//! Ek Docker matrisi (Task 9; `PGT_TEST_URLS` yoksa atlanır): yetki, RLS, kilit bekleme, salt okunur veritabanı
//! varsayılanı, kodlamalar, `\.` satırları, hedef türleri, istemci bölücüsünün ham PG COPY ile karşılaştırması
//! (spec §9.2) ve yerelleştirilmiş `CONTEXT` varsayımı.
//!
//! Her test kendi veritabanını (`pgt_csv_<ana sürüm>_<etiket>`) ve rollerini (`pgt_csv_role_<etiket>…`) kurar;
//! `ALTER DATABASE` ayarları yalnız bu test veritabanlarına yazılır ve veritabanıyla birlikte silinir. Doğrulama
//! iletileri yalnız sayı, anahtar ve SQLSTATE yazar (fikstür değeri, ad, yol, PG iletisi ve SQL yazılmaz).

mod common;

use std::io::Cursor;
use std::pin::pin;
use std::time::{Duration, Instant};

use common::{
    PgOk, assert_no_sessions, cleanup_with_roles, client, connected, count, create_db, db_oid, each_server, guarded,
    ids, login_as, major, manager, oid_of, role, servers, sql, write_csv,
};
use futures_util::SinkExt;
use pgt_core::testing::admin_client;
use pgt_csv::{
    CsvEncoding, CsvFormat, CsvOutcome, CsvSummary, HINT_23514, HINT_42501, HINT_55P03, HINT_ENCODING, HINT_RLS,
    NOTE_NO_TRUNCATE_PRIV, NOTE_RLS,
};
use pgt_ddl::{ObjectKind, quote_ident, quote_literal};
use tokio_postgres::Client;

fn header() -> CsvFormat {
    CsvFormat::default()
}

fn sqlstate(s: &CsvSummary) -> Option<&str> {
    s.error.as_ref().and_then(|e| e.sqlstate.as_deref())
}

/// Tek kolonlu sorgunun metin değerleri (sırayla).
async fn texts(c: &Client, query: &str) -> Vec<Option<String>> {
    c.query(query, &[]).await.pg("metin sorgusu").iter().map(|r| r.get(0)).collect()
}

fn some(v: &[&str]) -> Vec<Option<String>> {
    v.iter().map(|s| Some(s.to_string())).collect()
}

// ---- yetki ve RLS ----

