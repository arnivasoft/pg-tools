//! COPY/TRUNCATE ifade üretici (saf; Plan 33a Karar 12; Task 5).
//!
//! Adlar `pgt_ddl` `quote_ident`/`qualified` ile, seçenek sabitleri `quote_literal` ile yazılır (TAB ham karakterdir,
//! `'` → `''''`, `\` → `E'\\'`). COPY parametre almaz; bu yüzden seçenek izin kuralları (`validate.rs`) ve kolon
//! adlarının birebir `load_source` eşleşmesi tek savunmadır. Dosya parametresi yoktur: `PROGRAM` ya da sunucu dosyası
//! üretilemez. Her ifade tek ifadedir ve sonunda `;` yoktur. `ONLY` yalnız sıradan tablodadır (`relkind r`; kalıtım
//! çocuklarına dokunulmaz, veri düzenleyici kuralı); bölümlü tabloda yazılmaz. Bu dosya günlük yazmaz (Karar 19).

use pgt_ddl::data::model::{DataSource, RelKind};
use pgt_ddl::{qualified, quote_ident, quote_literal};

use crate::model::CsvFormat;

fn table(src: &DataSource) -> String {
    qualified(&src.schema, &src.name)
}

/// `ONLY ` öneki yalnız `r` için.
fn only(src: &DataSource) -> &'static str {
    if src.relkind == RelKind::Table { "ONLY " } else { "" }
}

fn ident_list(cols: &[&str]) -> String {
    cols.iter().map(|c| quote_ident(c)).collect::<Vec<_>>().join(", ")
}

/// Ortak seçenekler (`HEADER` hariç): ayırıcı, tırnak, kaçış, NULL dizgesi, kodlama.
fn options(f: &CsvFormat) -> String {
    format!(
        "DELIMITER {}, QUOTE {}, ESCAPE {}, NULL {}, ENCODING {}",
        quote_literal(&f.delimiter),
        quote_literal(&f.quote),
        quote_literal(&f.escape),
        quote_literal(&f.null_string),
        quote_literal(f.encoding.pg_name()),
    )
}

/// `COPY <t> (<kolonlar>) FROM STDIN WITH (FORMAT csv, …)`. Kolonlar CSV sırasıyla hedef adlardır; başlık istemcide
/// tüketildiği için `HEADER` yazılmaz (spec §2).
pub(crate) fn copy_from_sql(src: &DataSource, cols: &[&str], f: &CsvFormat) -> String {
    format!("COPY {} ({}) FROM STDIN WITH (FORMAT csv, {})", table(src), ident_list(cols), options(f))
}

/// `TRUNCATE TABLE ONLY <t>` (`r`) ya da `TRUNCATE TABLE <t>` (`p`; bölümleri de boşaltır). `CASCADE` ve
/// `RESTART IDENTITY` yoktur.
pub(crate) fn truncate_sql(src: &DataSource) -> String {
    format!("TRUNCATE TABLE {}{}", only(src), table(src))
}

/// `COPY (SELECT <kolonlar> FROM [ONLY] <t>) TO STDOUT WITH (FORMAT csv, HEADER …, …)`. Açık kolon listeli tek biçim:
/// bölümlü tabloda `COPY t TO` çalışmaz ve üretilmiş kolon kuralı sürüme göre değişir (spec §2).
pub(crate) fn copy_to_sql(src: &DataSource, cols: &[&str], f: &CsvFormat) -> String {
    format!(
        "COPY (SELECT {} FROM {}{}) TO STDOUT WITH (FORMAT csv, HEADER {}, {})",
        ident_list(cols),
        only(src),
        table(src),
        f.header,
        options(f),
    )
}

