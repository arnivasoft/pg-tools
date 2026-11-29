//! İçe aktarma Docker testleri (`PGT_TEST_URLS` yoksa atlanır): `csv_target` vakaları (Task 4) ve yürütücü (Task 6):
//! temel yükleme ve olay sırası, kimlik/üretilmiş kolon, hatalı kayıt ve SQLSTATE eşlemesi, TRUNCATE, iptal, kanal
//! kopması ve kapılar. Büyük dosyalar test içinde `TempDir`'de üretilir ve silinir.
//!
//! Her test kendi veritabanını (`pgt_csv_<ana sürüm>_<etiket>`) ve rollerini (`pgt_csv_role_<etiket>…`) kurar;
//! temizlik `guarded` ile (önce veritabanı, sonra roller) başarısız doğrulamadan sonra da çalışır. Parola ve adres
//! hiçbir iletiye yazılmaz.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{
    PgOk, RecSink, assert_no_sessions, cleanup_with_roles, client, connected, count, create_db, csv_sessions, db_oid,
    each_server, guarded, ids, login_as, major, manager, oid_of, role, servers, sql, write_csv,
};
use pgt_core::ErrorPayload;
use pgt_core::connection::ConnectionManager;
use pgt_core::testing::admin_client;
use pgt_csv::{
    CSV_ONLY_TABLE_MSG, CsvFormat, CsvImportRequest, CsvOutcome, HINT_22P02, HINT_22P04, HINT_23502, HINT_23505,
    HINT_55P03, HINT_TRUNCATE_FK, NOTE_IDENTITY_ALWAYS, NOTE_NOT_NULL_UNMAPPED, SYSTEM_TABLE_MSG, target_columns,
};
use pgt_ddl::data::model::RelKind;
use pgt_ddl::{ObjectKind, ObjectRef, quote_ident};
use uuid::Uuid;

