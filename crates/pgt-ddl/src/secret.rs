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
    #[cfg_attr(not(test), allow(dead_code))] // Plan 39a Task 5 (Server / User Mapping biçimleri) kullanır.
    pub(crate) fn embed(&self, head: &str, tail: &str) -> String {
        let v = self.render();
        let mut out = String::with_capacity(head.len() + v.len() + tail.len());
        out.push_str(head);
        out.push_str(&v);
        out.push_str(tail);
        zero(v);
        out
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
    let v = s.expose();
    if v.is_empty() {
        Err(SECRET_EMPTY_MSG)
    } else if v.contains('\0') {
        Err(SECRET_NUL_MSG)
    } else if v.len() > max_bytes {
        Err(SECRET_TOO_LONG_MSG)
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
