//! Tek baytlı kodlama tablolarının PG `convert_from` ile bayt bayt karşılaştırması (Plan 33a Karar 8; Task 3).
//!
//! Her sunucuda UTF8 test veritabanında 0x80–0xFF'nin her baytı her kodlama için PG'de çözülür: PG hatası ↔ `None`,
//! aksi tek karakter eşit olmalı. Ek olarak 0x01–0x7F her kodlamada ASCII özdeşliğidir. Fark sürüm + kodlama + bayt
//! olarak raporlanır (değer yazılmaz).

mod common;

use std::sync::{Arc, Mutex};

use common::{cleanup, client, create_db, guarded, major, servers};
use pgt_csv::{CsvEncoding, decode_table_for_test};

const TRY_CONV: &str = "CREATE FUNCTION pg_temp.try_conv(b int, enc text) RETURNS text LANGUAGE plpgsql AS $$ \
     BEGIN RETURN convert_from(decode(lpad(to_hex(b), 2, '0'), 'hex'), enc); \
     EXCEPTION WHEN OTHERS THEN RETURN NULL; END $$";
const CONV_HIGH: &str = "SELECT b, pg_temp.try_conv(b, $1) FROM generate_series(128, 255) b ORDER BY b";
const CONV_ASCII: &str = "SELECT b, pg_temp.try_conv(b, $1) FROM generate_series(1, 127) b ORDER BY b";

/// PG'nin sonucu beklenenle aynı mı: NULL ↔ `None`, aksi tek karakter eşit.
fn same(pg: Option<&str>, ours: Option<char>) -> bool {
    match (pg, ours) {
        (None, None) => true,
        (Some(s), Some(c)) => {
            let mut it = s.chars();
            it.next() == Some(c) && it.next().is_none()
        }
        _ => false,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn encoding_tables_match_pg_convert_from() {
    const TAG: &str = "dec";
    let diffs = Arc::new(Mutex::new(Vec::<String>::new()));
    for ts in servers() {
        let db = create_db(&ts, TAG).await;
        let ver = major(&ts).await;
        let (ts2, diffs2) = (ts.clone(), diffs.clone());
        let body = async move {
            let c = client(&ts2, &db).await;
            c.batch_execute(TRY_CONV).await.expect("try_conv kurulamadı");
            let mut checked = 0;
            for enc in CsvEncoding::ALL.into_iter().filter(|e| *e != CsvEncoding::Utf8) {
                let table = decode_table_for_test(enc);
                assert_eq!(table.len(), 128, "{enc:?}");
                let rows = c.query(CONV_HIGH, &[&enc.pg_name()]).await.expect("0x80–0xFF");
                assert_eq!(rows.len(), 128);
                for r in &rows {
                    let b: i32 = r.get(0);
                    let pg: Option<String> = r.get(1);
                    if !same(pg.as_deref(), table[(b - 0x80) as usize]) {
                        diffs2.lock().unwrap().push(format!("PG {ver} {} 0x{b:02X}", enc.pg_name()));
                    }
                    checked += 1;
                }
                let rows = c.query(CONV_ASCII, &[&enc.pg_name()]).await.expect("0x01–0x7F");
                assert_eq!(rows.len(), 127);
                for r in &rows {
                    let b: i32 = r.get(0);
                    let pg: Option<String> = r.get(1);
                    if !same(pg.as_deref(), Some(char::from(b as u8))) {
                        diffs2.lock().unwrap().push(format!("PG {ver} {} 0x{b:02X} (ASCII)", enc.pg_name()));
                    }
                }
            }
            assert_eq!(checked, 7 * 128);
        };
        guarded(body, cleanup(&ts, TAG)).await;
    }
    let diffs = diffs.lock().unwrap();
    assert!(diffs.is_empty(), "PG convert_from ile {} fark:\n{}", diffs.len(), diffs.join("\n"));
}