#[tokio::test(flavor = "multi_thread")]
async fn extra_privileges_and_rls() {
    const TAG: &str = "xprv";
    let roles = vec![role(TAG, "_ins"), role(TAG, "_trn"), role(TAG, "_rls")];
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
            let c = client(&ts, &db).await;
            let (ins, trn, rls) = (quote_ident(&roles2[0]), quote_ident(&roles2[1]), quote_ident(&roles2[2]));
            sql(
                &c,
                &format!(
                    "CREATE TABLE t (id int PRIMARY KEY, v text);
                     INSERT INTO t VALUES (1, 'eski');
                     CREATE TABLE t_rls (id int, v text);
                     ALTER TABLE t_rls ENABLE ROW LEVEL SECURITY;
                     CREATE POLICY p_all ON t_rls USING (true) WITH CHECK (true);
                     GRANT USAGE ON SCHEMA public TO {ins}, {trn}, {rls};
                     CREATE TABLE ts (id serial, v text);
                     GRANT SELECT ON t TO {ins};
                     GRANT SELECT, INSERT ON ts TO {ins};
                     GRANT SELECT, INSERT ON t TO {trn};
                     GRANT SELECT, INSERT ON t_rls TO {rls};"
                ),
            )
            .await;
            let db_oid = db_oid(&ts, &db).await;
            let dir = tempfile::tempdir().unwrap();
            let path = write_csv(dir.path(), "a.csv", b"id,v\n10,a\n11,b\n");
            let both = [Some("id"), Some("v")];

            // INSERT yetkisiz (tablo yetkisi yok): kolonlar `insertable = false` yüklenir; doğrulayıcı başlatmayı
            // bağlantı açılmadan `invalid_request` (`mapping[0]`) ile reddeder (spec §13.7, Task 9). Tablo değişmez.
            let (fx, m) = login_as(&ts, &c, &roles2[0], db_oid).await;
            let p = fx.code(fx.request(&c, "t", &path, header(), &both, false).await, true, false).await;
            assert_eq!((p.code.as_str(), p.detail.as_deref()), ("invalid_request", Some("mapping[0]")));
            assert_eq!(ids(&c, "t").await, [1]);
            // Sunucu 42501'i (Copy evresi): kolonlar yazılabilir ama `serial` varsayılanının sequence'ında USAGE yok;
            // COPY `nextval` çağrısında reddedilir → 42501 + ipucu; tablo boş.
            let seq_path = write_csv(dir.path(), "seq.csv", b"v\na\nb\n");
            let (s, shape) = fx.run(fx.request(&c, "ts", &seq_path, header(), &[Some("v")], false).await).await;
            assert_eq!((s.outcome, sqlstate(&s), s.hint.as_deref()), (CsvOutcome::Failed, Some("42501"), Some(HINT_42501)));
            // Ret veri akarken (ilk kayıtta) gelir: açılıştaki retten farklı olarak bir `progress` olayı görülür.
            assert_eq!(shape, ["started", "Copy", "P", "finished"]);
            assert_eq!((s.failed_record.is_some(), s.truncated), (true, false));
            assert_eq!(count(&c, "ts").await, 0);
            assert_no_sessions(&admin_client(&ts, &ts.config.maintenance_db).await, &db).await;
            m.disconnect(fx.server);

            // TRUNCATE yetkisiz (INSERT var): plan notu; Truncate evresinde 42501, aynı ipucu; tablo değişmez.
            let (fx, m) = login_as(&ts, &c, &roles2[1], db_oid).await;
            let req = fx.request(&c, "t", &path, header(), &both, true).await;
            let plan = fx.csv.import_plan(fx.server, fx.db, &req).await.unwrap();
            assert!(plan.notes.iter().any(|n| n == NOTE_NO_TRUNCATE_PRIV), "{} not", plan.notes.len());
            let (s, shape) = fx.run(req).await;
            assert_eq!((s.outcome, sqlstate(&s), s.hint.as_deref()), (CsvOutcome::Failed, Some("42501"), Some(HINT_42501)));
            assert_eq!(shape, ["started", "Truncate", "finished"]);
            assert!(!s.truncated);
            assert_eq!(ids(&c, "t").await, [1]);
            // Aynı rol TRUNCATE'siz yükleyebilir (yetki yalnız TRUNCATE'te eksik).
            let (s, _) = fx.run(fx.request(&c, "t", &path, header(), &both, false).await).await;
            assert_eq!((s.outcome, s.rows), (CsvOutcome::Success, Some(2)));
            assert_eq!(ids(&c, "t").await, [1, 10, 11]);
            m.disconnect(fx.server);

            // RLS (sahip olmayan rol, her şeye izin veren politika): hedef `rls_active`, plan notu; COPY evresinde
            // 0A000 → RLS ipucu; tablo boş.
            let (fx, m) = login_as(&ts, &c, &roles2[2], db_oid).await;
            assert!(fx.ok(ObjectKind::Table, oid_of(&c, "t_rls").await).await.rls_active);
            let req = fx.request(&c, "t_rls", &path, header(), &both, false).await;
            let plan = fx.csv.import_plan(fx.server, fx.db, &req).await.unwrap();
            assert!(plan.notes.iter().any(|n| n == NOTE_RLS), "{} not", plan.notes.len());
            let (s, shape) = fx.run(req).await;
            assert_eq!((s.outcome, sqlstate(&s), s.hint.as_deref()), (CsvOutcome::Failed, Some("0A000"), Some(HINT_RLS)));
            assert_eq!(shape, ["started", "Copy", "finished"]);
            assert_eq!(count(&c, "t_rls").await, 0);
            assert_no_sessions(&admin_client(&ts, &ts.config.maintenance_db).await, &db).await;
            m.disconnect(fx.server);
        };
        guarded(body, cleanup_with_roles(&ts, TAG, &roles)).await;
    }
}

// ---- kilit bekleme ve salt okunur veritabanı ----

