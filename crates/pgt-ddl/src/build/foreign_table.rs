//! Foreign table üreticisi (şema kapsamlı; Plan 39a Karar 3–4, 11): CREATE (kolonlar, kolon/tablo seçenekleri, yorum,
//! sahip), ALTER (rename, şema, kolon farkı, OPTIONS farkı, yorum, sahip), DROP.
//!
//! - **Kimlik ve bağlam:** `server` alter'da değişemez (`server` alan hatası; yeniden kurma yok).
//! - **Kolon dilbilgisi:** `<ad> <tip>[ OPTIONS (…)][ COLLATE <q>][ NOT NULL][ DEFAULT (<ifade>\n)]` (PG sırası: tip,
//!   seçenekler, kısıtlar). Tip `type_syntax::validate_type`'tan geçip olduğu gibi yerleşir; varsayılan serbest SQL
//!   (`check_free_sql` + `wrap`) ve birleşmiş nihai ifade `composed_is_clean` ile taranır.
//! - **Kolon eşlemesi:** `original` = yüklü kolon adı (yeni kolonda `None`). Eski kolonların göreli sırası korunmalı,
//!   yeni kolonlar yalnız sonda (`columns` hatası). `original` tekil ve eski tanımda var olmalı (`columns[j].original`).
//! - **Sıra (alter):** RENAME → SET SCHEMA (sonrakiler yeni nitelikli adla) → kaldırılan kolonlar (`DROP COLUMN`, eski
//!   sıra) → kolon ad değişimleri (`RENAME COLUMN`; zincirler hedef adı boşalan sırayla, döngü hata) → korunan kolonlar
//!   eski sırayla, yeni adla (`TYPE … [COLLATE …]`, `SET/DROP NOT NULL`, `SET/DROP DEFAULT`, kolon `OPTIONS`) → yeni
//!   kolonlar (`ADD COLUMN`) → tablo `OPTIONS` → COMMENT → OWNER TO. Her ifade ayrı, transaction içinde ve Safe (yerel
//!   veri yoktur; tip değişimi ve kolon silme notlu).
//! - **Drop:** Destructive (+ not); `CASCADE` DataLoss (bağımlı görünümler düşer; + not, uyarı). Salt okunur
//!   (`editable = false`) alter/drop `object`.
//! - **Modellenmeyen:** kolon yorumları (alter dokunmaz, korunur), CHECK, kalıtım, bölüm (yükleyici salt okunur yapar).

use std::collections::HashSet;

use super::fdw::{comment_stmt, has_comment, norm_comment};
use super::freesql::{check_free_sql, composed_is_clean, wrap};
use super::options::{SecretKeys, options_create_sql, options_diff_sql, options_equal, validate_old_option_names, validate_options, validate_written_options};
use super::routine::READ_ONLY_MSG;
use super::table::ident_ok;
use super::table_alter::{TYPE_DROP_DEFAULT_NOTE, rename_order};
use super::type_canon::canonical_type;
use super::type_syntax::validate_type;
use super::{BuildCtx, check_ident, check_old_ident, check_old_schema_ident, check_schema_ident, check_text, err, stmt};
use crate::model::{FieldError, ForeignColumnDef, ForeignTableDef};
use crate::plan::{Plan, Risk, Statement};
use crate::quote::{qualified, quote_ident};

pub const SERVER_CHANGE_MSG: &str = "Foreign table başka bir server'a taşınamaz; yeniden oluşturun.";
pub const ORDER_MSG: &str = "Kolon sırası değiştirilemez; yeni kolonlar sona eklenir.";
pub const ORIGINAL_MISSING_MSG: &str = "Eşleşen eski kolon yok; tanımı yeniden yükleyin.";
pub const ORIGINAL_DUPLICATE_MSG: &str = "Aynı eski kolon birden çok kez eşlenmiş.";
pub const DUPLICATE_COLUMN_MSG: &str = "Kolon adı birden çok kez kullanılmış.";
pub const RENAME_CYCLE_MSG: &str = "Kolon adları döngüsel olarak değiştirilemez (ör. a↔b takası); önce ara bir adla kaydedin.";
pub const COMPOSED_MSG: &str = "Serbest SQL alanları birleşince geçersiz ifade oluşuyor (ör. satır yorumuyla biten ifade).";
pub const DROP_COLUMN_NOTE: &str = "Yalnız yerel tanımdan çıkar; uzak veri etkilenmez.";
pub const TYPE_NOTE: &str = "Uzak veri dönüştürülmez; yalnız yerel tanım değişir.";
pub const DROP_NOTE: &str = "Yerel veri yoktur; uzak tablo etkilenmez.";
pub const CASCADE_NOTE: &str = "Bağımlı nesneler (ör. görünümler) de silinir; uzak tablo etkilenmez.";

/// Kolon tanımı (create ve `ADD COLUMN` ortak): `<q ad> <tip>[ OPTIONS (…)][ COLLATE <q>][ NOT NULL][ DEFAULT (…\n)]`.
pub(crate) fn column_sql(c: &ForeignColumnDef) -> String {
    // Tip metni `validate_type` ile doğrulandığından olduğu gibi yerleşir.
    let mut s = format!("{} {}", quote_ident(&c.name), c.type_name);
    if let Some(o) = options_create_sql(&c.options) {
        s.push(' ');
        s.push_str(&o);
    }
    if let Some(cl) = &c.collation {
        s.push_str(&format!(" COLLATE {}", quote_ident(cl)));
    }
    if c.not_null {
        s.push_str(" NOT NULL");
    }
    if let Some(d) = &c.default {
        s.push_str(&format!(" DEFAULT {}", wrap(d)));
    }
    s
}

fn create_sql(d: &ForeignTableDef) -> String {
    let cols: Vec<String> = d.columns.iter().map(column_sql).collect();
    let body = if cols.is_empty() { "()".to_string() } else { format!("(\n  {}\n)", cols.join(",\n  ")) };
    let mut sql = format!("CREATE FOREIGN TABLE {} {body} SERVER {}", qualified(&d.schema, &d.name), quote_ident(&d.server));
    if let Some(o) = options_create_sql(&d.options) {
        sql.push(' ');
        sql.push_str(&o);
    }
    sql
}

