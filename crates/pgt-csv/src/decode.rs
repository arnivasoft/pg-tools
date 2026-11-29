//! Kodlama çözücüleri, tek baytlı tablolar ve öneriler (Plan 33a Karar 7–8; Task 3).
//!
//! Çözücüler yalnız önizleme ve hatalı kayıt metni içindir; yüklemede kodlama dönüşümünü PG yapar (`ENCODING`).
//! Tek baytlı kodlamalarda 0x00–0x7F ASCII'dir, 0x80–0xFF elle yazılmış 128 girdilik tablodan çözülür. Tanımsız
//! girdiler (`None`) PG `convert_from`'un hata verdiği baytlardır; `tests/decode_tables.rs` her baytı PG ile
//! karşılaştırır (Karar 8: tablo PG'ye göre düzeltilir). Yeni dış crate yoktur (`encoding_rs` eklenmez).
//! Bu dosya günlük yazmaz (Karar 19).

use crate::model::CsvEncoding;

/// Tablo kaynağı: 0x80–0xFF için Unicode kod noktası; `0` = tanımsız (PG hata verir).
type Src = [u16; 128];

/// Kaynak diziyi `Option<char>` tablosuna çevirir (derleme anında).
const fn build(src: &Src) -> [Option<char>; 128] {
    let mut out = [None; 128];
    let mut i = 0;
    while i < 128 {
        if src[i] != 0 {
            out[i] = char::from_u32(src[i] as u32);
        }
        i += 1;
    }
    out
}

/// 0x80–0xFF özdeşliği (LATIN1) üzerine `(bayt, kod noktası)` yamaları. 0x80–0x9F C1 denetim karakterleridir.
const fn latin1_with(patches: &[(u8, u16)]) -> Src {
    let mut src = [0u16; 128];
    let mut i = 0;
    while i < 128 {
        src[i] = 0x80 + i as u16;
        i += 1;
    }
    let mut p = 0;
    while p < patches.len() {
        src[(patches[p].0 - 0x80) as usize] = patches[p].1;
        p += 1;
    }
    src
}

/// Windows kod sayfalarının 0xA0–0xFF'si LATIN1/LATIN5 ile aynı olduğunda: 0x80–0x9F kendi satırlarından gelir.
const fn win_with(c1: &[u16; 32], upper: &Src) -> Src {
    let mut src = *upper;
    let mut i = 0;
    while i < 32 {
        src[i] = c1[i];
        i += 1;
    }
    src
}

/// ISO-8859-9: LATIN1 + Türkçe altı harf.
const LATIN5_SRC: Src =
    latin1_with(&[(0xD0, 0x011E), (0xDD, 0x0130), (0xDE, 0x015E), (0xF0, 0x011F), (0xFD, 0x0131), (0xFE, 0x015F)]);

/// ISO-8859-15: LATIN1 + sekiz değişiklik (€, Š, š, Ž, ž, Œ, œ, Ÿ).
const LATIN9_SRC: Src = latin1_with(&[
    (0xA4, 0x20AC),
    (0xA6, 0x0160),
    (0xA8, 0x0161),
    (0xB4, 0x017D),
    (0xB8, 0x017E),
    (0xBC, 0x0152),
    (0xBD, 0x0153),
    (0xBE, 0x0178),
]);

/// CP1252 0x80–0x9F; 0x81, 0x8D, 0x8F, 0x90, 0x9D tanımsız.
#[rustfmt::skip]
const WIN1252_C1: [u16; 32] = [
    0x20AC, 0,      0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021,
    0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0,      0x017D, 0,
    0,      0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0,      0x017E, 0x0178,
];

/// CP1254 0x80–0x9F; CP1252'den farkı 0x8E/0x9E'nin tanımsız olmasıdır (0x81, 0x8D–0x90, 0x9D, 0x9E tanımsız).
#[rustfmt::skip]
const WIN1254_C1: [u16; 32] = [
    0x20AC, 0,      0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021,
    0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0,      0,      0,
    0,      0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0,      0,      0x0178,
];

