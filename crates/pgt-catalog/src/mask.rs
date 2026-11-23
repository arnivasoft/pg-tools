//! Gizli değerlerin maskelenmesi (Plan 38 Karar 2): subscription bağlantı dizgesi ve `password` seçenekleri.
//!
//! Saf işlevlerdir; ham değer yalnız çağıranın belleğinde, maskelemeden hemen önce bulunur. Çözümlemede herhangi
//! bir belirsizlik (bozuk tırnak, `=` yok, tanınmayan anahtar, iç içe bağlantı dizgesi …) olursa **tüm dizge**
//! `MASK` olur: yanlışlıkla gösterilen bir parça parola, gizlenen fazladan bir ayrıntıdan pahalıdır.

/// Gizli değerin yerine yazılan metin.
pub const MASK: &str = "********";

/// Değeri gizli sayılan anahtar: `password`, `sslpassword` … (büyük/küçük harf duyarsız, `password` ile biten).
pub fn is_secret_key(key: &str) -> bool {
    key.trim().to_ascii_lowercase().ends_with("password")
}

/// `anahtar=değer` seçenek öğelerinde gizli anahtarların değerini maskeler (`pg_*.…options` dizileri).
/// PostgreSQL öğeyi ilk `=`'den böler; `=` yoksa öğe olduğu gibi kalır.
pub fn mask_options(options: &[String]) -> Vec<String> {
    options
        .iter()
        .map(|o| match o.split_once('=') {
            Some((k, _)) if is_secret_key(k) => format!("{k}={MASK}"),
            _ => o.clone(),
        })
        .collect()
}

/// libpq bağlantı dizgesindeki parolaları maskeler: `anahtar=değer` biçimi ve `postgres(ql)://` URI biçimi.
/// Diğer anahtarlar ve boşluklar aynen kalır; belirsizlikte tüm dizge `MASK` olur.
pub fn mask_conninfo(conninfo: &str) -> String {
    conninfo_mask_state(conninfo).0
}

/// `mask_conninfo` çıktısı ve dizgede parola olup olmadığı (Plan 39b Karar 2): ayrıştırma başarılıysa
/// `Some(<anahtarı birebir 'password' (büyük/küçük harf duyarsız) olan bir öğe ya da URI kullanıcı-parolası var mı>)`;
/// `sslpassword` vb. sayılmaz (yalnız maskelenir). **Boş parola sayılmaz** (`password=`, `password=''`,
/// `postgresql://u:@h`): libpq boş parolayı saklamaz, sunucunun `password_required` denetimi de yalnız boş olmayan
/// parolayı sayar. Yinelenen anahtarda libpq gibi son değer geçerlidir (URI'de sorgu parametresi kullanıcı-parolasından
/// sonra işlenir). Belirsiz dizge (maske tümüyle `MASK`) → `None`. Her girdide `.0 == mask_conninfo(girdi)`.
pub fn conninfo_mask_state(conninfo: &str) -> (String, Option<bool>) {
    let rest = conninfo.trim_start();
    let lower = rest.get(..13).unwrap_or(rest).to_ascii_lowercase();
    let masked = if lower.starts_with("postgresql://") || lower.starts_with("postgres://") {
        mask_uri(conninfo, conninfo.len() - rest.len())
    } else {
        mask_keyword_value(conninfo)
    };
    match masked {
        Some((out, password)) => (out, Some(password)),
        None => (MASK.to_string(), None),
    }
}

/// Anahtar birebir `password` mı (büyük/küçük harf duyarsız; `sslpassword` değil).
fn is_password_key(key: &str) -> bool {
    key.eq_ignore_ascii_case("password")
}

/// Düşerken baytlarını sıfırlayan ara tampon (ayrıştırılan değer parola olabilir; en iyi çaba).
struct Wipe(Vec<u8>);

impl Drop for Wipe {
    fn drop(&mut self) {
        self.0.fill(0);
        std::hint::black_box(&self.0);
    }
}

/// libpq `isspace` kümesi (dikey sekme dahil).
fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r')
}

