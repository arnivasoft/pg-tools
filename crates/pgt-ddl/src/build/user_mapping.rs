//! User mapping üreticisi (bir server altında; Plan 39a Karar 3–5, 10): CREATE (seçenekler, gizli parola), ALTER
//! (OPTIONS farkı, gizli parola), DROP. Adı, sahibi ve yorumu yoktur (PG'de `COMMENT ON USER MAPPING` yok).
//!
//! - **Kimlik ve bağlam:** `server` bağlamdan gelir, `role` `None` = `PUBLIC`; alter'da ikisinin değişimi de alan
//!   hatasıdır (yeniden kurma yok). `public` adlı rol reddedilir (PUBLIC için rol boş bırakılır).
//! - **Gizli parola:** server üreticisiyle aynı kalıp (`foreign_server::redacted_stmt`): `set` → ayrı, `redacted` ifade
//!   `ALTER USER MAPPING FOR <rol> SERVER <q> OPTIONS (ADD|SET password ********)` (`ADD`/`SET` seçimi **eski**
//!   tanımın `password_set`'inden; create'te her zaman `ADD`); `clear` → gizli olmayan `OPTIONS (DROP password)`;
//!   `keep` hiçbir ifade üretmez. Metin `password_forms` biçimlerinden biriyle birebir aynıdır.
//! - **Sıra (create):** CREATE USER MAPPING → gizli parola. **(alter):** OPTIONS → parola. Hepsi transaction içinde, Safe.
//! - **Drop:** Destructive; CASCADE yoktur (dağıtıcı `cascade` alan hatası verir). Salt okunur (`editable = false`, ör.
//!   seçenekleri okunamayan eşleme) alter/drop `object`.

use super::foreign_server::{CREATE_CLEAR_MSG, NO_PASSWORD_MSG, plan, redacted_stmt};
use super::options::{SecretKeys, options_create_sql, options_diff_sql, options_equal, validate_old_option_names, validate_options, validate_written_options};
use super::routine::READ_ONLY_MSG;
use super::{BuildCtx, check_ident, check_old_ident, err, stmt};
use crate::model::{FieldError, PasswordChange, UserMappingDef};
use crate::plan::{Plan, Risk, Statement};
use crate::quote::quote_ident;
use crate::secret::SecretSql;

pub const PUBLIC_ROLE_MSG: &str = "PUBLIC için rolü boş bırakın.";
pub const NONE_ROLE_MSG: &str = "none ayrılmış bir addır; rol olarak kullanılamaz.";
pub const ROLE_CHANGE_MSG: &str = "Eşlemenin rolü değiştirilemez.";
pub const SERVER_CHANGE_MSG: &str = "Eşleme başka bir server'a taşınamaz.";
pub const CASCADE_MSG: &str = "User mapping silmede CASCADE yoktur.";

/// `FOR` hedefi: `None` → `PUBLIC`, aksi tırnaklı rol adı (`public` adı doğrulamada reddedilir).
fn for_sql(role: Option<&str>) -> String {
    role.map_or_else(|| "PUBLIC".to_string(), quote_ident)
}

/// Eşlemenin ifade öneki: `FOR <rol> SERVER <q>`.
fn target(server: &str, role: Option<&str>) -> String {
    format!("FOR {} SERVER {}", for_sql(role), quote_ident(server))
}

/// Gizli ifadenin biçimleri: [ADD, SET] (Karar 5/6); kimlik isteğin yeni tanımındaki server + rol. Üretici `Redacted`
/// hâlini plana koyar; materializer aynı sıradaki `Value` biçimini çalıştırır.
pub(crate) fn password_forms(server: &str, role: Option<&str>, v: SecretSql<'_>) -> [String; 2] {
    let t = target(server, role);
    ["ADD", "SET"].map(|op| v.embed(&format!("ALTER USER MAPPING {t} OPTIONS ({op} password "), ")"))
}

fn password_stmt(d: &UserMappingDef, replace: bool) -> Statement {
    redacted_stmt(password_forms(&d.server, d.role.as_deref(), SecretSql::Redacted), replace)
}

