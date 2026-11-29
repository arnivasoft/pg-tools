//! Bağımlılıklar / bağımlı nesneler (Plan 41): PG 10–18 entegrasyon testleri. Fikstür ortak `pgt_fixture`'ı
//! kirletmez; kendi veritabanlarını (`pgt_deps_fixture`, `pgt_deps_other`) ve rolünü (`pgt_dep_role`) kurar.

mod common;

use common::{Fixture, fixtures};
use pgt_catalog::Catalog;
use pgt_catalog::deps::{self, DepResult, DepRow, DepType};
use pgt_catalog::node::{Coll, NodeId, NodeKind, Seg};
use pgt_catalog::search::SearchHit;
use pgt_core::Error;
use pgt_core::testing::{admin_client, drop_database, test_servers};
use tokio::sync::OnceCell;

const DEPS_SQL: &str = include_str!("fixtures/deps.sql");
const DEPS_PG11: &str = "CREATE PROCEDURE dep_a.p1() LANGUAGE sql AS 'SELECT 1';";
const DEPS_PG12: &str = "CREATE TABLE dep_a.gen (a int, b int GENERATED ALWAYS AS (a * 2) STORED);";
const DB: &str = "pgt_deps_fixture";
const OTHER_DB: &str = "pgt_deps_other";
const ROLE: &str = "pgt_dep_role";

static SETUP: OnceCell<()> = OnceCell::const_new();

/// Her test sunucusunda (süreç başına bir kez) iki veritabanını ve rolü yeniden kurar. Rol yalnız bu iki
/// veritabanında nesne/politika taşır; veritabanları önce düşürüldüğü için `DROP ROLE` her seferinde geçer.
async fn setup_all() {
    for ts in test_servers() {
        let admin = admin_client(&ts, &ts.config.maintenance_db).await;
        for name in [DB, OTHER_DB] {
            drop_database(&admin, name).await;
        }
        admin.batch_execute(&format!("DROP ROLE IF EXISTS {ROLE}")).await.unwrap();
        admin.batch_execute(&format!("CREATE ROLE {ROLE}")).await.unwrap();
        for name in [DB, OTHER_DB] {
            admin.batch_execute(&format!("CREATE DATABASE {name} TEMPLATE template0 ENCODING 'UTF8'")).await.unwrap();
        }
        let db = admin_client(&ts, DB).await;
        db.batch_execute(DEPS_SQL).await.unwrap();
        let major: i32 = db.query_one("SELECT current_setting('server_version_num')::int4 / 10000", &[]).await.unwrap().get(0);
        if major >= 11 {
            db.batch_execute(DEPS_PG11).await.unwrap();
        }
        if major >= 12 {
            db.batch_execute(DEPS_PG12).await.unwrap();
        }
        admin_client(&ts, OTHER_DB)
            .await
            .batch_execute(&format!("CREATE TABLE public.owned_elsewhere (i int); ALTER TABLE public.owned_elsewhere OWNER TO {ROLE};"))
            .await
            .unwrap();
    }
}

/// Bir sunucudaki bağımlılık fikstürü: veritabanı ve `dep_a` şeması düğümleri.
struct Ctx<'a> {
    fx: &'a Fixture,
    db_oid: u32,
    db: NodeId,
    schema: NodeId,
    major: u32,
}

async fn deps_fixtures() -> Vec<Fixture> {
    let out = fixtures().await;
    SETUP.get_or_init(setup_all).await;
    out
}

async fn ctx(fx: &Fixture) -> Ctx<'_> {
    let admin = admin_client(&fx.ts, &fx.ts.config.maintenance_db).await;
    let db_oid: u32 = admin.query_one("SELECT oid FROM pg_database WHERE datname = $1", &[&DB]).await.unwrap().get(0);
    let db = fx.server_id().child(Seg::Db(db_oid));
    let schema = fx.child_of(&db, Coll::Schemas, "dep_a").await;
    Ctx { fx, db_oid, db, schema, major: fx.major().await }
}

