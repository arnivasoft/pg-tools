# Bağımlılıklar / Bağımlı Nesneler — Arka Uç (Plan 41) Uygulama Planı

> **Ajan çalıştırıcılar için:** ZORUNLU ALT-BECERİ: superpowers:subagent-driven-development (önerilen) ya da superpowers:executing-plans ile görev görev uygulayın. Adımlar `- [ ]` ile izlenir.

**Hedef:** `pgt-catalog`'a bir düğümün bağımlılıklarını (dayandıkları) ve bağımlı nesnelerini (dayananlar; isteğe bağlı CASCADE zinciriyle) döndüren `Catalog::dependencies` / `Catalog::dependents` ve iki Tauri komutu (`object_dependencies`, `object_dependents`). Ön yüz Plan 42'dedir.

**Mimari:**
- Yeni modül `crates/pgt-catalog/src/deps.rs`:
  - türler (`DepType`, `DepRow`, `DepResult`; ts-rs)
  - `NodeId` → hedef eşlemesi
  - sabit katalog OID'leri
  - saf yardımcılar: BFS, gizleme, özet, sıralama
  - SQL sabitleri ve `impl Catalog`
- Satırların ağaç yolu, aramanın `search::to_hit` işleviyle üretilir. Yol kuralı ikinci kez yazılmaz; `search.rs`'ten yalnız birkaç öğe `pub(crate)` yapılır.
- CASCADE zinciri Rust'ta düzey düzey izlenir (her düzeyde bir "adım" sorgusu, en çok 32). Tür, ad ve ağaç alanları tek bir "çözüm" sorgusuyla alınır.

**Teknoloji:** Rust (tokio, tokio-postgres, serde, ts-rs), mevcut `ConnectionManager` (`Target`), `VersionedSql`/`query_text`, Docker PG 10–18 matrisi (`scripts/test-matrix.ps1`).

**Spec:** `docs/superpowers/specs/2026-11-29-dependencies-design.md` — §2.1–§2.7 bağlayıcı, §3 (Rust testleri), §4 (performans). Spec'teki SQL taslağı ile bu plandaki SQL ayrışırsa **plan geçerlidir**. Plan, spec §2.3'ü uygulanabilir sorgulara çevirir.

**Dal:** `feat/deps-backend` (`main` d6c785a'dan açıldı; spec commit'leri 725db01 ve ardılı). Git worktree kullanılmaz.

## Kararlar

1. **Modül:** `crates/pgt-catalog/src/deps.rs`. `lib.rs`'e `pub mod deps;` eklenir. Dışa açık olanlar:
   - türler: `DepType`, `DepRow`, `DepResult`
   - sabitler: `MAX_DEPTH: u16 = 32`, `MAX_ROWS: usize = 1000`
   - `impl Catalog { pub async fn dependencies(&self, id: &NodeId) -> Result<DepResult>; pub async fn dependents(&self, id: &NodeId, cascade: bool) -> Result<DepResult>; }`

   Geri kalan her şey `pub(crate)` ya da özeldir.
2. **Türler (ts-rs, `#[serde(rename_all = "camelCase")]`, `#[ts(export)]`):**
   ```rust
   #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
   #[serde(rename_all = "camelCase")]
   #[ts(export)]
   pub enum DepType { Normal, Auto, Internal, InternalAuto, Extension, AutoExtension, PartitionPri, PartitionSec, Owner, Acl, Policy, InitAcl, Tablespace, Other }

   #[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
   #[serde(rename_all = "camelCase")]
   #[ts(export)]
   pub struct DepRow {
       pub type_label: String,
       pub identity: String,
       pub schema: Option<String>,
       pub deptype: DepType,
       pub code: String,
       pub depth: u16,
       pub hidden: bool,
       pub hit: Option<SearchHit>,
       pub other_db: Option<String>,
       pub count: Option<u32>,
   }

   #[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
   #[serde(rename_all = "camelCase")]
   #[ts(export)]
   pub struct DepResult { pub rows: Vec<DepRow>, pub truncated: bool }
   ```
3. **Katalog OID'leri** (spec §2.3; `pub(crate) mod cls`):
   ```rust
   pub const CLASS: u32 = 1259; pub const PROC: u32 = 1255; pub const TYPE: u32 = 1247; pub const NAMESPACE: u32 = 2615;
   pub const CONSTRAINT: u32 = 2606; pub const TRIGGER: u32 = 2620; pub const POLICY: u32 = 3256; pub const EXTENSION: u32 = 3079;
   pub const FDW: u32 = 2328; pub const FOREIGN_SERVER: u32 = 1417; pub const USER_MAPPING: u32 = 1418; pub const PUBLICATION: u32 = 6104;
   pub const SUBSCRIPTION: u32 = 6100; pub const DATABASE: u32 = 1262; pub const AUTHID: u32 = 1260; pub const TABLESPACE: u32 = 1213;
   pub const REWRITE: u32 = 2618; pub const ATTRDEF: u32 = 2604;
   /// (oid, regclass adı) — entegrasyon testi her sürümde `'<ad>'::regclass::oid` ile doğrular.
   pub const ALL: [(u32, &str); 18] = [ (CLASS, "pg_class"), (PROC, "pg_proc"), (TYPE, "pg_type"), (NAMESPACE, "pg_namespace"), (CONSTRAINT, "pg_constraint"), (TRIGGER, "pg_trigger"), (POLICY, "pg_policy"), (EXTENSION, "pg_extension"), (FDW, "pg_foreign_data_wrapper"), (FOREIGN_SERVER, "pg_foreign_server"), (USER_MAPPING, "pg_user_mapping"), (PUBLICATION, "pg_publication"), (SUBSCRIPTION, "pg_subscription"), (DATABASE, "pg_database"), (AUTHID, "pg_authid"), (TABLESPACE, "pg_tablespace"), (REWRITE, "pg_rewrite"), (ATTRDEF, "pg_attrdef") ];
   ```
   SQL metinlerinde bu sayılar sabit olarak yazılır, örneğin `d.classid = 1259`. Rust'ta `format!` ile eklenmez. Böylece sorgu metni değişmez kalır ve `static` olabilir.
4. **Hedef eşlemesi** (spec §2.1):
   ```rust
   #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
   pub(crate) struct Key { pub class: u32, pub oid: u32, pub sub: i32 }

   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub(crate) enum DepTarget { Local { db: u32, key: Key }, Shared { key: Key } }

   pub(crate) fn target_of(id: &NodeId) -> Result<(Uuid, DepTarget)>;
   ```
   - `NodeId::Node { server, path }` dışındaki her şey (`Root`, `Group`) ve `path` boş olan sunucu düğümü `Error::Invalid("bağımlılık gösterilemeyen düğüm")` verir. Son parça `Seg::Coll(_)` ise de aynı hata döner.
   - Paylaşılan hedefler (`Shared`, `Target::Maintenance`):
     - son parça `Seg::Db(o)` → `Key { DATABASE, o, 0 }`
     - `Seg::Role(o)` → `AUTHID`
     - `Seg::Tablespace(o)` → `TABLESPACE`
   - `Seg::Column(n)`: `path`'te sondan bir önceki parçalardan geriye doğru ilk `Table|View|MatView|ForeignTable(o)` bulunur → `Key { CLASS, o, n as i32 }`. Bulunmazsa `Invalid`.
   - Diğerleri `Local`'dır. `db` = yoldaki `Seg::Db(o)`; yoksa `Invalid`. Eşleme:
     - `Schema` → `NAMESPACE`
     - `Table`/`View`/`MatView`/`Sequence`/`Index`/`ForeignTable` → `CLASS`
     - `Function`/`Procedure`/`TriggerFunction` → `PROC`
     - `Type`/`Domain` → `TYPE`
     - `Constraint` → `CONSTRAINT`
     - `Trigger` → `TRIGGER`
     - `Policy` → `POLICY`
     - `Extension` → `EXTENSION`
     - `ForeignDataWrapper` → `FDW`
     - `ForeignServer` → `FOREIGN_SERVER`
     - `UserMapping` → `USER_MAPPING`
     - `Publication` → `PUBLICATION`
     - `Subscription` → `SUBSCRIPTION`

     `sub = 0`. Eşlemede `match` her `Seg` varyantını açıkça sayar (`_` kolu yok). Yeni bir `Seg` eklenince derleme hatası verir.
