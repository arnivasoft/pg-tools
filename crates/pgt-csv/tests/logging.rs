//! Günlük gizliliği (Task 9, Karar 19): süreç çapında `tracing` yakalayıcısı kurulduğu için ayrı test ikilisidir ve tek
//! test içerir (`pgt-backup/tests/roundtrip_log.rs` `Capture` kalıbı). Gerçek komutlar (önizleme, hedef, plan, başarılı,
//! 23505'li, `csv_shape`'li ve iptal edilmiş içe aktarma, dışa aktarma) işaretli adlarla çalıştırılır; yakalanan metinde
//! tablo, kolon, yol ve değer işaretleri ile SQL parçası bulunmamalıdır. Aynı nesnelerin `Debug` çıktısı da işaretsizdir.
//! Doğrulama iletileri işaretleri ya da yakalanan metni yazmaz; yalnız işaretin uzunluğunu yazar.

mod common;

use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use common::{RecSink, client, connected, create_db, db_oid, guarded, manager, oid_of, servers, sql, write_csv};
use pgt_core::ErrorPayload;
use pgt_csv::{CsvExportRequest, CsvFormat, CsvOutcome};
use pgt_ddl::ObjectKind;
use uuid::Uuid;

const TABLE: &str = "pgt_csv_ad_q9";
const COLUMN: &str = "pgt_csv_kolon_z2";
const DIR: &str = "pgt_csv_yol_m7";
const VALUE: &str = "pgt_csv_deger_k4";
const TAG: &str = "log";

/// `tracing` olaylarının ve span'lerinin tüm alanlarını metin olarak toplayan en küçük abone. Dize alanları tırnaksız
/// yazılır (`kind=csv_import`).
struct Capture(Arc<Mutex<String>>);

struct Visit<'a>(&'a mut String);

impl tracing::field::Visit for Visit<'_> {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        let _ = write!(self.0, "{}={} ", field.name(), value);
    }
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        let _ = write!(self.0, "{}={:?} ", field.name(), value);
    }
}

impl tracing::Subscriber for Capture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        span.record(&mut Visit(&mut self.0.lock().unwrap()));
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, values: &tracing::span::Record<'_>) {
        values.record(&mut Visit(&mut self.0.lock().unwrap()));
    }
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut s = self.0.lock().unwrap();
        s.push_str(event.metadata().target());
        s.push(' ');
        event.record(&mut Visit(&mut s));
        s.push('\n');
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

fn marked(text: &str) -> Option<usize> {
    [TABLE, COLUMN, DIR, VALUE].iter().find(|m| text.contains(**m)).map(|m| m.len())
}