/// CP1252 = C1 satırları + LATIN1 0xA0–0xFF.
const WIN1252_SRC: Src = win_with(&WIN1252_C1, &latin1_with(&[]));
/// CP1254 = C1 satırları + LATIN5 0xA0–0xFF.
const WIN1254_SRC: Src = win_with(&WIN1254_C1, &LATIN5_SRC);

/// CP1250 (Orta Avrupa); 0x81, 0x83, 0x88, 0x90, 0x98 tanımsız.
#[rustfmt::skip]
const WIN1250_SRC: Src = [
    0x20AC, 0,      0x201A, 0,      0x201E, 0x2026, 0x2020, 0x2021,
    0,      0x2030, 0x0160, 0x2039, 0x015A, 0x0164, 0x017D, 0x0179,
    0,      0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0,      0x2122, 0x0161, 0x203A, 0x015B, 0x0165, 0x017E, 0x017A,
    0x00A0, 0x02C7, 0x02D8, 0x0141, 0x00A4, 0x0104, 0x00A6, 0x00A7,
    0x00A8, 0x00A9, 0x015E, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x017B,
    0x00B0, 0x00B1, 0x02DB, 0x0142, 0x00B4, 0x00B5, 0x00B6, 0x00B7,
    0x00B8, 0x0105, 0x015F, 0x00BB, 0x013D, 0x02DD, 0x013E, 0x017C,
    0x0154, 0x00C1, 0x00C2, 0x0102, 0x00C4, 0x0139, 0x0106, 0x00C7,
    0x010C, 0x00C9, 0x0118, 0x00CB, 0x011A, 0x00CD, 0x00CE, 0x010E,
    0x0110, 0x0143, 0x0147, 0x00D3, 0x00D4, 0x0150, 0x00D6, 0x00D7,
    0x0158, 0x016E, 0x00DA, 0x0170, 0x00DC, 0x00DD, 0x0162, 0x00DF,
    0x0155, 0x00E1, 0x00E2, 0x0103, 0x00E4, 0x013A, 0x0107, 0x00E7,
    0x010D, 0x00E9, 0x0119, 0x00EB, 0x011B, 0x00ED, 0x00EE, 0x010F,
    0x0111, 0x0144, 0x0148, 0x00F3, 0x00F4, 0x0151, 0x00F6, 0x00F7,
    0x0159, 0x016F, 0x00FA, 0x0171, 0x00FC, 0x00FD, 0x0163, 0x02D9,
];

/// CP1251 (Kiril); 0x98 tanımsız, 0xC0–0xFF = U+0410–U+044F.
#[rustfmt::skip]
const WIN1251_SRC: Src = [
    0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021,
    0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C, 0x040B, 0x040F,
    0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0,      0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F,
    0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7,
    0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407,
    0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7,
    0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457,
    0x0410, 0x0411, 0x0412, 0x0413, 0x0414, 0x0415, 0x0416, 0x0417,
    0x0418, 0x0419, 0x041A, 0x041B, 0x041C, 0x041D, 0x041E, 0x041F,
    0x0420, 0x0421, 0x0422, 0x0423, 0x0424, 0x0425, 0x0426, 0x0427,
    0x0428, 0x0429, 0x042A, 0x042B, 0x042C, 0x042D, 0x042E, 0x042F,
    0x0430, 0x0431, 0x0432, 0x0433, 0x0434, 0x0435, 0x0436, 0x0437,
    0x0438, 0x0439, 0x043A, 0x043B, 0x043C, 0x043D, 0x043E, 0x043F,
    0x0440, 0x0441, 0x0442, 0x0443, 0x0444, 0x0445, 0x0446, 0x0447,
    0x0448, 0x0449, 0x044A, 0x044B, 0x044C, 0x044D, 0x044E, 0x044F,
];