#[tokio::test(flavor = "multi_thread")]
async fn csv_target_kinds_flags_and_roles() {
    const TAG: &str = "tgt";
    let roles = vec![role(TAG, ""), role(TAG, "_own")];
    for ts in servers() {
        cleanup_with_roles(&ts, TAG, &roles).await;
        let maint = admin_client(&ts, &ts.config.maintenance_db).await;
        for r in &roles {
            sql(&maint, &format!("CREATE ROLE {}", quote_ident(r))).await;
        }
        let db = create_db(&ts, TAG).await;
        let (ts2, roles2) = (ts.clone(), roles.clone());
        let body = async move {
            let ts = ts2;
            let ver = major(&ts).await;
            let c = client(&ts, &db).await;
            let (other, owner) = (quote_ident(&roles2[0]), quote_ident(&roles2[1]));
            sql(
                &c,
                &format!(
                    "CREATE TABLE t_plain (id int PRIMARY KEY, v text);
                     CREATE TABLE t_part (id int, v text) PARTITION BY RANGE (id);
                     CREATE TABLE t_part_1 PARTITION OF t_part FOR VALUES FROM (0) TO (100);
                     CREATE VIEW v_t AS SELECT * FROM t_plain;
                     CREATE MATERIALIZED VIEW mv_t AS SELECT * FROM t_plain;
                     CREATE FOREIGN DATA WRAPPER pgt_csv_fdw;
                     CREATE SERVER pgt_csv_srv FOREIGN DATA WRAPPER pgt_csv_fdw;
                     CREATE FOREIGN TABLE ft (a int) SERVER pgt_csv_srv;
                     CREATE TABLE t_rls (id int, v text);
                     ALTER TABLE t_rls ENABLE ROW LEVEL SECURITY;
                     ALTER TABLE t_rls OWNER TO {owner};
                     GRANT USAGE ON SCHEMA public TO {other}, {owner};
                     GRANT SELECT, INSERT ON t_plain, t_rls TO {other};"
                ),
            )
            .await;
            let db_oid = db_oid(&ts, &db).await;
            let mgr = Arc::new(ConnectionManager::new());
            mgr.connect(ts.config.clone(), ts.password.clone()).await.expect("yönetici bağlanamadı");

            // Yalın tablo: etiketsiz `production = false`, etiketli `true`; süper kullanıcı TRUNCATE edebilir.
            let plain = oid_of(&c, "t_plain").await;
            let f = manager(mgr.clone(), &ts.config, db_oid, false, None);
            let t = f.ok(ObjectKind::Table, plain).await;
            assert_eq!((t.production, t.rls_active, t.can_truncate, t.source.locked), (false, false, true, false));
            assert_eq!((t.source.relkind, t.source.name.as_str()), (RelKind::Table, "t_plain"));
            assert_eq!(t.source.object, ObjectRef { kind: ObjectKind::Table, oid: plain });
            let prod = manager(mgr.clone(), &ts.config, db_oid, true, Some("production"));
            let t = prod.ok(ObjectKind::Table, plain).await;
            assert!(t.production && t.source.locked && t.can_truncate);

            // Bölümlü tablo (`p`) ve bölüm (`r`; Explorer `Partition` türüyle de gönderir).
            let part = oid_of(&c, "t_part").await;
            assert_eq!(f.ok(ObjectKind::Table, part).await.source.relkind, RelKind::Partitioned);
            let part1 = oid_of(&c, "t_part_1").await;
            for kind in [ObjectKind::Table, ObjectKind::Partition] {
                let t = f.ok(kind, part1).await;
                assert_eq!((t.source.relkind, t.source.object.kind), (RelKind::Table, kind));
            }

            // Görünüm, MV, yabancı tablo → `invalid_request` (`object`).
            let only_table = ("invalid_request".to_string(), Some("object".to_string()), CSV_ONLY_TABLE_MSG.to_string());
            for (kind, name) in
                [(ObjectKind::View, "v_t"), (ObjectKind::MaterializedView, "mv_t"), (ObjectKind::ForeignTable, "ft")]
            {
                assert_eq!(f.err(kind, oid_of(&c, name).await).await, only_table, "tür {kind:?}");
            }
            // Yabancı tablo `Table` türüyle gelse de `relkind` reddeder; tablo olmayan tür yüklenmeden reddedilir.
            assert_eq!(f.err(ObjectKind::Table, oid_of(&c, "ft").await).await, only_table);
            assert_eq!(f.err(ObjectKind::Sequence, plain).await, only_table);
            // `Table` türüyle gelen r/p/v/m/f dışı oid (sequence, indeks) da aynı reddi alır (spec §3.5).
            sql(&c, "CREATE SEQUENCE s_csv").await;
            assert_eq!(f.err(ObjectKind::Table, oid_of(&c, "s_csv").await).await, only_table);
            assert_eq!(f.err(ObjectKind::Table, oid_of(&c, "t_plain_pkey").await).await, only_table);

            // Sistem şeması.
            let pg_class = oid_of(&c, "pg_catalog.pg_class").await;
            let system = ("invalid_request".to_string(), Some("object".to_string()), SYSTEM_TABLE_MSG.to_string());
            assert_eq!(f.err(ObjectKind::Table, pg_class).await, system);

            // Var olmayan oid.
            assert_eq!(f.err(ObjectKind::Table, 3_999_999_999).await.0, "not_found");

            // Üretilmiş kolon (PG 12+): `insertable = false`, hedef kolonlarda yok.
            if ver >= 12 {
                sql(&c, "CREATE TABLE t_gen (id int, g int GENERATED ALWAYS AS (id * 2) STORED, v text)").await;
                let t = f.ok(ObjectKind::Table, oid_of(&c, "t_gen").await).await;
                let g = t.source.columns.iter().find(|c| c.name == "g").unwrap();
                assert!(g.generated && !g.insertable);
                let names: Vec<&str> = target_columns(&t.source).iter().map(|c| c.name.as_str()).collect();
                assert_eq!(names, ["id", "v"]);
            }

            // RLS: süper kullanıcı atlar.
            let rls = oid_of(&c, "t_rls").await;
            assert!(!f.ok(ObjectKind::Table, rls).await.rls_active);
            // Sahip olmayan rol: RLS etkin; TRUNCATE yetkisi yok.
            let (of, omgr) = login_as(&ts, &c, &roles2[0], db_oid).await;
            assert!(of.ok(ObjectKind::Table, rls).await.rls_active);
            let t = of.ok(ObjectKind::Table, plain).await;
            assert!(!t.can_truncate && !t.rls_active);
            // Sahip: FORCE yoksa atlar, FORCE ile tabidir.
            let (wf, wmgr) = login_as(&ts, &c, &roles2[1], db_oid).await;
            let t = wf.ok(ObjectKind::Table, rls).await;
            assert!(!t.rls_active && t.can_truncate);
            sql(&c, "ALTER TABLE t_rls FORCE ROW LEVEL SECURITY").await;
            assert!(wf.ok(ObjectKind::Table, rls).await.rls_active);
            assert!(!f.ok(ObjectKind::Table, rls).await.rls_active);

            omgr.disconnect(of.server);
            wmgr.disconnect(wf.server);
            mgr.disconnect(ts.config.id);
        };
        guarded(body, cleanup_with_roles(&ts, TAG, &roles)).await;
    }
}