/// Eşlemeden izdüşüm seçimi ve COPY kolon listesi: `selected[i]` = i'nci CSV alanı gönderilir; adlar CSV sırasıyla
/// (izdüşümün yazdığı sırayla aynı).
pub(crate) fn import_columns(mapping: &[Option<String>]) -> (Vec<bool>, Vec<&str>) {
    let selected = mapping.iter().map(Option::is_some).collect();
    let names = mapping.iter().filter_map(Option::as_deref).collect();
    (selected, names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::CsvEncoding;
    use crate::validate::tests::{col, source};

    fn src(schema: &str, name: &str, relkind: RelKind) -> DataSource {
        let mut s = source(vec![col(1, "id", true, false)]);
        s.schema = schema.into();
        s.name = name.into();
        s.relkind = relkind;
        s
    }

    fn fmt(delimiter: &str, quote: &str, escape: &str, null: &str, encoding: CsvEncoding) -> CsvFormat {
        CsvFormat {
            delimiter: delimiter.into(),
            quote: quote.into(),
            escape: escape.into(),
            header: true,
            null_string: null.into(),
            encoding,
        }
    }

    /// Tırnak/tanımlayıcı dışında `;` yok, kapanmamış bölge yok, sonda `;` yok.
    fn assert_single(sql: &str) {
        assert!(pgt_ddl::scan_semicolons(sql).is_clean(), "{sql}");
        assert!(!sql.trim_end().ends_with(';'), "{sql}");
        assert!(!sql.contains("PROGRAM") && !sql.contains("FROM '") && !sql.contains("TO '"), "{sql}");
    }

    /// Spec §3.6 taslakları ve düşmanca adlar/sabitler. `quote_ident` düz küçük harfli adları tırnaksız bırakır
    /// (`public.t`); taslaklardaki `"public"."t"` gösterim içindir.
    #[test]
    fn statements_snapshot() {
        let t = src("public", "t", RelKind::Table);
        let pt = src("public", "pt", RelKind::Partitioned);
        let hostile = src("my \"schema\\", "x'); DROP TABLE t; --", RelKind::Table);
        let turkish = src("Şema", "İl Tablosu", RelKind::Partitioned);
        let win = fmt(",", "\"", "\"", "", CsvEncoding::Win1254);
        let tab = fmt("\t", "'", "\\", "\\N", CsvEncoding::Utf8);
        let odd_null = fmt(";", "\"", "\"", "a\\'b", CsvEncoding::Latin5);
        let cases = [
            copy_from_sql(&t, &["k1", "k3"], &win),
            copy_from_sql(&t, &["a\"b"], &tab),
            copy_from_sql(&hostile, &["a\"b", "x'); DROP", "İ", "boşluklu ad", "a\\b", "Upper"], &odd_null),
            copy_from_sql(&turkish, &["id"], &CsvFormat::default()),
            truncate_sql(&t),
            truncate_sql(&pt),
            truncate_sql(&hostile),
            truncate_sql(&turkish),
            copy_to_sql(&t, &["id", "v"], &CsvFormat::default()),
            copy_to_sql(&pt, &["id", "v"], &CsvFormat { header: false, ..win.clone() }),
            copy_to_sql(&hostile, &["a\"b", "x'); DROP", "a\\b"], &tab),
        ];
        for sql in &cases {
            assert_single(sql);
        }
        insta::assert_snapshot!(cases.join("\n"));
    }

    /// Anahtar sözcük adlı tanımlayıcılar (`quote_ident`'in `KEYWORDS` dalı): şema `order`, tablo `user`, kolonlar
    /// `select`, `from`, `limit` tırnaklanır; anahtar sözcük olmayan düz ad tırnaksız kalır. `quote_ident` gevşetilirse
    /// bu sabit bozulur.
    #[test]
    fn keyword_identifiers_snapshot() {
        let user = src("order", "user", RelKind::Table);
        let f = CsvFormat::default();
        let cols = ["select", "from", "limit", "ad"];
        let cases = [copy_from_sql(&user, &cols, &f), truncate_sql(&user), copy_to_sql(&user, &cols, &f)];
        for sql in &cases {
            assert_single(sql);
            assert!(sql.contains("\"order\".\"user\"") && !sql.contains("\"ad\""), "{sql}");
        }
        insta::assert_snapshot!(cases.join("\n"));
    }

    #[test]
    fn literals_are_quoted() {
        let t = src("public", "t", RelKind::Table);
        let sql = copy_from_sql(&t, &["a"], &fmt("\t", "'", "\\", "\\N", CsvEncoding::Utf8));
        assert!(sql.contains("DELIMITER '\t', QUOTE '''', ESCAPE E'\\\\', NULL E'\\\\N', ENCODING 'UTF8'"), "{sql}");
        let sql = copy_from_sql(&t, &["a"], &fmt(",", "\"", "\"", "", CsvEncoding::Win1254));
        assert!(sql.ends_with("WITH (FORMAT csv, DELIMITER ',', QUOTE '\"', ESCAPE '\"', NULL '', ENCODING 'WIN1254')"), "{sql}");
    }

    #[test]
    fn encoding_names_all_eight() {
        let t = src("public", "t", RelKind::Table);
        let want = ["UTF8", "LATIN1", "LATIN5", "LATIN9", "WIN1250", "WIN1251", "WIN1252", "WIN1254"];
        for (enc, name) in CsvEncoding::ALL.into_iter().zip(want) {
            let f = CsvFormat { encoding: enc, ..CsvFormat::default() };
            let tail = format!("ENCODING '{name}')");
            assert!(copy_from_sql(&t, &["a"], &f).ends_with(&tail));
            assert!(copy_to_sql(&t, &["a"], &f).ends_with(&tail));
        }
    }

    #[test]
    fn only_rule_and_header_rule() {
        let t = src("public", "t", RelKind::Table);
        let pt = src("public", "pt", RelKind::Partitioned);
        let f = CsvFormat::default();
        assert_eq!(truncate_sql(&t), "TRUNCATE TABLE ONLY public.t");
        assert_eq!(truncate_sql(&pt), "TRUNCATE TABLE public.pt");
        assert!(copy_to_sql(&t, &["id"], &f).contains("FROM ONLY public.t)"));
        assert!(copy_to_sql(&pt, &["id"], &f).contains("FROM public.pt)"));
        assert!(!copy_from_sql(&t, &["id"], &f).contains("ONLY"));
        // `HEADER` yalnız dışa aktarmada; içe aktarmada başlık açık olsa da yazılmaz.
        assert!(!copy_from_sql(&t, &["id"], &f).contains("HEADER"));
        assert!(copy_to_sql(&t, &["id"], &f).contains("HEADER true"));
        assert!(copy_to_sql(&t, &["id"], &CsvFormat { header: false, ..f }).contains("HEADER false"));
    }

    #[test]
    fn import_columns_keep_csv_order() {
        let mapping = vec![Some("c".to_string()), None, Some("a".to_string())];
        let (selected, names) = import_columns(&mapping);
        assert_eq!(selected, [true, false, true]);
        assert_eq!(names, ["c", "a"]);
        let t = src("public", "t", RelKind::Table);
        assert!(copy_from_sql(&t, &names, &CsvFormat::default()).starts_with("COPY public.t (c, a) FROM STDIN"));
    }
}