impl Ctx<'_> {
    fn cat(&self) -> &Catalog {
        &self.fx.catalog
    }
    async fn node(&self, parent: &NodeId, coll: Coll, label: &str) -> NodeId {
        self.fx.child_of(parent, coll, label).await
    }
    async fn table(&self, name: &str) -> NodeId {
        self.node(&self.schema, Coll::Tables, name).await
    }
    async fn column(&self, table: &str, col: &str) -> NodeId {
        let t = self.table(table).await;
        self.node(&t, Coll::Columns, col).await
    }
    async fn deps(&self, id: &NodeId) -> DepResult {
        self.cat().dependencies(id).await.unwrap()
    }
    async fn dents(&self, id: &NodeId, cascade: bool) -> DepResult {
        self.cat().dependents(id, cascade).await.unwrap()
    }
    /// Tüm `hit` dolu satırları ağaçta yürür.
    async fn walk_all(&self, r: &DepResult) {
        let sid = self.fx.server_id().to_string();
        for h in r.rows.iter().filter_map(|x| x.hit.as_ref()) {
            walk(self.cat(), h, &sid).await;
        }
    }
}

/// `search.rs` testindeki yardımcının kopyası: zinciri sunucu düğümünden `list_children` ile yürür.
async fn walk(cat: &Catalog, hit: &SearchHit, server_id: &str) {
    let mut parent = server_id.to_string();
    for (i, p) in hit.path.iter().enumerate() {
        let list = cat.list_children(&NodeId::parse(&parent).unwrap()).await.unwrap();
        assert!(list.iter().any(|n| &n.id == p), "{:?} sonucu: zincirin {i}. halkası ağaçta yok", hit.kind);
        parent = p.clone();
    }
    let list = cat.list_children(&NodeId::parse(&parent).unwrap()).await.unwrap();
    assert!(list.iter().any(|n| n.id == hit.id), "{:?} sonucu: düğümün kendisi son halkanın çocukları arasında yok", hit.kind);
}

fn idents(r: &DepResult) -> Vec<(&str, &str)> {
    r.rows.iter().map(|x| (x.type_label.as_str(), x.identity.as_str())).collect()
}

fn has(r: &DepResult, identity: &str) -> bool {
    r.rows.iter().any(|x| x.identity == identity)
}

fn row<'a>(r: &'a DepResult, identity: &str) -> &'a DepRow {
    r.rows.iter().find(|x| x.identity == identity).unwrap_or_else(|| panic!("'{identity}' yok; mevcut: {:?}", idents(r)))
}

/// `pg_identify_object` kısıt/trigger kimliği `<ad> on <şema>.<tablo>` biçimindedir.
fn count_prefix(r: &DepResult, prefix: &str) -> usize {
    r.rows.iter().filter(|x| x.identity.starts_with(prefix)).count()
}

#[tokio::test]
async fn catalog_oids_match_server() {
    for fx in deps_fixtures().await {
        let admin = admin_client(&fx.ts, &fx.ts.config.maintenance_db).await;
        for &(oid, name) in deps::catalog_oids() {
            let got: u32 = admin.query_one("SELECT $1::text::regclass::oid", &[&name]).await.unwrap().get(0);
            assert_eq!(got, oid, "{name}");
        }
    }
}

#[tokio::test]
async fn view_dependency_is_shown_as_view() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let r = c.dents(&c.table("base").await, false).await;
        let v1 = row(&r, "dep_a.v1");
        assert_eq!((v1.type_label.as_str(), v1.deptype, v1.depth), ("view", DepType::Normal, 1));
        assert_eq!(v1.hit.as_ref().map(|h| h.kind), Some(NodeKind::View));
        assert!(!r.rows.iter().any(|x| x.type_label == "rule"), "pg_rewrite satırı görünüme çevrilmeli: {:?}", idents(&r));
        assert!(!r.truncated);
    }
}