#[tokio::test(flavor = "multi_thread")]
async fn extra_lock_timeout_then_success() {
    each_server("xlck", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(&c, "CREATE TABLE t (id int PRIMARY KEY, v text); INSERT INTO t VALUES (1, 'eski');").await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();
        let path = write_csv(dir.path(), "a.csv", b"id,v\n10,a\n");
        let mut req = fx.request(&c, "t", &path, header(), &[Some("id"), Some("v")], true).await;
        req.lock_timeout_ms = 500;

        // Yönetici oturumu ACCESS SHARE tutar; TRUNCATE ACCESS EXCLUSIVE bekler → 55P03 (Truncate evresi).
        let locker = client(&ts, &db).await;
        sql(&locker, "BEGIN; LOCK TABLE t IN ACCESS SHARE MODE").await;
        let started = Instant::now();
        let (s, shape) = fx.run(req.clone()).await;
        let took = started.elapsed();
        assert_eq!((s.outcome, sqlstate(&s), s.hint.as_deref()), (CsvOutcome::Failed, Some("55P03"), Some(HINT_55P03)));
        assert_eq!(shape, ["started", "Truncate", "finished"]);
        assert!(took < Duration::from_secs(5), "kilit hatası {took:?} sürdü");
        assert!(!s.truncated);

        // Kilit bırakılınca aynı istek başarılıdır.
        sql(&locker, "ROLLBACK").await;
        assert_eq!(ids(&c, "t").await, [1]);
        let (s, _) = fx.run(req).await;
        assert_eq!((s.outcome, s.truncated, s.rows), (CsvOutcome::Success, true, Some(1)));
        assert_eq!(ids(&c, "t").await, [10]);
        assert_no_sessions(&admin_client(&ts, &ts.config.maintenance_db).await, &db).await;
        mgr.disconnect(ts.config.id);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn extra_read_only_database_default_is_overridden() {
    each_server("xro", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(&c, "CREATE TABLE t (id int, v text)").await;
        // Yalnız bu test veritabanı; veritabanı silinince ayar da gider.
        sql(&c, &format!("ALTER DATABASE {} SET default_transaction_read_only = on", quote_ident(&db))).await;
        // Yeni oturum gerçekten salt okunurdur (ayar etkin): INSERT 25006.
        let fresh = client(&ts, &db).await;
        let e = fresh.batch_execute("INSERT INTO t VALUES (0, 'x')").await.expect_err("salt okunur olmalıydı");
        assert_eq!(e.code().map(|c| c.code()), Some("25006"));

        // `Transfer` oturumu `default_transaction_read_only = off` başlangıç seçeneğiyle veritabanı varsayılanını ezer.
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();
        let path = write_csv(dir.path(), "a.csv", b"id,v\n1,a\n2,b\n");
        let (s, _) = fx.run(fx.request(&c, "t", &path, header(), &[Some("id"), Some("v")], false).await).await;
        assert_eq!((s.outcome, s.rows, sqlstate(&s)), (CsvOutcome::Success, Some(2), None));
        assert_eq!(ids(&c, "t").await, [1, 2]);
        mgr.disconnect(ts.config.id);
    })
    .await;
}

// ---- kodlamalar ----

#[tokio::test(flavor = "multi_thread")]
async fn extra_encodings() {
    each_server("xenc", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(&c, "CREATE TABLE t (n serial, v text)").await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();
        let v = [Some("v")];
        let enc = |e: CsvEncoding| CsvFormat { encoding: e, ..header() };

        // LATIN1 `çöü` ve WIN1254 `ğüşıöçİĞŞ` → UTF8 veritabanında doğru metin.
        let latin1 = write_csv(dir.path(), "latin1.csv", b"v\n\xE7\xF6\xFC\n");
        let (s, _) = fx.run(fx.request(&c, "t", &latin1, enc(CsvEncoding::Latin1), &v, false).await).await;
        assert_eq!((s.outcome, s.rows), (CsvOutcome::Success, Some(1)));
        let win = write_csv(dir.path(), "win1254.csv", b"v\n\xF0\xFC\xFE\xFD\xF6\xE7\xDD\xD0\xDE\n");
        let (s, _) = fx.run(fx.request(&c, "t", &win, enc(CsvEncoding::Win1254), &v, false).await).await;
        assert_eq!((s.outcome, s.rows), (CsvOutcome::Success, Some(1)));
        assert!(texts(&c, "SELECT v FROM t ORDER BY n").await == some(&["çöü", "ğüşıöçİĞŞ"]), "çözülen metin farklı");
        sql(&c, "TRUNCATE t").await;

        // WIN1254 dosyası + UTF8 seçimi → 22021 + kodlama ipucu; tablo boş.
        let (s, _) = fx.run(fx.request(&c, "t", &win, header(), &v, false).await).await;
        assert_eq!((s.outcome, sqlstate(&s), s.hint.as_deref()), (CsvOutcome::Failed, Some("22021"), Some(HINT_ENCODING)));
        assert_eq!(count(&c, "t").await, 0);

        // WIN1252'de tanımsız 0x81 (çözücü tablosunda `None`): PG dönüşümü 22P05 verir + kodlama ipucu; tablo boş.
        let undefined = write_csv(dir.path(), "win1252.csv", b"v\nA\x81B\n");
        let (s, _) = fx.run(fx.request(&c, "t", &undefined, enc(CsvEncoding::Win1252), &v, false).await).await;
        assert_eq!((s.outcome, sqlstate(&s), s.hint.as_deref()), (CsvOutcome::Failed, Some("22P05"), Some(HINT_ENCODING)));
        assert_eq!(count(&c, "t").await, 0);
        mgr.disconnect(ts.config.id);
    })
    .await;
}