#[tokio::test(flavor = "multi_thread")]
async fn csv_logging_is_name_and_value_free() {
    let servers = servers();
    if servers.is_empty() {
        return;
    }
    let logs = Arc::new(Mutex::new(String::new()));
    tracing::subscriber::set_global_default(Capture(Arc::clone(&logs))).unwrap();
    // `Debug` çıktıları (ayrık işaret denetimi için).
    let debug = Arc::new(Mutex::new(Vec::<String>::new()));

    for ts in servers {
        let db = create_db(&ts, TAG).await;
        let debug = debug.clone();
        let ts2 = ts.clone();
        let body = async move {
            let ts = ts2;
            let c = client(&ts, &db).await;
            // Birincil anahtar değer kolonundadır: 23505 DETAIL'i hem kolon adını hem değeri içerir.
            sql(&c, &format!("CREATE TABLE {TABLE} ({COLUMN} text PRIMARY KEY, n int)")).await;
            let mgr = connected(&ts).await;
            let fx = manager(mgr.clone(), &ts.config, db_oid(&ts, &db).await, false, None);
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path().join(DIR);
            std::fs::create_dir(&dir).unwrap();
            let both = [Some(COLUMN), Some("n")];
            let head = format!("{COLUMN},n\n");
            let mut out = Vec::new();

            // Önizleme ve hedef.
            let ok_path = write_csv(&dir, &format!("{VALUE}.csv"), format!("{head}{VALUE},1\n").as_bytes());
            let preview = fx.csv.inspect(ok_path.to_str().unwrap(), &CsvFormat::default()).await.unwrap();
            out.push(format!("{preview:?}"));
            let oid = oid_of(&c, TABLE).await;
            let target = fx.ok(ObjectKind::Table, oid).await;
            out.push(format!("{target:?}"));

            // Plan ve başarılı içe aktarma.
            let req = fx.request(&c, TABLE, &ok_path, CsvFormat::default(), &both, false).await;
            out.push(format!("{req:?}"));
            let plan = fx.csv.import_plan(fx.server, fx.db, &req).await.unwrap();
            out.push(format!("{plan:?}"));
            // İçe aktarma olaylarının `Debug`'ı da taranır (`Finished` özeti, `Progress`, `Phase`).
            let fxr = &fx;
            let run = |req| async move {
                let mut sink = RecSink::default();
                let s = fxr.start_as(req, Uuid::new_v4(), true, false, &mut sink).await.expect("içe aktarma başlamadı");
                let events: Vec<String> = sink.events.iter().map(|e| format!("{e:?}")).collect();
                assert!(events.len() >= 2, "olay bekleniyordu");
                (s, events)
            };
            let (s, events) = run(req.clone()).await;
            assert_eq!(s.outcome, CsvOutcome::Success);
            out.push(format!("{s:?}"));
            out.extend(events);

            // 23505: PG DETAIL değeri içerir (yalnız özete gider, günlüğe girmez).
            let (s, events) = run(fx.request(&c, TABLE, &ok_path, CsvFormat::default(), &both, false).await).await;
            out.extend(events);
            let error = s.error.clone().expect("23505 bekleniyordu");
            assert_eq!(error.sqlstate.as_deref(), Some("23505"));
            assert!(error.detail.as_deref().is_some_and(|d| d.contains(VALUE)), "DETAIL değeri içermeli");
            assert!(s.failed_record.as_ref().is_some_and(|f| f.raw.contains(VALUE)));
            out.push(format!("{s:?}"));

            // `csv_shape`: alan sayısı uyuşmazlığı.
            let shape = write_csv(&dir, "sekil.csv", format!("{head}{VALUE}_2,2\n{VALUE}_3,3,{VALUE}\n").as_bytes());
            let (s, events) = run(fx.request(&c, TABLE, &shape, CsvFormat::default(), &both, false).await).await;
            assert_eq!((s.outcome, s.error.as_ref().map(|e| e.sqlstate.is_none())), (CsvOutcome::Failed, Some(true)));
            out.push(format!("{s:?}"));
            out.extend(events);

            // Komut hatası (bilinmeyen kolon): `Debug` alan yolunu yazar, adı yazmaz.
            let mut bad = req.clone();
            bad.mapping = vec![Some(format!("{COLUMN}_yok")), Some("n".into())];
            let mut sink = RecSink::default();
            let e = fx.start_as(bad, Uuid::new_v4(), true, false, &mut sink).await.expect_err("alan hatası bekleniyordu");
            assert_eq!(ErrorPayload::from(&e).code, "invalid_request");
            out.push(format!("{e:?}"));

            // Dışa aktarma.
            let src = fx.source(&c, TABLE).await;
            let export = CsvExportRequest {
                path: dir.join(format!("{VALUE}_out.csv")).to_str().unwrap().to_string(),
                object: src.object,
                fingerprint: src.fingerprint,
                columns: Some(vec![COLUMN.to_string()]),
                format: CsvFormat { null_string: VALUE.into(), ..CsvFormat::default() },
                bom: false,
            };
            out.push(format!("{export:?}"));
            let mut sink = RecSink::default();
            let s = fx.csv.export_start(fx.server, fx.db, export, Uuid::new_v4(), &mut sink).await.unwrap();
            assert_eq!(s.outcome, CsvOutcome::Success);
            out.push(format!("{s:?}"));
            out.extend(sink.events.iter().map(|e| format!("{e:?}")));

            // İptal edilmiş iş: ilk `progress`'te.
            let mut big = head.clone();
            for i in 0..200_000 {
                let _ = writeln!(big, "{VALUE}_{i},{i}");
            }
            let big = write_csv(&dir, "buyuk.csv", big.as_bytes());
            let req = fx.request(&c, TABLE, &big, CsvFormat::default(), &both, false).await;
            let job = Uuid::new_v4();
            let mut sink = RecSink { cancel: Some((&fx.csv, job, 0)), ..RecSink::default() };
            let s = fx.start_as(req, job, true, false, &mut sink).await.unwrap();
            assert_eq!(s.outcome, CsvOutcome::Cancelled);
            out.push(format!("{s:?}"));
            out.extend(sink.events.iter().map(|e| format!("{e:?}")));
            mgr.disconnect(ts.config.id);
            debug.lock().unwrap().extend(out);
        };
        guarded(body, common::cleanup(&ts, TAG)).await;
    }

    for out in debug.lock().unwrap().iter() {
        assert_eq!(marked(out), None, "Debug çıktısında işaret var (işaret uzunluğu)");
    }
    let logs = logs.lock().unwrap().clone();
    assert_eq!(marked(&logs), None, "günlükte işaret var (işaret uzunluğu)");
    assert!(!logs.contains("COPY "), "günlükte SQL parçası var");
    // Olumlu denetim: önizleme, hedef, plan ve komut hatası yolları gerçekten günlüğe yazdı (taramanın boşa geçmediği).
    for want in [
        "kind=csv_inspect",
        "kind=csv_target",
        "kind=csv_import_plan",
        "kind=csv_import",
        "kind=csv_export",
        "outcome=",
        "outcome=ok",
        "outcome=error",
        "code=invalid_request",
        "sqlstate=23505",
        "records=",
        "elapsed_ms=",
    ] {
        assert!(logs.contains(want), "günlükte beklenen alan yok: {want}");
    }
    for outcome in ["outcome=success", "outcome=failed", "outcome=cancelled"] {
        assert!(logs.contains(outcome), "günlükte beklenen sonuç yok: {outcome}");
    }
}