// ---- yürütücü (Task 6) ----

fn header() -> CsvFormat {
    CsvFormat::default()
}

/// BOM + başlık + her 100. kayıttan önce iki boş satır + her 7. kayıtta çok satırlı tırnaklı `v`; `bad` kaydında
/// `id` = `x`. İkinci değer her kaydın başladığı fiziksel satırdır (dizin = kayıt − 1).
///
/// İkizi `src/errors.rs` testlerindedir (`hard_file`; birim testi bu ikiliye erişemez). İkisi aynı baytları üretmeli:
/// biri değişirse öteki de değişir (PG satırı 1586 ↔ kayıt 1234 eşlemesi ikisinde de sabittir).
fn hard_file(total: u64, bad: u64) -> (Vec<u8>, Vec<u64>) {
    let mut v = b"\xEF\xBB\xBFid,v\r\n".to_vec();
    let mut line = 2u64;
    let mut lines = Vec::new();
    for i in 1..=total {
        if i % 100 == 0 {
            v.extend_from_slice(b"\n\r\n");
            line += 2;
        }
        lines.push(line);
        let id = if i == bad { "x".to_string() } else { i.to_string() };
        if i % 7 == 0 {
            v.extend(format!("{id},\"çok\nsatırlı\r\nalan {i}\"\n").bytes());
            line += 3;
        } else {
            v.extend(format!("{id},düz {i}\r\n").bytes());
            line += 1;
        }
    }
    (v, lines)
}