/// Yeni (ya da oluşturulan) kolonun tüm alanları katı.
fn validate_column(j: usize, c: &ForeignColumnDef, e: &mut Vec<FieldError>) {
    let p = |f: &str| format!("columns[{j}].{f}");
    check_ident(&p("name"), &c.name, e);
    if let Err(m) = validate_type(&c.type_name) {
        e.push(err(&p("typeName"), m));
    }
    if let Some(cl) = &c.collation {
        check_ident(&p("collation"), cl, e);
    }
    if let Some(d) = &c.default {
        check_free_sql(&p("default"), d, e);
    }
    validate_options(&p("options"), &c.options, SecretKeys::Forbidden, e);
}

/// Kolon adları tekil (birebir; adlar tırnaklı yerleşir). Geçersiz ad kendi hatasını almıştır. İleti ad içermez.
fn check_duplicate_columns(cols: &[ForeignColumnDef], e: &mut Vec<FieldError>) {
    let mut seen = HashSet::new();
    for (j, c) in cols.iter().enumerate() {
        if ident_ok(&c.name) && !seen.insert(c.name.as_str()) {
            e.push(err(&format!("columns[{j}].name"), DUPLICATE_COLUMN_MSG));
        }
    }
}

/// Oluşturma doğrulaması (tüm alanlar katı; sıfır kolon geçerlidir). `original` oluşturmada kullanılmaz.
pub fn validate(_ctx: &BuildCtx, d: &ForeignTableDef) -> Vec<FieldError> {
    let mut e = vec![];
    check_schema_ident("schema", &d.schema, &mut e);
    check_ident("name", &d.name, &mut e);
    if let Some(o) = &d.owner {
        check_ident("owner", o, &mut e);
    }
    check_ident("server", &d.server, &mut e);
    for (j, c) in d.columns.iter().enumerate() {
        validate_column(j, c, &mut e);
    }
    check_duplicate_columns(&d.columns, &mut e);
    validate_options("options", &d.options, SecretKeys::Forbidden, &mut e);
    if let Some(c) = &d.comment {
        check_text("comment", c, &mut e);
    }
    // Nihai ifade: alan sınırlarında bölge/parantez kaymasını yakalar.
    if e.is_empty() && !composed_is_clean(&create_sql(d)) {
        e.push(err("columns", COMPOSED_MSG));
    }
    e
}

/// Sıra: CREATE FOREIGN TABLE, COMMENT (doluysa), OWNER TO (en sonda). Hepsi Safe.
pub fn create(ctx: &BuildCtx, d: &ForeignTableDef) -> Result<Plan, Vec<FieldError>> {
    let errs = validate(ctx, d);
    if !errs.is_empty() {
        return Err(errs);
    }
    let q = qualified(&d.schema, &d.name);
    let mut statements = vec![stmt(create_sql(d), Risk::Safe, None)];
    if has_comment(&d.comment) {
        statements.push(comment_stmt("FOREIGN TABLE", &q, norm_comment(&d.comment)));
    }
    if let Some(o) = &d.owner {
        statements.push(stmt(format!("ALTER FOREIGN TABLE {q} OWNER TO {}", quote_ident(o)), Risk::Safe, None));
    }
    Ok(Plan { statements, warnings: vec![] })
}

/// TYPE ifadesi gerekir mi: tip (kanonik biçimde) ya da collation değişti.
fn retyped(a: &ForeignColumnDef, b: &ForeignColumnDef) -> bool {
    canonical_type(&a.type_name) != canonical_type(&b.type_name) || a.collation != b.collation
}

fn column_changed(a: &ForeignColumnDef, b: &ForeignColumnDef) -> bool {
    a.name != b.name || retyped(a, b) || a.not_null != b.not_null || a.default != b.default || !options_equal(&a.options, &b.options)
}

/// Yeni kolon → eski kolon konumu (`original` ile) ve eşleme hataları (eksik/yinelenen `original`, sıra kuralı).
fn match_columns(old: &ForeignTableDef, new: &ForeignTableDef) -> (Vec<Option<usize>>, Vec<FieldError>) {
    let mut e = vec![];
    let mut used = HashSet::new();
    let mut matched = Vec::with_capacity(new.columns.len());
    for (j, c) in new.columns.iter().enumerate() {
        let k = match &c.original {
            None => None,
            Some(orig) => match old.columns.iter().position(|oc| &oc.name == orig) {
                None => {
                    e.push(err(&format!("columns[{j}].original"), ORIGINAL_MISSING_MSG));
                    None
                }
                Some(k) if !used.insert(k) => {
                    e.push(err(&format!("columns[{j}].original"), ORIGINAL_DUPLICATE_MSG));
                    None
                }
                Some(k) => Some(k),
            },
        };
        matched.push(k);
    }
    // Sıra: eşlenen eski konumlar artan, yeni kolonlar (`original = None`) yalnız sonda.
    let mut last: Option<usize> = None;
    let mut seen_new = false;
    for (c, k) in new.columns.iter().zip(&matched) {
        match (c.original.is_some(), k) {
            (false, _) => seen_new = true,
            (true, Some(k)) => {
                if seen_new || last.is_some_and(|l| *k < l) {
                    e.push(err("columns", ORDER_MSG));
                    break;
                }
                last = Some(*k);
            }
            (true, None) => {}
        }
    }
    (matched, e)
}

