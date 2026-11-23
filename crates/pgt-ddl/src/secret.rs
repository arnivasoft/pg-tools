//! Uygulamada gelen parola: Debug/Serialize asla değeri yazmaz; düşerken bayt sıfırlanır (en iyi çaba).
//!
//! Genel gizli değer altyapısı (Plan 39a Karar 6): rol dışı türlerde (Server / User Mapping `password` seçeneği)
//! üretici ifadeyi `SecretSql::Redacted` ile yazar; çalıştırma metni yalnız uygulayıcıda, kapılardan sonra aynı
//! biçimin `SecretSql::Value` ile yeniden kurulmasıyla `SecretStatement` içinde oluşur.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::plan::REDACTED;
use crate::quote::quote_literal;

/// Gizli değer kabul kuralının iletileri (değer ya da uzunluk yankılanmaz; rol parolası ile ortak).
pub const SECRET_EMPTY_MSG: &str = "Parola boş olamaz.";
pub const SECRET_NUL_MSG: &str = "Parola NUL karakteri içeremez.";
pub const SECRET_TOO_LONG_MSG: &str = "Parola en çok 1024 bayt olabilir.";
/// Gizli değer üst sınırı (bayt; `SECRET_TOO_LONG_MSG` bu sayıyı söyler).
pub const MAX_SECRET_BYTES: usize = 1024;

/// Subscription bağlantı dizgesinin (tümü gizli) kabul kuralı iletileri (Plan 39b Karar 4; değer/uzunluk yankısı yok).
pub const CONNINFO_EMPTY_MSG: &str = "Bağlantı dizgesi boş olamaz.";
pub const CONNINFO_NUL_MSG: &str = "Bağlantı dizgesi NUL karakteri içeremez.";
pub const CONNINFO_TOO_LONG_MSG: &str = "Bağlantı dizgesi en çok 8192 bayt olabilir.";
/// Bağlantı dizgesi üst sınırı (bayt; `CONNINFO_TOO_LONG_MSG` bu sayıyı söyler).
pub const MAX_CONNINFO_BYTES: usize = 8192;

/// Türe göre gizli değer kabul kuralı (Plan 39b Karar 4): üst sınır ve sabit iletiler (`build::secret_rule`).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SecretRule {
    pub max_bytes: usize,
    pub empty: &'static str,
    pub nul: &'static str,
    pub too_long: &'static str,
}

/// Parola kuralı: rol, Server ve User Mapping `password` seçeneği (1024 bayt, `SECRET_*_MSG`).
pub(crate) const PASSWORD_RULE: SecretRule =
    SecretRule { max_bytes: MAX_SECRET_BYTES, empty: SECRET_EMPTY_MSG, nul: SECRET_NUL_MSG, too_long: SECRET_TOO_LONG_MSG };

/// Bağlantı dizgesi kuralı: Subscription `CONNECTION` (8192 bayt, `CONNINFO_*_MSG`).
pub(crate) const CONNINFO_RULE: SecretRule =
    SecretRule { max_bytes: MAX_CONNINFO_BYTES, empty: CONNINFO_EMPTY_MSG, nul: CONNINFO_NUL_MSG, too_long: CONNINFO_TOO_LONG_MSG };

#[derive(Clone, PartialEq, Eq, TS)]
#[ts(export, type = "string")]
pub struct Secret(String);

impl Secret {
    /// Yalnızca bu crate'te (parola kabul kuralı ve SCRAM özeti); başka crate değeri okuyamaz (inceleme M-4).
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }

    #[cfg(test)]
    pub fn new(s: &str) -> Self {
        Secret(s.to_string())
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(********)")
    }
}

/// Girdi düz dizgedir (`serde(transparent)` ile aynı; elle yazıldı çünkü ts-rs o özniteliği ayrıştıramıyor).
impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(Secret)
    }
}