static TABLE_LATIN5: [Option<char>; 128] = build(&LATIN5_SRC);
static TABLE_LATIN9: [Option<char>; 128] = build(&LATIN9_SRC);
static TABLE_WIN1250: [Option<char>; 128] = build(&WIN1250_SRC);
static TABLE_WIN1251: [Option<char>; 128] = build(&WIN1251_SRC);
static TABLE_WIN1252: [Option<char>; 128] = build(&WIN1252_SRC);
static TABLE_WIN1254: [Option<char>; 128] = build(&WIN1254_SRC);

/// 0x80–0xFF tablosu. `Utf8` (tek baytlı değil) ve `Latin1` (özdeşlik) için `None`.
pub(crate) fn table(enc: CsvEncoding) -> Option<&'static [Option<char>; 128]> {
    match enc {
        CsvEncoding::Utf8 | CsvEncoding::Latin1 => None,
        CsvEncoding::Latin5 => Some(&TABLE_LATIN5),
        CsvEncoding::Latin9 => Some(&TABLE_LATIN9),
        CsvEncoding::Win1250 => Some(&TABLE_WIN1250),
        CsvEncoding::Win1251 => Some(&TABLE_WIN1251),
        CsvEncoding::Win1252 => Some(&TABLE_WIN1252),
        CsvEncoding::Win1254 => Some(&TABLE_WIN1254),
    }
}

/// Baytları seçili kodlamayla çözer: `(metin, invalid)`. Geçersiz UTF-8 ve tanımsız tek baytlı kod U+FFFD olur ve
/// `invalid = true` döner.
pub(crate) fn decode(bytes: &[u8], enc: CsvEncoding) -> (String, bool) {
    match enc {
        CsvEncoding::Utf8 => match String::from_utf8_lossy(bytes) {
            // `from_utf8_lossy` yalnız geçersiz bayt varken kopya üretir.
            std::borrow::Cow::Borrowed(s) => (s.to_string(), false),
            std::borrow::Cow::Owned(s) => (s, true),
        },
        CsvEncoding::Latin1 => (bytes.iter().map(|&b| char::from(b)).collect(), false),
        _ => {
            let Some(t) = table(enc) else { return (String::new(), false) };
            let mut invalid = false;
            let mut out = String::with_capacity(bytes.len());
            for &b in bytes {
                let c = if b < 0x80 { Some(char::from(b)) } else { t[(b - 0x80) as usize] };
                out.push(c.unwrap_or_else(|| {
                    invalid = true;
                    char::REPLACEMENT_CHARACTER
                }));
            }
            (out, invalid)
        }
    }
}

/// Sonda yarım kalmış çok baytlı UTF-8 dizisinin uzunluğu (0–3). Kırpılmış ham hücre bu kadar kısaltılınca kesim
/// yüzünden sahte `invalid` çıkmaz; dizinin geri kalanı denetlenmez.
pub(crate) fn utf8_incomplete_tail(bytes: &[u8]) -> usize {
    for n in 1..=3.min(bytes.len()) {
        let b = bytes[bytes.len() - n];
        if b & 0xC0 == 0x80 {
            continue; // devam baytı
        }
        let need = match b {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            _ => return 0,
        };
        return if need > n { n } else { 0 };
    }
    0
}

/// Kodlama önerisi: BOM ya da geçerli UTF-8 → `Utf8`, aksi `Win1254`. Okuma sınırında (`eof = false`) yarım kalan çok
/// baytlı dizi (`error_len() == None`) geçerli sayılır; dosya sonunda (`eof = true`) yarım dizi geçersizdir.
pub(crate) fn suggest_encoding(head: &[u8], bom: bool, eof: bool) -> CsvEncoding {
    if bom {
        return CsvEncoding::Utf8;
    }
    match std::str::from_utf8(head) {
        Ok(_) => CsvEncoding::Utf8,
        Err(e) if e.error_len().is_none() && !eof => CsvEncoding::Utf8,
        Err(_) => CsvEncoding::Win1254,
    }
}

