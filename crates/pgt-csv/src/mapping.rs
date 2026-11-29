//! Kolon eşleme (Plan 33a Karar 10; spec §3.5).
//!
//! `auto_map_by_name` ve `map_by_order` komutlarda çağrılmaz: ön yüz modelinin (33b `csv-mapping-model.ts`)
//! **başvuru gerçeklemesidir**. Ortak vaka tablosu `tests/fixtures/mapping_cases.json`'dadır; bu dosyanın testi ve
//! 33b vitest'i aynı tabloyu okur. İstekteki eşlemenin doğrulaması `validate::validate_mapping`'dedir (birebir ad).
//! Bu dosya günlük yazmaz (Karar 19).

use pgt_ddl::data::model::{DataColumn, DataSource};

/// Hedef olabilecek kolonlar: `insertable` (INSERT yetkisi ∧ üretilmemiş) kolonlar, attnum sırasıyla.
pub fn target_columns(src: &DataSource) -> Vec<&DataColumn> {
    let mut cols: Vec<&DataColumn> = src.columns.iter().filter(|c| c.insertable).collect();
    cols.sort_by_key(|c| c.attnum);
    cols
}

/// Otomatik eşleme sonucu. `mapping[i]`: i'nci CSV kolonunun hedefi (`None` = atla). `ambiguous`: adayı belirsiz
/// kaldığı için eşlenmeyen CSV kolonları (artan sıra).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoMap {
    pub mapping: Vec<Option<String>>,
    pub ambiguous: Vec<u32>,
}

/// Başlığın adayı: üç kademe sırayla denenir ve eşleşme bulunan ilk kademe kullanılır.
/// 1. Birebir eşitlik.
/// 2. Baştaki/sondaki ASCII boşluk kırpılmış birebir eşitlik.
/// 3. `to_lowercase` eşitliği (kırpılmış başlıkla; Unicode kuralı, `İ`/`ı` için ek kural yok: `"İl"` →
///    `"i̇l"` ≠ `"il"`).
///
/// Bir kademede birden çok kolon eşleşirse (yalnız 3'te olabilir: `Ad` ve `ad` kolonları) aday belirsizdir.
enum Candidate<'a> {
    None,
    One(&'a str),
    Ambiguous,
}

fn candidate<'a>(header: &str, cols: &[&'a DataColumn]) -> Candidate<'a> {
    let trimmed = header.trim_matches(|c: char| c.is_ascii_whitespace());
    let lower = trimmed.to_lowercase();
    let tiers: [&dyn Fn(&DataColumn) -> bool; 3] =
        [&|c| c.name == header, &|c| c.name == trimmed, &|c| c.name.to_lowercase() == lower];
    for tier in tiers {
        let mut hits = cols.iter().filter(|c| tier(c));
        match (hits.next(), hits.next()) {
            (None, _) => continue,
            (Some(c), None) => return Candidate::One(&c.name),
            (Some(_), Some(_)) => return Candidate::Ambiguous,
        }
    }
    Candidate::None
}

/// Başlık adlarıyla eşleme. Bir tablo kolonu en çok bir CSV kolonuna verilir: aynı aday birden çok başlığa düşerse
/// (kademesi ne olursa olsun) hiçbiri eşlenmez ve hepsi `ambiguous`'a girer. Eşleşmeyen başlık `None` olur.
pub fn auto_map_by_name(header: &[String], src: &DataSource) -> AutoMap {
    let cols = target_columns(src);
    let picks: Vec<Candidate> = header.iter().map(|h| candidate(h, &cols)).collect();
    let mut mapping = Vec::with_capacity(picks.len());
    let mut ambiguous = Vec::new();
    for (i, pick) in picks.iter().enumerate() {
        match pick {
            Candidate::None => mapping.push(None),
            Candidate::Ambiguous => {
                mapping.push(None);
                ambiguous.push(i as u32);
            }
            Candidate::One(name) => {
                let taken = picks.iter().filter(|p| matches!(p, Candidate::One(n) if n == name)).count();
                if taken > 1 {
                    mapping.push(None);
                    ambiguous.push(i as u32);
                } else {
                    mapping.push(Some((*name).to_string()));
                }
            }
        }
    }
    AutoMap { mapping, ambiguous }
}

/// Sıraya göre eşleme (başlık yok): CSV kolonu `i` → `i`'nci hedef olabilecek kolon. Fazla CSV kolonları `None`
/// olur; eksikse kalan tablo kolonları eşlenmez (varsayılan değerini alır).
pub fn map_by_order(k: u32, src: &DataSource) -> AutoMap {
    let cols = target_columns(src);
    let mapping = (0..k as usize).map(|i| cols.get(i).map(|c| c.name.clone())).collect();
    AutoMap { mapping, ambiguous: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::tests::{col, source};
    use serde_json::Value;

    const CASES: &str = include_str!("../tests/fixtures/mapping_cases.json");

    fn strings(v: &Value) -> Vec<String> {
        v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()
    }

    /// Ortak vaka tablosu (33b vitest'i de okur): `header = null` → `map_by_order(k)`, aksi `auto_map_by_name`.
    #[test]
    fn mapping_cases_json() {
        let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
        assert!(cases.len() >= 8);
        for case in &cases {
            let name = case["name"].as_str().unwrap();
            let columns = case["columns"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let (insertable, generated) = (c["insertable"].as_bool().unwrap(), c["generated"].as_bool().unwrap());
                    col(i as i16 + 1, c["name"].as_str().unwrap(), insertable, generated)
                })
                .collect();
            let src = source(columns);
            let k = case["k"].as_u64().unwrap() as u32;
            let got = match &case["header"] {
                Value::Null => map_by_order(k, &src),
                h => {
                    let header = strings(h);
                    assert_eq!(header.len(), k as usize, "{name}");
                    auto_map_by_name(&header, &src)
                }
            };
            let expected: Vec<Option<String>> =
                case["expected"].as_array().unwrap().iter().map(|v| v.as_str().map(str::to_string)).collect();
            let ambiguous: Vec<u32> = case["ambiguous"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect();
            assert_eq!(got.mapping, expected, "{name}");
            assert_eq!(got.ambiguous, ambiguous, "{name}");
        }
    }

    #[test]
    fn target_columns_skip_generated_and_unprivileged() {
        let src = source(vec![col(3, "c", true, false), col(1, "a", true, false), col(2, "g", false, true), col(4, "x", false, false)]);
        assert_eq!(target_columns(&src).iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["a", "c"]);
    }
}
