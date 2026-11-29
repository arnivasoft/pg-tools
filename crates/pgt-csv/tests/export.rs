//! Dışa aktarma Docker testleri (`PGT_TEST_URLS` yoksa atlanır; Task 7): dışa → içe gidiş-dönüş (uç değerli fikstür,
//! 12 seçenek temsilcisi), kodlama, kayıt sayımı, satır sonu, `ONLY`/bölümlü tablo, üretilmiş kolon, kolon alt kümesi,
//! iptal (2 M satır), kilitli sunucu, yetki, bayat `fingerprint` ve `pg-tools csv` oturumu.
//!
//! Her test kendi veritabanını (`pgt_csv_<ana sürüm>_<etiket>`) kurar; temizlik `guarded` ile başarısız doğrulamadan
//! sonra da çalışır. Çıktı dosyaları `TempDir`'dedir ve test bitince silinir. Doğrulama iletileri yalnız sayı, anahtar
//! ve seçenek dizinini yazar (fikstür değeri, yol ve SQL yazılmaz).

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use common::{
    APP, Fx, RecSink, assert_no_sessions, cleanup_with_roles, client, connected, count, create_db, csv_sessions,
    db_oid, each_server, guarded, login_as, major, manager, role, servers, sql,
};
use pgt_core::ErrorPayload;
use pgt_core::testing::admin_client;
use pgt_csv::{
    CsvEncoding, CsvExportRequest, CsvFormat, CsvOutcome, CsvSummary, EXPORT_TARGET_MSG, HINT_EXPORT_ENCODING,
    HINT_EXPORT_SELECT,
};
use pgt_ddl::{quote_ident, quote_literal};
use tokio_postgres::Client;
use uuid::Uuid;

/// UTF8, başlıklı, varsayılan ayırıcı/tırnak.
fn header() -> CsvFormat {
    CsvFormat::default()
}

fn no_tmp(dir: &Path) -> bool {
    std::fs::read_dir(dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".tmp"))
}

/// Dışa aktarma yardımcıları (ortak `Fx` üzerinde).
impl Fx {
    async fn export_req(
        &self,
        c: &Client,
        table: &str,
        path: &Path,
        format: CsvFormat,
        bom: bool,
        columns: Option<&[&str]>,
    ) -> CsvExportRequest {
        let src = self.source(c, table).await;
        CsvExportRequest {
            path: path.to_str().unwrap().to_string(),
            object: src.object,
            fingerprint: src.fingerprint,
            columns: columns.map(|cols| cols.iter().map(|s| s.to_string()).collect()),
            format,
            bom,
        }
    }

    /// Başlatma; özet son olayla aynı olmalı.
    async fn export(&self, req: CsvExportRequest, sink: &mut RecSink<'_>) -> CsvSummary {
        let s = self
            .csv
            .export_start(self.server, self.db, req, Uuid::new_v4(), sink)
            .await
            .unwrap_or_else(|e| panic!("komut hatası: {e:?}"));
        assert_eq!(sink.finished(), Some(&s), "finished son olay ve özetle aynı olmalı");
        s
    }

    /// Başarılı olmalı; `outputPath` istek yoludur.
    async fn export_ok(&self, req: CsvExportRequest) -> (CsvSummary, Vec<String>) {
        let path = req.path.clone();
        let mut sink = RecSink::default();
        let s = self.export(req, &mut sink).await;
        assert_eq!(s.outcome, CsvOutcome::Success, "{s:?}");
        assert_eq!((s.error.as_ref(), s.failed_record.as_ref(), s.truncated), (None, None, false));
        assert_eq!(s.rows, Some(s.records));
        assert_eq!(s.output_path.as_deref(), Some(path.as_str()));
        assert_eq!(s.bytes, std::fs::metadata(&path).unwrap().len());
        (s, sink.shape())
    }