#[tokio::test]
async fn cascade_follows_chain_with_depth() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let base = c.table("base").await;
        let r = c.dents(&base, true).await;
        assert_eq!(row(&r, "dep_a.v1").depth, 1);
        assert_eq!(row(&r, "dep_a.v2").depth, 2);
        assert!(!r.truncated);
        let direct = c.dents(&base, false).await;
        assert!(!has(&direct, "dep_a.v2"), "doğrudan görünümde v2 olmamalı");
        assert!(direct.rows.iter().all(|x| x.depth == 1));
    }
}

#[tokio::test]
async fn own_defaults_and_rules_are_not_self_rows() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let r = c.dents(&c.table("base").await, false).await;
        // Satır tipi (`type dep_a.base`) aynı kimlik metnini taşır ama ayrı nesnedir; yalnız tablo/kolon aranır.
        let own = |x: &DepRow| matches!(x.type_label.as_str(), "table" | "table column") && (x.identity == "dep_a.base" || x.identity.starts_with("dep_a.base."));
        assert!(!r.rows.iter().any(own), "base'in kendisi/kolonu: {:?}", idents(&r));
        let r = c.deps(&c.node(&c.schema, Coll::Views, "v1").await).await;
        assert!(!has(&r, "dep_a.v1"), "v1 kendine bağımlı görünmemeli: {:?}", idents(&r));
        assert!(r.rows.iter().any(|x| x.identity == "dep_a.base" || x.identity.starts_with("dep_a.base.")), "{:?}", idents(&r));
    }
}

#[tokio::test]
async fn serial_and_identity() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let r = c.dents(&c.table("base").await, false).await;
        let seq = row(&r, "dep_a.base_id_seq");
        assert_eq!((seq.hidden, seq.deptype), (false, DepType::Auto));
        let r = c.dents(&c.table("ident").await, false).await;
        let seq = row(&r, "dep_a.ident_id_seq");
        assert!(seq.hidden, "kimlik sequence'ı gizli olmalı");
        assert!(seq.hit.is_none(), "kimlik sequence'ı ağaçta yok");
    }
}

#[tokio::test]
async fn default_function_dependency_maps_to_column() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let f = c.node(&c.schema, Coll::Functions, "f_default()").await;
        let r = c.dents(&f, false).await;
        let col = row(&r, "dep_a.uses_fn.v");
        assert_eq!(col.type_label, "table column");
        assert_eq!(col.hit.as_ref().map(|h| h.kind), Some(NodeKind::Column));
        c.walk_all(&r).await;
    }
}

#[tokio::test]
async fn trigger_domain_enum() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let f = c.node(&c.schema, Coll::TriggerFunctions, "trg_fn()").await;
        let r = c.dents(&f, false).await;
        assert_eq!(count_prefix(&r, "dep_trg "), 1, "{:?}", idents(&r));
        let trg = r.rows.iter().find(|x| x.identity.starts_with("dep_trg ")).unwrap();
        assert_eq!(trg.hit.as_ref().map(|h| h.kind), Some(NodeKind::Trigger));
        let r = c.dents(&c.node(&c.schema, Coll::Domains, "posint").await, false).await;
        assert_eq!(row(&r, "dep_a.typed.p").type_label, "table column");
        let color = c.node(&c.schema, Coll::Types, "color").await;
        let r = c.dents(&color, false).await;
        assert_eq!(row(&r, "dep_a.typed.c").type_label, "table column");
        let r = c.deps(&color).await;
        assert_eq!(row(&r, "dep_a").type_label, "schema");
    }
}

#[tokio::test]
async fn constraint_index_is_kept() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let pk = c.node(&c.table("base").await, Coll::Constraints, "base_pkey").await;
        let r = c.dents(&pk, false).await;
        let idx = row(&r, "dep_a.base_pkey");
        assert_eq!(idx.type_label, "index");
        assert!(!idx.hidden, "kısıta bağlı indeks gizlenmemeli");
    }
}

