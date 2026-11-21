//! Ortak genel seçenekler (`OPTIONS (ad 'değer', …)`): FDW, foreign server, user mapping, foreign table ve foreign
//! kolonlar (Plan 39a Karar 2–4). Saf işlevlerdir; ad `quote_ident`, değer `quote_literal` ile yazılır.
//!
//! Fark **ada göre** hesaplanır (`original` yalnız arayüz satır kimliğidir); liste küme olarak karşılaştırılır (sıra
//! farkı değişiklik değildir). Gizli anahtarlar (`password` ile biten, büyük/küçük harf duyarsız; Plan 38 kuralı)
//! genel listede yazılamaz: parola yalnız gizli değer yolundan (`crate::secret`) gider.

use pgt_catalog::mask::is_secret_key;

use super::{check_ident, check_old_ident, check_text, err};
use crate::model::{FieldError, GenericOption};
use crate::quote::{quote_ident, quote_literal};

/// Seçenek değeri üst sınırı (bayt; ileti sabittir, uzunluğu yankılamaz).
pub(crate) const MAX_OPTION_VALUE_BYTES: usize = 8192;
pub(crate) const PASSWORD_FIELD_MSG: &str = "Parola için parola alanını kullanın.";
pub(crate) const SECRET_FORBIDDEN_MSG: &str = "Gizli seçenekler buradan düzenlenemez.";
pub(crate) const DUPLICATE_OPTION_MSG: &str = "Seçenek adı birden çok kez kullanılmış.";
pub(crate) const VALUE_TOO_LONG_MSG: &str = "Seçenek değeri en çok 8192 bayt olabilir.";
/// PG genel seçenekleri `ad=değer` olarak saklar; `pg_options_to_table` ve doğrulayıcılar ilk `=`'den böler. Adında
/// `=` olan seçenek (ör. `password=x`) gizli anahtar denetimini atlatır, düz metin yazılır ve FDW onu başka bir ad
/// olarak okur; gidiş-dönüş de bozulur (`a=b` → `a` / `b=…`). Bu yüzden yazılan adda `=` reddedilir.
pub(crate) const EQUALS_IN_NAME_MSG: &str = "Seçenek adı '=' içeremez.";

/// Gizli anahtarlı seçeneğin reddinde hangi iletinin verileceği (Karar 3): Server / User Mapping parola alanına
/// yönlendirir; FDW / Foreign Table / kolon seçeneklerinde gizli anahtar hiç düzenlenemez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SecretKeys {
    PasswordField,
    Forbidden,
}

/// Oluşturma: listenin tamamı yazılır (`validate_written_options(path, &[], …)`).
pub(crate) fn validate_options(path: &str, opts: &[GenericOption], secret: SecretKeys, errs: &mut Vec<FieldError>) {
    validate_written_options(path, &[], opts, secret, errs);
}

/// Seçenek `ADD`/`SET` ile yazılacak mı: eski listede aynı adlı (birebir) ve aynı değerli öğe yoksa. `options_diff_sql`
/// ile aynı ölçüt (gizli anahtarlar orada ayrıca atlanır; burada yazılırsa reddedilir).
fn written(old: &[GenericOption], o: &GenericOption) -> bool {
    find(old, &o.name).is_none_or(|p| p.value != o.value)
}