    async fn export_code(&self, req: CsvExportRequest) -> ErrorPayload {
        let mut sink = RecSink::default();
        match self.csv.export_start(self.server, self.db, req, Uuid::new_v4(), &mut sink).await {
            Ok(s) => panic!("komut hatası bekleniyordu: {s:?}"),
            Err(e) => {
                assert!(sink.events.is_empty(), "komut hatasında olay gönderilmez");
                ErrorPayload::from(&e)
            }
        }
    }
}

/// `a` ile `b` arasında iki yönlü `EXCEPT ALL` boş.
async fn assert_same(c: &Client, a: &str, b: &str, key: &str) {
    let ab = count(c, &format!("(SELECT * FROM {a} EXCEPT ALL SELECT * FROM {b}) x")).await;
    let ba = count(c, &format!("(SELECT * FROM {b} EXCEPT ALL SELECT * FROM {a}) x")).await;
    assert_eq!((ab, ba), (0, 0), "gidiş-dönüş farkı: {key}");
}

/// Dosyayı aynı biçimle `copy` tablosuna (boşaltılmış) içe aktarır; eşleme kolon sırasıyla tüm kolonlardır.
async fn import_back(fx: &Fx, c: &Client, copy: &str, path: &Path, format: CsvFormat, cols: &[Option<&str>], key: &str) {
    sql(c, &format!("TRUNCATE {copy}")).await;
    let req = fx.request(c, copy, path, format, cols, false).await;
    let (s, _) = fx.run(req).await;
    assert_eq!(s.outcome, CsvOutcome::Success, "içe aktarma başarısız: {key} ({:?})", s.error.as_ref().and_then(|e| e.sqlstate.clone()));
}

const RT_COLS: [&str; 12] = ["i", "b", "n", "f", "t", "y", "j", "a", "ts", "iv", "bo", "u"];

/// Gidiş-dönüş fikstürü: 12 tip; `float8` uç değerleri ve 15 haneyi aşan değerler; `text` virgül, tırnak, CR, LF,
/// CRLF, `\.`, Türkçe, bidi, `'` ve boş dizge; tümü NULL bir satır.
async fn rt_fixture(c: &Client) {
    sql(
        c,
        "CREATE TABLE rt (i int, b bigint, n numeric(30,10), f float8, t text, y bytea, j jsonb, a int[],
                          ts timestamptz, iv interval, bo bool, u uuid);
         CREATE TABLE rt_copy (LIKE rt);",
    )
    .await;
    let texts = [",", "\"", "\r", "\n", "\r\n", "\\.", "ğüşİı", "\u{202E}abc", "", "o'k", "a,\"b\"\r\nc"];
    let floats = [
        "'1e308'",
        "'-0'",
        "'5e-324'",
        "'NaN'",
        "'Infinity'",
        "'-Infinity'",
        "0.1::float8 + 0.2::float8",
        "1::float8 / 3",
        "'-1.7976931348623157e308'",
    ];
    let numerics = ["12345678901234567890.0123456789", "-0.0000000001", "0", "'NaN'"];
    let jsons = [r#"{"k": "v,\"x\"", "n": [1, 2.50, null]}"#, "[]", r#""a\nb""#, "{}"];
    let arrays = ["{1,2,3}", "{}", "{1,NULL,-3}", "{{1,2},{3,4}}"];
    let stamps = ["2024-02-29 12:34:56.789123+03", "infinity", "1970-01-01 00:00:00+00", "2000-06-15 23:59:59.5-07:30"];
    let intervals = ["1 year 2 mons 3 days 04:05:06.789", "-1 day +02:00", "0", "-178000000 years"];
    let mut stmt = String::from("INSERT INTO rt VALUES ");
    for (k, t) in texts.iter().enumerate() {
        if k > 0 {
            stmt.push_str(", ");
        }
        stmt.push_str(&format!(
            "({k}, {}, {}::numeric, ({})::float8, {}, '\\x00ff0a0d2c22{k:02x}'::bytea, {}::jsonb, {}::int[], {}::timestamptz,
              {}::interval, {}, md5('{k}')::uuid)",
            i64::MAX - k as i64,
            numerics[k % numerics.len()],
            floats[k % floats.len()],
            quote_literal(t),
            quote_literal(jsons[k % jsons.len()]),
            quote_literal(arrays[k % arrays.len()]),
            quote_literal(stamps[k % stamps.len()]),
            quote_literal(intervals[k % intervals.len()]),
            k % 2 == 0,
        ));
    }
    stmt.push_str(", (NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL)");
    sql(c, &stmt).await;
}