#[tokio::test]
async fn partition_link() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let parted = c.table("parted").await;
        let part = c.node(&parted, Coll::Partitions, "parted_1").await;
        let r = c.deps(&part).await;
        // Bölüm tablosu üst tabloya her sürümde `a` (auto) ile bağlıdır; `P`/`S` yalnız bölüm indeksleri,
        // kısıtları ve trigger'larında kullanılır (bkz. heap.c / tablecmds.c `child_dependency_type`).
        assert_eq!(row(&r, "dep_a.parted").deptype, DepType::Auto);
        let r = c.dents(&parted, false).await;
        let p1 = row(&r, "dep_a.parted_1");
        let hit = p1.hit.as_ref().expect("bölüm ağaçta");
        assert_eq!(hit.id, part.to_string());
        c.walk_all(&r).await;
    }
}

#[tokio::test]
async fn fk_cycle_terminates() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let r = c.dents(&c.table("cyc1").await, true).await;
        assert!(!r.truncated);
        assert_eq!(count_prefix(&r, "cyc2_other_fkey "), 1, "{:?}", idents(&r));
        assert_eq!(count_prefix(&r, "cyc1_other_fk "), 1, "{:?}", idents(&r));
    }
}

#[tokio::test]
async fn role_dependents_local_and_summary() {
    for fx in deps_fixtures().await {
        let role = fx.child_of(&fx.server_id(), Coll::Roles, ROLE).await;
        let r = fx.catalog.dependents(&role, false).await.unwrap();
        assert!(r.rows.iter().all(|x| x.other_db.is_some()), "bakım veritabanında yerel satır olmamalı: {:?}", idents(&r));
        let dbs: Vec<&str> = r.rows.iter().filter_map(|x| x.other_db.as_deref()).collect();
        assert_eq!(dbs, [DB, OTHER_DB]);
        for x in &r.rows {
            assert!(x.count.is_some_and(|n| n >= 1) && x.hit.is_none(), "{x:?}");
        }
        assert!(matches!(fx.catalog.dependents(&role, true).await, Err(Error::Invalid(_))));
    }
}

#[tokio::test]
async fn database_dependencies_and_empty_dependents() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let r = c.deps(&c.db).await;
        // Sahip bootstrap süper kullanıcıysa (sabitlenmiş) satır olmayabilir: yalnız tür denetlenir.
        assert!(r.rows.iter().all(|x| x.deptype == DepType::Owner), "{:?}", idents(&r));
        let r = c.dents(&c.db, false).await;
        assert!(r.rows.is_empty() && !r.truncated);
        assert_ne!(c.db_oid, 0);
    }
}

#[tokio::test]
async fn every_hit_is_reachable_in_tree() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let base = c.table("base").await;
        let parted = c.table("parted").await;
        let color = c.node(&c.schema, Coll::Types, "color").await;
        let results = vec![
            c.dents(&base, false).await,
            c.dents(&base, true).await,
            c.deps(&base).await,
            c.deps(&c.node(&c.schema, Coll::Views, "v1").await).await,
            c.dents(&c.table("ident").await, false).await,
            c.dents(&c.node(&c.schema, Coll::Functions, "f_default()").await, false).await,
            c.dents(&c.node(&c.schema, Coll::TriggerFunctions, "trg_fn()").await, false).await,
            c.dents(&c.node(&c.schema, Coll::Domains, "posint").await, false).await,
            c.dents(&color, false).await,
            c.deps(&color).await,
            c.dents(&c.node(&base, Coll::Constraints, "base_pkey").await, false).await,
            c.deps(&c.node(&parted, Coll::Partitions, "parted_1").await).await,
            c.dents(&parted, true).await,
            c.dents(&c.table("cyc1").await, true).await,
            c.deps(&c.column("uses_fn", "v").await).await,
        ];
        let hits = results.iter().flat_map(|r| &r.rows).filter(|x| x.hit.is_some()).count();
        assert!(hits >= 10, "beklenenden az ağaç sonucu: {hits}");
        for r in &results {
            c.walk_all(r).await;
        }
    }
}