impl Serialize for Secret {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(crate::plan::REDACTED)
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        let mut b = std::mem::take(&mut self.0).into_bytes();
        b.fill(0);
        std::hint::black_box(&b);
    }
}

/// Gizli değerin ifadedeki yeri: önizleme için tırnaksız `********` (kopyalanıp çalıştırılırsa sözdizimi hatası verir),
/// çalıştırma için `quote_literal(değer)`. Aynı biçim işlevi iki hâlde de çağrılır; materializer önce `Redacted`
/// metnini plandakiyle birebir karşılaştırır.
pub(crate) enum SecretSql<'a> {
    Redacted,
    Value(&'a Secret),
}

impl SecretSql<'_> {
    /// `Value` hâlinin çıktısı değeri taşır: çağıran onu yalnız `SecretStatement`'e koyar ya da `zero` ile siler.
    pub(crate) fn render(&self) -> String {
        match self {
            SecretSql::Redacted => REDACTED.to_string(),
            SecretSql::Value(s) => quote_literal(s.expose()),
        }
    }

    /// `head + render() + tail`; ara kopya (`render` çıktısı) sıfırlanır. Biçim işlevleri (`build::secret_forms`)
    /// bunu kullanır.
    pub(crate) fn embed(&self, head: &str, tail: &str) -> String {
        let v = self.render();
        let mut out = String::with_capacity(head.len() + v.len() + tail.len());
        out.push_str(head);
        out.push_str(&v);
        out.push_str(tail);
        zero(v);
        out
    }

    /// Tırnaklı yer tutuculu biçim (Plan 39b Karar 3; Subscription `CONNECTION`): `Redacted` → `head + '********' +
    /// tail`, `Value` → `head + quote_literal(değer) + tail` (`\` varsa `E'…'`). Ara kopya sıfırlanır. NUL değer
    /// buraya ulaşmaz: materializer kabul kuralını (`check_secret_value_with`) biçimlerden önce uygular.
    #[cfg_attr(not(test), expect(dead_code, reason = "Subscription biçimleri Plan 39b Task 5'te bağlanır"))]
    pub(crate) fn embed_literal(&self, head: &str, tail: &str) -> String {
        match self {
            SecretSql::Redacted => format!("{head}'{REDACTED}'{tail}"),
            SecretSql::Value(_) => self.embed(head, tail),
        }
    }
}

/// Somutlaştırılmış gizli ifade (düz metin değer içerir): `Debug` maskelidir, düşerken baytlar sıfırlanır (en iyi
/// çaba), `Statement`'e hiç konmaz, günlüğe/hata yüküne yazılmaz. Metin yalnız sürücüye verilir (`sql`).
pub(crate) struct SecretStatement(String);

impl SecretStatement {
    /// Yalnız materializer kurar (kapılardan ve birebir biçim eşleşmesinden sonra).
    pub(crate) fn new(sql: String) -> Self {
        SecretStatement(sql)
    }

    /// Yalnızca sürücüye vermek için (çalıştırma listesinde; hata yükünde/günlükte kullanılmaz).
    pub(crate) fn sql(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for SecretStatement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretStatement(********)")
    }
}

impl Drop for SecretStatement {
    fn drop(&mut self) {
        zero(std::mem::take(&mut self.0));
    }
}

/// Dizgenin baytlarını sıfırlayıp bırakır (en iyi çaba; ayırıcının önceki kopyaları kapsam dışıdır).
pub(crate) fn zero(s: String) {
    let mut b = s.into_bytes();
    b.fill(0);
    std::hint::black_box(&b);
}

/// Gizli değerin kabul kuralı (uygulama kapısı): boş değil, NUL yok, ≤ `max_bytes`. İleti sabittir; değeri (ya da
/// uzunluğunu) taşımaz. `SECRET_TOO_LONG_MSG` `MAX_SECRET_BYTES`'ı söyler; çağıranlar bu sınırı geçirir.
pub(crate) fn check_secret_value(s: &Secret, max_bytes: usize) -> Result<(), &'static str> {
    check_secret_value_with(s, &SecretRule { max_bytes, ..PASSWORD_RULE })
}