/// Rol adı: `check_ident` + `public` reddi (PG `FOR public`/`FOR "public"` ikisini de PUBLIC okur) + `none` reddi
/// (PG `RoleSpec`'te ayrılmış ad; tırnaklı da olsa reddedilir).
fn check_role(role: &str, e: &mut Vec<FieldError>) {
    let before = e.len();
    check_ident("role", role, e);
    if e.len() == before && role == "public" {
        e.push(err("role", PUBLIC_ROLE_MSG));
    } else if e.len() == before && role == "none" {
        e.push(err("role", NONE_ROLE_MSG));
    }
}

/// Oluşturma doğrulaması (tüm alanlar katı). `password = clear` oluşturmada anlamsızdır (alan hatası).
pub fn validate(_ctx: &BuildCtx, d: &UserMappingDef) -> Vec<FieldError> {
    let mut e = vec![];
    check_ident("server", &d.server, &mut e);
    if let Some(r) = &d.role {
        check_role(r, &mut e);
    }
    validate_options("options", &d.options, SecretKeys::PasswordField, &mut e);
    if d.password == PasswordChange::Clear {
        e.push(err("password", CREATE_CLEAR_MSG));
    }
    e
}

/// Sıra: CREATE USER MAPPING (+ OPTIONS), gizli `ADD password` (`set` ise).
pub fn create(ctx: &BuildCtx, d: &UserMappingDef) -> Result<Plan, Vec<FieldError>> {
    let errs = validate(ctx, d);
    if !errs.is_empty() {
        return Err(errs);
    }
    let mut sql = format!("CREATE USER MAPPING {}", target(&d.server, d.role.as_deref()));
    if let Some(o) = options_create_sql(&d.options) {
        sql.push(' ');
        sql.push_str(&o);
    }
    let mut statements = vec![stmt(sql, Risk::Safe, None)];
    if d.password == PasswordChange::Set {
        statements.push(password_stmt(d, false));
    }
    Ok(plan(statements))
}

