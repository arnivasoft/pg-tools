//! Doğrulayıcının PG'nin kendi reddiyle karşılaştırması (Plan 33a Karar 9, B11; Task 4).
//!
//! - `PG_MIRRORED`: PG'nin de reddettiği her kural için doğrulayıcı reddeder ve PG `COPY … FROM STDIN` açılışında
//!   hata verir. Gözlenen SQLSTATE vaka ve sürüm başına sabittir (`expected_code`). İfade `sql.rs` üretimi yerine
//!   testte elle, `quote_literal`'lı sabitlerle kurulur.
//! - Kabul edilen kombinasyonlar (ayırıcı × tırnak × kaçış × NULL × kodlama, 40 temsilci) PG'de COPY açılışını geçer;
//!   boş akışla `finish` 0 döner.
//! - İstemcinin daha sıkı kuralları (`CLIENT_ONLY`) PG'de denenmez.

mod common;

use std::io::Cursor;
use std::sync::{Arc, Mutex};

use common::{PgOk, cleanup, client, create_db, db_message, guarded, major, servers};
use pgt_csv::{CsvEncoding, CsvFormat, validate_format};
use pgt_ddl::quote_literal;
use tokio_postgres::Client;

/// Gözlenen kodlar (PG 10–18): çok karakterli/boş seçenek her sürümde `0A000` (feature_not_supported: "must be a
/// single one-byte character"); ayırıcı = tırnak, CR/LF ayırıcı ve satır sonlu NULL her sürümde `22023`
/// (invalid_parameter_value). NULL dizgesinin ayırıcıyı ya da tırnağı içermesi PG 10–16'da `0A000`, PG 17+'da
/// `22023`'tür (`NULL_CONTAINS`).
const SINGLE_BYTE: &str = "0A000";
const INVALID_VALUE: &str = "22023";
const NULL_CONTAINS: &str = "null_contains";

/// Vakanın sürümdeki beklenen SQLSTATE'i.
fn expected_code(code: &'static str, major: u32) -> &'static str {
    match code {
        NULL_CONTAINS if major < 17 => SINGLE_BYTE,
        NULL_CONTAINS => INVALID_VALUE,
        c => c,
    }
}

/// (etiket, ayırıcı, tırnak, kaçış, NULL, doğrulayıcı yolu, PG SQLSTATE).
const PG_MIRRORED: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
    ("ayırıcı = tırnak", ";", ";", "\"", "", "format.quote", INVALID_VALUE),
    ("ayırıcı = tırnak (\")", "\"", "\"", "\"", "", "format.quote", INVALID_VALUE),
    ("ayırıcı LF", "\n", "\"", "\"", "", "format.delimiter", INVALID_VALUE),
    ("ayırıcı CR", "\r", "\"", "\"", "", "format.delimiter", INVALID_VALUE),
    ("boş ayırıcı", "", "\"", "\"", "", "format.delimiter", SINGLE_BYTE),
    ("çok karakterli ayırıcı", ",,", "\"", "\"", "", "format.delimiter", SINGLE_BYTE),
    ("çok baytlı ayırıcı", "ş", "\"", "\"", "", "format.delimiter", SINGLE_BYTE),
    ("boş tırnak", ",", "", "\"", "", "format.quote", SINGLE_BYTE),
    ("çok karakterli tırnak", ",", "\"\"", "\"", "", "format.quote", SINGLE_BYTE),
    ("çok baytlı tırnak", ",", "ş", "\"", "", "format.quote", SINGLE_BYTE),
    ("boş kaçış", ",", "\"", "", "", "format.escape", SINGLE_BYTE),
    ("çok karakterli kaçış", ",", "\"", "\\\\", "", "format.escape", SINGLE_BYTE),
    ("çok baytlı kaçış", ",", "\"", "ş", "", "format.escape", SINGLE_BYTE),
    ("NULL ayırıcıyı içerir", ",", "\"", "\"", "a,b", "format.nullString", NULL_CONTAINS),
    ("NULL TAB ayırıcıyı içerir", "\t", "\"", "\"", "a\tb", "format.nullString", NULL_CONTAINS),
    ("NULL tırnağı içerir", ",", "\"", "\"", "x\"y", "format.nullString", NULL_CONTAINS),
    ("NULL tek tırnak tırnağını içerir", ",", "'", "'", "'", "format.nullString", NULL_CONTAINS),
    ("NULL satır sonu içerir", ",", "\"", "\"", "a\nb", "format.nullString", INVALID_VALUE),
];

/// `\` ve `.` ayırıcı olamaz (istemci kuralı, `CLIENT_ONLY`); yerine `:` denenir.
const DELIMITERS: [&str; 7] = [",", ";", "\t", "|", "'", ":", " "];
const QUOTES: [&str; 5] = ["\"", "'", "\\", "~", "!"];
const ESCAPES: [&str; 4] = ["\"", "\\", "'", ";"];
const NULLS: [&str; 3] = ["", "\\N", "NULL"];
const ACCEPTED: usize = 40;

fn format(d: &str, q: &str, e: &str, n: &str, encoding: CsvEncoding) -> CsvFormat {
    CsvFormat { delimiter: d.into(), quote: q.into(), escape: e.into(), header: false, null_string: n.into(), encoding }
}

