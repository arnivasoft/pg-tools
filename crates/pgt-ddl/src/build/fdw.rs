//! Foreign data wrapper üreticisi (veritabanı kapsamlı; Plan 39a Karar 3–4, 8): CREATE (HANDLER/VALIDATOR, seçenekler,
//! yorum, sahip), ALTER (rename, HANDLER/VALIDATOR, OPTIONS farkı, yorum, sahip), DROP.
//!
//! - **Risk:** create, RENAME, OPTIONS, COMMENT, OWNER TO Safe; `HANDLER`/`VALIDATOR` değişimi **Destructive** (+ not:
//!   mevcut foreign table'lar ve seçenekler etkilenir); DROP Destructive, `CASCADE` **DataLoss** (+ not, uyarı).
//! - **Sıra (alter):** RENAME → HANDLER → VALIDATOR → OPTIONS → COMMENT → OWNER TO (en sonda: sonraki ifadeler
//!   sahiplik ister). Her ifade ayrıdır (risk ayrı sınıflanır), hepsi transaction içindedir.
//! - **Doğrulama:** alter yalnız değişen/yazılan alanları doğrular (handler/validator yalnız değiştiyse, seçeneklerde
//!   yalnız `ADD`/`SET` öğeleri); eski tarafta yalnız ad ve `DROP` adları gevşek (`check_old_ident`).
//! - **Gizli anahtar:** FDW seçeneklerinde gizli anahtar hiç yazılamaz (`SecretKeys::Forbidden`); fark onları yok sayar.
//! - **Salt okunur** (`editable = false`, ör. eklentiye ait `postgres_fdw`): değişiklikli alter ve drop `object` hatası.

use super::options::{SecretKeys, options_create_sql, options_diff_sql, options_equal, validate_old_option_names, validate_options, validate_written_options};
use super::routine::READ_ONLY_MSG;
use super::{BuildCtx, check_ident, check_old_ident, check_text, err, is_system_schema, stmt};
use crate::model::{FieldError, ForeignDataWrapperDef, ProcRef};
use crate::plan::{Plan, Risk, Statement};
use crate::quote::{qualified, quote_ident, quote_literal};

pub const HANDLER_NOTE: &str = "Bu FDW'yi kullanan foreign table'ların davranışı değişir.";
pub const VALIDATOR_NOTE: &str = "Mevcut seçenekler yeni doğrulayıcıyla yeniden denetlenmez; geçersiz kalabilir.";
pub const CASCADE_NOTE: &str = "Bağlı server, user mapping ve foreign table'lar da silinir.";

/// Yorum doludur (`Some("")` yorumsuz sayılır; PG `IS ''` yorumu siler). Server üreticisi de kullanır.
pub(super) fn has_comment(c: &Option<String>) -> bool {
    c.as_deref().is_some_and(|s| !s.is_empty())
}

pub(super) fn norm_comment(c: &Option<String>) -> Option<&str> {
    c.as_deref().filter(|s| !s.is_empty())
}

/// `COMMENT ON <nesne> <q> IS …` (`None` → `NULL`: yorumu siler).
pub(super) fn comment_stmt(object: &str, q: &str, comment: Option<&str>) -> Statement {
    let value = comment.map_or_else(|| "NULL".to_string(), quote_literal);
    stmt(format!("COMMENT ON {object} {q} IS {value}"), Risk::Safe, None)
}

pub const PROC_SCHEMA_MSG: &str = "Sistem şemaları (pg_catalog dışındaki pg_*, information_schema) kullanılamaz.";

/// Fonksiyon başvurusu (yollar `{path}.schema` / `{path}.name`): şema ve ad `check_ident`. Başvuru nesne oluşturma
/// değildir: yerleşik doğrulayıcı (`pg_catalog.postgresql_fdw_validator`) seçilebilmeli, bu yüzden `pg_catalog`
/// izinlidir; diğer sistem şemaları (`pg_toast`, `pg_temp_*` vb., `information_schema`) reddedilir.
fn check_proc(path: &str, p: &ProcRef, e: &mut Vec<FieldError>) {
    let schema_path = format!("{path}.schema");
    let before = e.len();
    check_ident(&schema_path, &p.schema, e);
    if e.len() == before && p.schema != "pg_catalog" && is_system_schema(&p.schema) {
        e.push(err(&schema_path, PROC_SCHEMA_MSG));
    }
    check_ident(&format!("{path}.name"), &p.name, e);
}