/// Ayırıcı önerisinde örneklenen en çok kayıt.
const DELIMITER_SAMPLE: usize = 20;
const DELIMITER_CANDIDATES: [u8; 4] = *b",;\t|";

/// İlk en çok `DELIMITER_SAMPLE` boş olmayan fiziksel kaydın tırnak dışındaki aday sayıları. Tırnak (`q`) her
/// görüldüğünde tırnak durumu değişir; çift tırnak (`""`) iki kez değiştirir ve sonucu bozmaz. Kayıt tırnak dışındaki
/// `\n`/`\r`'de biter. Satır sonsuz son kayıt (okuma sınırında yarım olabilir) yalnız tek kayıtsa sayılır.
fn delimiter_counts(head: &[u8], q: u8) -> Vec<[u32; 4]> {
    let mut records = Vec::new();
    let mut counts = [0u32; 4];
    let mut has_bytes = false;
    let mut in_quote = false;
    for &b in head {
        if records.len() >= DELIMITER_SAMPLE {
            return records;
        }
        if b == q {
            in_quote = !in_quote;
            has_bytes = true;
            continue;
        }
        if in_quote {
            continue;
        }
        if b == b'\n' || b == b'\r' {
            if has_bytes {
                records.push(std::mem::take(&mut counts));
            }
            has_bytes = false;
            continue;
        }
        has_bytes = true;
        if let Some(i) = DELIMITER_CANDIDATES.iter().position(|&c| c == b) {
            counts[i] = counts[i].saturating_add(1);
        }
    }
    if has_bytes && records.is_empty() {
        records.push(counts);
    }
    records
}

/// En büyük tek değerin konumu; eşitlik ya da hepsi 0 ise `None`.
fn unique_max(values: &[u32; 4]) -> Option<usize> {
    let max = values.iter().copied().max().unwrap_or(0);
    if max == 0 || values.iter().filter(|&&c| c == max).count() > 1 {
        return None;
    }
    values.iter().position(|&c| c == max)
}