/// Alter: eski yalnızca kimlik ve `DROP`/`RENAME` adları (gevşek); yeni yalnızca değişen/yazılan alanlar (katı);
/// `server` eşit olmalı. Salt okunur eski tanımda her değişiklik `object` hatasıdır (değişiklik yoksa boş plan).
pub fn alter(_ctx: &BuildCtx, old: &ForeignTableDef, new: &ForeignTableDef) -> Result<Plan, Vec<FieldError>> {
    let mut e = vec![];
    check_old_schema_ident("old.schema", &old.schema, &mut e);
    check_old_ident("old.name", &old.name, &mut e);
    validate_old_option_names("old.options", &old.options, &mut e);
    for (k, oc) in old.columns.iter().enumerate() {
        check_old_ident(&format!("old.columns[{k}].name"), &oc.name, &mut e);
        validate_old_option_names(&format!("old.columns[{k}].options"), &oc.options, &mut e);
    }
    if !e.is_empty() {
        return Err(e);
    }
    let (matched, match_errs) = match_columns(old, new);
    let name_changed = old.name != new.name;
    let schema_changed = old.schema != new.schema;
    let server_changed = old.server != new.server;
    let options_changed = !options_equal(&old.options, &new.options);
    let comment_changed = norm_comment(&old.comment) != norm_comment(&new.comment);
    let owner_changed = new.owner.is_some() && new.owner != old.owner;
    let kept_count = matched.iter().flatten().count();
    let columns_changed = !match_errs.is_empty()
        || kept_count != old.columns.len()
        || kept_count != new.columns.len()
        || new.columns.iter().zip(&matched).any(|(c, k)| k.is_some_and(|k| column_changed(&old.columns[k], c)));
    let changed =
        name_changed || schema_changed || server_changed || options_changed || comment_changed || owner_changed || columns_changed;
    if !old.editable && changed {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    e.extend(match_errs);
    if server_changed {
        e.push(err("server", SERVER_CHANGE_MSG));
    }
    if name_changed {
        check_ident("name", &new.name, &mut e);
    }
    if schema_changed {
        check_schema_ident("schema", &new.schema, &mut e);
    }
    // Kolonlar: yeni kolon tam, korunan kolon yalnız değişen/yazılan alanlar.
    for (j, (c, k)) in new.columns.iter().zip(&matched).enumerate() {
        let Some(k) = k else {
            if c.original.is_none() {
                validate_column(j, c, &mut e);
            }
            continue;
        };
        let oc = &old.columns[*k];
        let p = |f: &str| format!("columns[{j}].{f}");
        if oc.name != c.name {
            check_ident(&p("name"), &c.name, &mut e);
        }
        if retyped(oc, c) {
            if let Err(m) = validate_type(&c.type_name) {
                e.push(err(&p("typeName"), m));
            }
            if oc.collation != c.collation && let Some(cl) = &c.collation {
                check_ident(&p("collation"), cl, &mut e);
            }
        }
        // Tip değişiminde eski varsayılan kaldırılıp yeniden kurulur: metin değişmemiş olsa da yazılır, doğrulanır.
        if (oc.default != c.default || retyped(oc, c) && oc.default.is_some()) && let Some(d) = &c.default {
            check_free_sql(&p("default"), d, &mut e);
        }
        validate_written_options(&p("options"), &oc.options, &c.options, SecretKeys::Forbidden, &mut e);
    }
    check_duplicate_columns(&new.columns, &mut e);
    validate_written_options("options", &old.options, &new.options, SecretKeys::Forbidden, &mut e);
    if comment_changed && let Some(c) = &new.comment {
        check_text("comment", c, &mut e);
    }
    if owner_changed && let Some(o) = &new.owner {
        check_ident("owner", o, &mut e);
    }
    if !e.is_empty() {
        return Err(e);
    }

    let mut statements: Vec<Statement> = vec![];
    // (1) ad, (2) şema: sonraki tüm ifadeler yeni nitelikli adı kullanır.
    if name_changed {
        let sql = format!("ALTER FOREIGN TABLE {} RENAME TO {}", qualified(&old.schema, &old.name), quote_ident(&new.name));
        statements.push(stmt(sql, Risk::Safe, None));
    }
    if schema_changed {
        let sql = format!("ALTER FOREIGN TABLE {} SET SCHEMA {}", qualified(&old.schema, &new.name), quote_ident(&new.schema));
        statements.push(stmt(sql, Risk::Safe, None));
    }
    let q = qualified(&new.schema, &new.name);
    let at = |rest: String| format!("ALTER FOREIGN TABLE {q} {rest}");

    // (3) kaldırılan kolonlar (eski sıra): ad değişimlerinden önce, böylece boşalan ad yeniden kullanılabilir.
    let kept: HashSet<usize> = matched.iter().flatten().copied().collect();
    for (k, oc) in old.columns.iter().enumerate() {
        if !kept.contains(&k) {
            statements.push(stmt(at(format!("DROP COLUMN {}", quote_ident(&oc.name))), Risk::Safe, Some(DROP_COLUMN_NOTE)));
        }
    }
    // (4) kolon adları: zincirler (a→b, b→c) hedef adı boşalan sırayla; döngü (a↔b) doğrulama hatası.
    let pairs: Vec<(usize, &ForeignColumnDef, &ForeignColumnDef)> =
        new.columns.iter().zip(&matched).enumerate().filter_map(|(j, (c, k))| k.map(|k| (j, &old.columns[k], c))).collect();
    let renames: Vec<(usize, &str, &str)> = pairs
        .iter()
        .filter(|(_, oc, c)| oc.name != c.name)
        .map(|(j, oc, c)| (*j, oc.name.as_str(), c.name.as_str()))
        .collect();
    let (order, cycle) = rename_order(&renames);
    if let Some(j) = cycle {
        return Err(vec![err(&format!("columns[{j}].name"), RENAME_CYCLE_MSG)]);
    }
    for r in order {
        let (_, from, to) = renames[r];
        statements.push(stmt(at(format!("RENAME COLUMN {} TO {}", quote_ident(from), quote_ident(to))), Risk::Safe, None));
    }
    // (5) korunan kolonlar (eski sıra = yeni sıra), yeni adla.
    for (j, oc, c) in &pairs {
        let col = quote_ident(&c.name);
        let ac = |rest: &str| at(format!("ALTER COLUMN {col} {rest}"));
        // Tip değişen kolonun eski varsayılanı TYPE'tan hemen önce kaldırılır (PG eski varsayılanı yeni tipe
        // dönüştürmeye çalışır: "default for column … cannot be cast automatically"); yeni varsayılan TYPE'tan sonra,
        // metni eskisiyle aynı olsa bile yeniden kurulur (tablo üreticisiyle aynı kural).
        let redefault = retyped(oc, c) && oc.default.is_some();
        if redefault {
            statements.push(stmt(ac("DROP DEFAULT"), Risk::Safe, Some(TYPE_DROP_DEFAULT_NOTE)));
        }
        if retyped(oc, c) {
            // Collation yalnız TYPE ifadesinin parçası olarak değişir (COLLATE yoksa tipin varsayılanı).
            let mut sql = ac(&format!("TYPE {}", c.type_name));
            if let Some(cl) = &c.collation {
                sql.push_str(&format!(" COLLATE {}", quote_ident(cl)));
            }
            statements.push(stmt(sql, Risk::Safe, Some(TYPE_NOTE)));
        }
        if oc.not_null != c.not_null {
            statements.push(stmt(ac(if c.not_null { "SET NOT NULL" } else { "DROP NOT NULL" }), Risk::Safe, None));
        }
        if redefault || oc.default != c.default {
            match &c.default {
                Some(d) => {
                    let sql = ac(&format!("SET DEFAULT {}", wrap(d)));
                    if !composed_is_clean(&sql) {
                        e.push(err(&format!("columns[{j}].default"), COMPOSED_MSG));
                    }
                    statements.push(stmt(sql, Risk::Safe, None));
                }
                // `redefault` ise varsayılan zaten TYPE'tan önce kaldırıldı.
                None if redefault => {}
                None => statements.push(stmt(ac("DROP DEFAULT"), Risk::Safe, None)),
            }
        }
        if let Some(o) = options_diff_sql(&oc.options, &c.options) {
            statements.push(stmt(ac(&o), Risk::Safe, None));
        }
    }
    // (6) yeni kolonlar (sona eklenir).
    for (j, (c, k)) in new.columns.iter().zip(&matched).enumerate() {
        if k.is_none() {
            let sql = at(format!("ADD COLUMN {}", column_sql(c)));
            if !composed_is_clean(&sql) {
                e.push(err(&format!("columns[{j}]"), COMPOSED_MSG));
            }
            statements.push(stmt(sql, Risk::Safe, None));
        }
    }
    if !e.is_empty() {
        return Err(e);
    }
    // (7) tablo seçenekleri, (8) yorum, (9) sahip (en sonda).
    if let Some(o) = options_diff_sql(&old.options, &new.options) {
        statements.push(stmt(at(o), Risk::Safe, None));
    }
    if comment_changed {
        statements.push(comment_stmt("FOREIGN TABLE", &q, norm_comment(&new.comment)));
    }
    if owner_changed && let Some(o) = &new.owner {
        statements.push(stmt(at(format!("OWNER TO {}", quote_ident(o))), Risk::Safe, None));
    }
    Ok(Plan { statements, warnings: vec![] })
}

/// `DROP FOREIGN TABLE <qualified>`: Destructive (+ not); `cascade` → `… CASCADE` DataLoss (+ not, uyarı). Kimlik
/// dağıtıcıda doğrulanır; salt okunur silinemez.
pub fn drop(d: &ForeignTableDef, cascade: bool) -> Result<Plan, Vec<FieldError>> {
    if !d.editable {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    let sql = format!("DROP FOREIGN TABLE {}", qualified(&d.schema, &d.name));
    Ok(if cascade {
        Plan {
            statements: vec![stmt(format!("{sql} CASCADE"), Risk::DataLoss, Some(CASCADE_NOTE))],
            warnings: vec![CASCADE_NOTE.into()],
        }
    } else {
        Plan { statements: vec![stmt(sql, Risk::Destructive, Some(DROP_NOTE))], warnings: vec![] }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::options::{EQUALS_IN_NAME_MSG, SECRET_FORBIDDEN_MSG};
    use crate::build::{alter as balter, assert_single_statements, create as bcreate, drop as bdrop, render};
    use crate::model::{GenericOption, ObjectDef};

    fn ctx() -> BuildCtx {
        BuildCtx { version_num: 160000, ..Default::default() }
    }
    fn s(x: &str) -> Option<String> {
        Some(x.into())
    }
    fn opt(name: &str, value: &str) -> GenericOption {
        GenericOption { name: name.into(), value: value.into(), original: None }
    }
    fn lopt(name: &str, value: &str) -> GenericOption {
        GenericOption { name: name.into(), value: value.into(), original: Some(name.into()) }
    }
    fn col(name: &str, ty: &str) -> ForeignColumnDef {
        ForeignColumnDef {
            attnum: None,
            name: name.into(),
            type_name: ty.into(),
            not_null: false,
            default: None,
            collation: None,
            options: vec![],
            original: None,
        }
    }
    /// Yüklü kolon: `original = Some(ad)`.
    fn lcol(name: &str, ty: &str) -> ForeignColumnDef {
        ForeignColumnDef { original: Some(name.into()), ..col(name, ty) }
    }
    fn ft() -> ForeignTableDef {
        ForeignTableDef {
            schema: "public".into(),
            name: "ft".into(),
            owner: None,
            server: "srv".into(),
            columns: vec![],
            options: vec![],
            comment: None,
            editable: true,
            unsupported: vec![],
        }
    }
    fn loaded() -> ForeignTableDef {
        ForeignTableDef {
            owner: s("o"),
            columns: vec![
                ForeignColumnDef { not_null: true, options: vec![lopt("column_name", "id")], ..lcol("id", "integer") },
                ForeignColumnDef { collation: s("C"), default: s("'x'"), ..lcol("name", "text") },
                lcol("note", "character varying(20)"),
            ],
            options: vec![lopt("schema_name", "remote"), lopt("table_name", "t")],
            comment: s("c"),
            ..ft()
        }
    }
    fn with(d: &ForeignTableDef, f: impl FnOnce(&mut ForeignTableDef)) -> ForeignTableDef {
        let mut x = d.clone();
        f(&mut x);
        x
    }
    fn o(d: &ForeignTableDef) -> ObjectDef {
        ObjectDef::ForeignTable(d.clone())
    }
    fn sqls(p: &Plan) -> Vec<&str> {
        p.statements.iter().map(|x| x.sql.as_str()).collect()
    }
    fn check_plan(p: &Plan) {
        assert_single_statements(p);
        assert!(p.statements.iter().all(|x| x.transactional && !x.redacted));
        for st in &p.statements {
            assert!(composed_is_clean(&st.sql), "{}", st.sql);
        }
    }
    fn create_ok(d: &ForeignTableDef) -> Plan {
        let p = bcreate(&o(d), &ctx()).unwrap();
        check_plan(&p);
        assert_eq!(p.risk(), Risk::Safe);
        p
    }
    fn create_err(d: &ForeignTableDef) -> Vec<(String, String)> {
        bcreate(&o(d), &ctx()).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect()
    }
    fn alter_ok(old: &ForeignTableDef, new: &ForeignTableDef) -> Plan {
        let p = balter(&o(old), &o(new), &ctx()).unwrap();
        check_plan(&p);
        assert!(p.statements.iter().all(|x| x.risk == Risk::Safe));
        p
    }
    fn alter_err(old: &ForeignTableDef, new: &ForeignTableDef) -> Vec<(String, String)> {
        balter(&o(old), &o(new), &ctx()).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect()
    }
    fn paths(e: &[(String, String)]) -> Vec<&str> {
        e.iter().map(|(p, _)| p.as_str()).collect()
    }
    fn one(path: &str, msg: &str) -> Vec<(String, String)> {
        vec![(path.to_string(), msg.to_string())]
    }

    #[test]
    fn create_variants() {
        let two = ForeignTableDef {
            columns: vec![
                ForeignColumnDef { not_null: true, options: vec![opt("column_name", "id")], ..col("id", "integer") },
                ForeignColumnDef { collation: s("C"), default: s("'x'"), ..col("name", "text") },
            ],
            options: vec![opt("schema_name", "remote"), opt("table_name", "t")],
            ..ft()
        };
        let cases = [
            two.clone(),
            ft(),
            ForeignTableDef { comment: s("yorum"), owner: s("Bob"), schema: "Şema".into(), ..two.clone() },
            ForeignTableDef { columns: vec![col("a", "numeric(10, 2)[]")], server: "Benim Srv".into(), ..ft() },
        ];
        let mut out = String::new();
        for d in &cases {
            out.push_str(&render(&create_ok(d)));
            out.push('\n');
        }
        insta::assert_snapshot!(out);
        assert_eq!(
            sqls(&create_ok(&two)),
            ["CREATE FOREIGN TABLE public.ft (\n  id integer OPTIONS (column_name 'id') NOT NULL,\n  \"name\" text COLLATE \"C\" DEFAULT ('x'\n)\n) SERVER srv OPTIONS (schema_name 'remote', table_name 't')"]
        );
        assert_eq!(sqls(&create_ok(&ft())), ["CREATE FOREIGN TABLE public.ft () SERVER srv"]);
        let p = create_ok(&cases[2]);
        assert_eq!(p.statements.len(), 3);
        assert!(p.statements[0].sql.starts_with("CREATE FOREIGN TABLE \"Şema\".ft ("));
        assert_eq!(sqls(&p)[1..], ["COMMENT ON FOREIGN TABLE \"Şema\".ft IS 'yorum'", "ALTER FOREIGN TABLE \"Şema\".ft OWNER TO \"Bob\""]);
    }

    #[test]
    fn create_validation() {
        let c = |c: ForeignColumnDef| ForeignTableDef { columns: vec![col("a", "int"), c], ..ft() };
        assert_eq!(paths(&create_err(&c(col("b", "int(")))), ["columns[1].typeName"]);
        assert_eq!(paths(&create_err(&c(ForeignColumnDef { default: s("1 --"), ..col("b", "int") }))), ["columns[1].default"]);
        assert_eq!(paths(&create_err(&c(ForeignColumnDef { default: s("'a\\b'"), ..col("b", "text") }))), ["columns[1].default"]);
        assert_eq!(create_err(&c(col("a", "text"))), one("columns[1].name", DUPLICATE_COLUMN_MSG));
        // Büyük/küçük harf farklı ad ayrı kolondur.
        create_ok(&c(col("A", "text")));
        assert_eq!(paths(&create_err(&c(ForeignColumnDef { collation: s(""), ..col("b", "text") }))), ["columns[1].collation"]);
        assert_eq!(
            create_err(&c(ForeignColumnDef { options: vec![opt("x", "1"), opt("sslpassword", "p")], ..col("b", "int") })),
            one("columns[1].options[1].name", SECRET_FORBIDDEN_MSG)
        );
        assert_eq!(create_err(&ForeignTableDef { options: vec![opt("password", "p")], ..ft() }), one("options[0].name", SECRET_FORBIDDEN_MSG));
        // Adında `=`: kolon ve tablo seçeneklerinde aynı ret.
        assert_eq!(
            create_err(&c(ForeignColumnDef { options: vec![opt("column_name=x", "p")], ..col("b", "int") })),
            one("columns[1].options[0].name", EQUALS_IN_NAME_MSG)
        );
        assert_eq!(create_err(&ForeignTableDef { options: vec![opt("a=b", "v")], ..ft() }), one("options[0].name", EQUALS_IN_NAME_MSG));
        assert_eq!(paths(&create_err(&ForeignTableDef { schema: "pg_catalog".into(), name: "".into(), server: "".into(), ..ft() })), ["schema", "name", "server"]);
        assert_eq!(paths(&create_err(&ForeignTableDef { owner: s("a\nb"), comment: s("\0"), ..ft() })), ["owner", "comment"]);
        // Saldırı: varsayılan ifadeden çıkış.
        assert_eq!(paths(&create_err(&c(ForeignColumnDef { default: s("'x'); DROP TABLE x; --"), ..col("b", "text") }))), ["columns[1].default"]);
    }

    #[test]
    fn alter_steps() {
        let l = loaded();
        let cases: Vec<(&str, ForeignTableDef)> = vec![
            ("ad + şema", with(&l, |d| { d.name = "ft2".into(); d.schema = "s2".into(); d.options[0].value = "r2".into(); })),
            ("kolon adı", with(&l, |d| d.columns[2].name = "memo".into())),
            ("tip", with(&l, |d| d.columns[0].type_name = "bigint".into())),
            ("yalnız collation", with(&l, |d| d.columns[1].collation = s("POSIX"))),
            ("collation kaldır", with(&l, |d| d.columns[1].collation = None)),
            ("NOT NULL aç/kapat", with(&l, |d| { d.columns[0].not_null = false; d.columns[2].not_null = true; })),
            ("DEFAULT ekle/kaldır", with(&l, |d| { d.columns[1].default = None; d.columns[2].default = s("'-'"); })),
            ("kolon seçenekleri", with(&l, |d| d.columns[0].options = vec![lopt("column_name", "ID"), opt("x", "1")])),
            ("yeni kolon sonda", with(&l, |d| d.columns.push(ForeignColumnDef { not_null: true, default: s("0"), ..col("n", "integer") }))),
            ("kolon sil", with(&l, |d| { d.columns.remove(1); })),
            ("yorum + sahip", with(&l, |d| { d.comment = None; d.owner = s("o2"); })),
            ("tip + aynı varsayılan", with(&l, |d| d.columns[1].type_name = "varchar(10)".into())),
            ("tip + yeni varsayılan", with(&l, |d| { d.columns[1].type_name = "integer".into(); d.columns[1].collation = None; d.columns[1].default = s("0"); })),
            ("tip + varsayılan kaldır", with(&l, |d| { d.columns[1].type_name = "integer".into(); d.columns[1].collation = None; d.columns[1].default = None; })),
            ("silinen kolonun adı başkasına", with(&l, |d| { d.columns.remove(1); d.columns[1].name = "name".into(); })),
        ];
        let mut out = String::new();
        for (label, new) in &cases {
            out.push_str(&format!("# {label}\n{}\n", render(&alter_ok(&l, new))));
        }
        insta::assert_snapshot!(out);

        assert_eq!(
            sqls(&alter_ok(&l, &cases[0].1)),
            [
                "ALTER FOREIGN TABLE public.ft RENAME TO ft2",
                "ALTER FOREIGN TABLE public.ft2 SET SCHEMA s2",
                "ALTER FOREIGN TABLE s2.ft2 OPTIONS (SET schema_name 'r2')",
            ]
        );
        assert_eq!(sqls(&alter_ok(&l, &cases[1].1)), ["ALTER FOREIGN TABLE public.ft RENAME COLUMN note TO memo"]);
        let p = alter_ok(&l, &cases[2].1);
        assert_eq!(sqls(&p), ["ALTER FOREIGN TABLE public.ft ALTER COLUMN id TYPE bigint"]);
        assert_eq!(p.statements[0].note.as_deref(), Some(TYPE_NOTE));
        // Yalnız collation değişimi de TYPE ifadesidir: varsayılanlı kolonda DROP/SET DEFAULT ile sarılır.
        assert_eq!(
            sqls(&alter_ok(&l, &cases[3].1)),
            [
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" DROP DEFAULT",
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" TYPE text COLLATE \"POSIX\"",
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" SET DEFAULT ('x'\n)",
            ]
        );
        assert_eq!(sqls(&alter_ok(&l, &cases[4].1))[1], "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" TYPE text");
        assert_eq!(
            sqls(&alter_ok(&l, &cases[5].1)),
            ["ALTER FOREIGN TABLE public.ft ALTER COLUMN id DROP NOT NULL", "ALTER FOREIGN TABLE public.ft ALTER COLUMN note SET NOT NULL"]
        );
        assert_eq!(
            sqls(&alter_ok(&l, &cases[6].1)),
            [
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" DROP DEFAULT",
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN note SET DEFAULT ('-'\n)",
            ]
        );
        assert_eq!(
            sqls(&alter_ok(&l, &cases[7].1)),
            ["ALTER FOREIGN TABLE public.ft ALTER COLUMN id OPTIONS (ADD x '1', SET column_name 'ID')"]
        );
        assert_eq!(
            sqls(&alter_ok(&l, &cases[8].1)),
            ["ALTER FOREIGN TABLE public.ft ADD COLUMN n integer NOT NULL DEFAULT (0\n)"]
        );
        let p = alter_ok(&l, &cases[9].1);
        assert_eq!(sqls(&p), ["ALTER FOREIGN TABLE public.ft DROP COLUMN \"name\""]);
        assert_eq!(p.statements[0].note.as_deref(), Some(DROP_COLUMN_NOTE));
        assert_eq!(
            sqls(&alter_ok(&l, &cases[10].1)),
            ["COMMENT ON FOREIGN TABLE public.ft IS NULL", "ALTER FOREIGN TABLE public.ft OWNER TO o2"]
        );
        // Tip değişiminde varsayılan: TYPE'tan önce DROP DEFAULT, sonra (aynı metin olsa da) SET DEFAULT.
        let p = alter_ok(&l, &cases[11].1);
        assert_eq!(
            sqls(&p),
            [
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" DROP DEFAULT",
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" TYPE varchar(10) COLLATE \"C\"",
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" SET DEFAULT ('x'\n)",
            ]
        );
        assert_eq!(p.statements[0].note.as_deref(), Some(TYPE_DROP_DEFAULT_NOTE));
        assert_eq!(
            sqls(&alter_ok(&l, &cases[12].1)),
            [
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" DROP DEFAULT",
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" TYPE integer",
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" SET DEFAULT (0\n)",
            ]
        );
        assert_eq!(
            sqls(&alter_ok(&l, &cases[13].1)),
            [
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" DROP DEFAULT",
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN \"name\" TYPE integer",
            ]
        );
        // Varsayılansız kolonda tip değişimi DROP DEFAULT üretmez; varsayılan eklenirse TYPE'tan sonra.
        let p = alter_ok(&l, &with(&l, |d| { d.columns[2].type_name = "text".into(); d.columns[2].default = s("'-'"); }));
        assert_eq!(
            sqls(&p),
            [
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN note TYPE text",
                "ALTER FOREIGN TABLE public.ft ALTER COLUMN note SET DEFAULT ('-'\n)",
            ]
        );
        // Yazılan (değişmemiş) varsayılan da doğrulanır: yüklü düz `\` içeren varsayılanlı kolonun tipi değişirse hata.
        let odd = with(&l, |d| d.columns[1].default = s("'a\\b'"));
        assert_eq!(paths(&alter_err(&odd, &with(&odd, |d| d.columns[1].type_name = "varchar(5)".into()))), ["columns[1].default"]);
        // Silinen kolonun adı başka kolona: DROP COLUMN, RENAME COLUMN'dan önce.
        assert_eq!(
            sqls(&alter_ok(&l, &cases[14].1)),
            ["ALTER FOREIGN TABLE public.ft DROP COLUMN \"name\"", "ALTER FOREIGN TABLE public.ft RENAME COLUMN note TO \"name\""]
        );
        // Ad + şema + kolon işleri: tüm sonraki ifadeler yeni nitelikli adla; sıra RENAME, SET SCHEMA, DROP, RENAME
        // COLUMN, kolon değişimi, ADD, tablo OPTIONS, COMMENT, OWNER.
        let all = with(&l, |d| {
            d.name = "Yeni".into();
            d.schema = "s2".into();
            d.columns.remove(1);
            d.columns[1].name = "name".into();
            d.columns[0].type_name = "bigint".into();
            d.columns.push(col("z", "text"));
            d.options = vec![];
            d.comment = s("k");
            d.owner = s("o2");
        });
        assert_eq!(
            sqls(&alter_ok(&l, &all)),
            [
                "ALTER FOREIGN TABLE public.ft RENAME TO \"Yeni\"",
                "ALTER FOREIGN TABLE public.\"Yeni\" SET SCHEMA s2",
                "ALTER FOREIGN TABLE s2.\"Yeni\" DROP COLUMN \"name\"",
                "ALTER FOREIGN TABLE s2.\"Yeni\" RENAME COLUMN note TO \"name\"",
                "ALTER FOREIGN TABLE s2.\"Yeni\" ALTER COLUMN id TYPE bigint",
                "ALTER FOREIGN TABLE s2.\"Yeni\" ADD COLUMN z text",
                "ALTER FOREIGN TABLE s2.\"Yeni\" OPTIONS (DROP schema_name, DROP table_name)",
                "COMMENT ON FOREIGN TABLE s2.\"Yeni\" IS 'k'",
                "ALTER FOREIGN TABLE s2.\"Yeni\" OWNER TO o2",
            ]
        );
        // Zincir a→b, b→c: hedef adı boşalan sırayla.
        let chain = with(&l, |d| {
            d.columns[1].name = "note".into();
            d.columns[2].name = "memo".into();
        });
        assert_eq!(
            sqls(&alter_ok(&l, &chain)),
            ["ALTER FOREIGN TABLE public.ft RENAME COLUMN note TO memo", "ALTER FOREIGN TABLE public.ft RENAME COLUMN \"name\" TO note"]
        );
    }

    #[test]
    fn alter_noop_and_fixed_point() {
        let l = loaded();
        assert!(alter_ok(&l, &l).statements.is_empty());
        assert!(alter_ok(&ft(), &ft()).statements.is_empty());
        // Kanonik tip eşitliği ve seçenek sırası fark değildir; sahip `None` fark değildir.
        let n = with(&l, |d| {
            d.columns[2].type_name = "varchar(20)".into();
            d.options.reverse();
            d.owner = None;
        });
        assert!(alter_ok(&l, &n).statements.is_empty());
        // `attnum` (salt okunur yükleme alanı) üreticide yok sayılır: eski ya da yeni tarafta farklı olması fark değildir.
        let numbered = with(&l, |d| d.columns.iter_mut().zip(1..).for_each(|(c, i)| c.attnum = Some(i)));
        assert!(alter_ok(&numbered, &l).statements.is_empty());
        assert!(alter_ok(&l, &numbered).statements.is_empty());
        assert!(alter_ok(&numbered, &with(&numbered, |d| d.columns[0].attnum = Some(7))).statements.is_empty());
        assert_eq!(create_ok(&numbered).statements[0].sql, create_ok(&l).statements[0].sql);
        // Yalnız yorum düzenlemesi: yüklü alışılmadık tip/varsayılan (düz `\`) doğrulanmaz.
        let odd = with(&l, |d| {
            d.columns[1].default = s("'a\\b'");
            d.columns[2].type_name = "weird(".into();
        });
        assert_eq!(sqls(&alter_ok(&odd, &with(&odd, |d| d.comment = s("k")))), ["COMMENT ON FOREIGN TABLE public.ft IS 'k'"]);
        // Yazılan (değişen) varsayılan düz `\` içerirse reddedilir.
        assert_eq!(paths(&alter_err(&l, &with(&l, |d| d.columns[1].default = s("'a\\b'")))), ["columns[1].default"]);
    }

    #[test]
    fn alter_validation() {
        let l = loaded();
        assert_eq!(alter_err(&l, &with(&l, |d| d.server = "s2".into())), one("server", SERVER_CHANGE_MSG));
        // Yeni kolon ortada.
        assert_eq!(alter_err(&l, &with(&l, |d| d.columns.insert(1, col("x", "int")))), one("columns", ORDER_MSG));
        // Eski iki kolonun yer değişimi.
        assert_eq!(alter_err(&l, &with(&l, |d| d.columns.swap(0, 1))), one("columns", ORDER_MSG));
        // Olmayan / yinelenen `original`.
        assert_eq!(alter_err(&l, &with(&l, |d| d.columns[2].original = s("yok"))), one("columns[2].original", ORIGINAL_MISSING_MSG));
        let dup = with(&l, |d| {
            d.columns[2].original = s("id");
            d.columns[2].name = "id2".into();
        });
        assert_eq!(alter_err(&l, &dup), one("columns[2].original", ORIGINAL_DUPLICATE_MSG));
        // Döngüsel ad değişimi.
        let swap = with(&l, |d| {
            d.columns[0].name = "name".into();
            d.columns[1].name = "id".into();
        });
        assert_eq!(alter_err(&l, &swap), one("columns[0].name", RENAME_CYCLE_MSG));
        // Yinelenen ad (yeni kolon eski adla).
        assert_eq!(alter_err(&l, &with(&l, |d| d.columns.push(col("id", "int")))), one("columns[3].name", DUPLICATE_COLUMN_MSG));
        assert_eq!(paths(&alter_err(&l, &with(&l, |d| d.columns[0].type_name = "int(".into()))), ["columns[0].typeName"]);
        assert_eq!(paths(&alter_err(&l, &with(&l, |d| d.columns[2].default = s("1 --")))), ["columns[2].default"]);
        assert_eq!(paths(&alter_err(&l, &with(&l, |d| d.columns.push(ForeignColumnDef { default: s("1 --"), ..col("z", "int") })))), ["columns[3].default"]);
        assert_eq!(paths(&alter_err(&l, &with(&l, |d| d.schema = "pg_toast".into()))), ["schema"]);
        assert_eq!(paths(&alter_err(&l, &with(&l, |d| d.name = "a\nb".into()))), ["name"]);
        assert_eq!(paths(&alter_err(&with(&l, |d| d.name = "".into()), &l)), ["old.name"]);
        assert_eq!(
            alter_err(&l, &with(&l, |d| d.columns[0].options.push(opt("password", "p")))),
            one("columns[0].options[1].name", SECRET_FORBIDDEN_MSG)
        );
        // Salt okunur: değişiklik `object`, değişiklik yoksa boş plan, silinemez.
        let ro = with(&l, |d| {
            d.editable = false;
            d.unsupported = vec!["CHECK ck".into()];
        });
        assert_eq!(alter_err(&ro, &with(&ro, |d| d.columns[0].not_null = false)), one("object", READ_ONLY_MSG));
        assert_eq!(alter_err(&ro, &with(&ro, |d| d.columns.swap(0, 1))), one("object", READ_ONLY_MSG));
        assert!(alter_ok(&ro, &ro).statements.is_empty());
        assert_eq!(paths(&bdrop(&o(&ro), false, &ctx()).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect::<Vec<_>>()), ["object"]);
    }

    #[test]
    fn drop_risks() {
        let mut out = String::new();
        let p = bdrop(&o(&ft()), false, &ctx()).unwrap();
        check_plan(&p);
        assert_eq!(p.risk(), Risk::Destructive);
        assert_eq!(p.statements[0].note.as_deref(), Some(DROP_NOTE));
        out.push_str(&render(&p));
        let p = bdrop(&o(&ForeignTableDef { schema: "Ş x".into(), ..ft() }), true, &ctx()).unwrap();
        check_plan(&p);
        assert_eq!(p.risk(), Risk::DataLoss);
        assert_eq!(p.warnings, [CASCADE_NOTE]);
        out.push_str(&render(&p));
        insta::assert_snapshot!(out);
    }

    #[test]
    fn invalid_utf8_reason_locks_but_drop_allowed() {
        let reason = vec![crate::load::INVALID_UTF8_REASON.to_string()];
        let t = with(&loaded(), |d| {
            d.editable = false;
            d.unsupported = reason.clone();
        });
        assert_eq!(paths(&alter_err(&t, &with(&t, |d| d.comment = None))), ["object"]);
        assert_eq!(sqls(&bdrop(&o(&t), false, &ctx()).unwrap()), ["DROP FOREIGN TABLE public.ft"]);
        let m = crate::model::UserMappingDef {
            server: "srv".into(),
            role: s("app"),
            options: vec![],
            password: crate::model::PasswordChange::Keep,
            password_set: false,
            editable: false,
            unsupported: reason,
        };
        let um = ObjectDef::UserMapping(m.clone());
        assert_eq!(sqls(&bdrop(&um, false, &ctx()).unwrap()), ["DROP USER MAPPING FOR app SERVER srv"]);
        let changed = ObjectDef::UserMapping(crate::model::UserMappingDef { password: crate::model::PasswordChange::Set, ..m });
        assert!(balter(&um, &changed, &ctx()).is_err());
        assert_eq!(paths(&create_err(&with(&t, |d| d.name = "x".into()))), ["object"]);
    }

    #[test]
    fn hostile_names_and_values_stay_single_statements() {
        for v in ["x\"; DROP SCHEMA public; --", "a;b", "it's", "--", "/*", "$$"] {
            let c = ForeignColumnDef { options: vec![opt(v, v)], collation: s(v), ..col(v, "text") };
            let d = ForeignTableDef {
                schema: v.into(),
                name: v.into(),
                owner: s(v),
                server: v.into(),
                columns: vec![c.clone()],
                options: vec![opt(v, "'); DROP TABLE t; --")],
                comment: s(v),
                ..ft()
            };
            create_ok(&d);
            let l = with(&d, |d| d.columns[0].original = Some(v.into()));
            let n = with(&l, |d| {
                d.name = format!("{v}2");
                d.schema = format!("{v}3");
                d.columns[0].name = format!("{v}4");
                d.columns[0].options = vec![opt("k", v)];
                d.columns[0].default = s("'x'");
                d.columns.push(ForeignColumnDef { name: format!("{v}5"), ..c.clone() });
                d.options = vec![opt("k", v)];
            });
            alter_ok(&l, &n);
            assert_single_statements(&bdrop(&o(&d), true, &ctx()).unwrap());
        }
        let evil = ForeignColumnDef { default: s("'x'); DROP TABLE x; --"), ..col("b", "text") };
        let l = ForeignTableDef { columns: vec![lcol("a", "int")], ..ft() };
        assert_eq!(paths(&alter_err(&l, &with(&l, |d| d.columns[0].default = evil.default.clone()))), ["columns[0].default"]);
        assert_eq!(paths(&alter_err(&l, &with(&l, |d| d.columns.push(evil.clone())))), ["columns[1].default"]);
    }
}