fn proc_sql(p: &ProcRef) -> String {
    qualified(&p.schema, &p.name)
}

/// Oluşturma doğrulaması (tüm alanlar katı).
pub fn validate(_ctx: &BuildCtx, d: &ForeignDataWrapperDef) -> Vec<FieldError> {
    let mut e = vec![];
    check_ident("name", &d.name, &mut e);
    if let Some(o) = &d.owner {
        check_ident("owner", o, &mut e);
    }
    if let Some(h) = &d.handler {
        check_proc("handler", h, &mut e);
    }
    if let Some(v) = &d.validator {
        check_proc("validator", v, &mut e);
    }
    validate_options("options", &d.options, SecretKeys::Forbidden, &mut e);
    if let Some(c) = &d.comment {
        check_text("comment", c, &mut e);
    }
    e
}

/// Sıra: CREATE FOREIGN DATA WRAPPER (+ HANDLER, VALIDATOR, OPTIONS), COMMENT (doluysa), OWNER TO (en sonda). Hepsi Safe.
pub fn create(ctx: &BuildCtx, d: &ForeignDataWrapperDef) -> Result<Plan, Vec<FieldError>> {
    let errs = validate(ctx, d);
    if !errs.is_empty() {
        return Err(errs);
    }
    let q = quote_ident(&d.name);
    let mut sql = format!("CREATE FOREIGN DATA WRAPPER {q}");
    if let Some(h) = &d.handler {
        sql.push_str(&format!(" HANDLER {}", proc_sql(h)));
    }
    if let Some(v) = &d.validator {
        sql.push_str(&format!(" VALIDATOR {}", proc_sql(v)));
    }
    if let Some(o) = options_create_sql(&d.options) {
        sql.push(' ');
        sql.push_str(&o);
    }
    let mut statements = vec![stmt(sql, Risk::Safe, None)];
    if has_comment(&d.comment) {
        statements.push(comment_stmt("FOREIGN DATA WRAPPER", &q, norm_comment(&d.comment)));
    }
    if let Some(o) = &d.owner {
        statements.push(stmt(format!("ALTER FOREIGN DATA WRAPPER {q} OWNER TO {}", quote_ident(o)), Risk::Safe, None));
    }
    Ok(Plan { statements, warnings: vec![] })
}