/// Türün kuralıyla kabul denetimi (Plan 39b Karar 4): boş değil, NUL yok, ≤ `rule.max_bytes`; ileti kuralın sabit
/// metnidir (değeri ya da uzunluğunu taşımaz).
pub(crate) fn check_secret_value_with(s: &Secret, rule: &SecretRule) -> Result<(), &'static str> {
    let v = s.expose();
    if v.is_empty() {
        Err(rule.empty)
    } else if v.contains('\0') {
        Err(rule.nul)
    } else if v.len() > rule.max_bytes {
        Err(rule.too_long)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_sql_renders_mask_or_quoted_literal() {
        assert_eq!(SecretSql::Redacted.render(), "********");
        let v = Secret::new("x'y\\z");
        assert_eq!(SecretSql::Value(&v).render(), "E'x''y\\\\z'");
        assert_eq!(SecretSql::Value(&Secret::new("düz")).render(), "'düz'");
        assert_eq!(
            SecretSql::Redacted.embed("ALTER SERVER s OPTIONS (ADD password ", ")"),
            "ALTER SERVER s OPTIONS (ADD password ********)"
        );
        assert_eq!(SecretSql::Value(&v).embed("A ", " B"), "A E'x''y\\\\z' B");
    }

    #[test]
    fn secret_statement_debug_is_masked() {
        let marker = "pgt_gizli_parola_7f3";
        let st = SecretStatement::new(format!("ALTER SERVER s OPTIONS (ADD password '{marker}')"));
        assert!(st.sql().contains(marker));
        let dbg = format!("{st:?} {:?} {st:#?}", Some(&st));
        assert!(!dbg.contains(marker) && !dbg.contains("ALTER"), "{dbg}");
        assert_eq!(format!("{st:?}"), "SecretStatement(********)");
    }

    #[test]
    fn check_secret_value_has_fixed_messages() {
        let marker = "pgt_gizli_parola_7f3";
        assert_eq!(check_secret_value(&Secret::new(marker), MAX_SECRET_BYTES), Ok(()));
        let at = "p".repeat(MAX_SECRET_BYTES);
        let over = "p".repeat(MAX_SECRET_BYTES + 1);
        assert_eq!(check_secret_value(&Secret::new(&at), MAX_SECRET_BYTES), Ok(()));
        let nul = format!("{marker}{}x", char::from(0));
        for (bad, want) in [("", SECRET_EMPTY_MSG), (nul.as_str(), SECRET_NUL_MSG), (over.as_str(), SECRET_TOO_LONG_MSG)] {
            let m = check_secret_value(&Secret::new(bad), MAX_SECRET_BYTES).unwrap_err();
            assert_eq!(m, want);
            assert!(!m.contains(marker) && !m.contains("ppp") && !m.contains(&(MAX_SECRET_BYTES + 1).to_string()), "{m}");
        }
        assert!(SECRET_TOO_LONG_MSG.contains(&MAX_SECRET_BYTES.to_string()));
        // Sınır parametredir: küçük sınırda aynı sabit ileti.
        assert_eq!(check_secret_value(&Secret::new("ab"), 1), Err(SECRET_TOO_LONG_MSG));
    }

    #[test]
    fn embed_literal_quotes_placeholder_and_value() {
        let marker = "pgt_gizli_parola_7f3";
        assert_eq!(
            SecretSql::Redacted.embed_literal("ALTER SUBSCRIPTION s CONNECTION ", ""),
            "ALTER SUBSCRIPTION s CONNECTION '********'"
        );
        assert_eq!(SecretSql::Redacted.embed_literal("A ", " B"), "A '********' B");
        // Değer quote_literal ile: tek tırnak ikilenir; ters bölü yoksa düz '…'.
        let plain = Secret::new(&format!("host=a password='{marker}'"));
        assert_eq!(
            SecretSql::Value(&plain).embed_literal("CONNECTION ", " PUBLICATION p"),
            format!("CONNECTION 'host=a password=''{marker}''' PUBLICATION p")
        );
        // Ters bölü → E'…' ve ters bölü ikilenir (libpq kaçışı `\'` değerde aynen kalır).
        let esc = Secret::new(&format!("host=a password='{marker}\\'x'"));
        let got = SecretSql::Value(&esc).embed_literal("CONNECTION ", "");
        assert_eq!(got, format!("CONNECTION E'host=a password=''{marker}\\\\''x'''"));
        assert_eq!(got, format!("CONNECTION {}", quote_literal(esc.expose())));
        // Redacted biçimi değeri asla taşımaz.
        assert!(!SecretSql::Redacted.embed_literal("x", "y").contains(marker));
    }

    #[test]
    fn check_secret_value_with_uses_rule_messages() {
        let marker = "pgt_gizli_parola_7f3";
        assert_eq!(PASSWORD_RULE.max_bytes, 1024);
        assert_eq!(CONNINFO_RULE.max_bytes, 8192);
        assert!(CONNINFO_TOO_LONG_MSG.contains("8192"));
        for rule in [&PASSWORD_RULE, &CONNINFO_RULE] {
            let at = "p".repeat(rule.max_bytes);
            let over = "p".repeat(rule.max_bytes + 1);
            assert_eq!(check_secret_value_with(&Secret::new(marker), rule), Ok(()));
            assert_eq!(check_secret_value_with(&Secret::new(&at), rule), Ok(()));
            let nul = format!("{marker}{}x", char::from(0));
            for (bad, want) in [("", rule.empty), (nul.as_str(), rule.nul), (over.as_str(), rule.too_long)] {
                let m = check_secret_value_with(&Secret::new(bad), rule).unwrap_err();
                assert_eq!(m, want);
                assert!(!m.contains(marker) && !m.contains("ppp") && !m.contains(&(rule.max_bytes + 1).to_string()), "{m}");
            }
        }
        // 8192 bayt bağlantı dizgesi kabul, parola kuralında reddedilir.
        let conn = Secret::new(&"p".repeat(MAX_CONNINFO_BYTES));
        assert_eq!(check_secret_value_with(&conn, &CONNINFO_RULE), Ok(()));
        assert_eq!(check_secret_value_with(&conn, &PASSWORD_RULE), Err(SECRET_TOO_LONG_MSG));
        // İletiler türe özgü.
        assert_eq!(check_secret_value_with(&Secret::new(""), &CONNINFO_RULE), Err(CONNINFO_EMPTY_MSG));
        assert_eq!(check_secret_value_with(&Secret::new("\0"), &CONNINFO_RULE), Err(CONNINFO_NUL_MSG));
        // Eski işlev parola iletileriyle aynı kalır.
        assert_eq!(check_secret_value(&Secret::new("ab"), 1), Err(SECRET_TOO_LONG_MSG));
    }

    #[test]
    fn secret_debug_and_serialize_hide_value() {
        let s = Secret::new("gizli-değer");
        assert_eq!(s.expose(), "gizli-değer");
        assert_eq!(format!("{s:?}"), "Secret(********)");
        assert_eq!(format!("{:?}", Some(s.clone())), "Some(Secret(********))");
        assert_eq!(serde_json::to_string(&s).unwrap(), "\"********\"");
        // Girdi düz dizgedir (transparent); başka biçim reddedilir.
        let d: Secret = serde_json::from_str("\"x\"").unwrap();
        assert_eq!(d, Secret::new("x"));
        assert!(serde_json::from_str::<Secret>("{\"0\": \"x\"}").is_err());
        assert!(serde_json::from_str::<Secret>("5").is_err());
    }
}
