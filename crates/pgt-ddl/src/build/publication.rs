//! Publication üreticisi (veritabanı kapsamlı; Plan 39b Karar 5–9, 15): CREATE (tablo/şema listesi, `WITH`, yorum,
//! sahip), ALTER (rename, tablo/şema farkı, `SET (…)`, yorum, sahip), DROP.
//!
//! - **`ONLY` her zaman yazılır:** `pg_publication_rel` satırlarıyla birebir eşleşme (kalıtım çocukları kendi
//!   satırlarıyla yüklenir; `ONLY` olmadan üst tabloyu eklemek çocukları da eklerdi). PG < 15: `FOR TABLE ONLY a,
//!   ONLY b`; PG ≥ 15: her öğe kendi anahtar sözcüğüyle (`TABLE ONLY a (…) WHERE (…), TABLES IN SCHEMA s`).
//! - **Sürüm kapıları (alan hatası, arayüz gizlemez):** kolon listesi/`WHERE`/şema 15+, `truncate` 11+, via root 13+,
//!   `publish_generated_columns` 18+.
//! - **Karşılaştırma:** tablolar `(schema, name)` anahtarlı küme, kolonlar küme, süzgeç metin eşitliği, şemalar küme;
//!   PG ≥ 18'de `publish_generated_columns = None` ≡ `Some(Excluded)`. `alter(x, x)` boş plandır.
//! - **Alter sırası:** RENAME → çıkarılan tabloların DROP'u (Destructive) → kolon listesi/süzgeci değişen tabloların
//!   DROP'u (Safe + not) → şema DROP (Destructive) → eklenen ve yeniden eklenen tabloların ADD'i → şema ADD → tek
//!   `SET (…)` (yalnız değişen parametreler; bir işlem kapanıyorsa Destructive) → COMMENT → OWNER TO (en sonda).
//!   Karar 8'den sapma: şema DROP'u tablo ADD'inden önce gelir; aksi hâlde şema yayından çıkarılırken eklenen kolon
//!   listeli tablo, şema henüz yayındayken PG 15–18 tarafından reddedilir.
//! - **Serbest SQL:** yalnız süzgeç (`tables[i].where`) → `check_free_sql` + `wrap`; nihai ifade `composed_is_clean`.
//!   Alter yalnız yazılan tabloları doğrular: yüklü süzgeç (ör. düz `\`) dokunulmadıkça engel olmaz.
//! - **Salt okunur** (`editable = false`): değişiklikli alter ve drop `object` hatası.

use super::fdw::{comment_stmt, norm_comment};
use super::freesql::{check_free_sql, composed_is_clean, wrap};
use super::routine::READ_ONLY_MSG;
use super::table::version_err;
use super::{BuildCtx, check_ident, check_old_ident, check_old_schema_ident, check_schema_ident, check_text, err, stmt};
use crate::model::{FieldError, PublicationDef, PublicationTable, PublishGeneratedColumns, PublishOps};
use crate::plan::{Plan, Risk};
use crate::quote::{qualified, quote_ident, quote_literal};

/// Kolon listesi ya da süzgeç değişiminde tablonun yeniden eklenmesi (Karar 8 adım 3).
pub(crate) const PUB_TABLE_REBUILD_NOTE: &str =
    "Kolon listesi/süzgeç değişimi: tablo aynı transaction'da çıkarılıp yeniden eklenir.";
pub const TABLE_DROP_NOTE: &str = "Abonelere bu tablonun değişiklikleri artık gönderilmez.";
pub const SCHEMA_DROP_NOTE: &str = "Bu şemadaki tabloların değişiklikleri artık gönderilmez.";
pub const PUBLISH_OFF_NOTE: &str = "Abonelere bu işlem türü artık gönderilmez.";
pub const VIA_ROOT_NOTE: &str =
    "Bölüm değişiklikleri kök tablo adıyla ya da bölüm adıyla yayınlanır; abonedeki tablo eşlemesi etkilenir.";
pub const DROP_NOTE: &str = "Bu yayına bağlı abonelikler çoğaltamaz hâle gelir.";
pub const ALL_TABLES_LIST_MSG: &str = "FOR ALL TABLES yayınında tablo ya da şema listesi olmaz.";
pub const ALL_TABLES_CHANGE_MSG: &str = "Tüm tablolar seçimi oluşturulduktan sonra değiştirilemez; yeniden oluşturun.";
pub const DUPLICATE_TABLE_MSG: &str = "Tablo listede yineleniyor.";
pub const EMPTY_COLUMNS_MSG: &str = "Kolon listesi boş olamaz; tüm kolonlar için listeyi kaldırın.";
pub const DUPLICATE_COLUMN_MSG: &str = "Kolon listede yineleniyor.";
pub const DUPLICATE_SCHEMA_MSG: &str = "Şema listede yineleniyor.";
pub const SCHEMA_COLUMNS_MSG: &str =
    "TABLES IN SCHEMA içeren yayında kolon listesi kullanılamaz; kolon listesini ya da şemaları kaldırın.";
const COMPOSED_BROKEN: &str = "Süzgeç, yerleştirildiği ifadeyi bozuyor";

const PG11: u32 = 110000;
const PG13: u32 = 130000;
const PG15: u32 = 150000;
const PG18: u32 = 180000;

/// Sürümün `publish` varsayılanı: PG 10'da `truncate` yoktur (false), PG 11+'da dört işlem.
fn publish_default(version_num: u32) -> PublishOps {
    PublishOps { insert: true, update: true, delete: true, truncate: version_num >= PG11 }
}

/// `publish` değeri: `insert, update, delete[, truncate]` sırasıyla açık işlemler (hepsi kapalıysa boş dizge).
fn publish_list(p: &PublishOps, version_num: u32) -> String {
    let ops = [
        (p.insert, "insert"),
        (p.update, "update"),
        (p.delete, "delete"),
        (p.truncate && version_num >= PG11, "truncate"),
    ];
    ops.iter().filter(|(on, _)| *on).map(|(_, n)| *n).collect::<Vec<_>>().join(", ")
}

/// PG ≥ 18'de `None` ≡ `Some(Excluded)` (yükleyici PG 18+'da her zaman `Some` yazar).
fn gencols(d: &PublicationDef, version_num: u32) -> Option<PublishGeneratedColumns> {
    if version_num >= PG18 {
        Some(d.publish_generated_columns.unwrap_or(PublishGeneratedColumns::Excluded))
    } else {
        d.publish_generated_columns
    }
}

fn gencols_sql(g: PublishGeneratedColumns) -> &'static str {
    match g {
        PublishGeneratedColumns::Excluded => "none",
        PublishGeneratedColumns::Stored => "stored",
    }
}

/// Tablo öğesi: `ONLY <şema.ad>[ (<kolon>, …)][ WHERE (<süzgeç>\n)]`; PG < 15 yalnız `ONLY <şema.ad>`.
fn table_item(ctx: &BuildCtx, t: &PublicationTable) -> String {
    let mut s = format!("ONLY {}", qualified(&t.schema, &t.name));
    if ctx.version_num >= PG15 {
        if let Some(cols) = &t.columns {
            let cols: Vec<String> = cols.iter().map(|c| quote_ident(c)).collect();
            s.push_str(&format!(" ({})", cols.join(", ")));
        }
        if let Some(w) = &t.row_filter {
            s.push_str(&format!(" WHERE {}", wrap(w)));
        }
    }
    s
}

fn same_table(a: &PublicationTable, b: &PublicationTable) -> bool {
    a.schema == b.schema && a.name == b.name
}