5. **Bağımlılık türü ve gizleme** (spec §2.2, §2.6):
   ```rust
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub(crate) enum Src { Depend, Shdepend }
   pub(crate) fn dep_type(src: Src, code: &str) -> DepType; // spec §2.2 tablosu; eşleşmeyen → Other
   pub(crate) fn is_hidden(src: Src, code: &str, keep: bool) -> bool { src == Src::Depend && matches!(code, "i" | "I") && !keep }
   ```
   Tablespace satırları (Karar 9) `Src::Shdepend` + `"t"` ile gelir ve `Tablespace` olur.
6. **BFS** (spec §2.3; saf, async kapanış alır, birim testi bellek içi grafla):
   ```rust
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub(crate) struct StepRow { pub key: Key, pub code: String, pub keep: bool }
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub(crate) struct Found { pub key: Key, pub src: Src, pub code: String, pub keep: bool, pub depth: u16 }
   pub(crate) struct Walk { pub found: Vec<Found>, pub rows_cut: bool, pub frontier_left: bool, pub steps: u16 }

   pub(crate) async fn walk<F, Fut>(start: Key, max_depth: u16, max_rows: usize, mut step: F) -> Result<Walk>
   where F: FnMut(Vec<Key>) -> Fut, Fut: std::future::Future<Output = Result<Vec<StepRow>>>
   ```
   Kurallar:
   - `seen = {start}`, `frontier = [start]`, `depth = 0`.
   - Döngü `frontier` boş değilken ve `depth < max_depth` iken sürer: `depth += 1`, `steps += 1`, `rows = step(frontier).await?`.
   - `rows` **`key`'e göre** sıralanır (eşitlerde `code`). Belirlenimci olsun diye sorgu sırasına güvenilmez.
   - Her satır için `seen.insert(key)` yeniyse:
     - `found.len() == max_rows` ise `rows_cut = true` olur ve **hemen** dönülür.
     - Değilse `found.push(Found { src: Src::Depend, depth, .. })` ve `next.push(key)`.
   - Döngü sonunda `frontier = next`.
   - Çıkışta `frontier_left = !frontier.is_empty()`.
   - Doğrudan görünüm `max_depth = 1` ile çağrılır ve `truncated = rows_cut` olur. CASCADE `MAX_DEPTH` ile çağrılır ve `truncated = rows_cut || frontier_left` olur.