/// Alter: eski yalnızca server/rol ve seçenek adları (gevşek); yeni yalnızca yazılan seçenekler (katı); server ve rol
/// eşit olmalı. Salt okunur eski tanımda her değişiklik `object` hatasıdır (değişiklik yoksa boş plan).
pub fn alter(_ctx: &BuildCtx, old: &UserMappingDef, new: &UserMappingDef) -> Result<Plan, Vec<FieldError>> {
    let mut e = vec![];
    check_old_ident("old.server", &old.server, &mut e);
    if let Some(r) = &old.role {
        check_old_ident("old.role", r, &mut e);
    }
    validate_old_option_names("old.options", &old.options, &mut e);
    if !e.is_empty() {
        return Err(e);
    }
    let server_changed = old.server != new.server;
    let role_changed = old.role != new.role;
    let options_changed = !options_equal(&old.options, &new.options);
    let password_changed = new.password != PasswordChange::Keep;
    if !old.editable && (server_changed || role_changed || options_changed || password_changed) {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    if server_changed {
        e.push(err("server", SERVER_CHANGE_MSG));
    }
    if role_changed {
        e.push(err("role", ROLE_CHANGE_MSG));
    }
    validate_written_options("options", &old.options, &new.options, SecretKeys::PasswordField, &mut e);
    // `ADD`/`SET` ve `DROP` seçimi yalnız ESKİ tanımın (yükleyicinin) `password_set`'inden.
    if new.password == PasswordChange::Clear && !old.password_set {
        e.push(err("password", NO_PASSWORD_MSG));
    }
    if !e.is_empty() {
        return Err(e);
    }

    let t = target(&new.server, new.role.as_deref());
    let mut statements = vec![];
    if let Some(o) = options_diff_sql(&old.options, &new.options) {
        statements.push(stmt(format!("ALTER USER MAPPING {t} {o}"), Risk::Safe, None));
    }
    match new.password {
        PasswordChange::Keep => {}
        PasswordChange::Set => statements.push(password_stmt(new, old.password_set)),
        PasswordChange::Clear => {
            statements.push(stmt(format!("ALTER USER MAPPING {t} OPTIONS (DROP password)"), Risk::Safe, None))
        }
    }
    Ok(plan(statements))
}

/// `DROP USER MAPPING FOR … SERVER …`: Destructive. CASCADE reddi ve kimlik doğrulaması dağıtıcıda; salt okunur
/// silinemez.
pub fn drop(d: &UserMappingDef) -> Result<Plan, Vec<FieldError>> {
    if !d.editable {
        return Err(vec![err("object", READ_ONLY_MSG)]);
    }
    let sql = format!("DROP USER MAPPING {}", target(&d.server, d.role.as_deref()));
    Ok(Plan { statements: vec![stmt(sql, Risk::Destructive, None)], warnings: vec![] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::options::{EQUALS_IN_NAME_MSG, PASSWORD_FIELD_MSG};
    use crate::build::{
        SECRET_NOTE, SECRET_PLAINTEXT_WARNING, alter as balter, assert_single_statements, create as bcreate, drop as bdrop,
        render, secret_forms,
    };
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
    fn um() -> UserMappingDef {
        UserMappingDef {
            server: "srv".into(),
            role: None,
            options: vec![],
            password: PasswordChange::Keep,
            password_set: false,
            editable: true,
            unsupported: vec![],
        }
    }
    /// Yüklenmiş biçim: adlı rol, `user` seçeneği, parola tanımlı (`password_set`), niyet `keep`.
    fn loaded() -> UserMappingDef {
        UserMappingDef { role: s("app"), options: vec![lopt("user", "u")], password_set: true, ..um() }
    }
    fn o(d: &UserMappingDef) -> ObjectDef {
        ObjectDef::UserMapping(d.clone())
    }
    fn sqls(p: &Plan) -> Vec<&str> {
        p.statements.iter().map(|x| x.sql.as_str()).collect()
    }
    /// Her plan: tek ifadeler, transaction içi, işaret dizgesi hiçbir biçimde yok; gizli ifade `secret_forms(yeni,
    /// Redacted)` biçimlerinden biriyle birebir aynı ve uyarı ancak gizli ifade varken.
    fn check_plan(p: &Plan, def: &UserMappingDef) {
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
    fn create_ok(d: &UserMappingDef) -> Plan {
        let p = bcreate(&o(d), &ctx()).unwrap();
        check_plan(&p, d);
        p
    }
    fn create_err(d: &UserMappingDef) -> Vec<(String, String)> {
        bcreate(&o(d), &ctx()).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect()
    }
    fn alter_ok(old: &UserMappingDef, new: &UserMappingDef) -> Plan {
        let p = balter(&o(old), &o(new), &ctx()).unwrap();
        check_plan(&p, new);
        p
    }
    fn alter_err(old: &UserMappingDef, new: &UserMappingDef) -> Vec<(String, String)> {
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
        let cases = [
            um(),
            UserMappingDef { role: s("Ünï"), ..um() },
            UserMappingDef { role: s("app"), options: vec![opt("user", "u")], password: PasswordChange::Set, ..um() },
            UserMappingDef { server: "Benim Srv".into(), options: vec![opt("user", "it's")], ..um() },
            UserMappingDef { password: PasswordChange::Set, ..um() },
        ];
        let mut out = String::new();
        for d in &cases {
            out.push_str(&render(&create_ok(d)));
            out.push('\n');
        }
        insta::assert_snapshot!(out);
        assert_eq!(sqls(&create_ok(&cases[0])), ["CREATE USER MAPPING FOR PUBLIC SERVER srv"]);
        assert_eq!(sqls(&create_ok(&cases[1])), ["CREATE USER MAPPING FOR \"Ünï\" SERVER srv"]);
        let p = create_ok(&cases[2]);
        assert_eq!(
            sqls(&p),
            [
                "CREATE USER MAPPING FOR app SERVER srv OPTIONS (\"user\" 'u')",
                "ALTER USER MAPPING FOR app SERVER srv OPTIONS (ADD password ********)",
            ]
        );
        let st = &p.statements[1];
        assert!(st.redacted && st.transactional && st.risk == Risk::Safe);
        assert_eq!(p.warnings, [SECRET_PLAINTEXT_WARNING]);
        assert_eq!(p.risk(), Risk::Safe);
        // `password_set` (salt okunur) create'te etkisiz: her zaman ADD.
        let p = create_ok(&UserMappingDef { password: PasswordChange::Set, ..loaded() });
        assert!(sqls(&p)[1].contains("(ADD password"));
        assert!(create_ok(&um()).warnings.is_empty());
    }

    #[test]
    fn create_validation() {
        assert_eq!(create_err(&UserMappingDef { role: s("public"), ..um() }), one("role", PUBLIC_ROLE_MSG));
        assert_eq!(create_err(&UserMappingDef { role: s("none"), ..um() }), one("role", NONE_ROLE_MSG));
        assert_eq!(sqls(&create_ok(&UserMappingDef { role: s("None"), ..um() })), ["CREATE USER MAPPING FOR \"None\" SERVER srv"]);
        // Büyük harfli tırnaklı ad ayrı bir roldür.
        assert_eq!(sqls(&create_ok(&UserMappingDef { role: s("Public"), ..um() })), ["CREATE USER MAPPING FOR \"Public\" SERVER srv"]);
        for key in ["password", "PASSWORD", "sslpassword"] {
            let e = create_err(&UserMappingDef { options: vec![opt("user", "u"), opt(key, MARKER)], ..um() });
            assert_eq!(e, one("options[1].name", PASSWORD_FIELD_MSG), "{key}");
            assert!(!format!("{e:?}").contains(MARKER));
        }
        // Adında `=` olan seçenek gizli anahtar kuralını atlatamaz (`password=x` PG'de `password` olarak okunurdu).
        let e = create_err(&UserMappingDef { options: vec![opt("user", "u"), opt("password=x", MARKER)], ..um() });
        assert_eq!(e, one("options[1].name", EQUALS_IN_NAME_MSG));
        assert!(!format!("{e:?}").contains(MARKER));
        let e = alter_err(&loaded(), &UserMappingDef { options: vec![lopt("user", "u"), opt("password=x", MARKER)], ..loaded() });
        assert_eq!(e, one("options[1].name", EQUALS_IN_NAME_MSG));
        assert_eq!(create_err(&UserMappingDef { password: PasswordChange::Clear, ..um() }), one("password", CREATE_CLEAR_MSG));
        assert_eq!(paths(&create_err(&UserMappingDef { server: "".into(), role: s("a\nb"), ..um() })), ["server", "role"]);
        assert_eq!(paths(&create_err(&UserMappingDef { options: vec![opt("a", "1"), opt("a", "2")], ..um() })), ["options[1].name"]);
    }

    #[test]
    fn alter_steps() {
        let l = loaded();
        let unset = UserMappingDef { password_set: false, ..l.clone() };
        let public = UserMappingDef { role: None, ..l.clone() };
        let cases: Vec<(&str, UserMappingDef, UserMappingDef)> = vec![
            ("seçenek", l.clone(), UserMappingDef { options: vec![lopt("user", "u2"), opt("opt", "x")], ..l.clone() }),
            ("parola set (tanımlı)", l.clone(), UserMappingDef { password: PasswordChange::Set, ..l.clone() }),
            ("parola set (tanımsız)", unset.clone(), UserMappingDef { password: PasswordChange::Set, ..unset.clone() }),
            ("parola clear", l.clone(), UserMappingDef { password: PasswordChange::Clear, ..l.clone() }),
            ("PUBLIC seçenek + parola", public.clone(), UserMappingDef { options: vec![], password: PasswordChange::Set, ..public.clone() }),
        ];
        let mut out = String::new();
        for (label, old, new) in &cases {
            out.push_str(&format!("# {label}\n{}\n", render(&alter_ok(old, new))));
        }
        insta::assert_snapshot!(out);
        assert_eq!(
            sqls(&alter_ok(&cases[0].1, &cases[0].2)),
            ["ALTER USER MAPPING FOR app SERVER srv OPTIONS (ADD opt 'x', SET \"user\" 'u2')"]
        );
        assert_eq!(sqls(&alter_ok(&cases[1].1, &cases[1].2)), ["ALTER USER MAPPING FOR app SERVER srv OPTIONS (SET password ********)"]);
        assert_eq!(sqls(&alter_ok(&cases[2].1, &cases[2].2)), ["ALTER USER MAPPING FOR app SERVER srv OPTIONS (ADD password ********)"]);
        let p = alter_ok(&cases[3].1, &cases[3].2);
        assert_eq!(sqls(&p), ["ALTER USER MAPPING FOR app SERVER srv OPTIONS (DROP password)"]);
        assert!(!p.statements[0].redacted && p.warnings.is_empty());
        assert_eq!(
            sqls(&alter_ok(&cases[4].1, &cases[4].2)),
            [
                "ALTER USER MAPPING FOR PUBLIC SERVER srv OPTIONS (DROP \"user\")",
                "ALTER USER MAPPING FOR PUBLIC SERVER srv OPTIONS (SET password ********)",
            ]
        );
    }

    #[test]
    fn alter_noop_validation_and_read_only() {
        let l = loaded();
        let p = alter_ok(&l, &l);
        assert!(p.statements.is_empty() && p.warnings.is_empty());
        assert!(alter_ok(&um(), &um()).statements.is_empty());
        // Seçenek sırası fark değildir; sızmış gizli anahtar sessiz DROP üretmez.
        let leaked = UserMappingDef { options: vec![lopt("user", "u"), lopt("password", MARKER)], ..l.clone() };
        assert!(alter_ok(&leaked, &UserMappingDef { options: vec![lopt("user", "u")], ..leaked.clone() }).statements.is_empty());

        let unset = UserMappingDef { password_set: false, ..l.clone() };
        assert_eq!(alter_err(&unset, &UserMappingDef { password: PasswordChange::Clear, ..unset.clone() }), one("password", NO_PASSWORD_MSG));
        // `password_set` yalnız ESKİ tanımdan.
        let p = alter_ok(&unset, &UserMappingDef { password: PasswordChange::Set, password_set: true, ..unset.clone() });
        assert!(sqls(&p)[0].contains("(ADD password"));
        assert_eq!(alter_err(&l, &UserMappingDef { role: s("other"), ..l.clone() }), one("role", ROLE_CHANGE_MSG));
        assert_eq!(alter_err(&l, &UserMappingDef { role: None, ..l.clone() }), one("role", ROLE_CHANGE_MSG));
        assert_eq!(alter_err(&l, &UserMappingDef { server: "s2".into(), ..l.clone() }), one("server", SERVER_CHANGE_MSG));
        let e = alter_err(&l, &UserMappingDef { options: vec![lopt("user", "u"), opt("password", MARKER)], ..l.clone() });
        assert_eq!(e, one("options[1].name", PASSWORD_FIELD_MSG));
        assert!(!format!("{e:?}").contains(MARKER));
        assert_eq!(paths(&alter_err(&UserMappingDef { server: "".into(), ..l.clone() }, &l)), ["old.server"]);

        // Seçenekleri okunamayan eşleme: değişiklik (parola niyeti dahil) `object`; değişiklik yoksa boş plan.
        let ro = UserMappingDef {
            options: vec![],
            password_set: false,
            editable: false,
            unsupported: vec!["seçenekler okunamadı (yetki)".into()],
            ..l
        };
        for new in [
            UserMappingDef { options: vec![opt("user", "x")], ..ro.clone() },
            UserMappingDef { password: PasswordChange::Set, ..ro.clone() },
        ] {
            assert_eq!(alter_err(&ro, &new), one("object", READ_ONLY_MSG));
        }
        assert!(alter_ok(&ro, &ro).statements.is_empty());
        let e: Vec<_> = bdrop(&o(&ro), false, &ctx()).unwrap_err().into_iter().map(|e| e.path).collect();
        assert_eq!(e, ["object"]);
    }

    #[test]
    fn drop_risks() {
        let mut out = String::new();
        for d in [um(), loaded(), UserMappingDef { role: s("Ünï"), server: "S x".into(), ..um() }] {
            let p = bdrop(&o(&d), false, &ctx()).unwrap();
            check_plan(&p, &d);
            assert_eq!(p.risk(), Risk::Destructive);
            out.push_str(&render(&p));
        }
        insta::assert_snapshot!(out);
        let e: Vec<_> = bdrop(&o(&um()), true, &ctx()).unwrap_err().into_iter().map(|e| (e.path, e.message)).collect();
        assert_eq!(e, one("cascade", CASCADE_MSG));
    }

    #[test]
    fn secret_forms_public_and_named_role() {
        let named = UserMappingDef { role: s("Rol \"x\""), server: "Srv".into(), password: PasswordChange::Set, ..um() };
        let public = UserMappingDef { password: PasswordChange::Set, ..um() };
        assert_eq!(
            secret_forms(&o(&public), &ctx(), SecretSql::Redacted),
            [
                "ALTER USER MAPPING FOR PUBLIC SERVER srv OPTIONS (ADD password ********)",
                "ALTER USER MAPPING FOR PUBLIC SERVER srv OPTIONS (SET password ********)",
            ]
        );
        let red = secret_forms(&o(&named), &ctx(), SecretSql::Redacted);
        assert_eq!(
            red,
            [
                "ALTER USER MAPPING FOR \"Rol \"\"x\"\"\" SERVER \"Srv\" OPTIONS (ADD password ********)",
                "ALTER USER MAPPING FOR \"Rol \"\"x\"\"\" SERVER \"Srv\" OPTIONS (SET password ********)",
            ]
        );
        // Plandaki gizli ifade biçimlerden biriyle birebir aynı (create → ADD; parolalı alter → SET).
        let p = create_ok(&named);
        assert_eq!(p.statements.iter().filter(|x| x.redacted).map(|x| &x.sql).collect::<Vec<_>>(), [&red[0]]);
        let old = UserMappingDef { password: PasswordChange::Keep, password_set: true, ..named.clone() };
        assert_eq!(sqls(&alter_ok(&old, &named)), [red[1].as_str()]);
        // `Value` biçiminde değer tırnaklı literal; sıra `Redacted` ile aynı.
        let secret = Secret::new(&format!("{MARKER}'\\"));
        for d in [&public, &named] {
            let val = secret_forms(&o(d), &ctx(), SecretSql::Value(&secret));
            assert_eq!(val.len(), 2);
            assert!(val[0].contains(&format!("(ADD password E'{MARKER}''\\\\')")), "{}", val[0]);
            assert!(val[1].contains("(SET password E'") && val[1].contains(MARKER));
        }
        assert_eq!(password_forms("srv", None, SecretSql::Redacted).to_vec(), secret_forms(&o(&public), &ctx(), SecretSql::Redacted));
        assert!(!format!("{p:?}").contains(MARKER));
    }

    #[test]
    fn hostile_names_and_values_stay_single_statements() {
        for v in ["x\"; DROP SCHEMA public; --", "a;b", "it's", "--", "/*", "$$"] {
            let d = UserMappingDef {
                server: v.into(),
                role: s(v),
                options: vec![opt(v, "'); DROP TABLE t; --")],
                password: PasswordChange::Set,
                ..um()
            };
            create_ok(&d);
            let l = UserMappingDef { password: PasswordChange::Keep, password_set: true, ..d.clone() };
            alter_ok(&l, &UserMappingDef { options: vec![opt("k", v)], password: PasswordChange::Set, ..l.clone() });
            alter_ok(&l, &UserMappingDef { password: PasswordChange::Clear, ..l.clone() });
            assert_single_statements(&bdrop(&o(&d), false, &ctx()).unwrap());
        }
    }
}
