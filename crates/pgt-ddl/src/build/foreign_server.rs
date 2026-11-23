//! Foreign server üreticisi (bir FDW altında; Plan 39a Karar 3–5, 9): CREATE (TYPE/VERSION, seçenekler, gizli parola,
//! yorum, sahip), ALTER (rename, VERSION, OPTIONS farkı, gizli parola, yorum, sahip), DROP.
//!
//! - **Kimlik ve bağlam:** `fdw` bağlamdan gelir; alter'da değişimi `fdw` alan hatasıdır. `server_type` yalnız create'te
//!   yazılır; alter'da değişimi `serverType` alan hatasıdır (yeniden kurma yok).
//! - **Gizli parola:** değer modele hiç girmez; yalnız niyet (`PasswordChange`). `set` → ayrı, `redacted` ifade
//!   `ALTER SERVER <q> OPTIONS (ADD|SET password ********)` (`ADD`/`SET` seçimi **eski** tanımın `password_set`'inden;
//!   create'te her zaman `ADD`), not `SECRET_NOTE`, plan uyarısı `SECRET_PLAINTEXT_WARNING`. Metin `password_forms`
//!   biçimlerinden biriyle birebir aynıdır (materializer yalnız eşleşen biçimi somutlaştırır). `clear` → gizli olmayan
//!   `OPTIONS (DROP password)`; `keep` hiçbir ifade üretmez. Gizli ifade yeniden adlandırmadan **sonra**, yeni adla.
//! - **Sıra (create):** CREATE SERVER → gizli parola → COMMENT → OWNER TO. **(alter):** RENAME → VERSION → OPTIONS →
//!   parola → COMMENT → OWNER TO. Hepsi transaction içinde ve Safe.
//! - **Drop:** Destructive; `CASCADE` DataLoss (+ not, uyarı). Salt okunur (`editable = false`) alter/drop `object`.

use super::fdw::{comment_stmt, has_comment, norm_comment};
use super::options::{SecretKeys, options_create_sql, options_diff_sql, options_equal, validate_old_option_names, validate_options, validate_written_options};
use super::routine::READ_ONLY_MSG;
use super::{BuildCtx, SECRET_NOTE, SECRET_PLAINTEXT_WARNING, check_ident, check_old_ident, check_text, err, stmt};
use crate::model::{FieldError, ForeignServerDef, PasswordChange};
use crate::plan::{Plan, Risk, Statement};
use crate::quote::{quote_ident, quote_literal};
use crate::secret::SecretSql;

pub const FDW_CHANGE_MSG: &str = "Server başka bir FDW'ye taşınamaz.";
pub const TYPE_CHANGE_MSG: &str = "Server türü değiştirilemez; yeniden oluşturun.";
pub const NO_PASSWORD_MSG: &str = "Tanımlı parola yok.";
pub const CREATE_CLEAR_MSG: &str = "Yeni nesnede parola kaldırılamaz.";
pub const CASCADE_NOTE: &str = "Bağlı user mapping ve foreign table'lar da silinir.";
const MAX_TEXT_BYTES: usize = 1024;
const TEXT_TOO_LONG_MSG: &str = "Değer en çok 1024 bayt olabilir.";

/// Gizli ifadenin biçimleri: [ADD, SET] (Karar 5/6); `name` isteğin yeni tanımındaki ad. Üretici `Redacted` hâlini
/// plana koyar; materializer aynı sıradaki `Value` biçimini çalıştırır.
pub(crate) fn password_forms(name: &str, v: SecretSql<'_>) -> [String; 2] {
    let q = quote_ident(name);
    ["ADD", "SET"].map(|op| v.embed(&format!("ALTER SERVER {q} OPTIONS ({op} password "), ")"))
}

/// Gizli parola ifadesi (`redacted`): `replace` → `SET` biçimi (eski tanımda parola var), aksi `ADD`.
fn password_stmt(name: &str, replace: bool) -> Statement {
    redacted_stmt(password_forms(name, SecretSql::Redacted), replace)
}