/// Spec §8 seçenek matrisinden (ayırıcı × tırnak × kaçış × NULL × başlık) 12 temsilci: her değer en az üç kez.
fn option_matrix() -> Vec<CsvFormat> {
    let rows: [(&str, &str, &str, &str, bool); 12] = [
        (",", "\"", "\"", "", true),
        (",", "\"", "\\", "\\N", false),
        (";", "\"", "\"", "\\N", true),
        (";", "'", "\\", "", false),
        ("\t", "\"", "\"", "", false),
        ("\t", "'", "'", "\\N", true),
        ("|", "\"", "\\", "", true),
        ("|", "'", "'", "", false),
        (",", "'", "\\", "\\N", true),
        (";", "\"", "\\", "", true),
        ("\t", "'", "\\", "\\N", false),
        ("|", "\"", "\"", "\\N", false),
    ];
    rows.iter()
        .map(|(d, q, e, n, h)| CsvFormat {
            delimiter: d.to_string(),
            quote: q.to_string(),
            escape: e.to_string(),
            header: *h,
            null_string: n.to_string(),
            encoding: CsvEncoding::Utf8,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn export_round_trip_and_option_matrix() {
    each_server("ert", |ts, db| async move {
        let c = client(&ts, &db).await;
        rt_fixture(&c).await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();
        let total = count(&c, "rt").await as u64;
        let mapping: Vec<Option<&str>> = RT_COLS.iter().map(|c| Some(*c)).collect();

        // UTF8 + başlık + BOM; başlık eşlemesiyle geri içe aktarma.
        let path = dir.path().join("rt.csv");
        let req = fx.export_req(&c, "rt", &path, header(), true, None).await;
        let (s, shape) = fx.export_ok(req).await;
        assert_eq!(s.rows, Some(total));
        assert_eq!(shape, ["started", "Copy", "P", "finished"]);
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"\xEF\xBB\xBFi,b,n,f,t,y,j,a,ts,iv,bo,u\n"), "BOM + başlık");
        let preview = fx.csv.inspect(path.to_str().unwrap(), &header()).await.unwrap();
        assert!(preview.bom);
        assert_eq!(preview.header.as_deref().map(|h| h.len()), Some(12));
        import_back(&fx, &c, "rt_copy", &path, header(), &mapping, "utf8-bom").await;
        assert_same(&c, "rt", "rt_copy", "utf8-bom").await;
        // NULL ile `''` ayrımı korunur.
        assert_eq!(count(&c, "rt_copy WHERE t IS NULL").await, 1);
        assert_eq!(count(&c, "rt_copy WHERE t = ''").await, 1);
        // `float8` bitleri aynı (PG 10–11'de de: `extra_float_digits = 3`).
        assert_eq!(
            count(&c, "rt r JOIN rt_copy k ON r.i = k.i WHERE r.f IS DISTINCT FROM k.f OR r.f::text <> k.f::text").await,
            0,
            "float8 farkı"
        );

        // Seçenek matrisi.
        for (k, format) in option_matrix().into_iter().enumerate() {
            let key = format!("seçenek {k}");
            let path = dir.path().join(format!("m{k}.csv"));
            let req = fx.export_req(&c, "rt", &path, format.clone(), false, None).await;
            let (s, _) = fx.export_ok(req).await;
            assert_eq!(s.rows, Some(total), "{key}");
            import_back(&fx, &c, "rt_copy", &path, format, &mapping, &key).await;
            assert_same(&c, "rt", "rt_copy", &key).await;
        }
        assert!(no_tmp(dir.path()));
        mgr.disconnect(ts.config.id);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn export_encoding_counts_and_line_endings() {
    each_server("eenc", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(
            &c,
            "CREATE TABLE tr (id int, v text); INSERT INTO tr VALUES (1, 'ğüşİı');
             CREATE TABLE tr_copy (LIKE tr);
             CREATE TABLE te (v text); INSERT INTO te SELECT 'a' FROM generate_series(1, 1000); INSERT INTO te VALUES ('€');
             CREATE TABLE tm (id int, v text);
             INSERT INTO tm VALUES (1, E'a\\nb\\nc'), (2, E'x\\r\\ny'), (3, NULL), (4, ''), (5, E'\\r');
             CREATE TABLE t0 (id int, v text);
             CREATE TABLE tl (id int, v text); INSERT INTO tl VALUES (1, E'a\\r\\nb'), (2, 'c'), (3, NULL), (4, '');",
        )
        .await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();

        // WIN1254: `ğüşİı` → F0 FC FE DD FD; geri içe aktarma (WIN1254) eşittir.
        let win = CsvFormat { encoding: CsvEncoding::Win1254, ..header() };
        let path = dir.path().join("win.csv");
        fx.export_ok(fx.export_req(&c, "tr", &path, win.clone(), false, None).await).await;
        assert_eq!(std::fs::read(&path).unwrap(), b"id,v\n1,\xF0\xFC\xFE\xDD\xFD\n");
        import_back(&fx, &c, "tr_copy", &path, win, &[Some("id"), Some("v")], "win1254").await;
        assert_same(&c, "tr", "tr_copy", "win1254").await;

        // LATIN5'te `€` yok: 22P05 + ipucu; `.tmp` silinir ve hedef oluşmaz.
        let latin5 = CsvFormat { encoding: CsvEncoding::Latin5, ..header() };
        let path = dir.path().join("euro.csv");
        let mut sink = RecSink::default();
        let s = fx.export(fx.export_req(&c, "te", &path, latin5, false, None).await, &mut sink).await;
        let sqlstate = s.error.as_ref().and_then(|e| e.sqlstate.clone());
        assert_eq!(
            (s.outcome, sqlstate.as_deref(), s.hint.as_deref(), s.rows),
            (CsvOutcome::Failed, Some("22P05"), Some(HINT_EXPORT_ENCODING), None)
        );
        assert!(s.output_path.is_none() && s.failed_record.is_none());
        assert!(!path.exists() && no_tmp(dir.path()));

        // Kayıt sayımı: çok satırlı alanlara rağmen tablo satır sayısı; başlıksızda da aynı.
        for h in [true, false] {
            let path = dir.path().join(format!("tm{h}.csv"));
            let (s, _) = fx.export_ok(fx.export_req(&c, "tm", &path, CsvFormat { header: h, ..header() }, false, None).await).await;
            assert_eq!((s.records, s.rows), (5, Some(5)), "başlık = {h}");
        }
        // 0 satırlı tablo: başlıklı dosya tek satırdır; başlıksız dosya boştur.
        let path = dir.path().join("bos.csv");
        let (s, shape) = fx.export_ok(fx.export_req(&c, "t0", &path, header(), false, None).await).await;
        assert_eq!((s.rows, std::fs::read(&path).unwrap()), (Some(0), b"id,v\n".to_vec()));
        assert_eq!(shape, ["started", "Copy", "P", "finished"]);
        let path = dir.path().join("bos2.csv");
        let (s, shape) =
            fx.export_ok(fx.export_req(&c, "t0", &path, CsvFormat { header: false, ..header() }, false, None).await).await;
        assert_eq!((s.rows, s.bytes), (Some(0), 0));
        assert_eq!(shape, ["started", "Copy", "finished"]);

        // Satır sonu: kayıt sonları `\n`; `\r\n` yalnız tırnaklı veride. NULL boş ve tırnaksız, `''` → `""`.
        let path = dir.path().join("lf.csv");
        let req = fx.export_req(&c, "tl", &path, header(), false, None).await;
        fx.export_ok(req).await;
        assert_eq!(std::fs::read(&path).unwrap(), b"id,v\n1,\"a\r\nb\"\n2,c\n3,\n4,\"\"\n");

        // Kolon alt kümesi ve sırası.
        let path = dir.path().join("alt.csv");
        let req = fx.export_req(&c, "tl", &path, header(), false, Some(&["v", "id"])).await;
        fx.export_ok(req).await;
        let text = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
        assert!(text.starts_with("v,id\n\"a\r\nb\",1\nc,2\n"), "alt küme");
        assert!(no_tmp(dir.path()));
        mgr.disconnect(ts.config.id);
    })
    .await;
}

/// Dosyanın başlıktan sonraki satırları, sıralı.
fn sorted_lines(path: &Path) -> Vec<String> {
    let text = String::from_utf8(std::fs::read(path).unwrap()).unwrap();
    let mut lines: Vec<String> = text.lines().skip(1).map(str::to_string).collect();
    lines.sort();
    lines
}

#[tokio::test(flavor = "multi_thread")]
async fn export_table_kinds_and_generated() {
    each_server("ekind", |ts, db| async move {
        let ver = major(&ts).await;
        let c = client(&ts, &db).await;
        sql(
            &c,
            "CREATE TABLE par (id int); CREATE TABLE chi () INHERITS (par);
             INSERT INTO par VALUES (1); INSERT INTO chi VALUES (2);
             CREATE TABLE pt (id int) PARTITION BY RANGE (id);
             CREATE TABLE pt_a PARTITION OF pt FOR VALUES FROM (0) TO (100);
             CREATE TABLE pt_b PARTITION OF pt FOR VALUES FROM (100) TO (200);
             INSERT INTO pt VALUES (1), (150);",
        )
        .await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();

        // Kalıtım: `ONLY`; çocuk satırları yok. Bölümlü tablo tüm bölümleri verir.
        let path = dir.path().join("par.csv");
        let (s, _) = fx.export_ok(fx.export_req(&c, "par", &path, header(), false, None).await).await;
        assert_eq!((s.rows, sorted_lines(&path)), (Some(1), vec!["1".to_string()]));
        let path = dir.path().join("pt.csv");
        let (s, _) = fx.export_ok(fx.export_req(&c, "pt", &path, header(), false, None).await).await;
        assert_eq!((s.rows, sorted_lines(&path)), (Some(2), vec!["1".to_string(), "150".to_string()]));

        // Üretilmiş kolon (12+): `columns = None` iken dışa aktarılır; içe aktarmada atlanır ve yeniden hesaplanır.
        if ver >= 12 {
            sql(
                &c,
                "CREATE TABLE tg (id int, g int GENERATED ALWAYS AS (id * 2) STORED, v text);
                 INSERT INTO tg (id, v) VALUES (1, 'a'), (2, NULL);
                 CREATE TABLE tg_copy (LIKE tg INCLUDING GENERATED);",
            )
            .await;
            let path = dir.path().join("tg.csv");
            let (s, _) = fx.export_ok(fx.export_req(&c, "tg", &path, header(), false, None).await).await;
            assert_eq!(s.rows, Some(2));
            assert_eq!(std::fs::read(&path).unwrap()[..7], *b"id,g,v\n");
            assert_eq!(sorted_lines(&path), ["1,2,a", "2,4,"]);
            import_back(&fx, &c, "tg_copy", &path, header(), &[Some("id"), None, Some("v")], "üretilmiş").await;
            assert_same(&c, "tg", "tg_copy", "üretilmiş").await;
        }
        // PG 18: sanal üretilmiş kolon da SELECT listesindedir.
        if ver >= 18 {
            sql(&c, "CREATE TABLE tv (id int, g int GENERATED ALWAYS AS (id * 3) VIRTUAL); INSERT INTO tv (id) VALUES (2);")
                .await;
            let path = dir.path().join("tv.csv");
            fx.export_ok(fx.export_req(&c, "tv", &path, header(), false, None).await).await;
            assert_eq!(std::fs::read(&path).unwrap(), b"id,g\n2,6\n");
        }
        mgr.disconnect(ts.config.id);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn export_cancel_and_session() {
    each_server("ecnl", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(&c, "CREATE TABLE big AS SELECT g AS id, repeat('y', 40) AS v FROM generate_series(1, 2000000) g").await;
        let admin = admin_client(&ts, &ts.config.maintenance_db).await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.csv");
        let old = b"eski icerik\n".to_vec();
        std::fs::write(&path, &old).unwrap();

        // İlk `progress`'te: önce yönetici bağlantısından oturum sayılır (iş sürerken), sonra iptal.
        let seen = Arc::new(AtomicI64::new(-1));
        let job = Uuid::new_v4();
        let req = fx.export_req(&c, "big", &path, header(), true, None).await;
        let (seen2, admin_ref, db_ref) = (seen.clone(), &admin, db.as_str());
        let hook = move || {
            let n = tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(csv_sessions(admin_ref, db_ref, false))
            });
            seen2.store(n, Ordering::SeqCst);
        };
        let mut sink =
            RecSink { cancel: Some((&fx.csv, job, 0)), on_first_progress: Some(Box::new(hook)), ..RecSink::default() };
        let s = fx.csv.export_start(fx.server, fx.db, req, job, &mut sink).await.unwrap();
        assert_eq!(seen.load(Ordering::SeqCst), 1, "iş sırasında tek {APP} oturumu görünmeli");
        let at = sink.cancelled_at.expect("iptal çağrılmalıydı");
        assert!(at.elapsed() < Duration::from_secs(3), "iptal {:?} sürdü", at.elapsed());
        assert_eq!((s.outcome, s.error.as_ref(), s.rows, s.output_path.as_ref()), (CsvOutcome::Cancelled, None, None, None));
        assert!(s.records < 2_000_000, "{}", s.records);
        assert_eq!(sink.finished(), Some(&s));
        assert!(!fx.csv.cancel(job), "iş kaydı silinmeli");
        // `.tmp` yok; var olan hedef değişmedi.
        assert!(no_tmp(dir.path()));
        assert_eq!(std::fs::read(&path).unwrap(), old);
        assert_no_sessions(&admin, &db).await;

        mgr.disconnect(ts.config.id);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn export_gates_and_locked_server() {
    each_server("egat", |ts, db| async move {
        let c = client(&ts, &db).await;
        sql(&c, "CREATE TABLE t (id int, v text); INSERT INTO t VALUES (1, 'a');").await;
        let db_oid = db_oid(&ts, &db).await;
        let mgr = connected(&ts).await;
        let fx = manager(mgr.clone(), &ts.config, db_oid, false, None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.csv");

        // Kilitli (ve üretim etiketli) sunucu: dışa aktarma serbesttir, onay istemez.
        let locked = manager(mgr.clone(), &ts.config, db_oid, true, Some("production"));
        let (s, _) = locked.export_ok(locked.export_req(&c, "t", &path, header(), true, None).await).await;
        assert_eq!(s.rows, Some(1));

        // Komut hataları: olay yok, dosya yok.
        let good = fx.export_req(&c, "t", &path, header(), false, None).await;
        let missing_dir = dir.path().join("yok").join("a.csv");
        let p = fx.export_code(CsvExportRequest { path: missing_dir.to_str().unwrap().into(), ..good.clone() }).await;
        assert_eq!((p.code.as_str(), p.message.as_str(), p.detail), ("config", EXPORT_TARGET_MSG, None));
        let p = fx.export_code(CsvExportRequest { path: dir.path().to_str().unwrap().into(), ..good.clone() }).await;
        assert_eq!((p.code.as_str(), p.message.as_str()), ("config", EXPORT_TARGET_MSG));
        let p = fx.export_code(CsvExportRequest { path: "goreli.csv".into(), ..good.clone() }).await;
        assert_eq!((p.code.as_str(), p.detail.as_deref()), ("invalid_request", Some("path")));
        let p = fx.export_code(CsvExportRequest { columns: Some(vec!["yok".into()]), ..good.clone() }).await;
        assert_eq!((p.code.as_str(), p.detail.as_deref()), ("invalid_request", Some("columns[0]")));
        let win_bom = CsvExportRequest { format: CsvFormat { encoding: CsvEncoding::Win1254, ..header() }, bom: true, ..good.clone() };
        let p = fx.export_code(win_bom).await;
        assert_eq!((p.code.as_str(), p.detail.as_deref()), ("invalid_request", Some("format.encoding")));
        // `\` ve `.` ayırıcı (istemci kuralı, final inceleme I1) → `format.delimiter`.
        for d in ["\\", "."] {
            let bad = CsvExportRequest { format: CsvFormat { delimiter: d.into(), ..header() }, ..good.clone() };
            let p = fx.export_code(bad).await;
            assert_eq!((p.code.as_str(), p.detail.as_deref()), ("invalid_request", Some("format.delimiter")));
        }
        // Ön iptal (final inceleme I2): `cancelled`; hedef ve `.tmp` oluşturulmaz, bağlantı açılmaz.
        let pre = dir.path().join("on_iptal.csv");
        let job = Uuid::new_v4();
        assert!(!fx.csv.cancel(job), "çalışan iş yok");
        let mut sink = RecSink::default();
        let req = CsvExportRequest { path: pre.to_str().unwrap().into(), ..good.clone() };
        let s = fx.csv.export_start(fx.server, fx.db, req, job, &mut sink).await.unwrap();
        assert_eq!(
            (s.outcome, s.records, s.bytes, s.rows, s.output_path.as_ref(), s.error.as_ref()),
            (CsvOutcome::Cancelled, 0, 0, None, None, None)
        );
        assert_eq!(sink.shape(), ["started", "finished"]);
        assert_eq!(sink.finished(), Some(&s));
        assert!(!pre.exists() && no_tmp(dir.path()));
        // Bayat `fingerprint` → `plan_changed`.
        sql(&c, "ALTER TABLE t ADD COLUMN z int").await;
        assert_eq!(fx.export_code(good).await.code, "plan_changed");
        assert!(no_tmp(dir.path()));
        assert_no_sessions(&admin_client(&ts, &ts.config.maintenance_db).await, &db).await;
        mgr.disconnect(ts.config.id);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn export_without_select_privilege() {
    const TAG: &str = "epriv";
    let roles = vec![role(TAG, "")];
    for ts in servers() {
        cleanup_with_roles(&ts, TAG, &roles).await;
        let maint = admin_client(&ts, &ts.config.maintenance_db).await;
        sql(&maint, &format!("CREATE ROLE {}", quote_ident(&roles[0]))).await;
        let db = create_db(&ts, TAG).await;
        let (ts2, roles2) = (ts.clone(), roles.clone());
        let body = async move {
            let ts = ts2;
            let c = client(&ts, &db).await;
            sql(
                &c,
                &format!(
                    "CREATE TABLE t (id int, v text); INSERT INTO t VALUES (1, 'a');
                     GRANT USAGE ON SCHEMA public TO {};",
                    quote_ident(&roles2[0])
                ),
            )
            .await;
            let (fx, rmgr) = login_as(&ts, &c, &roles2[0], db_oid(&ts, &db).await).await;
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("a.csv");
            let mut sink = RecSink::default();
            let s = fx.export(fx.export_req(&c, "t", &path, header(), true, None).await, &mut sink).await;
            let sqlstate = s.error.as_ref().and_then(|e| e.sqlstate.clone());
            assert_eq!(
                (s.outcome, sqlstate.as_deref(), s.hint.as_deref()),
                (CsvOutcome::Failed, Some("42501"), Some(HINT_EXPORT_SELECT))
            );
            assert!(!path.exists() && no_tmp(dir.path()));
            assert_no_sessions(&admin_client(&ts, &ts.config.maintenance_db).await, &db).await;
            rmgr.disconnect(fx.server);
        };
        guarded(body, cleanup_with_roles(&ts, TAG, &roles)).await;
    }
}