7. **Çözüm ve satır kurma:**
   - Çözüm sorgusu (Karar 10) `Vec<Key>`'i sırayla çözer: `Resolved { type_label, identity, schema, raw: Option<RawHit> }` ve bağlı veritabanı `db_oid`.
   - `identity` boş (`NULL`) dönen anahtarlar sessizce atlanır (PG 14+'ta silinmiş nesne).
   - Bölüm zincirleri `search::load_chains` ile yüklenir. Girdi, `search::chain_rels(&[RawHit])` ile seçilir; bu işlev aramadaki mevcut süzgecin aynısıdır ve `search` içinde kullanılmak üzere çıkarılır.
   - `hit = raw.map(|r| search::to_hit(server, db_oid, &r, &chains))`.
   - Sıralama (`sort_rows`): `(depth, type_label, identity)`. `other_db` özet satırları en sonda, `other_db` adına göre.
8. **Özet satırları** (spec §2.4): `summarize(others: Vec<(String /*datname*/, ...)>) -> Vec<DepRow>` saf işlev. Veritabanı adına göre gruplar, `count` = satır sayısıdır. Satır alanları:
   - `type_label: "database"`, `identity: datname`, `schema: None`
   - `deptype: Other`, `code: ""`
   - `depth: 1`, `hidden: false`, `hit: None`
   - `other_db: Some(datname)`, `count: Some(n)`

   `datname` `NULL` ise (veritabanı bu arada silinmiş) satır atılır.
9. **Akışlar:**
   - **Ön denetim:** `mgr.is_connected(server)` değilse `Error::NotConnected`. Sürüm `PgVersion(self.mgr.info(server).ok_or(Error::NotConnected)?.version_num).major()`.
   - **Bağlantı hedefi:** `Local` → `Target::Database(db)`, `Shared` → `Target::Maintenance`.
   - **Varlık denetimi:** `exists(key)` (Karar 11) `false` ise `Error::NotFound("nesne")`. Subscription için denetim atlanır (yetki; spec §2.5).
   - **`dependencies`:**
     1. `DEPENDENCIES` sorgusu `p![key.class, key.oid, key.sub]` ile koşar. Satırlar `(key, src, code, keep)`'tir. Anahtar başına ilk satır tutulur; sorgu `ORDER BY` ile belirlenimcidir.
     2. Toplam `MAX_ROWS`'u aşarsa ilk `MAX_ROWS` tutulur ve `truncated = true` olur.
     3. Satırlar çözülür, sıralanır, döner (`depth = 1`).
   - **`dependents`, `Local`:** `cascade` false ise `walk(key, 1, …)`, true ise `walk(key, MAX_DEPTH, …)`. `step` kapanışı `DEPENDENTS_STEP` sorgusunu `p![classes, oids, subs]` ile koşar; diziler sınırdan kurulur (`Vec<u32>`, `Vec<u32>`, `Vec<i32>`). Sonra çözülür ve sıralanır.
   - **`dependents`, `Shared`:**
     - `cascade == true` → `Error::Invalid("paylaşılan nesnede CASCADE yok")`.
     - `DATABASE` hedefi → boş sonuç (`rows: []`, `truncated: false`). Ön yüz bu çağrıyı yapmaz; savunma amaçlıdır.
     - Diğerleri: `SHARED_DEPENDENTS` koşulur. `local = true` satırlar `Found { src: Src::Shdepend, depth: 1 }` olur ve çözülür. `local = false` satırlar `summarize`'a gider.
     - `MAX_ROWS` sınırı tam satırlara uygulanır.
   - **`tracing::debug!`** yalnız `rows`, `truncated`, `steps`, `ms` alanlarıyla yazılır. Ad, kimlik, OID ya da SQL **yazılmaz**.
10. **SQL** (sabitler; kullanıcı verisi yalnız parametre). `DEPENDENCIES`, `DEPENDENTS_STEP` ve `SHARED_DEPENDENTS` `static … VersionedSql = VersionedSql(&[(10, "…")])` olarak tanımlanır. Çözüm sorgusu sürüme göre iki varyantlıdır (`(10, RESOLVE_PG10)`, `(11, RESOLVE_PG11)`). Hepsi `include_str!` ile `crates/pgt-catalog/src/sql/` altındaki yeni dosyalardan gelir:
    - `deps_dependencies.sql`, `deps_dependents_step.sql`, `deps_shared_dependents.sql`, `deps_resolve.pg10.sql`, `deps_resolve.sql`.

    Metinler aşağıdadır. Uygulayıcı yalnız sözdizimi ya da tür hatalarını düzeltebilir. Anlamı değiştirmek gerekirse durup raporlar.

    **`deps_dependencies.sql`** (`$1` oid sınıf, `$2` oid nesne, `$3` int4 alt nesne):
    ```sql
    WITH tgt(classid, objid, own) AS (
      SELECT $1::oid, $2::oid, true
      UNION ALL
      SELECT 2618::oid, r.oid, false FROM pg_rewrite r
      WHERE $1::oid = 1259 AND $3::int4 = 0 AND r.ev_class = $2::oid AND r.rulename = '_RETURN'
      UNION ALL
      SELECT 2604::oid, a.oid, false FROM pg_attrdef a
      WHERE $1::oid = 1259 AND a.adrelid = $2::oid AND ($3::int4 = 0 OR a.adnum = $3::int4)
    )
    SELECT x.classid, x.objid, x.objsubid, x.code, x.src, x.keep FROM (
      SELECT CASE WHEN rw.oid IS NOT NULL OR ad.oid IS NOT NULL THEN 1259::oid ELSE d.refclassid END AS classid,
             COALESCE(rw.ev_class, ad.adrelid, d.refobjid) AS objid,
             CASE WHEN rw.oid IS NOT NULL THEN 0 WHEN ad.oid IS NOT NULL THEN ad.adnum::int4 ELSE d.refobjsubid END AS objsubid,
             d.deptype::text AS code, 'd'::text AS src, (d.classid = 1259 AND d.refclassid = 2606) AS keep
      FROM tgt t
      JOIN pg_depend d ON d.classid = t.classid AND d.objid = t.objid AND (NOT t.own OR d.objsubid = $3::int4)
      LEFT JOIN pg_rewrite rw ON d.refclassid = 2618 AND rw.oid = d.refobjid AND rw.rulename = '_RETURN'
      LEFT JOIN pg_attrdef ad ON d.refclassid = 2604 AND ad.oid = d.refobjid
      WHERE d.deptype <> 'p'
      UNION ALL
      SELECT s.refclassid, s.refobjid, 0, s.deptype::text, 's', false
      FROM pg_shdepend s
      WHERE s.classid = $1::oid AND s.objid = $2::oid AND s.objsubid = $3::int4 AND s.deptype <> 'p'
        AND s.dbid IN (0, (SELECT db.oid FROM pg_database db WHERE db.datname = current_database()))
    ) x
    WHERE NOT (x.classid = $1::oid AND x.objid = $2::oid)
    ORDER BY x.classid, x.objid, x.objsubid, x.src, x.code
    LIMIT 5001
    ```

    **`deps_dependents_step.sql`** (`$1` oid[], `$2` oid[], `$3` int4[]):
    ```sql
    SELECT s.classid, s.objid, s.objsubid, s.code, s.keep FROM (
      SELECT f.classid AS f_class, f.objid AS f_oid, f.objsubid AS f_sub,
             CASE WHEN rw.oid IS NOT NULL OR ad.oid IS NOT NULL THEN 1259::oid ELSE d.classid END AS classid,
             COALESCE(rw.ev_class, ad.adrelid, d.objid) AS objid,
             CASE WHEN rw.oid IS NOT NULL THEN 0 WHEN ad.oid IS NOT NULL THEN ad.adnum::int4 ELSE d.objsubid END AS objsubid,
             d.deptype::text AS code, (d.classid = 1259 AND d.refclassid = 2606) AS keep
      FROM unnest($1::oid[], $2::oid[], $3::int4[]) AS f(classid, objid, objsubid)
      JOIN pg_depend d ON d.refclassid = f.classid AND d.refobjid = f.objid AND (f.objsubid = 0 OR d.refobjsubid = f.objsubid)
      LEFT JOIN pg_rewrite rw ON d.classid = 2618 AND rw.oid = d.objid AND rw.rulename = '_RETURN'
      LEFT JOIN pg_attrdef ad ON d.classid = 2604 AND ad.oid = d.objid
      WHERE d.deptype <> 'p'
    ) s
    WHERE NOT (s.classid = s.f_class AND s.objid = s.f_oid AND (s.f_sub = 0 OR s.objsubid = s.f_sub OR s.objsubid = 0))
    ORDER BY s.classid, s.objid, s.objsubid, s.code
    LIMIT 20001
    ```
    Tek adımda 20.000'den fazla satır gelirse adım `rows_cut = true` ile biter. `walk`'a `StepRow` yerine `Result` hatası verilmez: `step` kapanışı satır sayısı 20.001 ise ilk 20.000'i döndürür ve bir `Cell<bool>` bayrağını kaldırır. Akış bu bayrakla `truncated`'ı da `true` yapar.

    **`deps_shared_dependents.sql`** (`$1` oid sınıf, `$2` oid nesne):
    ```sql
    SELECT s.classid, s.objid, s.objsubid, s.deptype::text AS code,
           (s.dbid = 0 OR s.dbid = (SELECT d.oid FROM pg_database d WHERE d.datname = current_database())) AS local,
           db.datname::text AS datname
    FROM pg_shdepend s LEFT JOIN pg_database db ON db.oid = s.dbid
    WHERE s.refclassid = $1::oid AND s.refobjid = $2::oid AND s.deptype <> 'p'
    UNION ALL
    SELECT 1259::oid, c.oid, 0, 't', true, NULL::text FROM pg_class c
    WHERE $1::oid = 1213 AND c.reltablespace = $2::oid AND c.relkind IN ('r', 'p', 'm', 'i', 'I')
    UNION ALL
    SELECT 1262::oid, d.oid, 0, 't', true, NULL::text FROM pg_database d
    WHERE $1::oid = 1213 AND d.dattablespace = $2::oid
    ORDER BY 1, 2, 3, 4
    LIMIT 20001
    ```

    **`deps_resolve.sql`** (PG 11+; `$1` oid[], `$2` oid[], `$3` int4[]). `{SYS}` ve `{EXT}` yer tutucuları **derleme zamanında** değil, `LazyLock<String>` içinde bir kez `search::SYS` ve `search::EXT` sabitleriyle değiştirilir. İkisi de kod sabitidir. Sonuç, sürüme göre seçilen bir `Arc<String>` olarak `query_text` ile koşar:
    ```sql
    SELECT u.ord::int8 AS ord, o.type::text AS type_label, o.identity::text AS identity, o.schema::text AS obj_schema,
           (SELECT d.oid FROM pg_database d WHERE d.datname = current_database()) AS db_oid,
           h.kind, h.oid, h.attnum, h.name, h.schema_oid, h.schema_name, h.rel_oid, h.rel_kind, h.owner, h.is_system
    FROM unnest($1::oid[], $2::oid[], $3::int4[]) WITH ORDINALITY AS u(classid, objid, objsubid, ord)
    CROSS JOIN LATERAL pg_identify_object(u.classid, u.objid, u.objsubid) o
    LEFT JOIN LATERAL (
      SELECT CASE WHEN c.relispartition THEN 'partition' WHEN c.relkind IN ('r', 'p') THEN 'table' WHEN c.relkind = 'v' THEN 'view'
                  WHEN c.relkind = 'm' THEN 'matview' WHEN c.relkind = 'S' THEN 'sequence' ELSE 'foreignTable' END,
             c.oid, 0::int2, c.relname::text, n.oid, n.nspname::text,
             CASE WHEN c.relkind = 'S' OR (c.relkind = 'f' AND NOT c.relispartition) THEN 0::oid ELSE c.oid END,
             CASE WHEN c.relkind = 'S' OR (c.relkind = 'f' AND NOT c.relispartition) THEN '' ELSE c.relkind::text END,
             NULL::text, {SYS}
      FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
      WHERE u.classid = 1259 AND u.objsubid = 0 AND c.oid = u.objid AND c.relkind IN ('r', 'p', 'v', 'm', 'S', 'f')
        AND NOT (c.relkind = 'S' AND EXISTS (SELECT 1 FROM pg_depend i WHERE i.classid = 1259 AND i.objid = c.oid AND i.deptype = 'i'))
      UNION ALL
      SELECT 'column', 0::oid, a.attnum, a.attname::text, n.oid, n.nspname::text, c.oid, c.relkind::text, c.relname::text, {SYS}
      FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace
      WHERE u.classid = 1259 AND u.objsubid > 0 AND a.attrelid = u.objid AND a.attnum = u.objsubid AND NOT a.attisdropped
        AND (c.relkind IN ('r', 'p', 'v', 'm') OR (c.relkind = 'f' AND c.relispartition))
      UNION ALL
      SELECT 'index', ic.oid, 0::int2, ic.relname::text, n.oid, n.nspname::text, c.oid, c.relkind::text, c.relname::text, {SYS}
      FROM pg_index x JOIN pg_class ic ON ic.oid = x.indexrelid JOIN pg_class c ON c.oid = x.indrelid JOIN pg_namespace n ON n.oid = c.relnamespace
      WHERE u.classid = 1259 AND u.objsubid = 0 AND x.indexrelid = u.objid AND c.relkind IN ('r', 'p', 'm')
      UNION ALL
      SELECT CASE WHEN p.prokind = 'p' THEN 'procedure' WHEN p.prorettype = 'trigger'::regtype THEN 'triggerFunction' ELSE 'function' END,
             p.oid, 0::int2, p.proname::text, n.oid, n.nspname::text, 0::oid, '', NULL::text, {SYS}
      FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
      WHERE u.classid = 1255 AND p.oid = u.objid AND p.prokind IN ('f', 'w', 'p') AND NOT {EXT}
      UNION ALL
      SELECT CASE WHEN t.typtype = 'd' THEN 'domain' ELSE 'type' END, t.oid, 0::int2, t.typname::text, n.oid, n.nspname::text, 0::oid, '', NULL::text, {SYS}
      FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace
      WHERE u.classid = 1247 AND t.oid = u.objid AND t.typtype IN ('d', 'e', 'c', 'r', 'b')
        AND (t.typtype <> 'c' OR EXISTS (SELECT 1 FROM pg_class c WHERE c.oid = t.typrelid AND c.relkind = 'c'))
        AND NOT EXISTS (SELECT 1 FROM pg_type el WHERE el.oid = t.typelem AND el.typarray = t.oid)
      UNION ALL
      SELECT 'constraint', k.oid, 0::int2, k.conname::text, n.oid, n.nspname::text, c.oid, c.relkind::text, c.relname::text, {SYS}
      FROM pg_constraint k JOIN pg_class c ON c.oid = k.conrelid JOIN pg_namespace n ON n.oid = c.relnamespace
      WHERE u.classid = 2606 AND k.oid = u.objid AND c.relkind IN ('r', 'p') AND k.contype IN ('p', 'u', 'c', 'x', 'f')
      UNION ALL
      SELECT 'trigger', g.oid, 0::int2, g.tgname::text, n.oid, n.nspname::text, c.oid, c.relkind::text, c.relname::text, {SYS}
      FROM pg_trigger g JOIN pg_class c ON c.oid = g.tgrelid JOIN pg_namespace n ON n.oid = c.relnamespace
      WHERE u.classid = 2620 AND g.oid = u.objid AND c.relkind IN ('r', 'p') AND NOT g.tgisinternal
      UNION ALL
      SELECT 'policy', o2.oid, 0::int2, o2.polname::text, n.oid, n.nspname::text, c.oid, c.relkind::text, c.relname::text, {SYS}
      FROM pg_policy o2 JOIN pg_class c ON c.oid = o2.polrelid JOIN pg_namespace n ON n.oid = c.relnamespace
      WHERE u.classid = 3256 AND o2.oid = u.objid AND c.relkind IN ('r', 'p')
      UNION ALL
      SELECT 'schema', n.oid, 0::int2, n.nspname::text, n.oid, n.nspname::text, 0::oid, '', NULL::text, {SYS}
      FROM pg_namespace n WHERE u.classid = 2615 AND n.oid = u.objid
      UNION ALL
      SELECT 'extension', e.oid, 0::int2, e.extname::text, 0::oid, NULL::text, 0::oid, '', NULL::text, false
      FROM pg_extension e WHERE u.classid = 3079 AND e.oid = u.objid
      UNION ALL
      SELECT 'foreignServer', s.oid, 0::int2, s.srvname::text, 0::oid, NULL::text, s.srvfdw, '', NULL::text, false
      FROM pg_foreign_server s WHERE u.classid = 1417 AND s.oid = u.objid
      UNION ALL
      SELECT 'publication', p2.oid, 0::int2, p2.pubname::text, 0::oid, NULL::text, 0::oid, '', NULL::text, false
      FROM pg_publication p2 WHERE u.classid = 6104 AND p2.oid = u.objid
      UNION ALL
      SELECT 'subscription', u.objid, 0::int2, ''::text, 0::oid, NULL::text, 0::oid, '', NULL::text, false
      WHERE u.classid = 6100
    ) h(kind, oid, attnum, name, schema_oid, schema_name, rel_oid, rel_kind, owner, is_system) ON true
    WHERE o.identity IS NOT NULL
    ORDER BY u.ord
    ```
    **`deps_resolve.pg10.sql`** aynıdır, yalnız fonksiyon parçası farklıdır:
    ```sql
      SELECT CASE WHEN p.prorettype = 'trigger'::regtype THEN 'triggerFunction' ELSE 'function' END,
             p.oid, 0::int2, p.proname::text, n.oid, n.nspname::text, 0::oid, '', NULL::text, {SYS}
      FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
      WHERE u.classid = 1255 AND p.oid = u.objid AND NOT p.proisagg AND NOT {EXT}
    ```
    PG 10'da `pg_identify_object` sonuç kolonları aynıdır (`type, schema, name, identity`). `{SYS}` her parçada `n` takma adını ister; uzantı/kolon parçaları `n` yoksa `false` yazar.

    **Süzgeç eşitliği (spec §2.5):** parça süzgeçleri `search.rs` `FRAGMENTS`'teki karşılıklarıyla aynıdır. Uygulayıcı her parçayı arama karşılığıyla satır satır karşılaştırır. Fark bulursa aramadakini esas alır ve rapora yazar (ör. sequence kimlik süzgeci, `ForeignServer` `w` birleşimi gereksiz, eklenmez).
11. **Varlık denetimi:** `pub(crate) fn exists_sql(key: Key) -> Option<&'static str>`. `None` denetimi atlar. Sabit metinler (`$1` oid; kolon için ek `$2` int2):

    | Koşul | Sorgu |
    |---|---|
    | `CLASS` + `sub > 0` | `SELECT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = $1 AND attnum = $2 AND NOT attisdropped)` |
    | `CLASS` | `… FROM pg_class WHERE oid = $1` |
    | `PROC` | `pg_proc` |
    | `TYPE` | `pg_type` |
    | `NAMESPACE` | `pg_namespace` |
    | `CONSTRAINT` | `pg_constraint` |
    | `TRIGGER` | `pg_trigger` |
    | `POLICY` | `pg_policy` |
    | `EXTENSION` | `pg_extension` |
    | `FDW` | `pg_foreign_data_wrapper` |
    | `FOREIGN_SERVER` | `pg_foreign_server` |
    | `USER_MAPPING` | `pg_user_mappings WHERE umid = $1` |
    | `PUBLICATION` | `pg_publication` |
    | `DATABASE` | `pg_database` |
    | `AUTHID` | `pg_roles` |
    | `TABLESPACE` | `pg_tablespace` |
    | `SUBSCRIPTION` | `None` |

    Kolon parametresi `i16`'dır (`sub as i16`), çünkü `attnum` `int2`'dir. Metinler `query_text` ile, `Arc::new(String::from(..))` biçiminde koşar.
12. **`search.rs` değişiklikleri** (davranış değişmez, yalnız görünürlük ve çıkarma):
    - `const SYS` ve `const EXT` → `pub(crate) const`
    - `RawHit` ve alanları zaten `pub(crate)`
    - `load_chains` → `pub(crate)`
    - `search` içindeki `parts` süzgeci → yeni `pub(crate) fn chain_rels(raw: &[RawHit]) -> Vec<u32>`. `search` bunu kullanır.
    - `RawHit::from_row` → `pub(crate)` ve yeni `pub(crate) fn kind_from(s: &str) -> Option<SearchKind>` (mevcut `match`'in çıkarılmış hali). `from_row` bunu kullanır ve bilinmeyen türde mevcut hatayı korur.
    - Çözüm satırında `kind` `NULL` olabilir. `deps.rs`, `lossy_opt(r, "kind")` `Some` ise `RawHit`'i kendi kurar (alan adları aynıdır, `name`/`owner` dahil). `from_row` çağrılmaz.

    Mevcut arama testleri değişmeden geçer.
13. **Tauri komutları** (`src-tauri/src/commands.rs`, `get_ddl`'in ardına; `Box::pin` kalıbı):
    ```rust
    #[tauri::command]
    pub async fn object_dependencies(state: State<'_, AppState>, id: String) -> CmdResult<pgt_catalog::deps::DepResult> {
        Ok(Box::pin(state.catalog.dependencies(&NodeId::parse(&id)?)).await?)
    }
    #[tauri::command]
    pub async fn object_dependents(state: State<'_, AppState>, id: String, cascade: bool) -> CmdResult<pgt_catalog::deps::DepResult> {
        Ok(Box::pin(state.catalog.dependents(&NodeId::parse(&id)?, cascade)).await?)
    }
    ```
    `main.rs` `generate_handler!` listesine `commands::get_ddl`'in ardından eklenir. `tauri.conf.json` ve capabilities **değişmez**. Uygulama komutlarına izin gerekmez; önceki planlarda da eklenmedi.
14. **Bağlamalar:** `cargo test -p pgt-catalog` `src/ipc/bindings/DepType.ts`, `DepRow.ts` ve `DepResult.ts`'i üretir. Bunlar commit edilir; satır sonları ts-rs'in ürettiği gibi kalır (LF). Mevcut bağlamalar LF ile yeniden yazılırsa yalnız **yeni üç dosya** eklenir ve `git checkout -- src/ipc/bindings/` ile geri kalanı geri alınır (sıra: önce yeni dosyaları sahnele, sonra geri al). Ön yüz bu türleri Plan 42'de kullanır.

## Global Constraints

- **Yeni dış bağımlılık yok.** `Cargo.toml` değişmez (`tokio`, `serde`, `ts-rs` zaten var). `std::sync::LazyLock` Rust 1.80+'dır; araç zinciri bunu karşılıyorsa kullanılır, değilse `OnceLock`.
- **Gizlilik:** `tracing`'e nesne adı, kimlik metni, OID, SQL ya da veritabanı adı yazılmaz; yalnız sayılar ve süre. Hata iletilerinde de ad yoktur.
- **SQL:** yalnız kod sabitlerinden kurulur, kullanıcı verisi her zaman parametredir. `format!` yalnız `{SYS}`/`{EXT}` sabitleri ve varlık tablosunun sabit metinleri için kullanılır.
- **Ön yüz değişmez** (Plan 42). Yeni bağlama dosyaları dışında `src/` değişmez. `scripts/bundle-budget.json` değişmez.
- **Docker:** yalnız `scripts/test-matrix.ps1`'in kendi `pgt-matrix-*` geçici kapsayıcıları kullanılır ve betik bunları siler. Başka kapsayıcı ya da süreçe dokunulmaz. Docker Desktop başlatılmaz; çalışmıyorsa matris koşusu "Docker yok" diye raporlanır ve elle koşu için not düşülür. Bağlantı adresi ya da parola günlüğe/çıktıya yazılmaz.
- **Biçim:** crate genelinde `cargo fmt` yok; yalnız değişen dosyalar mevcut biçeme uyar. Dosyalar CRLF ise CRLF korunur (`sed -i` yok; düzenleme aracı ya da bayt düzeyinde değiştirme).
- **Kalite kapıları:** `cargo test --workspace` (Docker'sız; entegrasyon testleri `PGT_TEST_URLS` yoksa atlanır) ve `cargo clippy --workspace --all-targets -- -D warnings` yeşil. Commit eki: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. `graphify-out/` ve `.superpowers/` commit edilmez.

## Review Focus

- **Çeviri ve öz satırlar:** view'ın tabloya bağı view olarak görünür, kural olarak görünmez. Tablonun kendi default'ları ve view'ın kendi kuralı ne bağımlılıklarda ne bağımlı nesnelerde kendisini gösterir. Üretilmiş kolonun başka kolona bağı kolon hedefinde görünür.
- **BFS doğruluğu:** elmasta nesne bir kez, en kısa derinlikle görünür. Döngü sonsuza gitmez. Derinlik sınırında `frontier_left` CASCADE'de `truncated` yapar, doğrudan görünümde yapmaz. 1000. satırdan sonra hemen kesilir.
- **Ağaç yolu eşitliği:** her `hit`'in `path` zinciri `list_children` ile yürünebilir. Kimlik sequence'ı, iç trigger, dizi/satır tipi `hit = None` olur (satır yine listelenir).
- **Paylaşılan nesneler:** rol satırları bağlı veritabanında tam, diğerlerinde özet. Veritabanı hedefinde dependents boş. Paylaşılanda `cascade = true` → `invalid`. Bakım veritabanı hedefi kullanılır.
- **Sürüm farkları:** PG 10 (`proisagg`, procedure yok, `I` deptype); PG ≤ 14 `p` satırları; PG 14+ `pg_identify_object` boş kimlik.

---

## Dosya Yapısı

| Dosya | Sorumluluk |
|---|---|
| yeni `crates/pgt-catalog/src/deps.rs`, `lib.rs` | Türler, OID'ler, hedef eşlemesi, tür/gizleme, BFS, özet, sıralama (Task 1–2) |
| `crates/pgt-catalog/src/search.rs` | Görünürlük + `chain_rels`/`kind_from` çıkarma (Task 3) |
| yeni `crates/pgt-catalog/src/sql/deps_*.sql`, `deps.rs` | SQL ve `impl Catalog` akışları (Task 3) |
| yeni `crates/pgt-catalog/tests/deps.rs`, `tests/fixtures/deps.sql` | Docker PG 10–18 entegrasyon testleri (Task 4) |
| `src-tauri/src/commands.rs`, `main.rs`, yeni `src/ipc/bindings/Dep*.ts`, `docs/testing.md`, spec | Komutlar, bağlamalar, belgeler (Task 5) |

---

### Task 1: Türler, katalog OID'leri, hedef eşlemesi, tür ve gizleme kuralları

**Dosyalar:** Yeni `crates/pgt-catalog/src/deps.rs`; değiştir `crates/pgt-catalog/src/lib.rs` (`pub mod deps;`).

**Arayüzler:** Karar 1–5'teki adlar ve imzalar birebir (`DepType`, `DepRow`, `DepResult`, `MAX_DEPTH`, `MAX_ROWS`, `cls::*`, `Key`, `DepTarget`, `target_of`, `Src`, `dep_type`, `is_hidden`). Henüz kullanılmayan `pub(crate)` öğeler için dosya başına `#![allow(dead_code)]` **konmaz**. Yalnız Task 3'te kullanılacak öğelere tek tek `#[allow(dead_code)] // Task 3` konur, Task 3 bunları kaldırır.

- [ ] **Adım 1: Başarısız testleri yaz** (`deps.rs` `#[cfg(test)] mod tests`):
  - `target_of`, her `Seg` varyantı için:
    - `srv:U/db:1/sch:2200/tbl:40` → `Local { db: 1, key: Key { CLASS, 40, 0 } }`
    - `…/tbl:40/col:3` → `Key { CLASS, 40, 3 }`
    - `…/view:40/col:1` → `Key { CLASS, 40, 1 }`
    - `…/tbl:30/tbl:50/col:2` (bölüm) → `rel = 50`
    - `…/fdw:7/fsrv:9` → `Key { FOREIGN_SERVER, 9, 0 }`
    - `srv:U/db:5` → `Shared { DATABASE, 5 }`
    - `srv:U/role:10` → `Shared { AUTHID, 10 }`
    - `srv:U/ts:11` → `Shared { TABLESPACE, 11 }`
    - `srv:U`, `srv:U/dbs`, `srv:U/db:1/schemas`, `grp:x`, `""` → `Invalid`

    Kimlikler `NodeId::parse` ile kurulur; sunucu kimliği de döner. Örnek kimlik biçimleri `search.rs` testlerindeki gibidir.
  - `dep_type`: spec §2.2 tablosunun her satırı, `(Depend, "o")` → `Other` (kaynak ayrımı), `(Shdepend, "n")` → `Other`, `(Depend, "zz")` → `Other`.
  - `is_hidden`: `(Depend, "i", false)` true, `(Depend, "I", false)` true, `(Depend, "i", true)` false, `(Shdepend, "i", false)` false, `(Depend, "a", false)` false.
  - `DepRow` JSON biçimi: `serde_json::to_value` ile alan adları camelCase (`typeLabel`, `otherDb`), `deptype` `"partitionPri"`.
- [ ] **Adım 2:** `cargo test -p pgt-catalog deps::` → derleme hatası ya da başarısızlık (RED).
- [ ] **Adım 3:** Türleri, `cls` modülünü, `Key`, `DepTarget`, `target_of`, `Src`, `dep_type`, `is_hidden`'ı yaz.
- [ ] **Adım 4:** `cargo test -p pgt-catalog deps::` yeşil. `cargo clippy -p pgt-catalog --all-targets -- -D warnings` temiz.
- [ ] **Adım 5: Commit** — `feat(deps): bağımlılık türleri, katalog OID'leri ve düğüm → hedef eşlemesi`.

### Task 2: BFS, özet satırları ve sıralama (saf)

**Dosyalar:** Değiştir `crates/pgt-catalog/src/deps.rs`.

**Arayüzler:** Karar 6 (`StepRow`, `Found`, `Walk`, `walk`), Karar 8 (`summarize`), Karar 7 (`sort_rows(rows: &mut [DepRow])`). `summarize` imzası: `pub(crate) fn summarize(datnames: Vec<Option<String>>) -> Vec<DepRow>` (her öğe bir `pg_shdepend` satırının veritabanı adıdır).

- [ ] **Adım 1: Başarısız testleri yaz.** Bellek içi graf `HashMap<Key, Vec<(Key, &str)>>` kurulur. `step` kapanışı sınırdaki her anahtarın kenarlarını `StepRow` olarak döndürür; çağrı sayısı sayılır.
  - zincir A←B←C: doğrudan (`max_depth 1`) yalnız B, `frontier_left == true`; CASCADE B (1), C (2), `frontier_left == false`, `steps == 3`
  - elmas A←B, A←C, B←D, C←D: D bir kez, derinlik 2
  - döngü A←B, B←A: B bir kez; A (başlangıç) `found`'da yok
  - 40 uzunlukta zincir, `max_depth 32`: 32 satır, `frontier_left == true`
  - `max_rows 3`, 5 doğrudan bağımlı: 3 satır, `rows_cut == true`, `steps == 1`
  - sıra: kapanış satırları ters sırada döndürse de `found` `key`'e göre artan
  - `step` hata döndürürse `walk` hatayı iletir
  - `summarize(vec![Some("b"), Some("a"), Some("b"), None])` → iki satır: önce `a` (`count 1`), sonra `b` (`count 2`); alanlar Karar 8'deki gibi
  - `sort_rows`: derinlik, sonra tür, sonra kimlik; özet satırları en sonda
- [ ] **Adım 2:** RED.
- [ ] **Adım 3:** `walk`, `summarize`, `sort_rows`'u yaz. `walk` Tokio gerektirmez; testler `#[tokio::test]` ya da `futures::executor` yerine mevcut crate'teki kalıpla (`#[tokio::test]`, `tokio` zaten dev-dependency ise) koşar.
- [ ] **Adım 4:** Yeşil + clippy.
- [ ] **Adım 5: Commit** — `feat(deps): CASCADE için düzey düzey gezinme, başka veritabanı özeti ve sıralama`.

### Task 3: SQL, `search.rs` çıkarımları ve `impl Catalog`

**Dosyalar:** Yeni `crates/pgt-catalog/src/sql/deps_dependencies.sql`, `deps_dependents_step.sql`, `deps_shared_dependents.sql`, `deps_resolve.sql`, `deps_resolve.pg10.sql`; değiştir `deps.rs`, `search.rs`.

**Arayüzler:** Karar 9–12. `Catalog::dependencies(&self, id: &NodeId) -> Result<DepResult>` ve `Catalog::dependents(&self, id: &NodeId, cascade: bool) -> Result<DepResult>`.

- [ ] **Adım 1: `search.rs` çıkarımları** (Karar 12). `cargo test -p pgt-catalog search::` değişmeden yeşil.
- [ ] **Adım 2: Başarısız birim testleri yaz** (`deps.rs`):
  - `resolve_sql(10)` `proisagg` içerir, `prokind` içermez. `resolve_sql(16)` tersini sağlar. İkisi de `{SYS}`/`{EXT}` yer tutucusu içermez (değiştirilmiş). Yalnız `$1`, `$2`, `$3` parametreleri vardır (`$4` yok).
  - Beş SQL dosyasında `'p'` pin süzgeci vardır (`deptype <> 'p'`; çözüm sorgusu hariç).
  - `exists_sql`: `SUBSCRIPTION` → `None`; kolon anahtarı `attnum = $2`; `USER_MAPPING` → `pg_user_mappings`; `AUTHID` → `pg_roles`; geri kalan her `cls::ALL` öğesinde `Some` (`REWRITE`/`ATTRDEF` hedef olamaz, `None`).
  - `dependents` `Shared` + `cascade = true` → `Invalid`. Bağlantısız katalogda sınanır: varlık denetiminden **önce** reddedilir, bu yüzden bağlantı gerekmez. Bağlantısız sunucuda `Local` hedef `NotConnected` verir. `Catalog::new(Arc::new(ConnectionManager::new()), …)` kalıbı `lib.rs` testlerindedir.
- [ ] **Adım 3:** RED.
- [ ] **Adım 4:** SQL dosyalarını (Karar 10 metinleri) ve akışları (Karar 9, 11) yaz. Satır okumaları:
  - `classid`/`objid` `u32`, `objsubid` `i32`, `code` `lossy`, `keep`/`local` `bool`, `datname` `lossy_opt`
  - çözümde `ord` `i64`, `type_label`/`identity` `lossy`, `obj_schema` `lossy_opt`, `db_oid` `u32`
  - `RawHit` alanları `search::RawHit::from_row` ile aynı türlerde okunur

  Karar 10'daki adım kırpma bayrağı (`Cell<bool>` ya da `Arc<AtomicBool>`) `truncated`'a katılır.
- [ ] **Adım 5:** `cargo test -p pgt-catalog` (Docker'sız) yeşil + clippy.
- [ ] **Adım 6: Commit** — `feat(deps): bağımlılık/bağımlı nesne sorguları ve Catalog API'si`.

### Task 4: Entegrasyon testleri (Docker PG 10–18)

**Dosyalar:** Yeni `crates/pgt-catalog/tests/deps.rs`, `crates/pgt-catalog/tests/fixtures/deps.sql`.

**Arayüzler:** `common::fixtures()` ile yalnız bağlı `Catalog` ve sunucu alınır. Fikstür, ortak `pgt_fixture` veritabanını **kirletmez** (şema listesi/snapshot testleri etkilenmesin): test kendi veritabanlarını kurar. `pgt_deps_fixture` ve `pgt_deps_other` süreç başına bir kez (`tokio::sync::OnceCell`) `drop_database` ile düşürülüp yeniden kurulur (`TEMPLATE template0 ENCODING 'UTF8'`). Rol `pgt_dep_role`, veritabanları düşürüldükten sonra `DROP ROLE IF EXISTS` ile yeniden yaratılır. Veritabanı OID'i `pg_database`'den okunur. Ağaç yürüyüşü `search.rs` testindeki `walk` yardımcısının kopyasıdır (dosyada tanımlı).

- [ ] **Adım 1: Fikstür `deps.sql`** (her sürümde geçerli; PG 11+ parçası `deps_pg11` sabiti olarak test dosyasında):
  ```sql
  CREATE SCHEMA dep_a;
  CREATE TABLE dep_a.base (id serial PRIMARY KEY, code text NOT NULL, amount int DEFAULT 0);
  CREATE VIEW dep_a.v1 AS SELECT id, code FROM dep_a.base;
  CREATE VIEW dep_a.v2 AS SELECT id FROM dep_a.v1;
  CREATE TABLE dep_a.child (id int PRIMARY KEY, base_id int REFERENCES dep_a.base(id));
  CREATE TABLE dep_a.ident (id int GENERATED BY DEFAULT AS IDENTITY, x int);
  CREATE FUNCTION dep_a.f_default() RETURNS int LANGUAGE sql AS 'SELECT 1';
  CREATE TABLE dep_a.uses_fn (id int, v int DEFAULT dep_a.f_default());
  CREATE FUNCTION dep_a.trg_fn() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END';
  CREATE TRIGGER dep_trg BEFORE INSERT ON dep_a.base FOR EACH ROW EXECUTE PROCEDURE dep_a.trg_fn();
  CREATE DOMAIN dep_a.posint AS int CHECK (VALUE > 0);
  CREATE TYPE dep_a.color AS ENUM ('r', 'g');
  CREATE TABLE dep_a.typed (p dep_a.posint, c dep_a.color);
  CREATE TABLE dep_a.parted (k int, v int) PARTITION BY RANGE (k);
  CREATE TABLE dep_a.parted_1 PARTITION OF dep_a.parted FOR VALUES FROM (0) TO (10);
  CREATE TABLE dep_a.cyc1 (id int PRIMARY KEY, other int);
  CREATE TABLE dep_a.cyc2 (id int PRIMARY KEY, other int REFERENCES dep_a.cyc1(id));
  ALTER TABLE dep_a.cyc1 ADD CONSTRAINT cyc1_other_fk FOREIGN KEY (other) REFERENCES dep_a.cyc2(id);
  ALTER TABLE dep_a.base ENABLE ROW LEVEL SECURITY;
  CREATE POLICY dep_pol ON dep_a.base TO pgt_dep_role USING (true);
  ```
  PG 11+ (`deps_pg11`): `CREATE PROCEDURE dep_a.p1() LANGUAGE sql AS 'SELECT 1';`. PG 12+: `CREATE TABLE dep_a.gen (a int, b int GENERATED ALWAYS AS (a * 2) STORED);`.

  `pgt_deps_other` içinde: `CREATE TABLE public.owned_elsewhere (i int); ALTER TABLE public.owned_elsewhere OWNER TO pgt_dep_role;`. Bakım veritabanında rolün nesnesi yoktur; rol, fikstür veritabanındaki politikada geçer.
- [ ] **Adım 2: Testler** (her `fixtures()` sunucusu için; düğüm kimlikleri `list_children` ile bulunur, OID yazılmaz):
  1. `catalog_oids_match_server`: `cls::ALL` için `SELECT $1::text::regclass::oid` eşittir. Bunun için `cls` modülü testten erişilebilir olmalıdır: `pub mod cls` yapılır ya da `deps::catalog_oids() -> &'static [(u32, &'static str)]` `pub` olarak verilir; **ikincisi** seçilir.
  2. `view_dependency_is_shown_as_view`: `base` → `dependents` içinde `v1` (`type_label` `"view"`, `deptype` `Normal`, `hit` dolu). `pg_rewrite` satırı yoktur (`type_label` `"rule"` olan satır yok).
  3. `cascade_follows_chain_with_depth`: `base` CASCADE → `v1` derinlik 1, `v2` derinlik 2, `truncated == false`. Doğrudan görünümde `v2` yok.
  4. `own_defaults_and_rules_are_not_self_rows`: `base` dependents'ta `base`'in kendi kolonu yok. `v1` dependencies'te `v1` yok; `base` (ya da `base` kolonları) var.
  5. `serial_and_identity`: `base` dependents'ta `base_id_seq` var, `hidden == false`, `deptype` `Auto`. `ident` dependents'ta kimlik sequence'ı `hidden == true`, `hit == None`.
  6. `default_function_dependency_maps_to_column`: `f_default` dependents'ta `uses_fn` tablosunun kolonu `v` var (`type_label` `"table column"`, `hit` kolon düğümü, `walk` geçer).
  7. `trigger_domain_enum`: `trg_fn` dependents'ta `dep_trg` (`hit` trigger). `posint` dependents'ta `typed.p` kolonu. `color` dependents'ta `typed.c` kolonu. `color` dependencies'te şema `dep_a`.
  8. `constraint_index_is_kept`: `base` PK constraint düğümünün dependents'ında PK index'i var ve `hidden == false`.
  9. `partition_link`: `parted_1` dependencies'te `parted` (`deptype` `PartitionPri`). `parted` dependents'ta `parted_1` (`hit` bölüm zinciriyle; `walk` geçer).
  10. `fk_cycle_terminates`: `cyc1` CASCADE sonlanır. `cyc2_other_fkey` ve `cyc1_other_fk` constraint'leri bir kez görünür.
  11. `role_dependents_local_and_summary`: `pgt_dep_role` dependents. Rol düğümü bakım veritabanına göredir; bu yüzden bakım veritabanında yerel satır yoktur. `pgt_deps_fixture` (politika) ve `pgt_deps_other` (sahip) için iki özet satırı vardır (`count >= 1`, `hit == None`, sıralı). `cascade = true` → `Invalid`.
  12. `database_dependencies_and_empty_dependents`: fikstür veritabanı düğümü dependencies'te sahip rol satırı (`deptype` `Owner`) — PG ≤ 14'te sahip bootstrap süper kullanıcıysa satır olmayabilir. Test bu yüzden yalnız "hata yok ve tüm satırlar `Owner`" doğrular. Dependents boş.
  13. `every_hit_is_reachable_in_tree`: 2–10'daki tüm sonuçlarda `hit` dolu satırların `path`'i `walk` ile yürünür.
  14. `pg10_has_no_procedure_and_pg11_does`: PG ≥ 11'de `p1` düğümünün dependencies'inde şema satırı var.
  15. PG 12+: `gen` tablosunun `a` kolonu dependents'ında `b` kolonu var (üretilmiş kolon, aynı tablo).
  16. `deleted_object_is_not_found`: geçici bir tablo yaratılıp düğüm kimliği alınır, tablo düşürülür → `dependencies` `NotFound`.
- [ ] **Adım 3:** Docker'sız `cargo test -p pgt-catalog --test deps` atlar (yeşil). Docker çalışıyorsa: `powershell -File scripts/test-matrix.ps1 -SkipPerf` (9 sürüm). Çalışmıyorsa rapora "matris koşulamadı: Docker yok" yazılır ve görev `DONE_WITH_CONCERNS` olur. Denetleyici kullanıcıya bildirir.
- [ ] **Adım 4:** Matris kırmızıysa SQL'i düzelt. Anlam değişikliği gerekirse (Karar 10) durup raporla.
- [ ] **Adım 5: Commit** — `test(deps): PG 10–18 entegrasyon testleri ve fikstür`.

### Task 5: Tauri komutları, bağlamalar ve belgeler

**Dosyalar:** Değiştir `src-tauri/src/commands.rs`, `src-tauri/src/main.rs`, `docs/testing.md`, spec; yeni `src/ipc/bindings/DepType.ts`, `DepRow.ts`, `DepResult.ts`.

- [ ] **Adım 1:** Karar 13 komutları ve `generate_handler!` kaydı.
- [ ] **Adım 2:** `cargo test --workspace` (Docker'sız). Bağlamalar: Karar 14. Yeni üç `.ts` dosyası `SearchHit`'e başvurur (`import type { SearchHit } from "./SearchHit"`); dosya içeriği gözle denetlenir.
- [ ] **Adım 3: `docs/testing.md`** — "Bağımlılıklar arka uç testleri (Plan 41)" kısa bölümü:
  - birim testler: hedef eşlemesi, tür tablosu, BFS bellek içi graf
  - entegrasyon testleri: ayrı `pgt_deps_fixture`/`pgt_deps_other` veritabanları ve `pgt_dep_role` rolü; ortak fikstürü kirletmediği
  - katalog OID doğrulaması
- [ ] **Adım 4: Spec** — durum satırı: "Plan 41 (arka uç, `docs/superpowers/plans/2026-11-29-deps-p41-arka-uc.md`) uygulandı; Plan 42 (ön yüz) bekliyor". Sona **"## 7. Plan 41 uygulama notları"** eklenir: SQL'in spec taslağından ayrıldığı noktalar (`LIMIT 5001/20001` adım sınırları, özet satırının alanları, `exists_sql`), matris sonucu (sürüm listesi ya da "Docker yoktu") ve §4 performans ölçümü (yapılabildiyse; yapılamadıysa "Plan 42 smoke'ta").
- [ ] **Adım 5: Bütünleşik doğrulama** — `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm run typecheck` (yeni bağlamalar derlenir). `git status` yalnız beklenen dosyaları gösterir.
- [ ] **Adım 6: Kapanış grep'leri** — `rg -n "tracing::" crates/pgt-catalog/src/deps.rs` satırlarında ad/kimlik alanı yok; `rg -n "format!\(" crates/pgt-catalog/src/deps.rs` yalnız `{SYS}`/`{EXT}` ve varlık tablosu için.
- [ ] **Adım 7: Commit** — `feat(deps): object_dependencies / object_dependents komutları, bağlamalar ve belgeler`.

---

## Kapanış kontrolü (Plan 41 bitişi)

- `Catalog::dependencies`/`dependents` spec §2.1–§2.7'yi karşılar. Matris (Docker varsa) 9 sürümde yeşildir.
- Komutlar kayıtlı ve bağlamalar üretilmiş. Ön yüz ve paket bütçesi değişmemiş.
- `main`'e yerel birleştirme **yalnızca kullanıcı onayıyla** ("main'e yerel birleştir"). Plan 42 (ön yüz) bunun ardından yazılır.

## Öz inceleme (plan yazımı sonrası)

- **Spec kapsamı:**

  | Spec | Plan |
  |---|---|
  | §2.1 düğüm tablosu | Karar 4, Task 1 |
  | §2.2 satır biçimi ve tür tablosu | Karar 2, 5, Task 1 |
  | §2.3 OID'ler | Karar 3, Task 4 test 1 |
  | §2.3 bağlantı hedefi | Karar 9 |
  | §2.3 iç parçalar ve çeviri | Karar 10, Task 4 test 2/4/6 |
  | §2.3 BFS | Karar 6, Task 2 |
  | §2.3 yaklaşıklık notu | ön yüz (Plan 42) |
  | §2.4 paylaşılanlar | Karar 8–10, Task 4 test 11/12 |
  | §2.5 ağaç yolu ve süzgeç eşitliği | Karar 7, 10, 12, Task 4 test 13 |
  | §2.6 gizleme | Karar 5, Task 4 test 5/8 |
  | §2.7 IPC ve hatalar | Karar 9, 11, 13, Task 3 adım 2, Task 4 test 16 |
  | §3 Rust testleri | Task 1–4 |
  | §4 performans | Task 5 notu |

- **Yer tutucu taraması:** "TBD/TODO" yok. Her görevde dosya, imza, test vakası ve commit iletisi somut. SQL metinleri tam.
- **Tip tutarlılığı:** `Key` (Task 1) → `walk`/`StepRow`/`Found` (Task 2) → akışlar (Task 3). `DepRow` (Task 1) → `summarize`/`sort_rows` (Task 2) → çözüm (Task 3). `catalog_oids()` (Task 4 için `pub`) → `cls::ALL`.
- **Bilinçli ayrılıklar:**
  - Spec'teki `count`/`other_db` için `type_label` `"database"` sabittir.
  - Adım sorgusu 20.001 satır sınırı spec'te yoktur; patlamaya karşı ek güvencedir ve `truncated` ile bildirilir.
  - Çözüm sorgusu silinmiş nesneyi atlar; hedefin kendisi ayrıca `exists_sql` ile denetlenir.