/// Yeni listenin YALNIZ yazılacak (`ADD`/`SET`) öğeleri doğrulanır (Global Constraint: alter yalnız değişen ya da
/// ifadeye yazılan alanları doğrular; `settings::validate_written_settings` kalıbı). Değişmeyen yüklü öğe (uzun değer,
/// alışılmadık ad, sızmış gizli anahtar) yorum gibi ilgisiz bir düzenlemeyi engellemez; `options_diff_sql` onu yazmaz.
///
/// Yazılan öğe: ad `check_ident`, adda `=` yok (`EQUALS_IN_NAME_MSG`), gizli anahtar yok, ad tekil (PG seçenek adları büyük/küçük harf duyarlıdır;
/// karşılaştırma birebir — yazılan öğe, kendinden önceki ya da yazılmayan aynı adlı öğeyle çakışırsa hata alır), değer
/// NUL içermez ve ≤ `MAX_OPTION_VALUE_BYTES`. Yollar `{path}[i].name` / `{path}[i].value` (ör. `options[0].name`,
/// `columns[1].options[0].value`). İletiler ad ya da değer içermez.
pub(crate) fn validate_written_options(
    path: &str,
    old: &[GenericOption],
    opts: &[GenericOption],
    secret: SecretKeys,
    errs: &mut Vec<FieldError>,
) {
    let w: Vec<bool> = opts.iter().map(|o| written(old, o)).collect();
    for (i, o) in opts.iter().enumerate() {
        if !w[i] {
            continue;
        }
        let name_path = format!("{path}[{i}].name");
        let before = errs.len();
        check_ident(&name_path, &o.name, errs);
        if errs.len() == before {
            if o.name.contains('=') {
                errs.push(err(&name_path, EQUALS_IN_NAME_MSG));
            } else if is_secret_key(&o.name) {
                let msg = match secret {
                    SecretKeys::PasswordField => PASSWORD_FIELD_MSG,
                    SecretKeys::Forbidden => SECRET_FORBIDDEN_MSG,
                };
                errs.push(err(&name_path, msg));
            } else if opts.iter().enumerate().any(|(j, p)| j != i && p.name == o.name && (j < i || !w[j])) {
                errs.push(err(&name_path, DUPLICATE_OPTION_MSG));
            }
        }
        let value_path = format!("{path}[{i}].value");
        let before = errs.len();
        check_text(&value_path, &o.value, errs);
        if errs.len() == before && o.value.len() > MAX_OPTION_VALUE_BYTES {
            errs.push(err(&value_path, VALUE_TOO_LONG_MSG));
        }
    }
}

/// Yüklü (eski taraf) liste: `DROP` ile yazılabilecek adlar yalnız `check_old_ident` (boş/NUL değil).
pub(crate) fn validate_old_option_names(path: &str, opts: &[GenericOption], errs: &mut Vec<FieldError>) {
    for (i, o) in opts.iter().enumerate() {
        check_old_ident(&format!("{path}[{i}].name"), &o.name, errs);
    }
}

fn pair(o: &GenericOption) -> String {
    format!("{} {}", quote_ident(&o.name), quote_literal(&o.value))
}

/// Oluşturma yan tümcesi `OPTIONS (a 'x', b 'y')` (yeni liste sırası); boş liste → `None`.
pub(crate) fn options_create_sql(opts: &[GenericOption]) -> Option<String> {
    if opts.is_empty() {
        return None;
    }
    Some(format!("OPTIONS ({})", opts.iter().map(pair).collect::<Vec<_>>().join(", ")))
}

fn find<'a>(opts: &'a [GenericOption], name: &str) -> Option<&'a GenericOption> {
    opts.iter().find(|o| o.name == name)
}

/// Değişiklik yan tümcesi (Karar 4), tek parça: `OPTIONS (ADD a 'x', SET b 'y', DROP c)`. Sıra: `ADD` (yalnız yeni
/// listede; yeni liste sırası), `SET` (ikisinde, farklı değer; yeni liste sırası), `DROP` (yalnız eskide; eski liste
/// sırası). Fark yoksa (sıra farkı dahil) `None`. `original` kullanılmaz: ad değişimi `DROP eski` + `ADD yeni`dir.
///
/// Gizli anahtarlı adlar (`is_secret_key`) iki tarafta da **yok sayılır**: gizli değer yalnız `PasswordChange` yolundan
/// değişir. Yükleyici `password`'ü ayıklamayı unutursa eski listede kalan ad sessizce `DROP password` üretmez; yazılan
/// gizli ad zaten doğrulamada reddedilir (savunma: düz metin parola genel `OPTIONS` ifadesine hiç girmez).
pub(crate) fn options_diff_sql(old: &[GenericOption], new: &[GenericOption]) -> Option<String> {
    let old = public(old);
    let new = public(new);
    let has = |list: &[&GenericOption], name: &str| list.iter().any(|o| o.name == name);
    let mut parts = vec![];
    parts.extend(new.iter().filter(|n| !has(&old, &n.name)).map(|n| format!("ADD {}", pair(n))));
    parts.extend(
        new.iter()
            .filter(|n| old.iter().any(|o| o.name == n.name && o.value != n.value))
            .map(|n| format!("SET {}", pair(n))),
    );
    parts.extend(old.iter().filter(|o| !has(&new, &o.name)).map(|o| format!("DROP {}", quote_ident(&o.name))));
    (!parts.is_empty()).then(|| format!("OPTIONS ({})", parts.join(", ")))
}