// ---- `\.` satırları ----

#[tokio::test(flavor = "multi_thread")]
async fn extra_end_of_data_marker_rows_load() {
    each_server("xeod", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(&c, "CREATE TABLE t1 (n serial, v text); CREATE TABLE t2 (n serial, v text);").await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();
        let want = some(&["a", "\\.", "b", "\\."]);

        // K = 1: `a`, `\.`, `b`, `\.` (son satır, satır sonu yok) → 4 satır; `\.` dizge olarak (NULL değil).
        let path = write_csv(dir.path(), "k1.csv", b"v\na\n\\.\nb\n\\.");
        let (s, _) = fx.run(fx.request(&c, "t1", &path, header(), &[Some("v")], false).await).await;
        assert_eq!((s.outcome, s.records, s.rows), (CsvOutcome::Success, 4, Some(4)), "K = 1");
        assert!(texts(&c, "SELECT v FROM t1 ORDER BY n").await == want, "K = 1 değerleri farklı");

        // K = 2, yalnız ikinci kolon seçili ve o kolonda `\.`: izdüşüm K = 1 satırı üretir; yine tüm satırlar.
        let path = write_csv(dir.path(), "k2.csv", b"id,v\n1,a\n2,\\.\n3,b\n4,\\.");
        let (s, _) = fx.run(fx.request(&c, "t2", &path, header(), &[None, Some("v")], false).await).await;
        assert_eq!((s.outcome, s.records, s.rows), (CsvOutcome::Success, 4, Some(4)), "K = 2");
        assert!(texts(&c, "SELECT v FROM t2 ORDER BY n").await == want, "K = 2 değerleri farklı");
        mgr.disconnect(ts.config.id);
    })
    .await;
}

// ---- hedef türleri ----

#[tokio::test(flavor = "multi_thread")]
async fn extra_partition_targets() {
    each_server("xknd", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(
            &c,
            "CREATE TABLE pt (id int, v text) PARTITION BY RANGE (id);
             CREATE TABLE pt_a PARTITION OF pt FOR VALUES FROM (0) TO (100);
             CREATE TABLE pt_b PARTITION OF pt FOR VALUES FROM (100) TO (200);",
        )
        .await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();
        let both = [Some("id"), Some("v")];

        // Bölümlü tabloya yönlendirme: satırlar doğru bölümdedir.
        let path = write_csv(dir.path(), "yon.csv", b"id,v\n5,a\n150,b\n7,c\n");
        let (s, _) = fx.run(fx.request(&c, "pt", &path, header(), &both, false).await).await;
        assert_eq!((s.outcome, s.rows), (CsvOutcome::Success, Some(3)));
        assert_eq!((ids(&c, "pt_a").await, ids(&c, "pt_b").await), (vec![5, 7], vec![150]));
        sql(&c, "TRUNCATE pt").await;

        // Bölüme doğrudan yükleme: aralıktaki satırlar yüklenir.
        let path = write_csv(dir.path(), "bolum.csv", b"id,v\n1,a\n2,b\n");
        let (s, _) = fx.run(fx.request(&c, "pt_a", &path, header(), &both, false).await).await;
        assert_eq!((s.outcome, s.rows), (CsvOutcome::Success, Some(2)));
        assert_eq!(ids(&c, "pt").await, [1, 2]);
        sql(&c, "TRUNCATE pt").await;

        // Aralık dışı satır → 23514 (bölüm kısıtı) + CHECK ipucu; hatalı kayıt bulunur; tablo boş.
        let path = write_csv(dir.path(), "disi.csv", b"id,v\n1,a\n300,b\n3,c\n");
        let (s, _) = fx.run(fx.request(&c, "pt_a", &path, header(), &both, false).await).await;
        assert_eq!((s.outcome, sqlstate(&s), s.hint.as_deref()), (CsvOutcome::Failed, Some("23514"), Some(HINT_23514)));
        assert_eq!(s.failed_record.as_ref().map(|f| (f.record, f.line)), Some((2, 3)));
        assert_eq!(count(&c, "pt").await, 0);
        mgr.disconnect(ts.config.id);
    })
    .await;
}