/// `[ADD, SET]` biçimlerinden (`Redacted` hâli) gizli ifade: `replace` → `SET`, aksi `ADD`. Safe, transaction içi, not
/// `SECRET_NOTE`. User mapping üreticisi de kullanır.
pub(super) fn redacted_stmt([add, set]: [String; 2], replace: bool) -> Statement {
    Statement {
        sql: if replace { set } else { add },
        risk: Risk::Safe,
        transactional: true,
        note: Some(SECRET_NOTE.into()),
        redacted: true,
    }
}

/// `TYPE`/`VERSION` metni: NUL yok, ≤ 1024 bayt (literal olarak yazılır).
fn check_short_text(path: &str, value: &str, e: &mut Vec<FieldError>) {
    let before = e.len();
    check_text(path, value, e);
    if e.len() == before && value.len() > MAX_TEXT_BYTES {
        e.push(err(path, TEXT_TOO_LONG_MSG));
    }
}

/// Oluşturma doğrulaması (tüm alanlar katı). `password = clear` oluşturmada anlamsızdır (alan hatası).
pub fn validate(_ctx: &BuildCtx, d: &ForeignServerDef) -> Vec<FieldError> {
    let mut e = vec![];
    check_ident("name", &d.name, &mut e);
    check_ident("fdw", &d.fdw, &mut e);
    if let Some(t) = &d.server_type {
        check_short_text("serverType", t, &mut e);
    }
    if let Some(v) = &d.version {
        check_short_text("version", v, &mut e);
    }
    if let Some(o) = &d.owner {
        check_ident("owner", o, &mut e);
    }
    validate_options("options", &d.options, SecretKeys::PasswordField, &mut e);
    if d.password == PasswordChange::Clear {
        e.push(err("password", CREATE_CLEAR_MSG));
    }
    if let Some(c) = &d.comment {
        check_text("comment", c, &mut e);
    }
    e
}

/// Gizli ifade varsa plan uyarısı `SECRET_PLAINTEXT_WARNING` (User mapping üreticisi de kullanır).
pub(super) fn plan(statements: Vec<Statement>) -> Plan {
    let warnings = if statements.iter().any(|s| s.redacted) { vec![SECRET_PLAINTEXT_WARNING.into()] } else { vec![] };
    Plan { statements, warnings }
}

/// Sıra: CREATE SERVER (+ TYPE, VERSION, FDW, OPTIONS), gizli `ADD password` (`set` ise), COMMENT (doluysa), OWNER TO.
pub fn create(ctx: &BuildCtx, d: &ForeignServerDef) -> Result<Plan, Vec<FieldError>> {
    let errs = validate(ctx, d);
    if !errs.is_empty() {
        return Err(errs);
    }
    let q = quote_ident(&d.name);
    let mut sql = format!("CREATE SERVER {q}");
    if let Some(t) = &d.server_type {
        sql.push_str(&format!(" TYPE {}", quote_literal(t)));
    }
    if let Some(v) = &d.version {
        sql.push_str(&format!(" VERSION {}", quote_literal(v)));
    }
    sql.push_str(&format!(" FOREIGN DATA WRAPPER {}", quote_ident(&d.fdw)));
    if let Some(o) = options_create_sql(&d.options) {
        sql.push(' ');
        sql.push_str(&o);
    }
    let mut statements = vec![stmt(sql, Risk::Safe, None)];
    if d.password == PasswordChange::Set {
        statements.push(password_stmt(&d.name, false));
    }
    if has_comment(&d.comment) {
        statements.push(comment_stmt("SERVER", &q, norm_comment(&d.comment)));
    }
    if let Some(o) = &d.owner {
        statements.push(stmt(format!("ALTER SERVER {q} OWNER TO {}", quote_ident(o)), Risk::Safe, None));
    }
    Ok(plan(statements))
}