/// Alter: eski yalnızca ad ve seçenek adları (gevşek); yeni yalnızca değişen/yazılan alanlar (katı). Salt okunur eski
/// tanımda her değişiklik `object` hatasıdır (değişiklik yoksa boş plan).
pub fn alter(_ctx: &BuildCtx, old: &ForeignDataWrapperDef, new: &ForeignDataWrapperDef) -> Result<Plan, Vec<FieldError>> {
    let mut e = vec![];
    check_old_ident("old.name", &old.name, &mut e);
    validate_old_option_names("old.options", &old.options, &mut e);
    if !e.is_empty() {
        return Err(e);
    }
    let name_changed = old.name != new.name;
    let handler_changed = old.handler != new.handler;
    let validator_changed = old.validator != new.validator;
    let options_changed = !options_equal(&old.options, &new.options);
    let comment_changed = norm_comment(&old.comment) != norm_comment(&new.comment);
    let owner_changed = new.owner.is_some() && new.owner != old.owner;
    let changed = name_changed || handler_changed || validator_changed || options_changed || comment_changed || owner_changed;
    if !old.editable && changed {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    if name_changed {
        check_ident("name", &new.name, &mut e);
    }
    if handler_changed && let Some(h) = &new.handler {
        check_proc("handler", h, &mut e);
    }
    if validator_changed && let Some(v) = &new.validator {
        check_proc("validator", v, &mut e);
    }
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

    let q = quote_ident(&new.name);
    let mut statements = vec![];
    if name_changed {
        let sql = format!("ALTER FOREIGN DATA WRAPPER {} RENAME TO {q}", quote_ident(&old.name));
        statements.push(stmt(sql, Risk::Safe, None));
    }
    if handler_changed {
        let clause = new.handler.as_ref().map_or_else(|| "NO HANDLER".to_string(), |h| format!("HANDLER {}", proc_sql(h)));
        statements.push(stmt(format!("ALTER FOREIGN DATA WRAPPER {q} {clause}"), Risk::Destructive, Some(HANDLER_NOTE)));
    }
    if validator_changed {
        let clause =
            new.validator.as_ref().map_or_else(|| "NO VALIDATOR".to_string(), |v| format!("VALIDATOR {}", proc_sql(v)));
        statements.push(stmt(format!("ALTER FOREIGN DATA WRAPPER {q} {clause}"), Risk::Destructive, Some(VALIDATOR_NOTE)));
    }
    if let Some(o) = options_diff_sql(&old.options, &new.options) {
        statements.push(stmt(format!("ALTER FOREIGN DATA WRAPPER {q} {o}"), Risk::Safe, None));
    }
    if comment_changed {
        statements.push(comment_stmt("FOREIGN DATA WRAPPER", &q, norm_comment(&new.comment)));
    }
    if owner_changed && let Some(o) = &new.owner {
        statements.push(stmt(format!("ALTER FOREIGN DATA WRAPPER {q} OWNER TO {}", quote_ident(o)), Risk::Safe, None));
    }
    Ok(Plan { statements, warnings: vec![] })
}

/// `DROP FOREIGN DATA WRAPPER <q>`: Destructive; `cascade` → `… CASCADE` DataLoss (+ not, uyarı). Kimlik dağıtıcıda
/// doğrulanır; salt okunur silinemez.
pub fn drop(d: &ForeignDataWrapperDef, cascade: bool) -> Result<Plan, Vec<FieldError>> {
    if !d.editable {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    let sql = format!("DROP FOREIGN DATA WRAPPER {}", quote_ident(&d.name));
    Ok(if cascade {
        Plan {
            statements: vec![stmt(format!("{sql} CASCADE"), Risk::DataLoss, Some(CASCADE_NOTE))],
            warnings: vec![CASCADE_NOTE.into()],
        }
    } else {
        Plan { statements: vec![stmt(sql, Risk::Destructive, None)], warnings: vec![] }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::options::{EQUALS_IN_NAME_MSG, PASSWORD_FIELD_MSG, SECRET_FORBIDDEN_MSG};
    use crate::build::{alter as balter, assert_single_statements, create as bcreate, drop as bdrop, render};
    use crate::model::{GenericOption, ObjectDef};

    const MARKER: &str = "pgt_gizli_parola_7f3";

    fn ctx() -> BuildCtx {
        BuildCtx { version_num: 160000, ..Default::default() }
    }
    fn s(x: &str) -> Option<String> {
        Some(x.into())
    }
    fn p(schema: &str, name: &str) -> Option<ProcRef> {
        Some(ProcRef { schema: schema.into(), name: name.into() })
    }
    fn opt(name: &str, value: &str) -> GenericOption {
        GenericOption { name: name.into(), value: value.into(), original: None }
    }
    fn lopt(name: &str, value: &str) -> GenericOption {
        GenericOption { name: name.into(), value: value.into(), original: Some(name.into()) }
    }
    fn f() -> ForeignDataWrapperDef {
        ForeignDataWrapperDef {
            name: "w".into(),
            owner: None,
            handler: None,
            validator: None,
            options: vec![],
            comment: None,
            editable: true,
            unsupported: vec![],
        }
    }
    /// Yüklenmiş biçim (sahip dolu, şema nitelikli handler/validator, seçenekler `original` ile).
    fn loaded() -> ForeignDataWrapperDef {
        ForeignDataWrapperDef {
            owner: s("o"),
            handler: p("public", "pgt_h"),
            validator: p("public", "pgt_v"),
            options: vec![lopt("a", "1"), lopt("b", "2")],
            comment: s("c"),
            ..f()
        }
    }
    fn o(d: &ForeignDataWrapperDef) -> ObjectDef {
        ObjectDef::ForeignDataWrapper(d.clone())
    }
    fn sqls(p: &Plan) -> Vec<&str> {
        p.statements.iter().map(|x| x.sql.as_str()).collect()
    }
    fn check_plan(p: &Plan) {
        assert_single_statements(p);
        assert!(p.statements.iter().all(|x| x.transactional && !x.redacted));
        assert!(!format!("{p:?}").contains(MARKER));
    }
    fn create_ok(d: &ForeignDataWrapperDef) -> Plan {
        let p = bcreate(&o(d), &ctx()).unwrap();
        check_plan(&p);
        p
    }
    fn create_err(d: &ForeignDataWrapperDef) -> Vec<(String, String)> {
        bcreate(&o(d), &ctx()).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect()
    }
    fn alter_ok(old: &ForeignDataWrapperDef, new: &ForeignDataWrapperDef) -> Plan {
        let p = balter(&o(old), &o(new), &ctx()).unwrap();
        check_plan(&p);
        p
    }
    fn alter_err(old: &ForeignDataWrapperDef, new: &ForeignDataWrapperDef) -> Vec<String> {
        balter(&o(old), &o(new), &ctx()).unwrap_err().into_iter().map(|e| e.path).collect()
    }

    #[test]
    fn create_variants() {
        let cases = [
            f(),
            ForeignDataWrapperDef { handler: p("public", "pgt_h"), validator: p("public", "pgt_v"), ..f() },
            ForeignDataWrapperDef { handler: p("Ext Şema", "H"), ..f() },
            ForeignDataWrapperDef { options: vec![opt("debug", "true"), opt("q", "it's")], ..f() },
            ForeignDataWrapperDef { comment: s("it's"), ..f() },
            ForeignDataWrapperDef { comment: s(""), ..f() },
            ForeignDataWrapperDef { owner: s("Bob Sahip"), comment: s("c"), ..loaded() },
        ];
        let mut out = String::new();
        for d in &cases {
            out.push_str(&render(&create_ok(d)));
            out.push('\n');
        }
        insta::assert_snapshot!(out);
        let p = create_ok(&cases[6]);
        assert_eq!(
            sqls(&p),
            [
                "CREATE FOREIGN DATA WRAPPER w HANDLER public.pgt_h VALIDATOR public.pgt_v OPTIONS (a '1', b '2')",
                "COMMENT ON FOREIGN DATA WRAPPER w IS 'c'",
                "ALTER FOREIGN DATA WRAPPER w OWNER TO \"Bob Sahip\"",
            ]
        );
        assert!(p.statements.iter().all(|x| x.risk == Risk::Safe));
        assert!(p.warnings.is_empty());
    }

    #[test]
    fn create_validation() {
        assert_eq!(create_err(&ForeignDataWrapperDef { name: "".into(), ..f() })[0].0, "name");
        assert_eq!(create_err(&ForeignDataWrapperDef { owner: s(""), ..f() })[0].0, "owner");
        // `pg_catalog` başvurusu izinli; ad yine katı.
        let e = create_err(&ForeignDataWrapperDef { handler: p("pg_catalog", ""), validator: p("", "v\n"), ..f() });
        let paths: Vec<&str> = e.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(paths, ["handler.name", "validator.schema", "validator.name"]);
        // Diğer sistem şemaları reddedilir (büyük/küçük harf duyarlı PG kuralı: `PG_x` kullanıcı şemasıdır).
        for schema in ["pg_toast", "pg_temp_3", "information_schema", "pg_Catalog"] {
            let e = create_err(&ForeignDataWrapperDef { validator: p(schema, "v"), ..f() });
            assert_eq!(e, vec![("validator.schema".to_string(), PROC_SCHEMA_MSG.to_string())], "{schema}");
        }
        assert!(bcreate(&o(&ForeignDataWrapperDef { handler: p("PG_x", "h"), ..f() }), &ctx()).is_ok());
        assert_eq!(create_err(&ForeignDataWrapperDef { comment: s("a\0b"), ..f() })[0].0, "comment");
        // Gizli anahtar FDW seçeneklerinde hiç yazılamaz (Forbidden iletisi; değer iletiye girmez).
        for key in ["password", "sslpassword"] {
            let e = create_err(&ForeignDataWrapperDef { options: vec![opt("x", "1"), opt(key, MARKER)], ..f() });
            assert_eq!(e, vec![("options[1].name".to_string(), SECRET_FORBIDDEN_MSG.to_string())]);
            assert_ne!(SECRET_FORBIDDEN_MSG, PASSWORD_FIELD_MSG);
            assert!(!format!("{e:?}").contains(MARKER));
        }
        let e = create_err(&ForeignDataWrapperDef { options: vec![opt("a", "1"), opt("a", "2")], ..f() });
        assert_eq!(e[0].0, "options[1].name");
        // Adında `=`: `sslpassword=y` Forbidden kuralını atlatamaz.
        let e = create_err(&ForeignDataWrapperDef { options: vec![opt("x", "1"), opt("sslpassword=y", MARKER)], ..f() });
        assert_eq!(e, vec![("options[1].name".to_string(), EQUALS_IN_NAME_MSG.to_string())]);
        assert!(!format!("{e:?}").contains(MARKER));
    }

    #[test]
    fn alter_steps() {
        let l = loaded();
        let mut out = String::new();
        let cases: Vec<(&str, ForeignDataWrapperDef)> = vec![
            ("yalnız ad", ForeignDataWrapperDef { name: "w2".into(), ..l.clone() }),
            ("handler kaldır", ForeignDataWrapperDef { handler: None, ..l.clone() }),
            ("handler değiş", ForeignDataWrapperDef { handler: p("ext", "h2"), ..l.clone() }),
            ("validator değiş", ForeignDataWrapperDef { validator: p("public", "v2"), ..l.clone() }),
            ("validator kaldır", ForeignDataWrapperDef { validator: None, ..l.clone() }),
            (
                "seçenek ADD/SET/DROP",
                ForeignDataWrapperDef { options: vec![lopt("b", "20"), opt("c", "3")], ..l.clone() },
            ),
            ("yorum", ForeignDataWrapperDef { comment: s("yeni"), ..l.clone() }),
            ("yorum sil", ForeignDataWrapperDef { comment: None, ..l.clone() }),
            ("sahip", ForeignDataWrapperDef { owner: s("o2"), ..l.clone() }),
            (
                "ad + seçenek",
                ForeignDataWrapperDef { name: "w2".into(), options: vec![lopt("a", "1")], ..l.clone() },
            ),
            (
                "hepsi",
                ForeignDataWrapperDef {
                    name: "W 2".into(),
                    owner: s("o2"),
                    handler: p("public", "h2"),
                    validator: None,
                    options: vec![opt("z", "9")],
                    comment: s("k"),
                    ..l.clone()
                },
            ),
        ];
        for (label, new) in &cases {
            out.push_str(&format!("# {label}\n{}\n", render(&alter_ok(&l, new))));
        }
        insta::assert_snapshot!(out);

        assert_eq!(sqls(&alter_ok(&l, &cases[0].1)), ["ALTER FOREIGN DATA WRAPPER w RENAME TO w2"]);
        let p = alter_ok(&l, &cases[1].1);
        assert_eq!(sqls(&p), ["ALTER FOREIGN DATA WRAPPER w NO HANDLER"]);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Destructive, Some(HANDLER_NOTE)));
        let p = alter_ok(&l, &cases[3].1);
        assert_eq!(sqls(&p), ["ALTER FOREIGN DATA WRAPPER w VALIDATOR public.v2"]);
        assert_eq!((p.statements[0].risk, p.statements[0].note.as_deref()), (Risk::Destructive, Some(VALIDATOR_NOTE)));
        let p = alter_ok(&l, &cases[5].1);
        assert_eq!(sqls(&p), ["ALTER FOREIGN DATA WRAPPER w OPTIONS (ADD c '3', SET b '20', DROP a)"]);
        assert_eq!(p.risk(), Risk::Safe);
        // Ad + seçenek: RENAME önce, OPTIONS yeni adla.
        assert_eq!(
            sqls(&alter_ok(&l, &cases[9].1)),
            ["ALTER FOREIGN DATA WRAPPER w RENAME TO w2", "ALTER FOREIGN DATA WRAPPER w2 OPTIONS (DROP b)"]
        );
        // Sahip en sonda.
        let p = alter_ok(&l, &cases[10].1);
        assert!(sqls(&p).last().unwrap().ends_with("OWNER TO o2"), "{p:?}");
        assert_eq!(p.risk(), Risk::Destructive);
    }

    #[test]
    fn alter_noop_and_fixed_point() {
        let l = loaded();
        assert!(alter_ok(&l, &l).statements.is_empty());
        assert!(alter_ok(&f(), &f()).statements.is_empty());
        // Seçenek sırası ve `original` değişikliği fark değildir; sahip `None` → dokunulmaz; boş yorum = yorumsuz.
        let n = ForeignDataWrapperDef { options: vec![opt("b", "2"), opt("a", "1")], owner: None, ..l.clone() };
        assert!(alter_ok(&l, &n).statements.is_empty());
        let c = ForeignDataWrapperDef { comment: None, ..f() };
        assert!(alter_ok(&c, &ForeignDataWrapperDef { comment: s(""), ..f() }).statements.is_empty());
        // Yüklü handler şeması sistem şeması olsa da (yazılmadığı için) doğrulanmaz; yorum düzenlemesi geçer.
        let sys = ForeignDataWrapperDef { handler: p("pg_catalog", "h"), options: vec![lopt(&"x".repeat(70), "1")], ..l.clone() };
        assert_eq!(
            sqls(&alter_ok(&sys, &ForeignDataWrapperDef { comment: s("k"), ..sys.clone() })),
            ["COMMENT ON FOREIGN DATA WRAPPER w IS 'k'"]
        );
    }

    #[test]
    fn builtin_validator_is_selectable() {
        let builtin = p("pg_catalog", "postgresql_fdw_validator");
        let d = ForeignDataWrapperDef { validator: builtin.clone(), ..f() };
        let mut out = String::new();
        let p1 = create_ok(&d);
        assert_eq!(sqls(&p1), ["CREATE FOREIGN DATA WRAPPER w VALIDATOR pg_catalog.postgresql_fdw_validator"]);
        out.push_str(&format!("# create\n{}\n", render(&p1)));
        // Kullanıcı doğrulayıcısından yerleşiğe geri dönüş (Destructive + not) ve yerleşikten çıkış.
        let l = loaded();
        let back = ForeignDataWrapperDef { validator: builtin, ..l.clone() };
        let p2 = alter_ok(&l, &back);
        assert_eq!(sqls(&p2), ["ALTER FOREIGN DATA WRAPPER w VALIDATOR pg_catalog.postgresql_fdw_validator"]);
        assert_eq!((p2.statements[0].risk, p2.statements[0].note.as_deref()), (Risk::Destructive, Some(VALIDATOR_NOTE)));
        out.push_str(&format!("# alter → yerleşik\n{}\n", render(&p2)));
        let p3 = alter_ok(&back, &l);
        assert_eq!(sqls(&p3), ["ALTER FOREIGN DATA WRAPPER w VALIDATOR public.pgt_v"]);
        out.push_str(&format!("# alter yerleşik → kullanıcı\n{}\n", render(&p3)));
        assert!(alter_ok(&back, &back).statements.is_empty());
        insta::assert_snapshot!(out);
    }

    #[test]
    fn alter_validation_and_read_only() {
        let l = loaded();
        assert_eq!(alter_err(&l, &ForeignDataWrapperDef { name: "a\nb".into(), ..l.clone() }), ["name"]);
        assert_eq!(alter_err(&l, &ForeignDataWrapperDef { handler: p("pg_toast", "h"), ..l.clone() }), ["handler.schema"]);
        assert_eq!(alter_err(&l, &ForeignDataWrapperDef { validator: p("information_schema", "v"), ..l.clone() }), ["validator.schema"]);
        assert_eq!(alter_err(&l, &ForeignDataWrapperDef { validator: p("s", ""), ..l.clone() }), ["validator.name"]);
        assert_eq!(alter_err(&l, &ForeignDataWrapperDef { owner: s(""), ..l.clone() }), ["owner"]);
        assert_eq!(alter_err(&l, &ForeignDataWrapperDef { comment: s("\0"), ..l.clone() }), ["comment"]);
        let leak = ForeignDataWrapperDef { options: vec![lopt("a", "1"), opt("password", MARKER)], ..l.clone() };
        assert_eq!(alter_err(&l, &leak), ["options[1].name"]);
        assert_eq!(alter_err(&ForeignDataWrapperDef { name: "".into(), ..l.clone() }, &l), ["old.name"]);
        // Salt okunur eski tanım: değişiklik `object`, değişiklik yoksa boş plan.
        let ro = ForeignDataWrapperDef { editable: false, unsupported: vec!["EXTENSION postgres_fdw (eklentiye ait)".into()], ..l };
        assert_eq!(alter_err(&ro, &ForeignDataWrapperDef { comment: s("x"), ..ro.clone() }), ["object"]);
        assert!(alter_ok(&ro, &ro).statements.is_empty());
        let e = bdrop(&o(&ro), false, &ctx()).unwrap_err();
        assert_eq!((e[0].path.as_str(), e[0].message.as_str()), ("object", READ_ONLY_MSG));
    }

    #[test]
    fn drop_risks() {
        let mut out = String::new();
        let p = bdrop(&o(&f()), false, &ctx()).unwrap();
        check_plan(&p);
        assert_eq!(p.risk(), Risk::Destructive);
        out.push_str(&render(&p));
        let p = bdrop(&o(&ForeignDataWrapperDef { name: "W x".into(), ..f() }), true, &ctx()).unwrap();
        check_plan(&p);
        assert_eq!(p.risk(), Risk::DataLoss);
        assert_eq!(p.statements[0].note.as_deref(), Some(CASCADE_NOTE));
        assert_eq!(p.warnings, [CASCADE_NOTE]);
        out.push_str(&render(&p));
        insta::assert_snapshot!(out);
        assert!(bdrop(&o(&ForeignDataWrapperDef { name: "".into(), ..f() }), false, &ctx()).is_err());
    }

    #[test]
    fn hostile_names_and_values_stay_single_statements() {
        let evil = ["x\"; DROP SCHEMA public; --", "a;b", "it's", "--", "/*", "$$"];
        for v in evil {
            let d = ForeignDataWrapperDef {
                name: v.into(),
                owner: s(v),
                handler: p(v, v),
                validator: p(v, v),
                options: vec![opt(v, "'); DROP TABLE t; --")],
                comment: s(v),
                ..f()
            };
            create_ok(&d);
            let renamed = ForeignDataWrapperDef { name: format!("{v}2"), handler: None, options: vec![opt("k", v)], ..d.clone() };
            alter_ok(&d, &renamed);
            check_plan(&bdrop(&o(&d), true, &ctx()).unwrap());
        }
        // Satır sonu yeni adda reddedilir; yüklü adda gevşek (yalnız `quote_ident`).
        assert_eq!(create_err(&ForeignDataWrapperDef { name: "a\nb".into(), ..f() })[0].0, "name");
        let nl = ForeignDataWrapperDef { name: "a\nb".into(), ..f() };
        alter_ok(&nl, &ForeignDataWrapperDef { name: "ab".into(), ..nl.clone() });
        check_plan(&bdrop(&o(&nl), false, &ctx()).unwrap());
    }
}