#[tokio::test]
async fn pg10_has_no_procedure_and_pg11_does() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        if c.major < 11 {
            let kids = c.cat().list_children(&c.schema).await.unwrap();
            assert!(!kids.iter().any(|n| n.kind == NodeKind::ProcedureCollection), "PG 10'da prosedür koleksiyonu olmamalı");
            continue;
        }
        let p1 = c.node(&c.schema, Coll::Procedures, "p1()").await;
        let r = c.deps(&p1).await;
        assert_eq!(row(&r, "dep_a").type_label, "schema");
    }
}

#[tokio::test]
async fn generated_column_depends_on_source_column() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        if c.major < 12 {
            continue;
        }
        let r = c.dents(&c.column("gen", "a").await, false).await;
        let b = row(&r, "dep_a.gen.b");
        assert_eq!(b.type_label, "table column");
        c.walk_all(&r).await;
    }
}

/// `relname`'in `attname` kolonu var mı (silinmemiş).
async fn column_exists(db: &tokio_postgres::Client, rel: &str, att: &str) -> bool {
    let sql = "SELECT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = $1::text::regclass AND attname = $2 AND NOT attisdropped)";
    db.query_one(sql, &[&rel, &att]).await.unwrap().get(0)
}

async fn relation_exists(db: &tokio_postgres::Client, rel: &str) -> bool {
    db.query_one("SELECT to_regclass($1::text) IS NOT NULL", &[&rel]).await.unwrap().get(0)
}

#[tokio::test]
async fn sequence_cascade_stops_at_column_default() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let seq = c.node(&c.schema, Coll::Sequences, "base_id_seq").await;
        let r = c.dents(&seq, true).await;
        assert_eq!(row(&r, "dep_a.base.id").type_label, "table column");
        for gone in ["dep_a.v1", "dep_a.v2"] {
            assert!(!has(&r, gone), "{gone} listelenmemeli: {:?}", idents(&r));
        }
        assert_eq!(count_prefix(&r, "base_pkey "), 0, "{:?}", idents(&r));
        assert!(!has(&r, "dep_a.base_pkey"), "{:?}", idents(&r));
        assert_eq!(count_prefix(&r, "child_base_id_fkey "), 0, "{:?}", idents(&r));
        assert!(!r.truncated);

        // PostgreSQL'in kendisi de yalnız default'u siler: ayrı bir tabloda gerçekten düşürülür.
        let db = admin_client(&fx.ts, DB).await;
        db.batch_execute(
            "DROP TABLE IF EXISTS dep_a.seq_probe CASCADE;
             CREATE TABLE dep_a.seq_probe (id serial PRIMARY KEY);
             CREATE VIEW dep_a.seq_probe_v AS SELECT id FROM dep_a.seq_probe;",
        )
        .await
        .unwrap();
        let seq = c.node(&c.schema, Coll::Sequences, "seq_probe_id_seq").await;
        let r = c.dents(&seq, true).await;
        // PG 10'da sequence'ın iç (gizli) satır tipi de listelenir; görünür satır yalnız kolondur.
        let shown: Vec<_> = r.rows.iter().filter(|x| !x.hidden).map(|x| (x.type_label.as_str(), x.identity.as_str())).collect();
        assert_eq!(shown, [("table column", "dep_a.seq_probe.id")], "{:?}", r.rows);
        db.batch_execute("DROP SEQUENCE dep_a.seq_probe_id_seq CASCADE").await.unwrap();
        assert!(column_exists(&db, "dep_a.seq_probe", "id").await);
        assert!(relation_exists(&db, "dep_a.seq_probe_v").await, "görünüm düşmemeli");
        assert!(relation_exists(&db, "dep_a.seq_probe_pkey").await, "PK düşmemeli");
        let has_default: bool = db
            .query_one("SELECT EXISTS (SELECT 1 FROM pg_attrdef WHERE adrelid = 'dep_a.seq_probe'::regclass)", &[])
            .await
            .unwrap()
            .get(0);
        assert!(!has_default, "default düşmeli");
        db.batch_execute("DROP TABLE dep_a.seq_probe CASCADE").await.unwrap();
    }
}