/// Kolon kümesi (sıra bağımsız; `None` = tüm kolonlar).
fn column_set(t: &PublicationTable) -> Option<Vec<&str>> {
    t.columns.as_ref().map(|c| {
        let mut v: Vec<&str> = c.iter().map(String::as_str).collect();
        v.sort_unstable();
        v
    })
}

/// Aynı anahtarlı iki tablo öğesinin içeriği (kolon kümesi, süzgeç metni) farklı mı.
fn content_changed(a: &PublicationTable, b: &PublicationTable) -> bool {
    column_set(a) != column_set(b) || a.row_filter != b.row_filter
}

/// `WITH (…)` öğeleri: yalnız sürüm varsayılanından farklı parametreler.
fn with_params(ctx: &BuildCtx, d: &PublicationDef) -> Vec<String> {
    let v = ctx.version_num;
    let mut w = vec![];
    if d.publish != publish_default(v) {
        w.push(format!("publish = {}", quote_literal(&publish_list(&d.publish, v))));
    }
    if d.via_partition_root {
        w.push("publish_via_partition_root = true".to_string());
    }
    if gencols(d, v) == Some(PublishGeneratedColumns::Stored) {
        w.push(format!("publish_generated_columns = {}", gencols_sql(PublishGeneratedColumns::Stored)));
    }
    w
}

fn create_sql(ctx: &BuildCtx, d: &PublicationDef) -> String {
    let mut s = format!("CREATE PUBLICATION {}", quote_ident(&d.name));
    if d.all_tables {
        s.push_str(" FOR ALL TABLES");
    } else {
        let mut items = vec![];
        if ctx.version_num >= PG15 {
            items.extend(d.tables.iter().map(|t| format!("TABLE {}", table_item(ctx, t))));
            items.extend(d.schemas.iter().map(|sc| format!("TABLES IN SCHEMA {}", quote_ident(sc))));
        } else if !d.tables.is_empty() {
            let list: Vec<String> = d.tables.iter().map(|t| table_item(ctx, t)).collect();
            items.push(format!("TABLE {}", list.join(", ")));
        }
        if !items.is_empty() {
            s.push_str(&format!(" FOR {}", items.join(", ")));
        }
    }
    let with = with_params(ctx, d);
    if !with.is_empty() {
        s.push_str(&format!(" WITH ({})", with.join(", ")));
    }
    s
}

/// Yazılan tablo öğesi (yeni/değişen): şema/ad katı, kolon listesi ve süzgeç (sürüm kapısı, serbest SQL kapısı).
fn check_table(version_num: u32, i: usize, t: &PublicationTable, e: &mut Vec<FieldError>) {
    let p = |f: &str| format!("tables[{i}].{f}");
    check_schema_ident(&p("schema"), &t.schema, e);
    check_ident(&p("name"), &t.name, e);
    if let Some(cols) = &t.columns {
        if version_num < PG15 {
            e.push(version_err(&p("columns"), "Yayında kolon listesi", 15));
        } else if cols.is_empty() {
            e.push(err(&p("columns"), EMPTY_COLUMNS_MSG));
        } else {
            for (k, c) in cols.iter().enumerate() {
                let before = e.len();
                check_ident(&format!("tables[{i}].columns[{k}]"), c, e);
                if e.len() == before && cols[..k].contains(c) {
                    e.push(err(&p("columns"), DUPLICATE_COLUMN_MSG));
                }
            }
        }
    }
    if let Some(w) = &t.row_filter {
        if version_num < PG15 {
            e.push(version_err(&p("where"), "Yayında satır süzgeci (WHERE)", 15));
        } else {
            check_free_sql(&p("where"), w, e);
        }
    }
}

/// Yeni listenin bütününe ait kurallar: FOR ALL TABLES ile liste, yinelenen tablo/şema, şema + kolon listesi.
fn check_list_rules(version_num: u32, d: &PublicationDef, e: &mut Vec<FieldError>) {
    if d.all_tables {
        if !d.tables.is_empty() {
            e.push(err("tables", ALL_TABLES_LIST_MSG));
        }
        if !d.schemas.is_empty() {
            e.push(err("schemas", ALL_TABLES_LIST_MSG));
        }
    }
    for (i, t) in d.tables.iter().enumerate() {
        if d.tables[..i].iter().any(|x| same_table(x, t)) {
            e.push(err(&format!("tables[{i}].name"), DUPLICATE_TABLE_MSG));
        }
    }
    for (k, s) in d.schemas.iter().enumerate() {
        if d.schemas[..k].contains(s) {
            e.push(err(&format!("schemas[{k}]"), DUPLICATE_SCHEMA_MSG));
        }
    }
    // PG 15–18 kolon listeli tabloyu TABLES IN SCHEMA ile birlikte reddeder (PG < 15'te ikisi de zaten sürüm hatası).
    if version_num >= PG15 && !d.schemas.is_empty() {
        for (i, t) in d.tables.iter().enumerate() {
            if t.columns.is_some() {
                e.push(err(&format!("tables[{i}].columns"), SCHEMA_COLUMNS_MSG));
            }
        }
    }
}

/// Yazılan şemalar (`written[k]` = `d.schemas[k]` ifadeye girer): PG < 15 tek `schemas` hatası, aksi şema adı katı.
fn check_schemas(version_num: u32, d: &PublicationDef, written: impl Fn(usize) -> bool, e: &mut Vec<FieldError>) {
    let any = (0..d.schemas.len()).any(&written);
    if !any {
        return;
    }
    if version_num < PG15 {
        e.push(version_err("schemas", "TABLES IN SCHEMA", 15));
        return;
    }
    for (k, s) in d.schemas.iter().enumerate() {
        if written(k) {
            check_schema_ident(&format!("schemas[{k}]"), s, e);
        }
    }
}

/// `WITH`/`SET` parametrelerinin sürüm kapıları (yalnız yazılan parametreler).
fn check_params(version_num: u32, d: &PublicationDef, publish: bool, via: bool, gencols_written: bool, e: &mut Vec<FieldError>) {
    if publish && version_num < PG11 && d.publish.truncate {
        e.push(version_err("publish.truncate", "TRUNCATE yayını", 11));
    }
    if via && version_num < PG13 && d.via_partition_root {
        e.push(version_err("viaPartitionRoot", "publish_via_partition_root", 13));
    }
    if gencols_written && version_num < PG18 && d.publish_generated_columns.is_some() {
        e.push(version_err("publishGeneratedColumns", "publish_generated_columns", 18));
    }
}

/// Süzgeç hatasının yolu: süzgeçli ilk tablo (yoksa adı).
fn filter_path(d: &PublicationDef) -> String {
    d.tables
        .iter()
        .position(|t| t.row_filter.is_some())
        .map_or_else(|| "name".to_string(), |i| format!("tables[{i}].where"))
}

/// Oluşturma doğrulaması (tüm alanlar katı) ve nihai ifade taraması.
pub fn validate(ctx: &BuildCtx, d: &PublicationDef) -> Vec<FieldError> {
    let v = ctx.version_num;
    let mut e = vec![];
    check_ident("name", &d.name, &mut e);
    if let Some(o) = &d.owner {
        check_ident("owner", o, &mut e);
    }
    if let Some(c) = &d.comment {
        check_text("comment", c, &mut e);
    }
    for (i, t) in d.tables.iter().enumerate() {
        check_table(v, i, t, &mut e);
    }
    check_schemas(v, d, |_| true, &mut e);
    check_list_rules(v, d, &mut e);
    check_params(v, d, true, true, true, &mut e);
    if e.is_empty() && !composed_is_clean(&create_sql(ctx, d)) {
        e.push(err(&filter_path(d), COMPOSED_BROKEN));
    }
    e
}