/// Gizli anahtarlı adlar ayıklanmış liste (`options_diff_sql` / `options_equal`).
fn public(v: &[GenericOption]) -> Vec<&GenericOption> {
    v.iter().filter(|o| !is_secret_key(&o.name)).collect()
}

/// Ada göre küme eşitliği (sıra ve `original` önemsiz): aynı adlar, her adda aynı değer. Gizli anahtarlı adlar
/// `options_diff_sql` gibi yok sayılır (eşitlik ⇔ fark yok).
pub(crate) fn options_equal(a: &[GenericOption], b: &[GenericOption]) -> bool {
    fn sorted(v: &[GenericOption]) -> Vec<(&str, &str)> {
        let mut p: Vec<(&str, &str)> = public(v).iter().map(|o| (o.name.as_str(), o.value.as_str())).collect();
        p.sort_unstable();
        p
    }
    sorted(a) == sorted(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::scan_semicolons;

    fn o(name: &str, value: &str) -> GenericOption {
        GenericOption { name: name.into(), value: value.into(), original: Some(name.into()) }
    }

    fn n(name: &str, value: &str) -> GenericOption {
        GenericOption { name: name.into(), value: value.into(), original: None }
    }

    fn errs(opts: &[GenericOption], secret: SecretKeys) -> Vec<(String, String)> {
        let mut e = vec![];
        validate_options("options", opts, secret, &mut e);
        e.into_iter().map(|f| (f.path, f.message)).collect()
    }

    #[test]
    fn create_clause_keeps_order_and_quotes() {
        assert_eq!(options_create_sql(&[]), None);
        let cases: Vec<Vec<GenericOption>> = vec![
            vec![n("host", "localhost"), n("port", "5432"), n("dbname", "app")],
            vec![n("b", "2"), n("a", "1")],
            vec![n("q", "it's")],
            vec![n("path", "C:\\veri\\x'y")],
            vec![n("Büyük Ad", "değer"), n("select", "x")],
            vec![n("boş", "")],
        ];
        let mut out = String::new();
        for c in &cases {
            let sql = options_create_sql(c).unwrap();
            assert!(scan_semicolons(&sql).is_clean(), "{sql}");
            out.push_str(&sql);
            out.push('\n');
        }
        insta::assert_snapshot!(out);
        assert_eq!(options_create_sql(&cases[1]).unwrap(), "OPTIONS (b '2', a '1')");
        assert_eq!(options_create_sql(&cases[3]).unwrap(), "OPTIONS (\"path\" E'C:\\\\veri\\\\x''y')");
    }

    #[test]
    fn diff_table() {
        let cases: Vec<(&str, Vec<GenericOption>, Vec<GenericOption>)> = vec![
            ("yalnız ADD", vec![o("a", "1")], vec![o("a", "1"), n("b", "2"), n("c", "3")]),
            ("yalnız SET", vec![o("a", "1"), o("b", "2")], vec![o("a", "1"), o("b", "x'y")]),
            ("yalnız DROP", vec![o("a", "1"), o("b", "2"), o("c", "3")], vec![o("b", "2")]),
            (
                "üçü birlikte",
                vec![o("c", "3"), o("a", "1"), o("b", "2"), o("d", "4")],
                vec![n("z", "26"), o("b", "20"), n("y", "25"), o("a", "10")],
            ),
            ("sıra farkı", vec![o("a", "1"), o("b", "2")], vec![o("b", "2"), o("a", "1")]),
            (
                "original farklı ad",
                vec![o("a", "1")],
                vec![GenericOption { name: "b".into(), value: "1".into(), original: Some("a".into()) }],
            ),
            ("ad ve değer aynı", vec![o("a", "1")], vec![n("a", "1")]),
            ("büyük/küçük harf ayrı ad", vec![o("a", "1")], vec![n("A", "1")]),
            ("boştan", vec![], vec![n("Ünï", "\\")]),
            ("boşa", vec![o("Ünï", "x")], vec![]),
        ];
        let mut out = String::new();
        for (label, old, new) in &cases {
            let sql = options_diff_sql(old, new);
            if let Some(s) = &sql {
                assert!(scan_semicolons(s).is_clean(), "{s}");
            }
            // Küme eşitliği ile fark yokluğu aynı şeydir.
            assert_eq!(options_equal(old, new), sql.is_none(), "{label}");
            out.push_str(&format!("{label}: {}\n", sql.as_deref().unwrap_or("-")));
        }
        insta::assert_snapshot!(out);
        assert_eq!(options_diff_sql(&cases[3].1, &cases[3].2).unwrap(), "OPTIONS (ADD z '26', ADD y '25', SET b '20', SET a '10', DROP c, DROP d)");
        assert_eq!(options_diff_sql(&cases[4].1, &cases[4].2), None);
        assert_eq!(options_diff_sql(&cases[5].1, &cases[5].2).unwrap(), "OPTIONS (ADD b '1', DROP a)");
        assert_eq!(options_diff_sql(&cases[6].1, &cases[6].2), None);
    }

    #[test]
    fn equality_is_by_name_as_a_set() {
        assert!(options_equal(&[], &[]));
        assert!(options_equal(&[o("a", "1"), o("b", "2")], &[n("b", "2"), n("a", "1")]));
        assert!(!options_equal(&[o("a", "1")], &[o("a", "2")]));
        assert!(!options_equal(&[o("a", "1")], &[o("A", "1")]));
        assert!(!options_equal(&[o("a", "1")], &[o("a", "1"), o("b", "2")]));
    }

    #[test]
    fn validation_paths_and_messages() {
        let long_name = "a".repeat(64);
        let max_value = "v".repeat(MAX_OPTION_VALUE_BYTES);
        let over_value = "v".repeat(MAX_OPTION_VALUE_BYTES + 1);
        // Geçerli: büyük/küçük harf farklı adlar ayrı seçenektir; 63 bayt ad; sınırdaki değer; `password_required`.
        let ok = [
            n("A", "1"),
            n("a", "1"),
            n(&"b".repeat(63), &max_value),
            n("password_required", "false"),
            n("Ünï ad", "x'y\\z"),
            n("boş", ""),
        ];
        for s in [SecretKeys::PasswordField, SecretKeys::Forbidden] {
            assert_eq!(errs(&ok, s), vec![]);
        }
        let cases: Vec<(GenericOption, &str, &str)> = vec![
            (n("", "1"), "options[1].name", "Ad boş olamaz."),
            (n("a\0b", "1"), "options[1].name", "Ad NUL karakteri içeremez."),
            (n(&long_name, "1"), "options[1].name", "Ad en çok 63 bayt olabilir (şu an 64 bayt)."),
            (n("x", "1"), "options[1].name", DUPLICATE_OPTION_MSG),
            (n("y", "a\0b"), "options[1].value", "Değer NUL karakteri içeremez."),
            (n("y", &over_value), "options[1].value", VALUE_TOO_LONG_MSG),
        ];
        for (bad, path, msg) in cases {
            let list = [n("x", "0"), bad.clone()];
            assert_eq!(errs(&list, SecretKeys::Forbidden), vec![(path.to_string(), msg.to_string())], "{bad:?}");
        }
        assert!(VALUE_TOO_LONG_MSG.contains(&MAX_OPTION_VALUE_BYTES.to_string()));
        // Gizli anahtarlar: türüne göre iki ileti; değer iletiye girmez.
        for key in ["password", "sslpassword", "PassWord"] {
            let list = [n("host", "h"), n(key, "pgt_gizli_parola_7f3")];
            for (s, msg) in [(SecretKeys::PasswordField, PASSWORD_FIELD_MSG), (SecretKeys::Forbidden, SECRET_FORBIDDEN_MSG)] {
                let e = errs(&list, s);
                assert_eq!(e, vec![("options[1].name".to_string(), msg.to_string())], "{key}");
                assert!(e.iter().all(|(p, m)| !p.contains("pgt_gizli") && !m.contains("pgt_gizli")));
            }
        }
        // Adda `=`: gizli anahtar denetimini atlatma ve gidiş-dönüş bozulması (I1); her iki türde aynı ileti, değer
        // iletiye girmez. `=` gizli kuraldan önce denetlenir.
        for key in ["password=x", "sslpassword=y", "a=b", "=", "x="] {
            let list = [n("host", "h"), n(key, "pgt_gizli_parola_7f3")];
            for s in [SecretKeys::PasswordField, SecretKeys::Forbidden] {
                let e = errs(&list, s);
                assert_eq!(e, vec![("options[1].name".to_string(), EQUALS_IN_NAME_MSG.to_string())], "{key}");
                assert!(e.iter().all(|(p, m)| !p.contains("pgt_gizli") && !m.contains("pgt_gizli")));
            }
        }
        // Değişiklikte de yazılan ad katıdır; kolon yolu öneki korunur.
        let mut e = vec![];
        validate_written_options("columns[0].options", &[o("a", "1")], &[o("a", "1"), n("b=c", "2")], SecretKeys::Forbidden, &mut e);
        assert_eq!(e.iter().map(|f| (f.path.as_str(), f.message.as_str())).collect::<Vec<_>>(), [("columns[0].options[1].name", EQUALS_IN_NAME_MSG)]);
        // Kolon yolu öneki.
        let mut e = vec![];
        validate_options("columns[2].options", &[n("a", "1"), n("a", "2")], SecretKeys::Forbidden, &mut e);
        assert_eq!(e[0].path, "columns[2].options[1].name");
        // Ad ve değer hataları birlikte raporlanır.
        let e = errs(&[n("", "a\0")], SecretKeys::Forbidden);
        assert_eq!(e.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), ["options[0].name", "options[0].value"]);
    }

    #[test]
    fn equals_in_name_is_rejected_snapshot() {
        // I1: User Mapping `password=x`, FDW `sslpassword=y`, foreign table kolonu `column_name=z`.
        let cases: [(&str, &str, SecretKeys, Vec<GenericOption>); 3] = [
            ("user mapping", "options", SecretKeys::PasswordField, vec![n("user", "u"), n("password=x", "pgt_gizli_parola_7f3")]),
            ("fdw", "options", SecretKeys::Forbidden, vec![n("sslpassword=y", "pgt_gizli_parola_7f3")]),
            ("foreign table kolon", "columns[1].options", SecretKeys::Forbidden, vec![n("column_name=z", "v")]),
        ];
        let mut out = String::new();
        for (label, path, secret, opts) in &cases {
            let mut e = vec![];
            validate_options(path, opts, *secret, &mut e);
            for f in &e {
                out.push_str(&format!("{label}: {} -> {}\n", f.path, f.message));
            }
        }
        assert!(!out.contains("pgt_gizli"));
        insta::assert_snapshot!(out);
    }

    #[test]
    fn old_names_are_checked_loosely() {
        let mut e = vec![];
        // Yüklü ad gevşek: uzun ya da denetim karakterli ad kabul (yalnız `quote_ident` ile yazılır).
        validate_old_option_names("options", &[o(&"a".repeat(64), "1"), o("a\tb", "1")], &mut e);
        assert!(e.is_empty(), "{e:?}");
        validate_old_option_names("options", &[o("a", "1"), o("", "1"), o("a\0", "1")], &mut e);
        assert_eq!(e.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["options[1].name", "options[2].name"]);
    }

    #[test]
    fn only_written_options_are_validated() {
        let long_name = "a".repeat(64);
        let over_value = "v".repeat(MAX_OPTION_VALUE_BYTES + 1);
        let written_errs = |old: &[GenericOption], new: &[GenericOption]| {
            let mut e = vec![];
            validate_written_options("options", old, new, SecretKeys::PasswordField, &mut e);
            e.into_iter().map(|f| (f.path, f.message)).collect::<Vec<_>>()
        };
        // Yüklü (değişmeyen) öğeler katı kurala takılsa da doğrulanmaz: uzun ad, sınır üstü değer, denetim karakterli
        // ad, sızmış gizli anahtar. Sıra farkı ve `original` önemsiz.
        let old = [o(&long_name, "1"), o("a", &over_value), o("t	b", "x"), o("password", "gizli")];
        let same = [o("password", "gizli"), o("t	b", "x"), o("a", &over_value), n(&long_name, "1")];
        assert_eq!(written_errs(&old, &same), vec![]);
        assert_eq!(options_diff_sql(&old, &same), None);
        // Yazılan (yeni ya da değeri değişen) öğe katıdır; komşu değişmeyen öğeler hâlâ hata üretmez.
        let mut changed = same.to_vec();
        changed[2] = o("a", &format!("{over_value}x"));
        changed.push(n("Yeni", "y"));
        assert_eq!(written_errs(&old, &changed), vec![("options[2].value".to_string(), VALUE_TOO_LONG_MSG.to_string())]);
        // Gizli anahtarın değerini genel listede değiştirmek ya da eklemek reddedilir.
        let mut leak = same.to_vec();
        leak[0] = o("password", "pgt_gizli_parola_7f3");
        assert_eq!(written_errs(&old, &leak), vec![("options[0].name".to_string(), PASSWORD_FIELD_MSG.to_string())]);
        assert_eq!(written_errs(&[], &[n("sslpassword", "x")]), vec![("options[0].name".to_string(), PASSWORD_FIELD_MSG.to_string())]);
        // Yinelenen ad: yalnız yazılan öğe hata alır (önündeki ya da değişmeyen aynı adlıyla çakışınca).
        assert_eq!(
            written_errs(&[o("a", "1")], &[n("a", "2"), o("a", "1")]),
            vec![("options[0].name".to_string(), DUPLICATE_OPTION_MSG.to_string())]
        );
        assert_eq!(
            written_errs(&[], &[n("a", "1"), n("a", "2")]),
            vec![("options[1].name".to_string(), DUPLICATE_OPTION_MSG.to_string())]
        );
        // Oluşturma = boş eski liste: her öğe yazılır.
        let mut e = vec![];
        validate_options("options", &same, SecretKeys::PasswordField, &mut e);
        assert_eq!(e.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["options[0].name", "options[1].name", "options[2].value", "options[3].name"]);
    }

    #[test]
    fn secret_keys_never_enter_the_diff() {
        // Yükleyici gizli anahtarı ayıklamayı unutsa da genel fark onu ne düşürür ne yazar (yalnız `PasswordChange`).
        for key in ["password", "PassWord", "sslpassword"] {
            let old = [o("host", "h"), o(key, "pgt_gizli_parola_7f3")];
            assert_eq!(options_diff_sql(&old, &[o("host", "h")]), None, "{key}");
            assert!(options_equal(&old, &[o("host", "h")]));
            assert_eq!(options_diff_sql(&old, &[o("host", "h2")]).unwrap(), "OPTIONS (SET host 'h2')");
            assert_eq!(options_diff_sql(&old, &[]).unwrap(), "OPTIONS (DROP host)");
            assert_eq!(options_diff_sql(&old, &old), None);
            // Yeni tarafta (doğrulama atlatılsa bile) düz metin gizli değer ifadeye girmez.
            assert_eq!(options_diff_sql(&[], &[n(key, "pgt_gizli_parola_7f3")]), None);
            assert_eq!(options_diff_sql(&old, &[o("host", "h"), o(key, "başka")]), None);
        }
    }

    #[test]
    fn hostile_names_and_values_stay_single_clause() {
        let evil = ["x\"; DROP SCHEMA public; --", "'", "\\", "a;b", "/*", "--", "$$", ")", "a, b 'c'"];
        for v in evil {
            let opts = [n(v, v)];
            for sql in [options_create_sql(&opts).unwrap(), options_diff_sql(&[], &opts).unwrap(), options_diff_sql(&[o(v, "0")], &opts).unwrap(), options_diff_sql(&opts, &[]).unwrap()] {
                assert!(scan_semicolons(&sql).is_clean(), "{sql}");
                assert!(sql.starts_with("OPTIONS (") && sql.ends_with(')'), "{sql}");
            }
        }
        assert_eq!(options_create_sql(&[n(")", ")")]).unwrap(), "OPTIONS (\")\" ')')");
    }
}