#[tokio::test]
async fn function_default_cascade_stops_at_column() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let f = c.node(&c.schema, Coll::Functions, "f_default()").await;
        let r = c.dents(&f, true).await;
        assert_eq!(row(&r, "dep_a.uses_fn.v").depth, 1);
        assert!(!has(&r, "dep_a.uses_fn_view"), "zincir kolonda durmalı: {:?}", idents(&r));
        assert!(r.rows.iter().all(|x| x.depth == 1), "{:?}", idents(&r));
        assert!(!r.truncated);
    }
}

#[tokio::test]
async fn generated_column_cascade_and_dependencies() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        if c.major < 12 {
            continue;
        }
        let r = c.dents(&c.column("gen", "a").await, true).await;
        assert_eq!(row(&r, "dep_a.gen.b").type_label, "table column");
        // M3: kolon hedefinde aynı tablonun başka kolonu görünür.
        let r = c.deps(&c.column("gen", "b").await).await;
        assert_eq!(row(&r, "dep_a.gen.a").type_label, "table column");
        assert!(!has(&r, "dep_a.gen.b"), "kolon kendine bağımlı görünmemeli: {:?}", idents(&r));

        // PostgreSQL gerçeği: kaynak kolon düşünce üretilmiş kolon (ve ona dayanan görünüm) da düşer.
        let db = admin_client(&fx.ts, DB).await;
        db.batch_execute(
            "DROP TABLE IF EXISTS dep_a.gen_probe CASCADE;
             CREATE TABLE dep_a.gen_probe (a int, b int GENERATED ALWAYS AS (a * 2) STORED);
             CREATE VIEW dep_a.gen_probe_v AS SELECT b FROM dep_a.gen_probe;",
        )
        .await
        .unwrap();
        // Kaynak kolona hangi kayıt bağlı (bilgi amaçlı): matriste PG 12–14 `pg_class:2:a` (kolon → kolon),
        // PG 15–18 `pg_attrdef:0:n` (attrdef → kolon; Ruling 4 istisnası bu yüzden gerekli).
        let shape: Vec<String> = db
            .query(
                "SELECT d.classid::regclass::text || ':' || d.objsubid || ':' || d.deptype::text FROM pg_depend d
                 WHERE d.refclassid = 1259 AND d.refobjid = 'dep_a.gen_probe'::regclass AND d.refobjsubid = 1
                 ORDER BY 1",
                &[],
            )
            .await
            .unwrap()
            .iter()
            .map(|x| x.get(0))
            .collect();
        eprintln!("PGT_GEN_SHAPE pg{} {:?}", c.major, shape);
        let r = c.dents(&c.column("gen_probe", "a").await, true).await;
        assert!(has(&r, "dep_a.gen_probe.b") && has(&r, "dep_a.gen_probe_v"), "{:?}", idents(&r));
        db.batch_execute("ALTER TABLE dep_a.gen_probe DROP COLUMN a CASCADE").await.unwrap();
        assert!(!column_exists(&db, "dep_a.gen_probe", "b").await, "üretilmiş kolon düşmeli");
        assert!(!relation_exists(&db, "dep_a.gen_probe_v").await, "görünüm düşmeli");
        db.batch_execute("DROP TABLE dep_a.gen_probe CASCADE").await.unwrap();
    }
}