// ---- karşılaştırmalı bölücü (spec §9.2) ----

/// Zor fikstür 1: `,` ayırıcı, `"` tırnak, `'` kaçış (e ≠ q), NULL `\N`, başlık, tek tip LF. Alan ortasında tırnak,
/// tırnak içi kaçışlar (`'"`, `''`, `'x`), e ≠ q iken `""` (kapanış + yeniden açılış), tırnak içi LF, boş ve tırnaklı
/// boş alanlar, tırnaksız ve tırnaklı `\N`, tırnak dışında `'`.
const CMP_1: &[u8] = b"a,b,c\n\
ab\"c,d\"e,x,\\N\n\
\"q'\"uote\",\"it''s\",\"'x\"\n\
\"a\"\"b\",\"\",\"\\N\"\n\
,\"line1\nline2\",\\N\n\
'plain,mid\"q,uo\"te,tail\n\
x,\"\",\n\
\"\"\"\",\"a\nb\nc\",\"\"\n";

/// Zor fikstür 2: `;` ayırıcı, `"` tırnak, `\` kaçış, NULL `\N`, başlık, tek tip LF. Tırnak içi `\"` ve `\\`, tırnak
/// dışında ham `\`, alan ortasında tırnak (içinde `;`), e ≠ q iken `""`, tırnak içi LF, tırnaklı `\N` ve `\t`.
const CMP_2: &[u8] = b"a;b;c\n\
\"x\\\"y\";\"back\\\\slash\";\\N\n\
mid\"dle;q\"x;\"semi;colon\";plain\n\
\"a\"\"b\";\"\";\"multi\nline\"\n\
\"\\N\";\\N;\"tab\\tand\\\\\"\n\
\\\\;x\\y;\n\
;;\n";

/// `import_start` (cmp_a) ile ham `copy_in` (cmp_b) aynı satırları ve NULL sayılarını üretmeli.
async fn compare(c: &Client, fx: &common::Fx, dir: &std::path::Path, key: &str, bytes: &[u8], format: CsvFormat) {
    sql(c, "TRUNCATE cmp_a; TRUNCATE cmp_b;").await;
    let path = write_csv(dir, &format!("{key}.csv"), bytes);
    let (s, _) = fx.run(fx.request(c, "cmp_a", &path, format.clone(), &[Some("a"), Some("b"), Some("c")], false).await).await;
    assert_eq!((s.outcome, sqlstate(&s)), (CsvOutcome::Success, None), "{key}: içe aktarma");

    let stmt = format!(
        "COPY cmp_b FROM STDIN WITH (FORMAT csv, HEADER true, DELIMITER {}, QUOTE {}, ESCAPE {}, NULL {})",
        quote_literal(&format.delimiter),
        quote_literal(&format.quote),
        quote_literal(&format.escape),
        quote_literal(&format.null_string),
    );
    let sink = c.copy_in::<_, Cursor<Vec<u8>>>(stmt.as_str()).await.pg("ham copy_in");
    let mut sink = pin!(sink);
    sink.as_mut().send(Cursor::new(bytes.to_vec())).await.pg("ham copy gönderimi");
    let raw_rows = sink.as_mut().finish().await.pg("ham copy bitişi");

    assert!(raw_rows > 0, "{key}: ham COPY satır yüklemedi");
    assert_eq!(s.rows, Some(raw_rows), "{key}: satır sayısı");
    let ab = count(c, "(SELECT * FROM cmp_a EXCEPT ALL SELECT * FROM cmp_b) x").await;
    let ba = count(c, "(SELECT * FROM cmp_b EXCEPT ALL SELECT * FROM cmp_a) x").await;
    assert_eq!((ab, ba), (0, 0), "{key}: istemci izdüşümü ham COPY'den farklı");
    let nulls = |t: &str| {
        format!("(SELECT 1 FROM {t}, LATERAL (VALUES (a), (b), (c)) v(x) WHERE x IS NULL) n")
    };
    let (na, nb) = (count(c, &nulls("cmp_a")).await, count(c, &nulls("cmp_b")).await);
    assert!(na > 0, "{key}: fikstürde NULL olmalı");
    assert_eq!(na, nb, "{key}: NULL sayısı");
}