/// Alter: eski yalnızca ad ve seçenek adları (gevşek); yeni yalnızca değişen/yazılan alanlar (katı); `fdw` ve
/// `server_type` eşit olmalı. Salt okunur eski tanımda her değişiklik `object` hatasıdır (değişiklik yoksa boş plan).
pub fn alter(_ctx: &BuildCtx, old: &ForeignServerDef, new: &ForeignServerDef) -> Result<Plan, Vec<FieldError>> {
    let mut e = vec![];
    check_old_ident("old.name", &old.name, &mut e);
    validate_old_option_names("old.options", &old.options, &mut e);
    if !e.is_empty() {
        return Err(e);
    }
    let name_changed = old.name != new.name;
    let fdw_changed = old.fdw != new.fdw;
    let type_changed = old.server_type != new.server_type;
    let version_changed = old.version != new.version;
    let options_changed = !options_equal(&old.options, &new.options);
    let password_changed = new.password != PasswordChange::Keep;
    let comment_changed = norm_comment(&old.comment) != norm_comment(&new.comment);
    let owner_changed = new.owner.is_some() && new.owner != old.owner;
    let changed = name_changed
        || fdw_changed
        || type_changed
        || version_changed
        || options_changed
        || password_changed
        || comment_changed
        || owner_changed;
    if !old.editable && changed {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    if fdw_changed {
        e.push(err("fdw", FDW_CHANGE_MSG));
    }
    if type_changed {
        e.push(err("serverType", TYPE_CHANGE_MSG));
    }
    if name_changed {
        check_ident("name", &new.name, &mut e);
    }
    if version_changed && let Some(v) = &new.version {
        check_short_text("version", v, &mut e);
    }
    validate_written_options("options", &old.options, &new.options, SecretKeys::PasswordField, &mut e);
    // `ADD`/`SET` ve `DROP` seçimi yalnız ESKİ tanımın (yükleyicinin) `password_set`'inden.
    if new.password == PasswordChange::Clear && !old.password_set {
        e.push(err("password", NO_PASSWORD_MSG));
    }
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
        statements.push(stmt(format!("ALTER SERVER {} RENAME TO {q}", quote_ident(&old.name)), Risk::Safe, None));
    }
    if version_changed {
        let v = new.version.as_deref().map_or_else(|| "NULL".to_string(), quote_literal);
        statements.push(stmt(format!("ALTER SERVER {q} VERSION {v}"), Risk::Safe, None));
    }
    if let Some(o) = options_diff_sql(&old.options, &new.options) {
        statements.push(stmt(format!("ALTER SERVER {q} {o}"), Risk::Safe, None));
    }
    match new.password {
        PasswordChange::Keep => {}
        PasswordChange::Set => statements.push(password_stmt(&new.name, old.password_set)),
        PasswordChange::Clear => statements.push(stmt(format!("ALTER SERVER {q} OPTIONS (DROP password)"), Risk::Safe, None)),
    }
    if comment_changed {
        statements.push(comment_stmt("SERVER", &q, norm_comment(&new.comment)));
    }
    if owner_changed && let Some(o) = &new.owner {
        statements.push(stmt(format!("ALTER SERVER {q} OWNER TO {}", quote_ident(o)), Risk::Safe, None));
    }
    Ok(plan(statements))
}