/// Ayırıcı önerisi (`,` `;` `\t` `|`): birkaç kayıt örneklenir (`DELIMITER_SAMPLE`). Önce **tutarlı** adaylar
/// aranır: örneklenen her kayıtta aynı, sıfırdan büyük sayıda görülen. Birden çoksa en çok görülen tek aday seçilir.
/// Tutarlı aday yoksa ilk kaydın en çok görülen tek adayı seçilir. Eşitlik ya da hiç aday yoksa `,`.
pub(crate) fn suggest_delimiter(head: &[u8], q: u8) -> char {
    let records = delimiter_counts(head, q);
    let Some(first) = records.first() else { return ',' };
    let mut consistent = [0u32; 4];
    for i in 0..DELIMITER_CANDIDATES.len() {
        if first[i] > 0 && records.iter().all(|r| r[i] == first[i]) {
            consistent[i] = first[i];
        }
    }
    let pick = if consistent.iter().any(|&c| c > 0) { unique_max(&consistent) } else { unique_max(first) };
    pick.map_or(',', |i| char::from(DELIMITER_CANDIDATES[i]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ğüşıöçİĞŞ`'nin ISO-8859-9 / CP1254 baytları (bu harflerde iki kodlama aynıdır).
    const TR_BYTES: &[u8] = &[0xF0, 0xFC, 0xFE, 0xFD, 0xF6, 0xE7, 0xDD, 0xD0, 0xDE];
    const TR_TEXT: &str = "ğüşıöçİĞŞ";

    #[test]
    fn turkish_letters_latin5_and_win1254() {
        for enc in [CsvEncoding::Latin5, CsvEncoding::Win1254] {
            assert_eq!(decode(TR_BYTES, enc), (TR_TEXT.to_string(), false), "{enc:?}");
            let mut mixed = b"ad;".to_vec();
            mixed.extend_from_slice(TR_BYTES);
            assert_eq!(decode(&mixed, enc).0, format!("ad;{TR_TEXT}"));
        }
        // LATIN1'de aynı baytlar başka harflerdir (ð ü þ ý …).
        assert_ne!(decode(TR_BYTES, CsvEncoding::Latin1).0, TR_TEXT);
    }

    #[test]
    fn latin1_is_identity() {
        let all: Vec<u8> = (0u8..=255).collect();
        let (s, invalid) = decode(&all, CsvEncoding::Latin1);
        assert!(!invalid);
        let expected: Vec<u32> = (0u32..=255).collect();
        assert_eq!(s.chars().map(u32::from).collect::<Vec<_>>(), expected);
        assert!(table(CsvEncoding::Latin1).is_none() && table(CsvEncoding::Utf8).is_none());
    }

    #[test]
    fn single_byte_samples() {
        assert_eq!(decode(&[0xA4], CsvEncoding::Latin9), ("€".to_string(), false));
        assert_eq!(decode(&[0xA4], CsvEncoding::Latin1), ("¤".to_string(), false));
        assert_eq!(decode(&[0x80], CsvEncoding::Win1252), ("€".to_string(), false));
        assert_eq!(table(CsvEncoding::Win1252).unwrap()[0x01], None);
        assert_eq!(decode(&[b'a', 0x81, b'b'], CsvEncoding::Win1252), ("a\u{FFFD}b".to_string(), true));
        assert_eq!(decode(&[0xC0], CsvEncoding::Win1251), ("А".to_string(), false));
        assert_eq!(decode(&[0x8A], CsvEncoding::Win1250), ("Š".to_string(), false));
        // CP1254'te CP1252'nin Ž/ž'si (0x8E/0x9E) tanımsızdır.
        assert_eq!(decode(&[0x8E], CsvEncoding::Win1252).0, "Ž");
        assert!(decode(&[0x8E], CsvEncoding::Win1254).1);
    }

    #[test]
    fn ascii_is_identity_in_every_single_byte_table() {
        let ascii: Vec<u8> = (0u8..0x80).collect();
        let text: String = ascii.iter().map(|&b| char::from(b)).collect();
        for enc in CsvEncoding::ALL {
            assert_eq!(decode(&ascii, enc), (text.clone(), false), "{enc:?}");
        }
    }

    #[test]
    fn utf8_invalid_becomes_replacement() {
        assert_eq!(decode("ağ".as_bytes(), CsvEncoding::Utf8), ("ağ".to_string(), false));
        assert_eq!(decode(&[b'a', 0xFF, b'b'], CsvEncoding::Utf8), ("a\u{FFFD}b".to_string(), true));
    }

    #[test]
    fn incomplete_utf8_tail() {
        assert_eq!(utf8_incomplete_tail(b"abc"), 0);
        assert_eq!(utf8_incomplete_tail("ağ".as_bytes()), 0);
        assert_eq!(utf8_incomplete_tail(&[b'a', 0xC4]), 1);
        assert_eq!(utf8_incomplete_tail(&[b'a', 0xE2, 0x82]), 2);
        assert_eq!(utf8_incomplete_tail(&[0xF0, 0x9F, 0x98]), 3);
        assert_eq!(utf8_incomplete_tail("€".as_bytes()), 0);
        assert_eq!(utf8_incomplete_tail(&[]), 0);
    }

    #[test]
    fn encoding_suggestion() {
        for eof in [false, true] {
            assert_eq!(suggest_encoding(TR_BYTES, true, eof), CsvEncoding::Utf8);
            assert_eq!(suggest_encoding("ad;şehir\r\n".as_bytes(), false, eof), CsvEncoding::Utf8);
            assert_eq!(suggest_encoding(b"ascii,only\n", false, eof), CsvEncoding::Utf8);
            assert_eq!(suggest_encoding(TR_BYTES, false, eof), CsvEncoding::Win1254);
        }
        // 1 MiB sınırında yarım kalan `ğ` (C4 9F'nin ilk baytı) geçerli sayılır.
        let mut head = vec![b'a'; 1024 * 1024 - 1];
        head.push(0xC4);
        assert_eq!(suggest_encoding(&head, false, false), CsvEncoding::Utf8);
        // Dosya sonunda yarım dizi geçersizdir (tek baytlı kodlamadaki son harf, ör. CP1254 `Ä`).
        assert_eq!(suggest_encoding(&head, false, true), CsvEncoding::Win1254);
        assert_eq!(suggest_encoding(b"ad\xE2\x82", false, true), CsvEncoding::Win1254);
        // Ortadaki geçersiz bayt geçerli sayılmaz.
        head.extend_from_slice(b"x");
        assert_eq!(suggest_encoding(&head, false, false), CsvEncoding::Win1254);
    }

    #[test]
    fn delimiter_suggestion() {
        assert_eq!(suggest_delimiter(b"a;b;c\n1;2;3\n", b'"'), ';');
        assert_eq!(suggest_delimiter(b"\"x;y;z\",b\n", b'"'), ',');
        assert_eq!(suggest_delimiter(b"\"a\"\"b;c\";d;e\n", b'"'), ';');
        assert_eq!(suggest_delimiter(b"a;b,c\n", b'"'), ',');
        assert_eq!(suggest_delimiter(b"abc\n", b'"'), ',');
        assert_eq!(suggest_delimiter(b"a\tb\tc,d\r\n", b'"'), '\t');
        assert_eq!(suggest_delimiter(b"a|b|c\n", b'"'), '|');
        // Tutarlı aday yoksa ilk kayıt belirler; tırnak içindeki satır sonu kaydı bitirmez.
        assert_eq!(suggest_delimiter(b"a\n;;;;\n", b'"'), ',');
        assert_eq!(suggest_delimiter(b"\"a\n;\";b;c\n", b'"'), ';');
        // Tırnak isteğin `format.quote`'udur.
        assert_eq!(suggest_delimiter(b"'x;y;z',b\n", b'\''), ',');
    }

    /// Birkaç kayıt örneklenir: başlıkta virgüllü tırnaksız adlar olsa da her kayıtta aynı sayıda görülen `;` seçilir.
    #[test]
    fn delimiter_suggestion_samples_several_records() {
        let file = b"Ad, Soyad, Unvan;Sehir\nAli;Izmir\n\nVeli;Mugla\r\nAyse;Bursa\n";
        assert_eq!(suggest_delimiter(file, b'"'), ';');
        // Yalnız ilk kayıt: virgül kazanırdı.
        assert_eq!(suggest_delimiter(b"Ad, Soyad, Unvan;Sehir\n", b'"'), ',');
        // İki tutarlı aday: en çok görülen; eşitse `,`.
        assert_eq!(suggest_delimiter(b"a|b|c;d\n1|2|3;4\n", b'"'), '|');
        assert_eq!(suggest_delimiter(b"a|b;c\n1|2;3\n", b'"'), ',');
        // Örnek sınırından sonraki kayıtlar sayılmaz.
        let mut many = b"a;b\n".repeat(DELIMITER_SAMPLE);
        many.extend_from_slice(b"a,b,c,d,e\n");
        assert_eq!(suggest_delimiter(&many, b'"'), ';');
        // Satır sonsuz son kayıt (okuma sınırında yarım olabilir) tutarlılığı bozmaz.
        assert_eq!(suggest_delimiter(b"a;b\n1;2\n3;4;5;6", b'"'), ';');
        assert_eq!(suggest_delimiter(b"", b'"'), ',');
    }
}