/// libpq anahtarları yalnız harf, rakam ve `_` içerir; başka bir şey belirsizliktir.
fn plain_key(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Gizli olmayan bir değer iç içe bağlantı dizgesi ya da parola içeriyor gibi görünüyorsa belirsizdir.
fn suspicious_value(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.contains("password") || lower.contains("://")
}

/// `anahtar = değer` biçimi (libpq `conninfo_parse` kuralları: tırnaklı değerde `\'`/`\\` kaçışları). İkinci
/// değer: birebir `password` anahtarının (son) değeri boş değil mi.
fn mask_keyword_value(s: &str) -> Option<(String, bool)> {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut copied = 0;
    let mut password = false;
    let mut i = 0;
    loop {
        while i < b.len() && is_space(b[i]) {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let key_start = i;
        while i < b.len() && b[i] != b'=' && !is_space(b[i]) {
            i += 1;
        }
        let key = &s[key_start..i];
        if !plain_key(key) {
            return None;
        }
        while i < b.len() && is_space(b[i]) {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            return None;
        }
        i += 1;
        while i < b.len() && is_space(b[i]) {
            i += 1;
        }
        // Değer baytları (gizli anahtarda parola): her öğe sonunda ya da erken dönüşte sıfırlanır (en iyi çaba).
        let mut value = Wipe(Vec::new());
        if i < b.len() && b[i] == b'\'' {
            i += 1;
            loop {
                match b.get(i) {
                    None => return None, // kapanmamış tırnak
                    Some(b'\\') => {
                        value.0.push(*b.get(i + 1)?);
                        i += 2;
                    }
                    Some(b'\'') => {
                        i += 1;
                        break;
                    }
                    Some(&c) => {
                        value.0.push(c);
                        i += 1;
                    }
                }
            }
        } else {
            while i < b.len() && !is_space(b[i]) {
                if b[i] == b'\\' {
                    // Sonda tek ters bölü: libpq sessizce atar; belirsiz say.
                    value.0.push(*b.get(i + 1)?);
                    i += 2;
                } else {
                    value.0.push(b[i]);
                    i += 1;
                }
            }
        }
        if is_secret_key(key) {
            if is_password_key(key) {
                // Son değer geçerli (libpq); boş parola saklanmaz.
                password = !value.0.is_empty();
            }
            out.push_str(&s[copied..key_start]);
            out.push_str(key);
            out.push('=');
            out.push_str(MASK);
            copied = i;
        } else if suspicious_value(&String::from_utf8_lossy(&value.0)) {
            return None;
        }
    }
    out.push_str(&s[copied..]);
    Some((out, password))
}

/// `%XX` kodlamasını çözer; bozuk kodlama `None`.
fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

/// URI biçimi: `postgres(ql)://[kullanıcı[:parola]@][konak][/vt][?anahtar=değer&…]`. `start` önekin başladığı bayt.
/// İkinci değer: boş olmayan kullanıcı-parolası (`kullanıcı:…@`) ya da birebir `password` sorgu anahtarının (son)
/// değeri boş değil mi (boş parola libpq'da saklanmaz; maske yine yazılır).
fn mask_uri(s: &str, start: usize) -> Option<(String, bool)> {
    let after = start + s[start..].find("://")? + 3;
    // libpq kullanıcı bilgisini ilk `/`'ye kadar arar; birden çok `@` ya da `/`'den sonra `@` belirsizdir.
    let authority_end = s[after..].find('/').map_or(s.len(), |p| after + p);
    let ats = s[after..].matches('@').count();
    let at = s[after..authority_end].find('@').map(|p| after + p);
    if ats > 1 || (ats == 1 && at.is_none()) {
        return None;
    }
    let mut out = String::with_capacity(s.len());
    let mut password = false;
    let host_start = match at {
        Some(at) => {
            let userinfo = &s[after..at];
            match userinfo.find(':') {
                Some(colon) => {
                    password = colon + 1 < userinfo.len();
                    out.push_str(&s[..after + colon + 1]);
                    out.push_str(MASK);
                    out.push('@');
                }
                None => out.push_str(&s[..=at]),
            }
            at + 1
        }
        None => {
            out.push_str(&s[..after]);
            after
        }
    };
    let Some(q) = s[host_start..].find('?').map(|p| host_start + p) else {
        out.push_str(&s[host_start..]);
        return Some((out, password));
    };
    out.push_str(&s[host_start..=q]);
    let params: Vec<String> = s[q + 1..]
        .split('&')
        .map(|param| {
            let (key, value) = param.split_once('=')?;
            if value.contains('=') {
                return None;
            }
            let decoded_key = percent_decode(key)?;
            if !plain_key(&decoded_key) {
                return None;
            }
            if is_secret_key(&decoded_key) {
                if is_password_key(&decoded_key) {
                    password = !value.is_empty();
                }
                return Some(format!("{key}={MASK}"));
            }
            if suspicious_value(&percent_decode(value)?) {
                return None;
            }
            Some(param.to_string())
        })
        .collect::<Option<_>>()?;
    out.push_str(&params.join("&"));
    Some((out, password))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "pgt_gizli_parola_7f3";

    #[test]
    fn conninfo_formats_are_masked_and_other_keys_kept() {
        let cases: &[(&str, &str)] = &[
            // anahtar=değer
            ("host=h password=SECRET dbname=d", "host=h password=******** dbname=d"),
            ("host=h password = SECRET  port=5432", "host=h password=********  port=5432"),
            ("password='SE CR\\'ET' host=h", "password=******** host=h"),
            ("password='SECRET\\\\' host=h", "password=******** host=h"),
            ("password=SE\\ CRET host=h", "password=******** host=h"),
            ("PASSWORD=SECRET host=h", "PASSWORD=******** host=h"),
            ("Password='SECRET'", "Password=********"),
            ("password=SECRET host=h password='SECRET'", "password=******** host=h password=********"),
            ("sslpassword=SECRET sslmode=require", "sslpassword=******** sslmode=require"),
            ("host=h port=5432 user=u", "host=h port=5432 user=u"),
            ("application_name='a b' host=h", "application_name='a b' host=h"),
            ("", ""),
            ("   ", "   "),
            // URI
            ("postgresql://user:SECRET@host:5432/db", "postgresql://user:********@host:5432/db"),
            ("postgres://user:SECRET@host/db?sslmode=require&password=SECRET", "postgres://user:********@host/db?sslmode=require&password=********"),
            ("postgres://host/db?PASSWORD=SECRET", "postgres://host/db?PASSWORD=********"),
            ("postgres://host/db?pass%77ord=SECRET", "postgres://host/db?pass%77ord=********"),
            ("POSTGRESQL://u:SECRET@h", "POSTGRESQL://u:********@h"),
            ("  postgres://u:SECRET@h/db", "  postgres://u:********@h/db"),
            ("postgres://u@h/db", "postgres://u@h/db"),
            ("postgres://h1:5432,h2:5433/db?target_session_attrs=any", "postgres://h1:5432,h2:5433/db?target_session_attrs=any"),
            ("postgres://u:SE?CRET@h/db", "postgres://u:********@h/db"),
            ("postgres://u:@h", "postgres://u:********@h"),
        ];
        for (input, expected) in cases {
            let input = input.replace("SECRET", SECRET);
            let got = mask_conninfo(&input);
            assert_eq!(got, *expected, "girdi: {input}");
            assert!(!got.contains(SECRET), "sır kaldı: {got}");
        }
    }

    #[test]
    fn ambiguous_conninfo_is_masked_entirely() {
        for input in [
            "password='SECRET host=h",           // kapanmamış tırnak
            "password='SECRET\\",                // kaçışla biten kapanmamış tırnak
            "host=h password",                   // `=` yok
            "host=h SECRET",                     // `=` yok
            "password=SECRET\\",                 // sonda tek ters bölü
            "=SECRET",                           // boş anahtar
            "pass-word=SECRET",                  // tanınmayan anahtar biçimi
            "dbname='postgresql://u:SECRET@h'",  // iç içe URI
            "options='-c password=SECRET'",      // değerde parola
            "postgres://u:SE@CRET@h/db",         // birden çok @
            "postgres://u:SE/CRET@h/db",         // / sonrasında @
            "postgres://h/db?password",          // sorguda `=` yok
            "postgres://h/db?password=a=SECRET", // fazladan `=`
            "postgres://h/db?pass%7=SECRET",     // bozuk yüzde kodlaması
            "postgres://h/db?x-y=SECRET",        // tanınmayan anahtar
            "postgres://h/db?options=password%3DSECRET",
        ] {
            let input = input.replace("SECRET", SECRET);
            assert_eq!(mask_conninfo(&input), MASK, "girdi: {input}");
        }
    }

    /// Plan 39b Karar 2: maske + parola durumu; maske her girdide `mask_conninfo` ile aynı, çıktıda parola yok.
    #[test]
    fn conninfo_mask_state_reports_password_presence() {
        let cases: &[(&str, &str, Option<bool>)] = &[
            ("host=h password=SECRET", "host=h password=********", Some(true)),
            ("host=h user=u", "host=h user=u", Some(false)),
            ("host=h sslpassword=SECRET", "host=h sslpassword=********", Some(false)),
            ("PASSWORD=SECRET", "PASSWORD=********", Some(true)),
            ("host=h Password='SE CR\\'ET'", "host=h Password=********", Some(true)),
            ("sslpassword=SECRET password=SECRET", "sslpassword=******** password=********", Some(true)),
            ("postgresql://u:SECRET@h/db", "postgresql://u:********@h/db", Some(true)),
            ("postgresql://u@h/db?password=SECRET", "postgresql://u@h/db?password=********", Some(true)),
            ("postgresql://u@h/db?PassWord=SECRET", "postgresql://u@h/db?PassWord=********", Some(true)),
            ("postgresql://h/db?pass%77ord=SECRET", "postgresql://h/db?pass%77ord=********", Some(true)),
            ("postgresql://h/db?sslpassword=SECRET", "postgresql://h/db?sslpassword=********", Some(false)),
            ("postgresql://h/db", "postgresql://h/db", Some(false)),
            ("postgresql://u@h/db", "postgresql://u@h/db", Some(false)),
            // Boş parola sayılmaz (libpq saklamaz); maske yine yazılır.
            ("host=h password=", "host=h password=********", Some(false)),
            ("host=h password='' user=u", "host=h password=******** user=u", Some(false)),
            ("host=h password = ''", "host=h password=********", Some(false)),
            ("postgresql://u:@h", "postgresql://u:********@h", Some(false)),
            ("postgresql://u:@h/db?password=", "postgresql://u:********@h/db?password=********", Some(false)),
            ("postgresql://h/db?password=", "postgresql://h/db?password=********", Some(false)),
            // Yinelenen anahtar: son değer geçerli (libpq).
            ("password=SECRET host=h password=''", "password=******** host=h password=********", Some(false)),
            ("password='' password=SECRET", "password=******** password=********", Some(true)),
            ("postgresql://u:SECRET@h/db?password=", "postgresql://u:********@h/db?password=********", Some(false)),
            ("postgresql://u:@h/db?password=SECRET", "postgresql://u:********@h/db?password=********", Some(true)),
            ("password='SECRET host=h", MASK, None),
            ("host=h SECRET", MASK, None),
            ("postgres://u:SE@CRET@h/db", MASK, None),
            ("", "", Some(false)),
            ("   ", "   ", Some(false)),
        ];
        for (input, masked, password) in cases {
            let input = input.replace("SECRET", SECRET);
            let got = conninfo_mask_state(&input);
            assert_eq!(got, (masked.to_string(), *password), "girdi: {input}");
            assert_eq!(got.0, mask_conninfo(&input), "girdi: {input}");
            assert!(!got.0.contains(SECRET), "sır kaldı: {}", got.0);
        }
    }

    /// Mevcut tablo girdilerinin hepsinde maske `mask_conninfo` ile aynı; belirsizler `(MASK, None)`.
    #[test]
    fn conninfo_mask_state_matches_mask_conninfo_everywhere() {
        let inputs = [
            "host=h password=SECRET dbname=d",
            "password=SE\\ CRET host=h",
            "application_name='a b' host=h",
            "postgres://user:SECRET@host/db?sslmode=require&password=SECRET",
            "  postgres://u:SECRET@h/db",
            "postgres://u:@h",
            "postgres://h1:5432,h2:5433/db?target_session_attrs=any",
            "password='SECRET\\",
            "=SECRET",
            "dbname='postgresql://u:SECRET@h'",
            "options='-c password=SECRET'",
            "postgres://h/db?password",
            "postgres://h/db?options=password%3DSECRET",
        ];
        for input in inputs {
            let input = input.replace("SECRET", SECRET);
            let (masked, password) = conninfo_mask_state(&input);
            assert_eq!(masked, mask_conninfo(&input), "girdi: {input}");
            assert!(!masked.contains(SECRET));
            assert_eq!(password.is_none(), masked == MASK, "girdi: {input}");
        }
    }

    #[test]
    fn options_mask_password_keys_only() {
        let input: Vec<String> =
            ["user=u", "password=SECRET", "PASSWORD=SECRET", "sslpassword=SECRET", "flag", "password_required=false", "host=a=b"]
                .iter()
                .map(|s| s.replace("SECRET", SECRET))
                .collect();
        assert_eq!(
            mask_options(&input),
            ["user=u", "password=********", "PASSWORD=********", "sslpassword=********", "flag", "password_required=false", "host=a=b"]
        );
        assert!(mask_options(&[]).is_empty());
    }

    #[test]
    fn secret_keys() {
        for k in ["password", "PASSWORD", " Password ", "sslpassword"] {
            assert!(is_secret_key(k), "{k}");
        }
        for k in ["passfile", "user", "password_required", ""] {
            assert!(!is_secret_key(k), "{k}");
        }
    }
}