#[tokio::test(flavor = "multi_thread")]
async fn extra_splitter_matches_raw_copy() {
    each_server("xcmp", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(&c, "CREATE TABLE cmp_a (a text, b text, c text); CREATE TABLE cmp_b (LIKE cmp_a);").await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();
        let f1 = CsvFormat { escape: "'".into(), null_string: "\\N".into(), ..header() };
        compare(&c, &fx, dir.path(), "fikstur1", CMP_1, f1).await;
        let f2 = CsvFormat { delimiter: ";".into(), escape: "\\".into(), null_string: "\\N".into(), ..header() };
        compare(&c, &fx, dir.path(), "fikstur2", CMP_2, f2).await;
        mgr.disconnect(ts.config.id);
    })
    .await;
}

// ---- yerelleştirilmiş CONTEXT ----

/// Denenecek İngilizce olmayan ileti yerelleri; imajda kurulu değilse `SET` 22023 ile reddedilir.
const LOCALES: [&str; 6] = ["tr_TR.UTF-8", "tr_TR.utf8", "de_DE.UTF-8", "de_DE.utf8", "fr_FR.UTF-8", "fr_FR.utf8"];

/// `'x'::int` hatasının iletisi (yalnız karşılaştırılır, yazılmaz).
async fn sample_message(c: &Client) -> String {
    let e = c.batch_execute("SELECT 'x'::int").await.expect_err("22P02 bekleniyordu");
    e.as_db_error().map(|d| d.message().to_string()).unwrap_or_default()
}

/// İletileri gerçekten çevrilen ilk yerel; yoksa `C`. İkinci değer: çeviri var mı.
async fn messages_locale(c: &Client) -> (&'static str, bool) {
    sql(c, "SET lc_messages = 'C'").await;
    let base = sample_message(c).await;
    for l in LOCALES {
        if c.batch_execute(&format!("SET lc_messages = {}", quote_literal(l))).await.is_ok() && sample_message(c).await != base {
            return (l, true);
        }
    }
    sql(c, "RESET lc_messages").await;
    ("C", false)
}

#[tokio::test(flavor = "multi_thread")]
async fn extra_localized_context_still_locates_record() {
    each_server("xloc", |ts, db| async move {
        let ver = major(&ts).await;
        let c = client(&ts, &db).await;
        sql(&c, "CREATE TABLE t (id int, v text)").await;
        let (locale, localized) = messages_locale(&c).await;
        // Yerel adı veri değildir; matriste hangi yerelin denenebildiği rapora girer.
        eprintln!("PG {ver}: lc_messages = {locale}, çeviri = {localized}");
        sql(&c, &format!("ALTER DATABASE {} SET lc_messages = {}", quote_ident(&db), quote_literal(locale))).await;

        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();
        let path = write_csv(dir.path(), "a.csv", b"id,v\n1,a\n2,\"b\nc\"\nx,d\n4,e\n");
        let (s, _) = fx.run(fx.request(&c, "t", &path, header(), &[Some("id"), Some("v")], false).await).await;
        assert_eq!(sqlstate(&s), Some("22P02"));
        let f = s.failed_record.as_ref().expect("hatalı kayıt bulunmalı (CONTEXT ayrıştırıldı)");
        assert_eq!((f.record, f.line, f.column.as_deref()), (3, 5, Some("id")));
        assert_eq!(count(&c, "t").await, 0);
        mgr.disconnect(ts.config.id);
    })
    .await;
}