/// `DROP SERVER <q>`: Destructive; `cascade` → `… CASCADE` DataLoss (+ not, uyarı). Kimlik dağıtıcıda doğrulanır;
/// salt okunur silinemez.
pub fn drop(d: &ForeignServerDef, cascade: bool) -> Result<Plan, Vec<FieldError>> {
    if !d.editable {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    let sql = format!("DROP SERVER {}", quote_ident(&d.name));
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
    use crate::build::options::PASSWORD_FIELD_MSG;
    use crate::build::{alter as balter, assert_single_statements, create as bcreate, drop as bdrop, render, secret_forms};
    use crate::model::{GenericOption, ObjectDef};
    use crate::secret::Secret;

    const MARKER: &str = "pgt_gizli_parola_7f3";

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
    fn sv() -> ForeignServerDef {
        ForeignServerDef {
            name: "s".into(),
            fdw: "w".into(),
            server_type: None,
            version: None,
            owner: None,
            options: vec![],
            password: PasswordChange::Keep,
            password_set: false,
            comment: None,
            editable: true,
            unsupported: vec![],
        }
    }
    /// Yüklenmiş biçim: parola tanımlı (`password_set`), seçeneklerde `password` yok, niyet `keep`.
    fn loaded() -> ForeignServerDef {
        ForeignServerDef {
            server_type: s("pg"),
            version: s("16"),
            owner: s("o"),
            options: vec![lopt("host", "h"), lopt("port", "5432")],
            password_set: true,
            comment: s("c"),
            ..sv()
        }
    }
    fn o(d: &ForeignServerDef) -> ObjectDef {
        ObjectDef::ForeignServer(d.clone())
    }
    fn sqls(p: &Plan) -> Vec<&str> {
        p.statements.iter().map(|x| x.sql.as_str()).collect()
    }
    /// Her plan: tek ifadeler, transaction içi, Safe dışı risk yok, işaret dizgesi hiçbir biçimde yok; gizli ifade
    /// `secret_forms(yeni, Redacted)` biçimlerinden biriyle birebir aynı ve uyarı ancak gizli ifade varken.
    fn check_plan(p: &Plan, def: &ForeignServerDef) {
        assert_single_statements(p);
        assert!(p.statements.iter().all(|x| x.transactional));
        let dump = format!("{p:?} {p:#?} {}", render(p));
        assert!(!dump.contains(MARKER), "{dump}");
        let forms = secret_forms(&o(def), &ctx(), SecretSql::Redacted);
        let redacted: Vec<_> = p.statements.iter().filter(|x| x.redacted).collect();
        assert!(redacted.len() <= 1);
        for r in &redacted {
            assert!(forms.contains(&r.sql), "{}", r.sql);
            assert_eq!((r.risk, r.note.as_deref()), (Risk::Safe, Some(SECRET_NOTE)));
        }
        assert_eq!(p.warnings.contains(&SECRET_PLAINTEXT_WARNING.to_string()), !redacted.is_empty());
    }
    fn create_ok(d: &ForeignServerDef) -> Plan {
        let p = bcreate(&o(d), &ctx()).unwrap();
        check_plan(&p, d);
        p
    }
    fn create_err(d: &ForeignServerDef) -> Vec<(String, String)> {
        bcreate(&o(d), &ctx()).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect()
    }
    fn alter_ok(old: &ForeignServerDef, new: &ForeignServerDef) -> Plan {
        let p = balter(&o(old), &o(new), &ctx()).unwrap();
        check_plan(&p, new);
        p
    }
    fn alter_err(old: &ForeignServerDef, new: &ForeignServerDef) -> Vec<(String, String)> {
        balter(&o(old), &o(new), &ctx()).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect()
    }
    fn paths(e: &[(String, String)]) -> Vec<&str> {
        e.iter().map(|(p, _)| p.as_str()).collect()
    }

    #[test]
    fn create_variants() {
        let cases = [
            sv(),
            ForeignServerDef { server_type: s("it's"), version: s("it's"), ..sv() },
            ForeignServerDef { server_type: s(""), fdw: "Benim FDW".into(), ..sv() },
            ForeignServerDef { options: vec![opt("host", "localhost"), opt("dbname", "x'y")], ..sv() },
            ForeignServerDef { password: PasswordChange::Set, ..sv() },
            ForeignServerDef { password: PasswordChange::Set, comment: s("k"), owner: s("Bob"), ..loaded() },
        ];
        let mut out = String::new();
        for d in &cases {
            out.push_str(&render(&create_ok(d)));
            out.push('\n');
        }
        insta::assert_snapshot!(out);
        assert_eq!(sqls(&create_ok(&cases[1])), ["CREATE SERVER s TYPE 'it''s' VERSION 'it''s' FOREIGN DATA WRAPPER w"]);
        let p = create_ok(&cases[5]);
        assert_eq!(
            sqls(&p),
            [
                "CREATE SERVER s TYPE 'pg' VERSION '16' FOREIGN DATA WRAPPER w OPTIONS (host 'h', port '5432')",
                "ALTER SERVER s OPTIONS (ADD password ********)",
                "COMMENT ON SERVER s IS 'k'",
                "ALTER SERVER s OWNER TO \"Bob\"",
            ]
        );
        let st = &p.statements[1];
        assert!(st.redacted && st.transactional && st.risk == Risk::Safe);
        assert_eq!(st.note.as_deref(), Some(SECRET_NOTE));
        assert_eq!(p.warnings, [SECRET_PLAINTEXT_WARNING]);
        // `create` üzerinde `password_set` (salt okunur, yükleyici alanı) etkisizdir: her zaman ADD.
        assert!(sqls(&create_ok(&cases[5]))[1].contains("(ADD password"));
        assert!(create_ok(&sv()).warnings.is_empty());
    }

    #[test]
    fn create_validation() {
        let e = create_err(&ForeignServerDef { password: PasswordChange::Clear, ..sv() });
        assert_eq!(e, vec![("password".to_string(), CREATE_CLEAR_MSG.to_string())]);
        for key in ["password", "PASSWORD", "sslpassword"] {
            let e = create_err(&ForeignServerDef { options: vec![opt("host", "h"), opt(key, MARKER)], ..sv() });
            assert_eq!(e, vec![("options[1].name".to_string(), PASSWORD_FIELD_MSG.to_string())], "{key}");
            assert!(!format!("{e:?}").contains(MARKER));
        }
        assert_eq!(paths(&create_err(&ForeignServerDef { name: "".into(), fdw: "".into(), ..sv() })), ["name", "fdw"]);
        let long = "v".repeat(MAX_TEXT_BYTES + 1);
        let e = create_err(&ForeignServerDef { server_type: Some(long.clone()), version: s("a\0"), ..sv() });
        assert_eq!(paths(&e), ["serverType", "version"]);
        assert!(create_ok(&ForeignServerDef { version: Some("v".repeat(MAX_TEXT_BYTES)), ..sv() }).statements.len() == 1);
        assert_eq!(paths(&create_err(&ForeignServerDef { owner: s("a\nb"), comment: s("\0"), ..sv() })), ["owner", "comment"]);
    }

    #[test]
    fn alter_steps() {
        let l = loaded();
        let unset = ForeignServerDef { password_set: false, ..l.clone() };
        let mut out = String::new();
        let cases: Vec<(&str, ForeignServerDef, ForeignServerDef)> = vec![
            ("yalnız ad", l.clone(), ForeignServerDef { name: "s2".into(), ..l.clone() }),
            ("parola set (tanımlı)", l.clone(), ForeignServerDef { password: PasswordChange::Set, ..l.clone() }),
            ("parola set (tanımsız)", unset.clone(), ForeignServerDef { password: PasswordChange::Set, ..unset.clone() }),
            ("parola clear", l.clone(), ForeignServerDef { password: PasswordChange::Clear, ..l.clone() }),
            (
                "ad + parola",
                l.clone(),
                ForeignServerDef { name: "Yeni Ad".into(), password: PasswordChange::Set, ..l.clone() },
            ),
            ("sürüm kaldır", l.clone(), ForeignServerDef { version: None, ..l.clone() }),
            ("sürüm değiş", l.clone(), ForeignServerDef { version: s("17'beta"), ..l.clone() }),
            (
                "seçenek",
                l.clone(),
                ForeignServerDef { options: vec![lopt("port", "6543"), opt("dbname", "app")], ..l.clone() },
            ),
            ("yorum sil", l.clone(), ForeignServerDef { comment: None, ..l.clone() }),
            ("sahip", l.clone(), ForeignServerDef { owner: s("o2"), ..l.clone() }),
            (
                "hepsi",
                l.clone(),
                ForeignServerDef {
                    name: "s2".into(),
                    version: s("17"),
                    owner: s("o2"),
                    options: vec![opt("host", "h2")],
                    password: PasswordChange::Set,
                    comment: s("yeni"),
                    ..l.clone()
                },
            ),
        ];
        for (label, old, new) in &cases {
            out.push_str(&format!("# {label}\n{}\n", render(&alter_ok(old, new))));
        }
        insta::assert_snapshot!(out);

        assert_eq!(sqls(&alter_ok(&cases[0].1, &cases[0].2)), ["ALTER SERVER s RENAME TO s2"]);
        assert_eq!(sqls(&alter_ok(&cases[1].1, &cases[1].2)), ["ALTER SERVER s OPTIONS (SET password ********)"]);
        assert_eq!(sqls(&alter_ok(&cases[2].1, &cases[2].2)), ["ALTER SERVER s OPTIONS (ADD password ********)"]);
        let p = alter_ok(&cases[3].1, &cases[3].2);
        assert_eq!(sqls(&p), ["ALTER SERVER s OPTIONS (DROP password)"]);
        assert!(!p.statements[0].redacted && p.warnings.is_empty());
        // Gizli ifade RENAME'den sonra, yeni adla.
        assert_eq!(
            sqls(&alter_ok(&cases[4].1, &cases[4].2)),
            ["ALTER SERVER s RENAME TO \"Yeni Ad\"", "ALTER SERVER \"Yeni Ad\" OPTIONS (SET password ********)"]
        );
        assert_eq!(sqls(&alter_ok(&cases[5].1, &cases[5].2)), ["ALTER SERVER s VERSION NULL"]);
        assert_eq!(sqls(&alter_ok(&cases[6].1, &cases[6].2)), ["ALTER SERVER s VERSION '17''beta'"]);
        assert_eq!(
            sqls(&alter_ok(&cases[7].1, &cases[7].2)),
            ["ALTER SERVER s OPTIONS (ADD dbname 'app', SET port '6543', DROP host)"]
        );
        let p = alter_ok(&cases[10].1, &cases[10].2);
        assert_eq!(
            sqls(&p),
            [
                "ALTER SERVER s RENAME TO s2",
                "ALTER SERVER s2 VERSION '17'",
                "ALTER SERVER s2 OPTIONS (SET host 'h2', DROP port)",
                "ALTER SERVER s2 OPTIONS (SET password ********)",
                "COMMENT ON SERVER s2 IS 'yeni'",
                "ALTER SERVER s2 OWNER TO o2",
            ]
        );
        assert_eq!(p.risk(), Risk::Safe);
    }

    #[test]
    fn alter_noop_and_fixed_point() {
        let l = loaded();
        // Parolalı server: `alter(loaded, loaded)` boş plan (`keep` hiçbir ifade üretmez, `password_set` yazılmaz).
        let p = alter_ok(&l, &l);
        assert!(p.statements.is_empty() && p.warnings.is_empty());
        assert!(alter_ok(&sv(), &sv()).statements.is_empty());
        // Yükleyici `password`'ü seçeneklerden ayıklamayı unutsa bile: boş plan, sessiz `DROP password` yok.
        let leaked = ForeignServerDef { options: vec![lopt("host", "h"), lopt("password", MARKER)], ..l.clone() };
        assert!(alter_ok(&leaked, &leaked).statements.is_empty());
        let removed = ForeignServerDef { options: vec![lopt("host", "h")], ..leaked.clone() };
        assert!(alter_ok(&leaked, &removed).statements.is_empty());
        assert_eq!(
            sqls(&alter_ok(&leaked, &ForeignServerDef { comment: s("k"), ..leaked.clone() })),
            ["COMMENT ON SERVER s IS 'k'"]
        );
        // Seçenek sırası ve sahip `None` fark değildir.
        let n = ForeignServerDef { options: vec![opt("port", "5432"), opt("host", "h")], owner: None, ..l.clone() };
        assert!(alter_ok(&l, &n).statements.is_empty());
        // Yalnız yorum düzenlemesi: yüklü uzun/alışılmadık değerler doğrulanmaz.
        let odd = ForeignServerDef {
            version: Some("v".repeat(MAX_TEXT_BYTES + 5)),
            options: vec![lopt(&"n".repeat(70), &"x".repeat(9000))],
            ..l.clone()
        };
        assert_eq!(sqls(&alter_ok(&odd, &ForeignServerDef { comment: s("k"), ..odd.clone() })), ["COMMENT ON SERVER s IS 'k'"]);
    }

    #[test]
    fn alter_validation_and_read_only() {
        let l = loaded();
        let unset = ForeignServerDef { password_set: false, ..l.clone() };
        assert_eq!(
            alter_err(&unset, &ForeignServerDef { password: PasswordChange::Clear, ..unset.clone() }),
            vec![("password".to_string(), NO_PASSWORD_MSG.to_string())]
        );
        // `password_set` yalnız ESKİ tanımdan okunur: yeni tanımdaki değer etkisiz.
        let p = alter_ok(&unset, &ForeignServerDef { password: PasswordChange::Set, password_set: true, ..unset.clone() });
        assert!(sqls(&p)[0].contains("(ADD password"));
        assert!(alter_err(&unset, &ForeignServerDef { password: PasswordChange::Clear, password_set: true, ..unset.clone() })
            .iter()
            .any(|(p, _)| p == "password"));
        assert_eq!(
            alter_err(&l, &ForeignServerDef { server_type: s("x"), ..l.clone() }),
            vec![("serverType".to_string(), TYPE_CHANGE_MSG.to_string())]
        );
        assert_eq!(paths(&alter_err(&l, &ForeignServerDef { server_type: None, ..l.clone() })), ["serverType"]);
        assert_eq!(
            alter_err(&l, &ForeignServerDef { fdw: "w2".into(), ..l.clone() }),
            vec![("fdw".to_string(), FDW_CHANGE_MSG.to_string())]
        );
        assert_eq!(paths(&alter_err(&l, &ForeignServerDef { name: "a\nb".into(), ..l.clone() })), ["name"]);
        assert_eq!(paths(&alter_err(&l, &ForeignServerDef { version: s("\0"), ..l.clone() })), ["version"]);
        let e = alter_err(&l, &ForeignServerDef { options: vec![lopt("host", "h"), opt("password", MARKER)], ..l.clone() });
        assert_eq!(e, vec![("options[1].name".to_string(), PASSWORD_FIELD_MSG.to_string())]);
        assert!(!format!("{e:?}").contains(MARKER));
        assert_eq!(paths(&alter_err(&ForeignServerDef { name: "".into(), ..l.clone() }, &l)), ["old.name"]);
        // Salt okunur eski tanım: değişiklik (parola niyeti dahil) `object`; değişiklik yoksa boş plan.
        let ro = ForeignServerDef { editable: false, unsupported: vec!["EXTENSION e (eklentiye ait)".into()], ..l };
        for new in [ForeignServerDef { comment: s("x"), ..ro.clone() }, ForeignServerDef { password: PasswordChange::Set, ..ro.clone() }] {
            assert_eq!(alter_err(&ro, &new), vec![("object".to_string(), READ_ONLY_MSG.to_string())]);
        }
        assert!(alter_ok(&ro, &ro).statements.is_empty());
        assert_eq!(paths(&bdrop(&o(&ro), true, &ctx()).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect::<Vec<_>>()), ["object"]);
    }

    #[test]
    fn drop_risks() {
        let mut out = String::new();
        let p = bdrop(&o(&sv()), false, &ctx()).unwrap();
        check_plan(&p, &sv());
        assert_eq!(p.risk(), Risk::Destructive);
        out.push_str(&render(&p));
        let d = ForeignServerDef { name: "S x".into(), ..sv() };
        let p = bdrop(&o(&d), true, &ctx()).unwrap();
        assert_single_statements(&p);
        assert_eq!(p.risk(), Risk::DataLoss);
        assert_eq!(p.statements[0].note.as_deref(), Some(CASCADE_NOTE));
        assert_eq!(p.warnings, [CASCADE_NOTE]);
        out.push_str(&render(&p));
        insta::assert_snapshot!(out);
    }

    #[test]
    fn secret_forms_match_plan_and_quote_value() {
        let d = ForeignServerDef { name: "Yeni \"Ad\"".into(), password: PasswordChange::Set, ..sv() };
        let red = secret_forms(&o(&d), &ctx(), SecretSql::Redacted);
        assert_eq!(
            red,
            [
                "ALTER SERVER \"Yeni \"\"Ad\"\"\" OPTIONS (ADD password ********)",
                "ALTER SERVER \"Yeni \"\"Ad\"\"\" OPTIONS (SET password ********)",
            ]
        );
        // Plandaki gizli ifade biçimlerden biriyle birebir aynı (create → ADD; parolalı alter → SET).
        let p = create_ok(&d);
        assert_eq!(p.statements.iter().filter(|x| x.redacted).map(|x| &x.sql).collect::<Vec<_>>(), [&red[0]]);
        let old = ForeignServerDef { password: PasswordChange::Keep, password_set: true, ..d.clone() };
        let p = alter_ok(&old, &d);
        assert_eq!(sqls(&p), [red[1].as_str()]);
        // `Value` biçiminde değer tırnaklı literal (E'' kaçışı dahil); sıra `Redacted` ile aynı.
        let secret = Secret::new(&format!("{MARKER}'\\"));
        let val = secret_forms(&o(&d), &ctx(), SecretSql::Value(&secret));
        assert_eq!(val.len(), red.len());
        assert_eq!(val[0], format!("ALTER SERVER \"Yeni \"\"Ad\"\"\" OPTIONS (ADD password E'{MARKER}''\\\\')"));
        assert!(val[1].starts_with("ALTER SERVER \"Yeni \"\"Ad\"\"\" OPTIONS (SET password E'") && val[1].contains(MARKER));
        // Biçim adı isteğin yeni tanımından gelir; `password_forms` doğrudan da aynı.
        assert_eq!(password_forms(&d.name, SecretSql::Redacted).to_vec(), red);
        // Planın Debug çıktısında değer yok (değer modele/üreticiye hiç ulaşmaz).
        assert!(!format!("{p:?}").contains(MARKER));
    }

    #[test]
    fn hostile_names_and_values_stay_single_statements() {
        let evil = ["x\"; DROP SCHEMA public; --", "a;b", "it's", "--", "/*", "$$"];
        for v in evil {
            let d = ForeignServerDef {
                name: v.into(),
                fdw: v.into(),
                server_type: s(v),
                version: s("'); DROP TABLE t; --"),
                owner: s(v),
                options: vec![opt(v, "'); DROP TABLE t; --")],
                password: PasswordChange::Set,
                comment: s(v),
                ..sv()
            };
            create_ok(&d);
            let loaded = ForeignServerDef { password: PasswordChange::Keep, password_set: true, ..d.clone() };
            let renamed = ForeignServerDef {
                name: format!("{v}2"),
                version: s(v),
                options: vec![opt("k", v)],
                password: PasswordChange::Set,
                ..loaded.clone()
            };
            alter_ok(&loaded, &renamed);
            alter_ok(&loaded, &ForeignServerDef { password: PasswordChange::Clear, ..loaded.clone() });
            assert_single_statements(&bdrop(&o(&d), true, &ctx()).unwrap());
        }
        assert_eq!(paths(&create_err(&ForeignServerDef { name: "a\nb".into(), ..sv() })), ["name"]);
    }
}