/// `PGT_TEST_TS_ROOT` (bkz. `pgt-ddl/tests/common/mod.rs` `ts_root`); yoksa tablespace testi atlanır.
fn ts_root() -> Option<String> {
    let v = std::env::var("PGT_TEST_TS_ROOT").ok().filter(|v| !v.is_empty());
    if v.is_none() {
        eprintln!("PGT_TEST_TS_ROOT tanımlı değil, tablespace testi atlanıyor");
    }
    v
}

#[tokio::test]
async fn tablespace_dependents_listed_once() {
    let Some(root) = ts_root() else { return };
    for fx in deps_fixtures().await {
        let admin = admin_client(&fx.ts, &fx.ts.config.maintenance_db).await;
        let major = fx.major().await;
        admin.batch_execute("DROP TABLE IF EXISTS public.pgt_dep_ts_tbl, public.pgt_dep_ts_part").await.unwrap();
        admin.batch_execute("DROP TABLESPACE IF EXISTS pgt_dep_ts").await.unwrap();
        // ts9 bu teste ayrılmıştır (ts1…ts8 pgt-ddl testlerinde).
        admin.batch_execute(&format!("CREATE TABLESPACE pgt_dep_ts LOCATION '{root}/ts9'")).await.unwrap();
        admin.batch_execute("CREATE TABLE public.pgt_dep_ts_tbl (i int) TABLESPACE pgt_dep_ts").await.unwrap();
        if major >= 12 {
            // Bölümlü tablo depolamasızdır; bazı sürümler onu `pg_shdepend` ile de kaydeder (çift satır adayı).
            admin.batch_execute("CREATE TABLE public.pgt_dep_ts_part (i int) PARTITION BY RANGE (i) TABLESPACE pgt_dep_ts").await.unwrap();
        }
        let ts = fx.child_of(&fx.server_id(), Coll::Tablespaces, "pgt_dep_ts").await;
        let r = fx.catalog.dependents(&ts, false).await;
        admin.batch_execute("DROP TABLE IF EXISTS public.pgt_dep_ts_tbl, public.pgt_dep_ts_part").await.unwrap();
        admin.batch_execute("DROP TABLESPACE pgt_dep_ts").await.unwrap();
        let r = r.unwrap();
        let mut want = vec!["public.pgt_dep_ts_tbl"];
        if major >= 12 {
            want.push("public.pgt_dep_ts_part");
        }
        for name in want {
            let n = r.rows.iter().filter(|x| x.identity == name).count();
            assert_eq!(n, 1, "{name} bir kez görünmeli: {:?}", idents(&r));
            assert_eq!(row(&r, name).deptype, DepType::Tablespace);
        }
    }
}

#[tokio::test]
async fn extension_member_language() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let ext = c.node(&c.db, Coll::Extensions, "plpgsql").await;
        let r = c.dents(&ext, false).await;
        let lang = r.rows.iter().find(|x| x.type_label == "language" && x.identity == "plpgsql");
        let lang = lang.unwrap_or_else(|| panic!("language plpgsql yok: {:?}", idents(&r)));
        assert_eq!(lang.deptype, DepType::Extension);
        assert!(lang.hit.is_none());
    }
}

#[tokio::test]
async fn deleted_object_is_not_found() {
    for fx in deps_fixtures().await {
        let c = ctx(&fx).await;
        let db = admin_client(&fx.ts, DB).await;
        db.batch_execute("CREATE TABLE dep_a.gone_soon (i int)").await.unwrap();
        let id = c.table("gone_soon").await;
        db.batch_execute("DROP TABLE dep_a.gone_soon").await.unwrap();
        assert!(matches!(c.cat().dependencies(&id).await, Err(Error::NotFound(_))));
        assert!(matches!(c.cat().dependents(&id, true).await, Err(Error::NotFound(_))));
    }
}