#[tokio::test(flavor = "multi_thread")]
async fn import_basic_identity_and_generated() {
    each_server("imp", |ts, db| async move {
        let ver = major(&ts).await;
        let c = client(&ts, &db).await;
        sql(
            &c,
            "CREATE TABLE t (id int PRIMARY KEY, v text, d date DEFAULT current_date, s serial);
             CREATE TABLE ti (id int GENERATED ALWAYS AS IDENTITY, v text);",
        )
        .await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();

        // Başlıklı `v,id,fazla`; `fazla` atlanır, `d` ve `s` varsayılanlarını alır.
        let body = "v,id,fazla\nbir,1,x\n\"iki, iki\",2,y\r\nüç,3,\"z\nz\"\n";
        let path = write_csv(dir.path(), "a.csv", body.as_bytes());
        let req = fx.request(&c, "t", &path, header(), &[Some("v"), Some("id"), None], false).await;
        let (s, shape) = fx.run(req).await;
        assert_eq!((s.outcome, s.records, s.rows, s.truncated), (CsvOutcome::Success, 3, Some(3), false));
        assert_eq!((s.error.as_ref(), s.failed_record.as_ref(), s.hint.as_ref()), (None, None, None));
        assert_eq!(s.bytes, body.len() as u64);
        assert!(s.notes.is_empty(), "{} not", s.notes.len());
        assert_eq!(shape, ["started", "Copy", "P", "Commit", "finished"]);
        let rows = c
            .query("SELECT id, v, d = current_date, s FROM t ORDER BY id", &[])
            .await
            .pg("satırlar")
            .iter()
            .map(|r| (r.get::<_, i32>(0), r.get::<_, String>(1), r.get::<_, bool>(2), r.get::<_, i32>(3)))
            .collect::<Vec<_>>();
        assert_eq!(
            rows,
            [(1, "bir".to_string(), true, 1), (2, "iki, iki".to_string(), true, 2), (3, "üç".to_string(), true, 3)]
        );
        assert_no_sessions(&admin_client(&ts, &ts.config.maintenance_db).await, &db).await;

        // `GENERATED ALWAYS` kimlik: değer olduğu gibi yazılır, plan notu gelir.
        let path = write_csv(dir.path(), "kimlik.csv", b"id,v\n100,a\n200,b\n");
        let req = fx.request(&c, "ti", &path, header(), &[Some("id"), Some("v")], false).await;
        let plan = fx.csv.import_plan(fx.server, fx.db, &req).await.unwrap();
        assert!(plan.notes.contains(&NOTE_IDENTITY_ALWAYS.replace("{ad}", "id")), "{} not", plan.notes.len());
        let (s, _) = fx.run(req).await;
        assert_eq!((s.outcome, s.rows), (CsvOutcome::Success, Some(2)));
        assert_eq!(ids(&c, "ti").await, [100, 200]);

        // Üretilmiş kolon (12+) eşleme hedefi olamaz.
        if ver >= 12 {
            sql(&c, "CREATE TABLE tg (id int, g int GENERATED ALWAYS AS (id * 2) STORED)").await;
            let path = write_csv(dir.path(), "uretilmis.csv", b"id,g\n1,2\n");
            let req = fx.request(&c, "tg", &path, header(), &[Some("id"), Some("g")], false).await;
            let p = fx.code(req, true, false).await;
            assert_eq!((p.code.as_str(), p.detail.as_deref()), ("invalid_request", Some("mapping[1]")));
            assert_eq!(count(&c, "tg").await, 0);
        }
        mgr.disconnect(ts.config.id);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn import_failed_record_and_sqlstates() {
    each_server("err", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(&c, "CREATE TABLE t (id int PRIMARY KEY, v text); CREATE TABLE tn (id int, n text NOT NULL);").await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();
        let both = [Some("id"), Some("v")];

        // 22P02, 1234. kayıt: PG'nin `line N`'i gönderilen kayıttır (spec §9.1); yeniden tarama fiziksel satırı bulur.
        let (bytes, lines) = hard_file(1300, 1234);
        let path = write_csv(dir.path(), "bozuk.csv", &bytes);
        let (s, _) = fx.run(fx.request(&c, "t", &path, header(), &both, false).await).await;
        assert_eq!(s.outcome, CsvOutcome::Failed);
        let error = s.error.clone().unwrap();
        assert_eq!((error.sqlstate.as_deref(), s.hint.as_deref()), (Some("22P02"), Some(HINT_22P02)));
        // Gerçek DbError: ileti gelir; CONTEXT (`where_`) ve konum aktarılmaz.
        assert!(!error.message.is_empty() && !error.message.contains("COPY t"));
        let json = serde_json::to_value(&error).unwrap();
        let keys: Vec<&String> = json.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["detail", "hint", "message", "sqlstate"]);
        assert!(!json.to_string().contains("line 1234"), "hata JSON'unda CONTEXT satırı var");
        let f = s.failed_record.clone().expect("hatalı kayıt bulunmalı");
        assert_eq!((f.record, f.line, f.column.as_deref()), (1234, lines[1233], Some("id")));
        assert!(f.raw.starts_with("x,") && !f.raw_truncated, "{f:?}");
        assert!(f.line > 1234 + 1, "fiziksel satır kayıt numarasından büyük olmalı");
        assert_eq!(count(&c, "t").await, 0);

        // PG satır sayacının ayrıntısı (§13): ilk kayıtta tırnak içi `\r` sayılır, sonra yalnız `\n`; seçilmeyen alanın
        // satır sonları gönderilmez. PG bu dosyada `line 5` der; eşleme 3. kaydı bulmalı.
        let path = write_csv(dir.path(), "satir.csv", b"id,v,w\n1,\"a\r\rb\nc\",s\n2,\"b\rc\",\"u\nv\"\nx,c,z\n");
        let (s, _) = fx.run(fx.request(&c, "t", &path, header(), &[Some("id"), Some("v"), None], false).await).await;
        assert_eq!(s.error.as_ref().and_then(|e| e.sqlstate.as_deref()), Some("22P02"));
        let f = s.failed_record.clone().expect("hatalı kayıt bulunmalı");
        assert_eq!((f.record, f.line, f.raw.as_str(), f.column.as_deref()), (3, 9, "x,c,z", Some("id")));
        // Hatalı kayıt çok satırlıysa PG kaydın son satırını bildirir; eşleme yine kaydın kendisini bulur.
        let path = write_csv(dir.path(), "cok.csv", b"id,v\n1,a\nx,\"b\nc\nd\"\n3,e\n");
        let (s, _) = fx.run(fx.request(&c, "t", &path, header(), &both, false).await).await;
        let f = s.failed_record.clone().expect("hatalı kayıt bulunmalı");
        assert_eq!((f.record, f.line, f.raw.as_str()), (2, 3, "x,\"b\nc\nd\""));
        assert_eq!(count(&c, "t").await, 0);

        // 23505: yinelenen anahtar; DETAIL gerçek DbError'dan gelir; kolon yok.
        let path = write_csv(dir.path(), "yinelenen.csv", b"id,v\n1,a\n2,b\n1,c\n");
        let (s, _) = fx.run(fx.request(&c, "t", &path, header(), &both, false).await).await;
        let error = s.error.clone().unwrap();
        assert_eq!((error.sqlstate.as_deref(), s.hint.as_deref()), (Some("23505"), Some(HINT_23505)));
        assert!(error.detail.is_some(), "23505 DETAIL bekleniyordu");
        let f = s.failed_record.clone().expect("hatalı kayıt bulunmalı");
        assert_eq!((f.record, f.line, f.column.as_deref(), f.raw.as_str()), (3, 4, None, "1,c"));
        assert_eq!(count(&c, "t").await, 0);

        // 23502: NOT NULL kolon eşlenmemiş; plan notu ve ipucu.
        let path = write_csv(dir.path(), "notnull.csv", b"id\n1\n");
        let req = fx.request(&c, "tn", &path, header(), &[Some("id")], false).await;
        let plan = fx.csv.import_plan(fx.server, fx.db, &req).await.unwrap();
        assert!(plan.notes.contains(&NOTE_NOT_NULL_UNMAPPED.replace("{ad}", "n")), "{} not", plan.notes.len());
        let (s, _) = fx.run(req).await;
        let sqlstate = s.error.as_ref().and_then(|e| e.sqlstate.clone());
        assert_eq!((s.outcome, sqlstate.as_deref(), s.hint.as_deref()), (CsvOutcome::Failed, Some("23502"), Some(HINT_23502)));
        assert_eq!(count(&c, "tn").await, 0);

        // Alan sayısı uyuşmazlığı: istemci `csv_shape` (PG'ye gönderilmeden), tablo boş.
        let path = write_csv(dir.path(), "sekil.csv", b"id,v\n1,a\n2,b,c\n3,d\n");
        let (s, _) = fx.run(fx.request(&c, "t", &path, header(), &both, false).await).await;
        let error = s.error.clone().unwrap();
        assert_eq!((s.outcome, error.sqlstate, s.hint.as_deref()), (CsvOutcome::Failed, None, Some(HINT_22P04)));
        assert_eq!(error.message, "Kayıt 2 (satır 3): 2 alan bekleniyordu, 3 bulundu.");
        let f = s.failed_record.unwrap();
        assert_eq!((f.record, f.line, f.raw.as_str(), f.column), (2, 3, "2,b,c", None));
        assert_eq!(count(&c, "t").await, 0);

        // 22P04 adayı (e ≠ q, `"a\"` sonrası satır sonu): istemci bölücüsü PG ile aynı kuralla tırnağı açık görür ve
        // `csv_shape` (kapanmamış tırnak) verir; kayıt PG'ye hiç gitmez (spec §13).
        let esc = CsvFormat { escape: "\\".into(), ..header() };
        let path = write_csv(dir.path(), "kacis.csv", b"id,v\n1,\"a\\\"\n2,b\n");
        let (s, _) = fx.run(fx.request(&c, "t", &path, esc, &both, false).await).await;
        let error = s.error.clone().unwrap();
        assert_eq!((s.outcome, error.sqlstate), (CsvOutcome::Failed, None));
        assert_eq!(error.message, "Kayıt 1 (satır 2'de başlayan) kapanmamış tırnakla bitiyor.");
        assert_eq!(s.failed_record.map(|f| (f.record, f.line)), Some((1, 2)));

        // COPY açılışında ret (kilit zaman aşımı, 55P03): tokio-postgres bağlantıyı kapatır, `ROLLBACK` `Closed`
        // döner; sonuç yine özgün SQLSTATE ve ipucudur.
        let locker = client(&ts, &db).await;
        sql(&locker, "BEGIN; LOCK TABLE t IN ACCESS EXCLUSIVE MODE").await;
        let path = write_csv(dir.path(), "kilit.csv", b"id,v\n1,a\n");
        let mut req = fx.request(&c, "t", &path, header(), &both, false).await;
        req.lock_timeout_ms = 300;
        let started = Instant::now();
        let (s, shape) = fx.run(req).await;
        let sqlstate = s.error.as_ref().and_then(|e| e.sqlstate.clone());
        assert_eq!((s.outcome, sqlstate.as_deref(), s.hint.as_deref()), (CsvOutcome::Failed, Some("55P03"), Some(HINT_55P03)));
        assert_eq!(s.failed_record, None);
        assert_eq!(shape, ["started", "Copy", "finished"]);
        assert!(started.elapsed() < Duration::from_secs(5), "ROLLBACK_TIMEOUT ile sınırlı olmalı");
        sql(&locker, "ROLLBACK").await;
        assert_eq!(count(&c, "t").await, 0);
        assert_no_sessions(&admin_client(&ts, &ts.config.maintenance_db).await, &db).await;
        mgr.disconnect(ts.config.id);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn import_truncate() {
    each_server("trn", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(
            &c,
            "CREATE TABLE t (id int PRIMARY KEY, v text);
             INSERT INTO t VALUES (1, 'eski1'), (2, 'eski2');
             CREATE TABLE snap AS SELECT * FROM t;
             CREATE TABLE par (id int, v text);
             CREATE TABLE chi () INHERITS (par);
             INSERT INTO par VALUES (1, 'p'); INSERT INTO chi VALUES (2, 'c');
             CREATE TABLE pt (id int, v text) PARTITION BY RANGE (id);
             CREATE TABLE pt_a PARTITION OF pt FOR VALUES FROM (0) TO (100);
             CREATE TABLE pt_b PARTITION OF pt FOR VALUES FROM (100) TO (200);
             INSERT INTO pt VALUES (1, 'a'), (150, 'b');
             CREATE TABLE ref (id int PRIMARY KEY);
             CREATE TABLE refc (r int REFERENCES ref);
             INSERT INTO ref VALUES (1); INSERT INTO refc VALUES (1);",
        )
        .await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();
        let both = [Some("id"), Some("v")];

        // Ön iptal (final inceleme I2): `csv_cancel` başlatmadan önce geldi. TRUNCATE'li iş dosya ve bağlantı açmadan
        // `cancelled` biter; olaylar yalnız `started` + `finished`; tablo değişmez; oturum açılmaz.
        let path = write_csv(dir.path(), "on_iptal.csv", b"id,v\n10,a\n");
        let req = fx.request(&c, "t", &path, header(), &both, true).await;
        let job = Uuid::new_v4();
        assert!(!fx.csv.cancel(job), "çalışan iş yok");
        let mut sink = RecSink::default();
        let s = fx.start_as(req, job, true, false, &mut sink).await.unwrap();
        assert_eq!((s.outcome, s.truncated, s.records, s.bytes, s.rows), (CsvOutcome::Cancelled, false, 0, 0, None));
        assert_eq!((s.error.as_ref(), s.failed_record.as_ref()), (None, None));
        assert_eq!(sink.shape(), ["started", "finished"]);
        assert_eq!(sink.finished(), Some(&s));
        assert_eq!(ids(&c, "t").await, [1, 2]);
        assert_no_sessions(&admin_client(&ts, &ts.config.maintenance_db).await, &db).await;

        // Son kayıtta başarısız yükleme: eski satırlar aynen geri gelir, `truncated = false`.
        let path = write_csv(dir.path(), "son.csv", b"id,v\n10,a\n11,b\nx,c\n");
        let (s, shape) = fx.run(fx.request(&c, "t", &path, header(), &both, true).await).await;
        assert_eq!((s.outcome, s.truncated), (CsvOutcome::Failed, false));
        assert_eq!(s.failed_record.as_ref().map(|f| f.record), Some(3));
        assert_eq!(shape, ["started", "Truncate", "Copy", "P", "finished"]);
        assert_eq!(count(&c, "(SELECT * FROM t EXCEPT ALL SELECT * FROM snap) x").await, 0);
        assert_eq!(count(&c, "(SELECT * FROM snap EXCEPT ALL SELECT * FROM t) x").await, 0);

        // Başarı: yalnız yeni satırlar kalır.
        let path = write_csv(dir.path(), "yeni.csv", b"id,v\n10,yeni\n11,yeni2\n");
        let (s, shape) = fx.run(fx.request(&c, "t", &path, header(), &both, true).await).await;
        assert_eq!((s.outcome, s.truncated, s.rows), (CsvOutcome::Success, true, Some(2)));
        assert_eq!(shape, ["started", "Truncate", "Copy", "P", "Commit", "finished"]);
        assert_eq!(ids(&c, "t").await, [10, 11]);

        // Kalıtım: `ONLY`; çocuk satırları kalır.
        let path = write_csv(dir.path(), "ust.csv", b"id,v\n5,yeni\n");
        let (s, _) = fx.run(fx.request(&c, "par", &path, header(), &both, true).await).await;
        assert_eq!((s.outcome, s.truncated), (CsvOutcome::Success, true));
        assert_eq!(ids(&c, "ONLY par").await, [5]);
        assert_eq!(ids(&c, "chi").await, [2]);

        // Bölümlü tablo: bölümler boşalır, yeni satırlar yönlendirilir.
        let path = write_csv(dir.path(), "bolum.csv", b"id,v\n5,x\n120,y\n");
        let (s, _) = fx.run(fx.request(&c, "pt", &path, header(), &both, true).await).await;
        assert_eq!((s.outcome, s.truncated), (CsvOutcome::Success, true));
        assert_eq!((ids(&c, "pt_a").await, ids(&c, "pt_b").await), (vec![5], vec![120]));

        // FK ile başvurulan tablo: 0A000 (TRUNCATE evresi) → FK ipucu; PG'nin DETAIL/HINT'i de gelir; tablo değişmez.
        let path = write_csv(dir.path(), "ref.csv", b"id\n2\n");
        let (s, shape) = fx.run(fx.request(&c, "ref", &path, header(), &[Some("id")], true).await).await;
        let error = s.error.clone().unwrap();
        assert_eq!(
            (s.outcome, error.sqlstate.as_deref(), s.hint.as_deref()),
            (CsvOutcome::Failed, Some("0A000"), Some(HINT_TRUNCATE_FK))
        );
        assert!(error.detail.is_some() && error.hint.is_some(), "PG DETAIL ve HINT bekleniyordu");
        assert_eq!((s.failed_record, s.truncated), (None, false));
        assert_eq!(shape, ["started", "Truncate", "finished"]);
        assert_eq!(ids(&c, "ref").await, [1]);
        mgr.disconnect(ts.config.id);
    })
    .await;
}

/// ~200 MB, 3 M kayıt (`id,v`).
fn big_file(dir: &Path) -> PathBuf {
    use std::io::Write;
    let path = dir.join("buyuk.csv");
    let mut w = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&path).unwrap());
    w.write_all(b"id,v\n").unwrap();
    let filler = "y".repeat(58);
    for i in 0..3_000_000u32 {
        writeln!(w, "{i},{filler}").unwrap();
    }
    w.flush().unwrap();
    path
}

#[tokio::test(flavor = "multi_thread")]
async fn import_cancel_and_channel_drop() {
    if servers().is_empty() {
        return;
    }
    // Dosya bir kez üretilir; `TempDir` test bitince (panikte de) silinir.
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let big = big_file(dir.path());
    assert!(std::fs::metadata(&big).unwrap().len() > 190_000_000);
    each_server("cnl", |ts, db| {
        let (big, _keep) = (big.clone(), dir.clone());
        async move {
            let c = client(&ts, &db).await;
            sql(&c, "CREATE TABLE t (id int, v text); INSERT INTO t SELECT g, 'eski' FROM generate_series(1, 3) g").await;
            let admin = admin_client(&ts, &ts.config.maintenance_db).await;
            let mgr = connected(&ts).await;
            let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
            let both = [Some("id"), Some("v")];

            // İptal (TRUNCATE'siz ve TRUNCATE'li): `bytes > 8 MiB` olan ilk ilerlemede.
            for truncate in [false, true] {
                let req = fx.request(&c, "t", &big, header(), &both, truncate).await;
                let job = Uuid::new_v4();
                let mut sink = RecSink { cancel: Some((&fx.csv, job, 8 << 20)), ..RecSink::default() };
                let s = fx.start_as(req, job, true, false, &mut sink).await.unwrap();
                let at = sink.cancelled_at.expect("iptal çağrılmalıydı");
                assert!(at.elapsed() < Duration::from_secs(3), "iptal {:?} sürdü", at.elapsed());
                assert_eq!((s.outcome, s.truncated, s.error.as_ref(), s.rows), (CsvOutcome::Cancelled, false, None, None));
                assert!(s.bytes > 8 << 20 && s.bytes < 190_000_000, "{}", s.bytes);
                assert_eq!(sink.finished(), Some(&s));
                assert!(!fx.csv.cancel(job), "iş kaydı silinmeli");
                assert_eq!(ids(&c, "t").await, [1, 2, 3], "truncate = {truncate}");
                assert_no_sessions(&admin, &db).await;
            }

            // Kanal kopması: ikinci `progress`'te `send` `false` → iptal.
            let req = fx.request(&c, "t", &big, header(), &both, false).await;
            let mut sink = RecSink { drop_at: Some(2), ..RecSink::default() };
            let s = fx.start_as(req, Uuid::new_v4(), true, false, &mut sink).await.unwrap();
            assert_eq!(s.outcome, CsvOutcome::Cancelled);
            assert_eq!(sink.progress, 2, "kanal kopunca ilerleme durmalı");
            assert_eq!(ids(&c, "t").await, [1, 2, 3]);
            assert_no_sessions(&admin, &db).await;
            mgr.disconnect(ts.config.id);
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn import_gates() {
    each_server("gat", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(&c, "CREATE TABLE t (id int PRIMARY KEY, v text)").await;
        let admin = admin_client(&ts, &ts.config.maintenance_db).await;
        let db_oid = db_oid(&ts, &db).await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid, false, None);
        let dir = tempfile::tempdir().unwrap();
        let both = [Some("id"), Some("v")];
        let path = write_csv(dir.path(), "a.csv", b"id,v\n1,a\n");
        let good = fx.request(&c, "t", &path, header(), &both, false).await;

        // Kilitli + var olmayan yol + bağlantısız sunucu → `locked` (dosya, katalog ve bağlantı açılmaz).
        let offline = Arc::new(ConnectionManager::new());
        let locked = manager(offline.clone(), &ts.config, db_oid, true, None);
        let missing = CsvImportRequest { path: dir.path().join("yok.csv").to_str().unwrap().into(), ..good.clone() };
        assert_eq!(locked.code(missing, true, true).await.code, "locked");
        // Kilitsiz bağlantısız sunucu → `not_connected`.
        let unlocked = manager(offline, &ts.config, db_oid, false, None);
        assert_eq!(unlocked.code(good.clone(), true, false).await.code, "not_connected");
        assert_eq!(csv_sessions(&admin, &db, false).await, 0);

        // `\` ve `.` ayırıcı (istemci kuralı, final inceleme I1) → `format.delimiter`; bağlantı açılmaz.
        for d in ["\\", "."] {
            let bad = CsvImportRequest { format: CsvFormat { delimiter: d.into(), ..header() }, ..good.clone() };
            let p = fx.code(bad, true, false).await;
            assert_eq!((p.code.as_str(), p.detail.as_deref()), ("invalid_request", Some("format.delimiter")));
        }
        assert_eq!(csv_sessions(&admin, &db, false).await, 0);

        // Onay her zaman istenir.
        assert_eq!(fx.code(good.clone(), false, false).await.code, "confirmation_required");
        // Üretim + TRUNCATE ad onayı ister; TRUNCATE'siz geçer.
        let prod = manager(mgr.clone(), &ts.config, db_oid, false, Some("production"));
        let truncating = CsvImportRequest { truncate: true, ..good.clone() };
        assert_eq!(prod.code(truncating, true, false).await.code, "production_confirmation_required");
        let (s, _) = prod.run(good.clone()).await;
        assert_eq!(s.outcome, CsvOutcome::Success);
        assert_eq!(ids(&c, "t").await, [1]);

        // Tablo tanımı değişti → `plan_changed`.
        let path2 = write_csv(dir.path(), "b.csv", b"id,v\n2,b\n");
        let stale = fx.request(&c, "t", &path2, header(), &both, false).await;
        sql(&c, "ALTER TABLE t ADD COLUMN z int").await;
        assert_eq!(fx.code(stale, true, false).await.code, "plan_changed");
        // Dosyaya bayt eklendi → `file_changed`.
        let req = fx.request(&c, "t", &path2, header(), &both, false).await;
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().append(true).open(&path2).unwrap();
            f.write_all(b"3,c\n").unwrap();
        }
        assert_eq!(fx.code(req, true, false).await.code, "file_changed");

        // Aynı `jobId` ile süren iş → `invalid`. İlk iş başka oturumun kilidinde bekler.
        let req = fx.request(&c, "t", &path2, header(), &both, false).await;
        let locker = client(&ts, &db).await;
        sql(&locker, "BEGIN; LOCK TABLE t IN ACCESS EXCLUSIVE MODE").await;
        let job = Uuid::new_v4();
        let mut first_sink = RecSink::default();
        let mut second_sink = RecSink::default();
        let slow = CsvImportRequest { lock_timeout_ms: 30_000, ..req.clone() };
        let first = fx.start_as(slow, job, true, false, &mut first_sink);
        let second = async {
            let deadline = Instant::now() + Duration::from_secs(20);
            while csv_sessions(&admin, &db, true).await == 0 {
                assert!(Instant::now() < deadline, "ilk iş kilitte beklemeye geçmedi");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let r = fx.start_as(req.clone(), job, true, false, &mut second_sink).await;
            sql(&locker, "ROLLBACK").await;
            r
        };
        let (first, second) = tokio::join!(first, second);
        assert_eq!(ErrorPayload::from(&second.unwrap_err()).code, "invalid");
        assert!(second_sink.events.is_empty());
        let first = first.unwrap();
        assert_eq!((first.outcome, first.rows), (CsvOutcome::Success, Some(2)));
        assert_eq!(ids(&c, "t").await, [1, 2, 3]);
        assert_no_sessions(&admin, &db).await;
        mgr.disconnect(ts.config.id);
    })
    .await;
}