/// Sabitleri elle, `quote_literal` ile yazar (`sql.rs` üreticisinden bağımsız).
fn copy_sql(f: &CsvFormat) -> String {
    format!(
        "COPY t (a, b) FROM STDIN WITH (FORMAT csv, DELIMITER {}, QUOTE {}, ESCAPE {}, NULL {}, ENCODING {})",
        quote_literal(&f.delimiter),
        quote_literal(&f.quote),
        quote_literal(&f.escape),
        quote_literal(&f.null_string),
        quote_literal(f.encoding.pg_name())
    )
}

/// Kabul edilen kombinasyonlar: çarpımın (7 × 5 × 4 × 3, aralarında asal döngüler) ilk 40 geçerli öğesi; 64 baytlık
/// NULL dizgesi ve 8 kodlamanın her biri de en az bir kez yer alır.
fn accepted() -> Vec<CsvFormat> {
    let long_null = "x".repeat(64);
    let mut out = vec![format(",", "\"", "\"", &long_null, CsvEncoding::Utf8)];
    let mut i = 0usize;
    while out.len() < ACCEPTED {
        let f = format(
            DELIMITERS[i % 7],
            QUOTES[i % 5],
            ESCAPES[i % 4],
            NULLS[i % 3],
            CsvEncoding::ALL[i % CsvEncoding::ALL.len()],
        );
        if validate_format(&f).is_empty() {
            out.push(f);
        }
        i += 1;
        assert!(i < 7 * 5 * 4 * 3 * 8, "yeterli geçerli kombinasyon yok");
    }
    out
}

async fn open_copy(c: &Client, f: &CsvFormat) -> Result<u64, tokio_postgres::Error> {
    let sink = c.copy_in::<_, Cursor<Vec<u8>>>(&copy_sql(f)).await?;
    let mut sink = std::pin::pin!(sink);
    sink.as_mut().finish().await
}

#[test]
fn mirrored_cases_are_rejected_by_validator() {
    for (label, d, q, e, n, path, _) in PG_MIRRORED {
        let errors = validate_format(&format(d, q, e, n, CsvEncoding::Utf8));
        assert_eq!(errors.first().map(|e| e.path.as_str()), Some(*path), "{label}");
    }
    let acc = accepted();
    assert_eq!(acc.len(), ACCEPTED);
    for enc in CsvEncoding::ALL {
        assert!(acc.iter().any(|f| f.encoding == enc), "{enc:?}");
    }
    for (name, set) in [("ayırıcı", &DELIMITERS[..]), ("tırnak", &QUOTES[..]), ("kaçış", &ESCAPES[..])] {
        for v in set {
            let seen = acc.iter().any(|f| match name {
                "ayırıcı" => f.delimiter == *v,
                "tırnak" => f.quote == *v,
                _ => f.escape == *v,
            });
            assert!(seen, "{name} {v:?} temsil edilmiyor");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn validate_format_agrees_with_pg() {
    const TAG: &str = "val";
    let diffs = Arc::new(Mutex::new(Vec::<String>::new()));
    for ts in servers() {
        let db = create_db(&ts, TAG).await;
        let ver = major(&ts).await;
        let (ts2, diffs2) = (ts.clone(), diffs.clone());
        let body = async move {
            let c = client(&ts2, &db).await;
            c.batch_execute("CREATE TABLE t (a text, b text)").await.pg("tablo kurulamadı");
            for (label, d, q, e, n, _, code) in PG_MIRRORED {
                let f = format(d, q, e, n, CsvEncoding::Utf8);
                assert!(!validate_format(&f).is_empty(), "{label}");
                // tokio-postgres, açılışta reddedilen `copy_in`'den sonra bağlantıyı kapatır: her ret ayrı bağlantıda.
                let rc = client(&ts2, &db).await;
                match open_copy(&rc, &f).await {
                    Ok(_) => diffs2.lock().unwrap().push(format!("PG {ver} {label}: PG kabul etti")),
                    Err(err) => {
                        let got = err.as_db_error().map(|d| d.code().code().to_string());
                        let code = expected_code(code, ver);
                        if got.as_deref() != Some(code) {
                            diffs2.lock().unwrap().push(format!("PG {ver} {label}: {got:?} ≠ {code} ({})", db_message(&err)));
                        }
                    }
                }
            }
            for f in accepted() {
                match open_copy(&c, &f).await {
                    Ok(0) => {}
                    Ok(n) => diffs2.lock().unwrap().push(format!("PG {ver} {f:?}: boş akış {n} satır")),
                    Err(err) => diffs2.lock().unwrap().push(format!("PG {ver} {f:?}: reddedildi ({})", db_message(&err))),
                }
                assert!(!c.is_closed(), "PG {ver} {f:?}: bağlantı kapandı");
            }
            let rows: i64 = c.query_one("SELECT count(*) FROM t", &[]).await.pg("satır sayısı okunamadı").get(0);
            assert_eq!(rows, 0);
        };
        guarded(body, cleanup(&ts, TAG)).await;
    }
    let diffs = diffs.lock().unwrap();
    assert!(diffs.is_empty(), "doğrulayıcı ile PG arasında {} fark:\n{}", diffs.len(), diffs.join("\n"));
}