/// Sıra: CREATE PUBLICATION, COMMENT (doluysa), OWNER TO (en sonda). Hepsi Safe, transaction içinde.
pub fn create(ctx: &BuildCtx, d: &PublicationDef) -> Result<Plan, Vec<FieldError>> {
    let errs = validate(ctx, d);
    if !errs.is_empty() {
        return Err(errs);
    }
    let q = quote_ident(&d.name);
    let mut statements = vec![stmt(create_sql(ctx, d), Risk::Safe, None)];
    if let Some(c) = norm_comment(&d.comment) {
        statements.push(comment_stmt("PUBLICATION", &q, Some(c)));
    }
    if let Some(o) = &d.owner {
        statements.push(stmt(format!("ALTER PUBLICATION {q} OWNER TO {}", quote_ident(o)), Risk::Safe, None));
    }
    Ok(Plan { statements, warnings: vec![] })
}

/// Alter (Karar 8): eski taraf yalnız ad ve çıkarılan tablo/şema adları (gevşek); yeni taraf yalnız yazılan öğeler
/// (katı). Salt okunur eski tanımda her değişiklik `object` hatasıdır (değişiklik yoksa boş plan).
pub fn alter(ctx: &BuildCtx, old: &PublicationDef, new: &PublicationDef) -> Result<Plan, Vec<FieldError>> {
    let v = ctx.version_num;
    let find_old = |t: &PublicationTable| old.tables.iter().find(|o| same_table(o, t));
    // Çıkarılan tablolar (eski liste sırası), eklenen ve içeriği değişen tablolar (yeni liste sırası, indeksleriyle).
    let removed: Vec<(usize, &PublicationTable)> =
        old.tables.iter().enumerate().filter(|(_, o)| !new.tables.iter().any(|t| same_table(o, t))).collect();
    let added: Vec<usize> = (0..new.tables.len()).filter(|&i| find_old(&new.tables[i]).is_none()).collect();
    let rebuilt: Vec<usize> = (0..new.tables.len())
        .filter(|&i| find_old(&new.tables[i]).is_some_and(|o| content_changed(o, &new.tables[i])))
        .collect();
    let removed_schemas: Vec<(usize, &String)> =
        old.schemas.iter().enumerate().filter(|(_, s)| !new.schemas.contains(s)).collect();
    let added_schemas: Vec<usize> = (0..new.schemas.len()).filter(|&k| !old.schemas.contains(&new.schemas[k])).collect();

    let name_changed = old.name != new.name;
    let tables_changed = !removed.is_empty() || !added.is_empty() || !rebuilt.is_empty();
    let schemas_changed = !removed_schemas.is_empty() || !added_schemas.is_empty();
    let publish_changed = old.publish != new.publish;
    let via_changed = old.via_partition_root != new.via_partition_root;
    let gen_changed = gencols(old, v) != gencols(new, v);
    let comment_changed = norm_comment(&old.comment) != norm_comment(&new.comment);
    let owner_changed = new.owner.is_some() && new.owner != old.owner;
    let all_tables_changed = old.all_tables != new.all_tables;
    // Yinelenen öğeler küme farkında görünmez; yine de yeni tanımın bir değişikliğidir (aşağıda reddedilir).
    let lists_differ = old.tables.len() != new.tables.len() || old.schemas.len() != new.schemas.len();
    let changed = name_changed
        || tables_changed
        || schemas_changed
        || publish_changed
        || via_changed
        || gen_changed
        || comment_changed
        || owner_changed
        || all_tables_changed
        || lists_differ;
    // Salt okunur kapısı eski taraf denetiminden önce: salt okunur nesne `old.*` değil `object` hatası alır.
    if !old.editable && changed {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    let mut e = vec![];
    check_old_ident("old.name", &old.name, &mut e);
    for (i, t) in &removed {
        check_old_schema_ident(&format!("old.tables[{i}].schema"), &t.schema, &mut e);
        check_old_ident(&format!("old.tables[{i}].name"), &t.name, &mut e);
    }
    for (k, s) in &removed_schemas {
        check_old_schema_ident(&format!("old.schemas[{k}]"), s, &mut e);
    }
    if !e.is_empty() {
        return Err(e);
    }
    if all_tables_changed {
        return Err(vec![err("allTables", ALL_TABLES_CHANGE_MSG)]);
    }

    if name_changed {
        check_ident("name", &new.name, &mut e);
    }
    if comment_changed && let Some(c) = &new.comment {
        check_text("comment", c, &mut e);
    }
    if owner_changed && let Some(o) = &new.owner {
        check_ident("owner", o, &mut e);
    }
    for &i in added.iter().chain(&rebuilt) {
        check_table(v, i, &new.tables[i], &mut e);
    }
    check_schemas(v, new, |k| added_schemas.contains(&k), &mut e);
    check_list_rules(v, new, &mut e);
    check_params(v, new, publish_changed, via_changed, gen_changed, &mut e);
    if !e.is_empty() {
        return Err(e);
    }

    let q = quote_ident(&new.name);
    let mut statements = vec![];
    if name_changed {
        let sql = format!("ALTER PUBLICATION {} RENAME TO {q}", quote_ident(&old.name));
        statements.push(stmt(sql, Risk::Safe, None));
    }
    for (_, t) in &removed {
        let sql = format!("ALTER PUBLICATION {q} DROP TABLE ONLY {}", qualified(&t.schema, &t.name));
        statements.push(stmt(sql, Risk::Destructive, Some(TABLE_DROP_NOTE)));
    }
    for &i in &rebuilt {
        let t = &new.tables[i];
        let sql = format!("ALTER PUBLICATION {q} DROP TABLE ONLY {}", qualified(&t.schema, &t.name));
        statements.push(stmt(sql, Risk::Safe, Some(PUB_TABLE_REBUILD_NOTE)));
    }
    // Karar 8'den sapma: şema DROP'u tablo ADD'lerinden önce. Şema yayından çıkarılırken kolon listeli tablo
    // ekleniyorsa, şema hâlâ yayındayken ADD PG 15–18'de reddedilir ("Column lists cannot be specified …").
    for (_, s) in &removed_schemas {
        let sql = format!("ALTER PUBLICATION {q} DROP TABLES IN SCHEMA {}", quote_ident(s));
        statements.push(stmt(sql, Risk::Destructive, Some(SCHEMA_DROP_NOTE)));
    }
    for (i, t) in new.tables.iter().enumerate() {
        if !added.contains(&i) && !rebuilt.contains(&i) {
            continue;
        }
        let sql = format!("ALTER PUBLICATION {q} ADD TABLE {}", table_item(ctx, t));
        if !composed_is_clean(&sql) {
            let field = if t.row_filter.is_some() { "where" } else { "name" };
            e.push(err(&format!("tables[{i}].{field}"), COMPOSED_BROKEN));
        }
        statements.push(stmt(sql, Risk::Safe, None));
    }
    if !e.is_empty() {
        return Err(e);
    }
    for &k in &added_schemas {
        let sql = format!("ALTER PUBLICATION {q} ADD TABLES IN SCHEMA {}", quote_ident(&new.schemas[k]));
        statements.push(stmt(sql, Risk::Safe, None));
    }
    // Tek SET: yalnız değişen parametreler; bir işlem `true → false` oluyorsa Destructive (Karar 15).
    let mut params = vec![];
    let mut notes = vec![];
    let mut risk = Risk::Safe;
    if publish_changed {
        params.push(format!("publish = {}", quote_literal(&publish_list(&new.publish, v))));
        let (a, b) = (&old.publish, &new.publish);
        if (a.insert && !b.insert) || (a.update && !b.update) || (a.delete && !b.delete) || (a.truncate && !b.truncate) {
            risk = Risk::Destructive;
            notes.push(PUBLISH_OFF_NOTE);
        }
    }
    if via_changed {
        params.push(format!("publish_via_partition_root = {}", new.via_partition_root));
        notes.push(VIA_ROOT_NOTE);
    }
    if gen_changed {
        let g = gencols(new, v).unwrap_or(PublishGeneratedColumns::Excluded);
        params.push(format!("publish_generated_columns = {}", gencols_sql(g)));
    }
    if !params.is_empty() {
        let note = (!notes.is_empty()).then(|| notes.join(" "));
        statements.push(stmt(format!("ALTER PUBLICATION {q} SET ({})", params.join(", ")), risk, note.as_deref()));
    }
    if comment_changed {
        statements.push(comment_stmt("PUBLICATION", &q, norm_comment(&new.comment)));
    }
    if owner_changed && let Some(o) = &new.owner {
        statements.push(stmt(format!("ALTER PUBLICATION {q} OWNER TO {}", quote_ident(o)), Risk::Safe, None));
    }
    Ok(Plan { statements, warnings: vec![] })
}

/// `DROP PUBLICATION <q>`: Destructive + not (CASCADE dağıtıcıda alan hatası; kimlik dağıtıcıda doğrulanır). Salt
/// okunur silinemez.
pub fn drop(d: &PublicationDef) -> Result<Plan, Vec<FieldError>> {
    if !d.editable {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    let sql = format!("DROP PUBLICATION {}", quote_ident(&d.name));
    Ok(Plan { statements: vec![stmt(sql, Risk::Destructive, Some(DROP_NOTE))], warnings: vec![] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::{
        DropOptions, PUBLICATION_CASCADE_MSG, alter as balter, assert_single_statements, create as bcreate, drop_with, render,
    };
    use crate::model::ObjectDef;

    fn ctx(v: u32) -> BuildCtx {
        BuildCtx { version_num: v, ..Default::default() }
    }
    fn s(x: &str) -> Option<String> {
        Some(x.into())
    }
    fn t(schema: &str, name: &str) -> PublicationTable {
        PublicationTable { schema: schema.into(), name: name.into(), columns: None, row_filter: None }
    }
    fn tc(schema: &str, name: &str, cols: &[&str], w: Option<&str>) -> PublicationTable {
        PublicationTable {
            columns: (!cols.is_empty()).then(|| cols.iter().map(|c| (*c).to_string()).collect()),
            row_filter: w.map(str::to_string),
            ..t(schema, name)
        }
    }
    fn ops(insert: bool, update: bool, delete: bool, truncate: bool) -> PublishOps {
        PublishOps { insert, update, delete, truncate }
    }
    /// PG 11+ varsayılanlarıyla boş yayın.
    fn b() -> PublicationDef {
        PublicationDef {
            name: "p".into(),
            owner: None,
            all_tables: false,
            tables: vec![],
            schemas: vec![],
            publish: ops(true, true, true, true),
            via_partition_root: false,
            publish_generated_columns: None,
            comment: None,
            editable: true,
            unsupported: vec![],
        }
    }
    /// PG 10 varsayılanlarıyla (truncate yok).
    fn b10() -> PublicationDef {
        PublicationDef { publish: ops(true, true, true, false), ..b() }
    }
    fn o(d: &PublicationDef) -> ObjectDef {
        ObjectDef::Publication(d.clone())
    }
    fn sqls(p: &Plan) -> Vec<&str> {
        p.statements.iter().map(|x| x.sql.as_str()).collect()
    }
    fn check_plan(p: &Plan) {
        assert_single_statements(p);
        assert!(p.statements.iter().all(|x| x.transactional && !x.redacted));
        assert!(p.warnings.is_empty());
    }
    fn create_ok(v: u32, d: &PublicationDef) -> Plan {
        let p = bcreate(&o(d), &ctx(v)).unwrap();
        check_plan(&p);
        p
    }
    fn create_err(v: u32, d: &PublicationDef) -> Vec<(String, String)> {
        bcreate(&o(d), &ctx(v)).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect()
    }
    fn create_paths(v: u32, d: &PublicationDef) -> Vec<String> {
        create_err(v, d).into_iter().map(|(p, _)| p).collect()
    }
    fn alter_ok(v: u32, old: &PublicationDef, new: &PublicationDef) -> Plan {
        let p = balter(&o(old), &o(new), &ctx(v)).unwrap();
        check_plan(&p);
        p
    }
    fn alter_err(v: u32, old: &PublicationDef, new: &PublicationDef) -> Vec<(String, String)> {
        balter(&o(old), &o(new), &ctx(v)).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect()
    }
    fn alter_paths(v: u32, old: &PublicationDef, new: &PublicationDef) -> Vec<String> {
        alter_err(v, old, new).into_iter().map(|(p, _)| p).collect()
    }

    #[test]
    fn helpers() {
        assert_eq!(publish_default(100000), ops(true, true, true, false));
        assert_eq!(publish_default(110000), ops(true, true, true, true));
        assert_eq!(publish_list(&ops(true, true, true, true), 110000), "insert, update, delete, truncate");
        assert_eq!(publish_list(&ops(true, true, true, true), 100000), "insert, update, delete");
        assert_eq!(publish_list(&ops(false, false, false, false), 150000), "");
        assert_eq!(publish_list(&ops(false, true, false, true), 150000), "update, truncate");
        let x = tc("public", "t", &["id", "v"], Some("id > 10"));
        assert_eq!(table_item(&ctx(150000), &x), "ONLY public.t (id, v) WHERE (id > 10\n)");
        assert_eq!(table_item(&ctx(140000), &x), "ONLY public.t");
    }

    #[test]
    fn create_variants() {
        let cases: Vec<(&str, u32, PublicationDef)> = vec![
            ("boş", 150000, b()),
            ("tüm tablolar", 150000, PublicationDef { all_tables: true, ..b() }),
            ("PG 10 tablolar", 100000, PublicationDef { tables: vec![t("public", "t"), t("public", "u")], ..b10() }),
            ("PG 15 Unicode/tırnaklı", 150000, PublicationDef { tables: vec![t("Şema x", "Tab\"lo"), t("public", "select")], ..b() }),
            (
                "PG 15 kolon + WHERE",
                150000,
                PublicationDef {
                    tables: vec![tc("public", "t", &["id", "v"], Some("id > 10")), t("public", "u")],
                    publish: ops(true, true, false, false),
                    ..b()
                },
            ),
            (
                "PG 15 süzgeç + şemalar",
                150000,
                PublicationDef {
                    tables: vec![tc("public", "t", &[], Some("id > 10"))],
                    schemas: vec!["s1".into(), "Şema 2".into()],
                    ..b()
                },
            ),
            ("PG 10 varsayılan publish", 100000, b10()),
            ("PG 11 varsayılan publish", 110000, b()),
            ("PG 11 truncate kapalı", 110000, b10()),
            ("tümü kapalı", 110000, PublicationDef { publish: ops(false, false, false, false), ..b() }),
            ("PG 13 via root", 130000, PublicationDef { via_partition_root: true, ..b() }),
            ("PG 18 gencols stored", 180000, PublicationDef { publish_generated_columns: Some(PublishGeneratedColumns::Stored), ..b() }),
            ("PG 18 gencols none", 180000, PublicationDef { publish_generated_columns: Some(PublishGeneratedColumns::Excluded), ..b() }),
            ("PG 18 gencols yok", 180000, b()),
            ("yorum + sahip", 150000, PublicationDef { comment: s("it's"), owner: s("Bob Sahip"), ..b() }),
            ("boş yorum", 150000, PublicationDef { comment: s(""), ..b() }),
            ("süzgeç yorumla biter", 150000, PublicationDef { tables: vec![tc("public", "t", &[], Some("a > 1 -- k\n"))], ..b() }),
        ];
        let mut out = String::new();
        for (label, v, d) in &cases {
            out.push_str(&format!("# {label} (PG {v})\n"));
            out.push_str(&render(&create_ok(*v, d)));
            out.push('\n');
        }
        insta::assert_snapshot!(out);

        assert_eq!(sqls(&create_ok(150000, &cases[0].2)), ["CREATE PUBLICATION p"]);
        assert_eq!(sqls(&create_ok(150000, &cases[1].2)), ["CREATE PUBLICATION p FOR ALL TABLES"]);
        assert_eq!(sqls(&create_ok(100000, &cases[2].2)), ["CREATE PUBLICATION p FOR TABLE ONLY public.t, ONLY public.u"]);
        assert_eq!(
            sqls(&create_ok(150000, &cases[4].2)),
            ["CREATE PUBLICATION p FOR TABLE ONLY public.t (id, v) WHERE (id > 10\n), TABLE ONLY public.u WITH (publish = 'insert, update')"]
        );
        assert_eq!(
            sqls(&create_ok(150000, &cases[5].2)),
            ["CREATE PUBLICATION p FOR TABLE ONLY public.t WHERE (id > 10\n), TABLES IN SCHEMA s1, TABLES IN SCHEMA \"Şema 2\""]
        );
        for i in [6, 7, 12, 13] {
            assert!(!create_ok(cases[i].1, &cases[i].2).statements[0].sql.contains("WITH"), "{}", cases[i].0);
        }
        assert!(sqls(&create_ok(110000, &cases[8].2))[0].ends_with("WITH (publish = 'insert, update, delete')"));
        assert!(sqls(&create_ok(110000, &cases[9].2))[0].ends_with("WITH (publish = '')"));
        assert!(sqls(&create_ok(130000, &cases[10].2))[0].ends_with("WITH (publish_via_partition_root = true)"));
        assert!(sqls(&create_ok(180000, &cases[11].2))[0].ends_with("WITH (publish_generated_columns = stored)"));
        assert_eq!(
            sqls(&create_ok(150000, &cases[14].2)),
            ["CREATE PUBLICATION p", "COMMENT ON PUBLICATION p IS 'it''s'", "ALTER PUBLICATION p OWNER TO \"Bob Sahip\""]
        );
        assert_eq!(sqls(&create_ok(150000, &cases[15].2)), ["CREATE PUBLICATION p"]);
        for (_, v, d) in &cases {
            assert!(create_ok(*v, d).statements.iter().all(|x| x.risk == Risk::Safe));
        }
    }

    #[test]
    fn version_gates() {
        let cols = PublicationDef { tables: vec![tc("public", "t", &["a"], None)], ..b() };
        assert_eq!(create_paths(140000, &cols), ["tables[0].columns"]);
        assert_eq!(create_err(140000, &cols)[0].1, "Yayında kolon listesi PG 15+ gerektirir.");
        let w = PublicationDef { tables: vec![tc("public", "t", &[], Some("a > 1"))], ..b() };
        assert_eq!(create_paths(140000, &w), ["tables[0].where"]);
        let sch = PublicationDef { schemas: vec!["s".into()], ..b() };
        assert_eq!(create_paths(140000, &sch), ["schemas"]);
        for v in [150000, 180000] {
            create_ok(v, &cols);
            create_ok(v, &w);
            create_ok(v, &sch);
        }
        assert_eq!(create_paths(100000, &b()), ["publish.truncate"]);
        create_ok(110000, &b());
        let via = PublicationDef { via_partition_root: true, ..b() };
        assert_eq!(create_paths(120000, &via), ["viaPartitionRoot"]);
        create_ok(130000, &via);
        for g in [PublishGeneratedColumns::Stored, PublishGeneratedColumns::Excluded] {
            let d = PublicationDef { publish_generated_columns: Some(g), ..b() };
            assert_eq!(create_paths(170000, &d), ["publishGeneratedColumns"]);
            create_ok(180000, &d);
        }
    }

    #[test]
    fn create_validation() {
        let v = 150000;
        let all = PublicationDef { all_tables: true, tables: vec![t("public", "t")], schemas: vec!["s".into()], ..b() };
        let e = create_err(v, &all);
        assert_eq!(e, [("tables".into(), ALL_TABLES_LIST_MSG.into()), ("schemas".into(), ALL_TABLES_LIST_MSG.into())]);
        let dup = PublicationDef { tables: vec![t("public", "t"), t("public", "u"), tc("public", "t", &["a"], None)], ..b() };
        assert_eq!(create_err(v, &dup), [("tables[2].name".into(), DUPLICATE_TABLE_MSG.into())]);
        // Aynı ad, farklı şema yineleme değildir.
        create_ok(v, &PublicationDef { tables: vec![t("a", "t"), t("b", "t")], ..b() });
        let empty = PublicationDef { tables: vec![PublicationTable { columns: Some(vec![]), ..t("public", "t") }], ..b() };
        assert_eq!(create_err(v, &empty), [("tables[0].columns".into(), EMPTY_COLUMNS_MSG.into())]);
        let dupc = PublicationDef { tables: vec![tc("public", "t", &["a", "b", "a"], None)], ..b() };
        assert_eq!(create_err(v, &dupc), [("tables[0].columns".into(), DUPLICATE_COLUMN_MSG.into())]);
        let badc = PublicationDef { tables: vec![tc("public", "t", &["a", "b\nc"], None)], ..b() };
        assert_eq!(create_paths(v, &badc), ["tables[0].columns[1]"]);
        let sc = PublicationDef { tables: vec![t("public", "u"), tc("public", "t", &["a"], None)], schemas: vec!["s".into()], ..b() };
        assert_eq!(create_err(v, &sc), [("tables[1].columns".into(), SCHEMA_COLUMNS_MSG.into())]);
        // Şema + süzgeç serbesttir.
        create_ok(v, &PublicationDef { tables: vec![tc("public", "t", &[], Some("a > 1"))], schemas: vec!["s".into()], ..b() });
        let dups = PublicationDef { schemas: vec!["s".into(), "t".into(), "s".into()], ..b() };
        assert_eq!(create_err(v, &dups), [("schemas[2]".into(), DUPLICATE_SCHEMA_MSG.into())]);
        // Hostile süzgeçler ve boş süzgeç.
        for w in ["id > 1); DROP TABLE x; --", "id > 1 --", r"x = 'a\b'", "", "   \n", "a; b", "(a", "a'"] {
            let d = PublicationDef { tables: vec![tc("public", "t", &[], Some(w))], ..b() };
            assert_eq!(create_paths(v, &d), ["tables[0].where"], "{w:?}");
        }
        // E'…' içinde `\` serbest.
        create_ok(v, &PublicationDef { tables: vec![tc("public", "t", &[], Some(r"x = E'a\\b'"))], ..b() });
        // Sistem şemaları.
        for sys in ["pg_catalog", "information_schema", "pg_toast"] {
            let d = PublicationDef { tables: vec![t(sys, "t")], ..b() };
            assert_eq!(create_paths(v, &d), ["tables[0].schema"], "{sys}");
            let d = PublicationDef { schemas: vec!["ok".into(), sys.into()], ..b() };
            assert_eq!(create_paths(v, &d), ["schemas[1]"], "{sys}");
        }
        // Hostile adlar: `"` ve `;` tırnaklanır; satır sonu reddedilir.
        let hostile = PublicationDef {
            name: "p\"; DROP".into(),
            owner: s("o;\""),
            tables: vec![tc("s\"x", "t;\"", &["c\";"], None)],
            ..b()
        };
        let p = create_ok(v, &hostile);
        assert!(p.statements[0].sql.starts_with("CREATE PUBLICATION \"p\"\"; DROP\" FOR TABLE ONLY \"s\"\"x\".\"t;\"\"\" (\"c\"\";\")"));
        let p = create_ok(v, &PublicationDef { schemas: vec!["sc;\"".into()], ..b() });
        assert_eq!(sqls(&p), ["CREATE PUBLICATION p FOR TABLES IN SCHEMA \"sc;\"\"\""]);
        assert_eq!(create_paths(v, &PublicationDef { name: "a\nb".into(), ..b() }), ["name"]);
        assert_eq!(create_paths(v, &PublicationDef { owner: s("a\nb"), ..b() }), ["owner"]);
        assert_eq!(create_paths(v, &PublicationDef { tables: vec![t("public", "a\nb")], ..b() }), ["tables[0].name"]);
        assert_eq!(create_paths(v, &PublicationDef { tables: vec![t("a\nb", "t")], ..b() }), ["tables[0].schema"]);
        assert_eq!(create_paths(v, &PublicationDef { schemas: vec!["a\nb".into()], ..b() }), ["schemas[0]"]);
        assert_eq!(create_paths(v, &PublicationDef { comment: s("a\0b"), ..b() }), ["comment"]);
    }

    /// Yüklenmiş biçim (PG 15): iki tablo (biri süzgeçli), şema, sahip, yorum.
    fn loaded() -> PublicationDef {
        PublicationDef {
            owner: s("o"),
            tables: vec![tc("public", "t", &[], Some("(id > 10)")), t("public", "u")],
            schemas: vec!["s1".into()],
            comment: s("c"),
            ..b()
        }
    }
    /// Yüklenmiş biçim, şemasız (kolon listesi şema ile birlikte olamaz): biri kolon + süzgeçli iki tablo.
    fn loaded_cols() -> PublicationDef {
        PublicationDef {
            tables: vec![tc("public", "t", &["id", "v"], Some("(id > 10)")), t("public", "u")],
            schemas: vec![],
            ..loaded()
        }
    }

    #[test]
    fn alter_steps() {
        let v = 150000;
        let l = loaded_cols();
        let mut tables_mixed = l.tables.clone();
        tables_mixed.remove(1); // u çıkarılır
        tables_mixed[0].row_filter = s("id > 20"); // t yeniden eklenir
        tables_mixed.push(t("public", "w")); // w eklenir
        let cases: Vec<(&str, PublicationDef, PublicationDef)> = vec![
            ("yalnız ad", l.clone(), PublicationDef { name: "p2".into(), ..l.clone() }),
            (
                "ad + tablo ekle",
                l.clone(),
                PublicationDef { name: "Yeni Ad".into(), tables: [l.tables.clone(), vec![t("public", "w")]].concat(), ..l.clone() },
            ),
            ("tablo çıkar", l.clone(), PublicationDef { tables: vec![l.tables[0].clone()], ..l.clone() }),
            ("karışık tablo farkı", l.clone(), PublicationDef { tables: tables_mixed, ..l.clone() }),
            (
                "kolon kümesi değişimi",
                l.clone(),
                PublicationDef { tables: vec![tc("public", "t", &["id"], Some("(id > 10)")), t("public", "u")], ..l.clone() },
            ),
            (
                "süzgeç kaldır",
                l.clone(),
                PublicationDef { tables: vec![tc("public", "t", &["id", "v"], None), t("public", "u")], ..l.clone() },
            ),
            ("şema ekle/çıkar", loaded(), PublicationDef { schemas: vec!["s2".into(), "Şema 3".into()], tables: vec![t("public", "u")], ..loaded() }),
            ("insert kapat", l.clone(), PublicationDef { publish: ops(false, true, true, true), ..l.clone() }),
            (
                "truncate aç",
                PublicationDef { publish: ops(true, true, true, false), ..l.clone() },
                l.clone(),
            ),
            (
                "insert kapat + truncate aç",
                PublicationDef { publish: ops(true, true, true, false), ..l.clone() },
                PublicationDef { publish: ops(false, true, true, true), ..l.clone() },
            ),
            ("via root aç", l.clone(), PublicationDef { via_partition_root: true, ..l.clone() }),
            (
                "publish + via root",
                l.clone(),
                PublicationDef { publish: ops(true, false, true, true), via_partition_root: true, ..l.clone() },
            ),
            ("yorum kaldır + sahip", l.clone(), PublicationDef { comment: None, owner: s("Yeni Sahip"), ..l.clone() }),
        ];
        let mut out = String::new();
        for (label, old, new) in &cases {
            out.push_str(&format!("# {label}\n"));
            out.push_str(&render(&alter_ok(v, old, new)));
            out.push('\n');
        }
        insta::assert_snapshot!(out);

        let run = |i: usize| alter_ok(v, &cases[i].1, &cases[i].2);
        assert_eq!(sqls(&run(0)), ["ALTER PUBLICATION p RENAME TO p2"]);
        assert_eq!(
            sqls(&run(1)),
            ["ALTER PUBLICATION p RENAME TO \"Yeni Ad\"", "ALTER PUBLICATION \"Yeni Ad\" ADD TABLE ONLY public.w"]
        );
        assert_eq!(run(1).statements[1].risk, Risk::Safe);
        let p = run(2);
        assert_eq!(sqls(&p), ["ALTER PUBLICATION p DROP TABLE ONLY public.u"]);
        assert_eq!(p.statements[0].risk, Risk::Destructive);
        assert_eq!(p.statements[0].note.as_deref(), Some(TABLE_DROP_NOTE));
        // Sıra: tüm DROP'lar (çıkarılan, sonra yeniden eklenen), sonra tüm ADD'ler (yeni liste sırası).
        let p = run(3);
        assert_eq!(
            sqls(&p),
            [
                "ALTER PUBLICATION p DROP TABLE ONLY public.u",
                "ALTER PUBLICATION p DROP TABLE ONLY public.t",
                "ALTER PUBLICATION p ADD TABLE ONLY public.t (id, v) WHERE (id > 20\n)",
                "ALTER PUBLICATION p ADD TABLE ONLY public.w",
            ]
        );
        let risks: Vec<Risk> = p.statements.iter().map(|x| x.risk).collect();
        assert_eq!(risks, [Risk::Destructive, Risk::Safe, Risk::Safe, Risk::Safe]);
        assert_eq!(p.statements[1].note.as_deref(), Some(PUB_TABLE_REBUILD_NOTE));
        assert_eq!(sqls(&run(4))[1], "ALTER PUBLICATION p ADD TABLE ONLY public.t (id) WHERE ((id > 10)\n)");
        assert_eq!(sqls(&run(5))[1], "ALTER PUBLICATION p ADD TABLE ONLY public.t (id, v)");
        let p = run(6);
        assert_eq!(
            sqls(&p),
            [
                "ALTER PUBLICATION p DROP TABLE ONLY public.t",
                "ALTER PUBLICATION p DROP TABLES IN SCHEMA s1",
                "ALTER PUBLICATION p ADD TABLES IN SCHEMA s2",
                "ALTER PUBLICATION p ADD TABLES IN SCHEMA \"Şema 3\"",
            ]
        );
        assert_eq!(p.statements[1].risk, Risk::Destructive);
        assert_eq!(p.statements[1].note.as_deref(), Some(SCHEMA_DROP_NOTE));
        assert_eq!(p.statements[2].risk, Risk::Safe);
        let p = run(7);
        assert_eq!(sqls(&p), ["ALTER PUBLICATION p SET (publish = 'update, delete, truncate')"]);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Destructive, Some(PUBLISH_OFF_NOTE)));
        let p = run(8);
        assert_eq!(sqls(&p), ["ALTER PUBLICATION p SET (publish = 'insert, update, delete, truncate')"]);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Safe, None));
        let p = run(9);
        assert_eq!(p.statements.len(), 1);
        assert_eq!(p.statements[0].risk, Risk::Destructive);
        let p = run(10);
        assert_eq!(sqls(&p), ["ALTER PUBLICATION p SET (publish_via_partition_root = true)"]);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Safe, Some(VIA_ROOT_NOTE)));
        let p = run(11);
        assert_eq!(sqls(&p), ["ALTER PUBLICATION p SET (publish = 'insert, delete, truncate', publish_via_partition_root = true)"]);
        assert_eq!(p.statements[0].risk, Risk::Destructive);
        assert_eq!(p.statements[0].note.as_deref(), Some(format!("{PUBLISH_OFF_NOTE} {VIA_ROOT_NOTE}").as_str()));
        assert_eq!(sqls(&run(12)), ["COMMENT ON PUBLICATION p IS NULL", "ALTER PUBLICATION p OWNER TO \"Yeni Sahip\""]);
    }

    #[test]
    fn alter_fixed_point_and_order_insensitive() {
        for (v, d) in [(150000, loaded()), (150000, loaded_cols()), (100000, PublicationDef { tables: vec![t("public", "t")], ..b10() })] {
            assert!(alter_ok(v, &d, &d).statements.is_empty());
        }
        // Kolon sırası ve tablo/şema sırası farkı değişiklik değildir.
        let l = loaded_cols();
        let mut r = l.clone();
        r.tables.reverse();
        r.tables[1].columns = Some(vec!["v".into(), "id".into()]);
        assert!(alter_ok(150000, &l, &r).statements.is_empty());
        let a = PublicationDef { schemas: vec!["a".into(), "b".into()], ..b() };
        let z = PublicationDef { schemas: vec!["b".into(), "a".into()], ..b() };
        assert!(alter_ok(150000, &a, &z).statements.is_empty());
        // PG 18: gencols None ≡ Some(Excluded).
        let none = b();
        let excl = PublicationDef { publish_generated_columns: Some(PublishGeneratedColumns::Excluded), ..b() };
        assert!(alter_ok(180000, &none, &excl).statements.is_empty());
        assert!(alter_ok(180000, &excl, &none).statements.is_empty());
        let stored = PublicationDef { publish_generated_columns: Some(PublishGeneratedColumns::Stored), ..b() };
        assert_eq!(sqls(&alter_ok(180000, &excl, &stored)), ["ALTER PUBLICATION p SET (publish_generated_columns = stored)"]);
        assert_eq!(sqls(&alter_ok(180000, &stored, &none)), ["ALTER PUBLICATION p SET (publish_generated_columns = none)"]);
        assert!(alter_ok(180000, &stored, &none).statements.iter().all(|x| x.risk == Risk::Safe));
        assert_eq!(alter_paths(170000, &none, &stored), ["publishGeneratedColumns"]);
        // Dağıtıcı üzerinden de: tam yüklü tanım (PG 18) sabit nokta.
        let full = PublicationDef { publish_generated_columns: Some(PublishGeneratedColumns::Excluded), ..loaded() };
        assert!(alter_ok(180000, &full, &full).statements.is_empty());
    }

    #[test]
    fn alter_validation() {
        let v = 150000;
        let l = loaded_cols();
        // allTables değiştirilemez.
        let e = alter_err(v, &l, &PublicationDef { all_tables: true, tables: vec![], ..l.clone() });
        assert_eq!(e, [("allTables".into(), ALL_TABLES_CHANGE_MSG.into())]);
        let all = PublicationDef { all_tables: true, ..b() };
        assert_eq!(alter_paths(v, &all, &PublicationDef { all_tables: false, ..all.clone() }), ["allTables"]);
        // Salt okunur eski.
        let ro = PublicationDef { editable: false, unsupported: vec!["x".into()], ..l.clone() };
        assert_eq!(alter_err(v, &ro, &PublicationDef { comment: s("d"), ..ro.clone() }), [("object".into(), READ_ONLY_MSG.into())]);
        assert!(alter_ok(v, &ro, &ro).statements.is_empty());
        // Sürüm kapıları alter'da (yalnız yazılan öğeler).
        let l14 = PublicationDef { tables: vec![t("public", "t")], ..b() };
        let add_w = PublicationDef { tables: vec![t("public", "t"), tc("public", "u", &[], Some("a > 1"))], ..l14.clone() };
        assert_eq!(alter_paths(140000, &l14, &add_w), ["tables[1].where"]);
        let set_cols = PublicationDef { tables: vec![tc("public", "t", &["a"], None)], ..l14.clone() };
        assert_eq!(alter_paths(140000, &l14, &set_cols), ["tables[0].columns"]);
        assert_eq!(alter_paths(140000, &l14, &PublicationDef { schemas: vec!["s".into()], ..l14.clone() }), ["schemas"]);
        let l10 = PublicationDef { tables: vec![t("public", "t")], ..b10() };
        assert_eq!(alter_paths(100000, &l10, &PublicationDef { publish: ops(true, true, true, true), ..l10.clone() }), ["publish.truncate"]);
        // PG 10: truncate dışındaki publish değişimi serbest.
        assert_eq!(
            sqls(&alter_ok(100000, &l10, &PublicationDef { publish: ops(true, false, true, false), ..l10.clone() })),
            ["ALTER PUBLICATION p SET (publish = 'insert, delete')"]
        );
        assert_eq!(alter_paths(120000, &b(), &PublicationDef { via_partition_root: true, ..b() }), ["viaPartitionRoot"]);
        // Yeni tarafta yinelenen tablo, şema + kolon listesi.
        let dup = PublicationDef { tables: [l.tables.clone(), vec![t("public", "u")]].concat(), ..l.clone() };
        assert_eq!(alter_paths(v, &l, &dup), ["tables[2].name"]);
        assert_eq!(alter_err(v, &l, &PublicationDef { schemas: vec!["s".into()], ..l.clone() }), [("tables[0].columns".into(), SCHEMA_COLUMNS_MSG.into())]);
        let dups = PublicationDef { schemas: vec!["s1".into(), "s1".into()], ..loaded() };
        assert_eq!(alter_paths(v, &PublicationDef { tables: vec![], ..loaded() }, &PublicationDef { tables: vec![], ..dups }), ["schemas[1]"]);
        // Yazılan öğeler katı: hostile süzgeç, sistem şeması, yeni ad.
        let hostile = PublicationDef { tables: vec![tc("public", "t", &["id", "v"], Some("x); DROP TABLE y; --")), t("public", "u")], ..l.clone() };
        assert_eq!(alter_paths(v, &l, &hostile), ["tables[0].where"]);
        assert_eq!(alter_paths(v, &l, &PublicationDef { schemas: vec!["pg_catalog".into()], tables: vec![], ..l.clone() }), ["schemas[0]"]);
        assert_eq!(alter_paths(v, &l, &PublicationDef { name: "a\nb".into(), ..l.clone() }), ["name"]);
        assert_eq!(alter_paths(v, &l, &PublicationDef { owner: s(""), ..l.clone() }), ["owner"]);
        // Eski taraf gevşek: çıkarılan tablonun yüklü adı denetim karakteri içerebilir; NUL/boş reddedilir.
        let odd = PublicationDef { tables: vec![t("public", "a\nb")], ..b() };
        let p = alter_ok(v, &odd, &b());
        assert_eq!(sqls(&p), ["ALTER PUBLICATION p DROP TABLE ONLY public.\"a\nb\""]);
        let nul = PublicationDef { tables: vec![t("public", "t"), t("public", "")], ..b() };
        assert_eq!(alter_paths(v, &nul, &b()), ["old.tables[1].name"]);
        let nul_schema = PublicationDef { schemas: vec!["".into()], ..b() };
        assert_eq!(alter_paths(v, &nul_schema, &b()), ["old.schemas[0]"]);
        assert_eq!(alter_paths(v, &PublicationDef { name: "".into(), ..b() }, &b()), ["old.name"]);
    }

    /// Yüklenmiş süzgeç düz `\` içerir: dokunulmadıkça başka değişiklik kabul; o tablo yeniden yazılırsa reddedilir.
    #[test]
    fn alter_loaded_backslash_filter() {
        let v = 150000;
        let old = PublicationDef { tables: vec![tc("public", "t", &["a", "b"], Some(r"(x = 'a\b'::text)")), t("public", "u")], ..b() };
        let add = PublicationDef { tables: [old.tables.clone(), vec![t("public", "w")]].concat(), comment: s("c"), ..old.clone() };
        assert_eq!(
            sqls(&alter_ok(v, &old, &add)),
            ["ALTER PUBLICATION p ADD TABLE ONLY public.w", "COMMENT ON PUBLICATION p IS 'c'"]
        );
        // Kolon sırası farkı yeniden yazma değildir.
        let reorder = PublicationDef { tables: vec![tc("public", "t", &["b", "a"], Some(r"(x = 'a\b'::text)")), t("public", "u")], ..b() };
        assert!(alter_ok(v, &old, &reorder).statements.is_empty());
        let rewrite = PublicationDef { tables: vec![tc("public", "t", &["a"], Some(r"(x = 'a\b'::text)")), t("public", "u")], ..b() };
        assert_eq!(alter_paths(v, &old, &rewrite), ["tables[0].where"]);
    }

    /// Fix 1: şema DROP'u tablo ADD'inden önce (kolon listeli tablo, şema yayındayken eklenemez); ters yönde kolon
    /// listesi kaldırılıp şema eklenir (tablo DROP/ADD şema ADD'inden önce).
    #[test]
    fn alter_schema_drop_before_table_add() {
        let v = 150000;
        let with_schema = PublicationDef { tables: vec![t("public", "u")], schemas: vec!["s".into()], ..b() };
        let cols = PublicationDef { tables: vec![t("public", "u"), tc("public", "t", &["a"], None)], schemas: vec![], ..b() };
        let to_cols = alter_ok(v, &with_schema, &cols);
        assert_eq!(
            sqls(&to_cols),
            ["ALTER PUBLICATION p DROP TABLES IN SCHEMA s", "ALTER PUBLICATION p ADD TABLE ONLY public.t (a)"]
        );
        let old_cols = PublicationDef { tables: vec![tc("public", "t", &["a"], None)], ..b() };
        let new_schema = PublicationDef { tables: vec![t("public", "t")], schemas: vec!["s".into()], ..b() };
        let to_schema = alter_ok(v, &old_cols, &new_schema);
        assert_eq!(
            sqls(&to_schema),
            [
                "ALTER PUBLICATION p DROP TABLE ONLY public.t",
                "ALTER PUBLICATION p ADD TABLE ONLY public.t",
                "ALTER PUBLICATION p ADD TABLES IN SCHEMA s",
            ]
        );
        // Tam sıra: tablo DROP'ları, şema DROP'ları, tablo ADD'leri, şema ADD'leri.
        let old_all = PublicationDef {
            tables: vec![t("public", "x"), tc("public", "r", &[], Some("a > 1"))],
            schemas: vec!["s".into()],
            ..b()
        };
        let new_all = PublicationDef {
            tables: vec![tc("public", "r", &[], Some("a > 2")), t("public", "w")],
            schemas: vec!["s2".into()],
            ..b()
        };
        let all = alter_ok(v, &old_all, &new_all);
        let mut out = String::new();
        let cases = [
            ("şema çıkar + kolon listeli tablo ekle", &to_cols),
            ("kolon listesi kaldır + şema ekle", &to_schema),
            ("tam sıra", &all),
        ];
        for (label, p) in cases {
            out.push_str(&format!("# {label}\n"));
            out.push_str(&render(p));
            out.push('\n');
        }
        insta::assert_snapshot!(out);
        assert_eq!(
            sqls(&all),
            [
                "ALTER PUBLICATION p DROP TABLE ONLY public.x",
                "ALTER PUBLICATION p DROP TABLE ONLY public.r",
                "ALTER PUBLICATION p DROP TABLES IN SCHEMA s",
                "ALTER PUBLICATION p ADD TABLE ONLY public.r WHERE (a > 2\n)",
                "ALTER PUBLICATION p ADD TABLE ONLY public.w",
                "ALTER PUBLICATION p ADD TABLES IN SCHEMA s2",
            ]
        );
    }

    /// Fix 1: salt okunur kapısı eski taraf denetiminden önce (`old.*` değil `object`).
    #[test]
    fn alter_read_only_before_old_checks() {
        let v = 150000;
        let ro = PublicationDef {
            name: "".into(),
            tables: vec![t("public", "")],
            schemas: vec!["".into()],
            editable: false,
            unsupported: vec!["x".into()],
            ..b()
        };
        let new = PublicationDef { tables: vec![], schemas: vec![], ..ro.clone() };
        assert_eq!(alter_err(v, &ro, &new), [("object".into(), READ_ONLY_MSG.into())]);
        // Düzenlenebilir aynı tanımda eski taraf hataları görünür.
        let ed = PublicationDef { editable: true, unsupported: vec![], ..ro.clone() };
        let paths = alter_paths(v, &ed, &PublicationDef { editable: true, unsupported: vec![], ..new });
        assert_eq!(paths, ["old.name", "old.tables[0].name", "old.schemas[0]"]);
    }

    #[test]
    fn drop_plan() {
        let c = ctx(150000);
        let p = drop_with(&o(&loaded()), DropOptions::default(), &c).unwrap();
        check_plan(&p);
        assert_eq!(sqls(&p), ["DROP PUBLICATION p"]);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Destructive, Some(DROP_NOTE)));
        let p = drop_with(&o(&PublicationDef { name: "Yayın \"x\"".into(), ..b() }), DropOptions::default(), &c).unwrap();
        assert_eq!(sqls(&p), ["DROP PUBLICATION \"Yayın \"\"x\"\"\""]);
        let e = drop_with(&o(&b()), DropOptions { cascade: true, ..Default::default() }, &c).unwrap_err();
        assert_eq!((e[0].path.as_str(), e[0].message.as_str()), ("cascade", PUBLICATION_CASCADE_MSG));
        let ro = PublicationDef { editable: false, unsupported: vec!["EXTENSION e (eklentiye ait)".into()], ..b() };
        assert_eq!(drop_with(&o(&ro), DropOptions::default(), &c).unwrap_err()[0].path, "object");
        // Geçersiz UTF-8 tek gerekçeyse silinebilir; başka gerekçeyle birlikte kilitli.
        let bad = PublicationDef { editable: false, unsupported: vec![crate::load::INVALID_UTF8_REASON.into()], ..b() };
        assert_eq!(sqls(&drop_with(&o(&bad), DropOptions::default(), &c).unwrap()), ["DROP PUBLICATION p"]);
        let both = PublicationDef { unsupported: vec![crate::load::INVALID_UTF8_REASON.into(), "x".into()], ..bad.clone() };
        assert_eq!(drop_with(&o(&both), DropOptions::default(), &c).unwrap_err()[0].path, "object");
        assert_eq!(drop_with(&o(&PublicationDef { name: "".into(), ..b() }), DropOptions::default(), &c).unwrap_err()[0].path, "name");
    }
}
