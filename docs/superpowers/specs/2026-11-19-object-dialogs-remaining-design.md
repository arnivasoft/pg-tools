# pg-tools — Alt Proje 5c: Kalan Nesne Diyalogları Tasarımı (Policy, Tablespace, Bölümler, FDW, Publication, Subscription)

- **Tarih:** 2026-11-19
- **Durum:** Alt Proje 5c tamamlandı (Plan 34–40b uygulandı; elle kontrol `docs/smoke-test.md` Plan 35/37/40a/40b bölümlerinde bekliyor)
- **Kapsam:** Explorer'da bulunup diyaloğu olmayan **RLS politikası** ve **tablespace**; bölümlü tabloya **bölüm oluşturma / bağlama / ayırma**; ağaçta henüz bulunmayan **Foreign Data Wrapper, Foreign Server, User Mapping, Foreign Table, Publication, Subscription** (önce Explorer düğümleri, sonra diyaloglar).
- **Temel:** `docs/superpowers/specs/2026-10-06-object-dialogs-design.md` (mimari §2, risk modeli §3, arayüz §4, güvenlik §6, test §7 ve tüm sözleşme notları) ile `docs/superpowers/specs/2026-10-16-object-dialogs-routines-types-design.md` (R5 salt okunur kuralı, `editable`/`unsupported`, eklentiye ait nesneler, `OWNER TO` en sonda) **aynen geçerlidir**. Bu belge yalnızca yeni türleri, kurallarını ve kararlarını ekler; ana spec'in §1.3 "kapsam dışı" listesinden RLS politikaları, FDW/publication/subscription diyalogları, partition oluşturma/bağlama ve tablespace oluşturma çıkarılır.
- **Kullanıcı kararı (2026-11-19):** dört grubun tamamı kapsamda. Plan 33 CSV içe aktarmaya ayrılmıştır; bu alt proje Plan 34'ten başlar.

---

## 0. Teslim grupları ve sıra

| Grup | Planlar | İçerik |
|---|---|---|
| A | **Plan 34** (arka uç) → **Plan 35** (ön yüz) | Policy + tablo RLS bayrakları; Tablespace |
| B | **Plan 36** (arka uç) → **Plan 37** (ön yüz) | Bölüm oluştur / bağla / ayır / sınır değiştir |
| C | **Plan 38** (Explorer düğümleri) → **Plan 39** (arka uç) → **Plan 40** (ön yüz) | FDW, Foreign Server, User Mapping, Foreign Table, Publication, Subscription |

Her grup kendi dalında biter ve `main`'e ayrı birleşir; sonraki grup bir öncekinin birleşmesini bekler (ortak dosyalar: `model.rs`, `target.rs`, `manager.rs`, `ddl-kinds.ts`).

---

## 1. Kararlar (tüm gruplar)

| Konu | Karar |
|---|---|
| Ana paket | Bütçe tavanları **yükseltilmez**. Her ön yüz planının menü/ikon kancası, aynı görevde **adı konmuş bir telafiyle** (yalnız tembel kullanılan komutları `src/ipc/commands.ts`'ten tembel modüle taşımak) karşılanır; tavanlar ölçülen değere indirilir. |
| Yeni türler | `ObjectKind`'e eklenir: `policy`, `tablespace`, `partition`, `foreign_data_wrapper`, `foreign_server`, `user_mapping`, `foreign_table`, `publication`, `subscription`. |
| Sunucu kapsamı | `Tablespace` sunucu kapsamlıdır (`server_scoped() = true`; bakım veritabanında yüklenir/uygulanır; `databaseOid = null`). Diğer yeni türler veritabanı kapsamlıdır (Subscription dahil: `pg_subscription.subdbid`). |
| Gizli değerler | Subscription `CONNECTION` dizgesindeki `password` ve User Mapping / Foreign Server `OPTIONS` içindeki **`password`** anahtarı gizlidir: `Secret` tipinde taşınır, önizlemede `********`, `tracing`'e ve hata iletisine yazılmaz; yükleyici bu değeri **hiç döndürmez** (yerine `passwordSet: bool`). Değiştirilmeyen gizli değer ifadeye yazılmaz. |
| Genel `OPTIONS` | FDW / Server / User Mapping / Foreign Table / foreign kolon seçenekleri ortak `GenericOption { name, value, original }` listesidir; alter farkı `OPTIONS (ADD a 'x', SET b 'y', DROP c)` olarak tek ifadede yazılır. Ad: boş olmayan, NUL/denetim karakteri içermeyen tanımlayıcı (tırnaklanır); değer: `quote_literal`. |
| Serbest SQL | Policy `USING` / `WITH CHECK`, bölüm sınır değerleri, Publication satır süzgeci (PG 15+) mevcut kapıdan geçer (`check_free_sql` + `wrap` + `composed_is_clean`; sıradan `'…'` içinde `\` → `E'…'`). |
| Transaction dışı | `CREATE/DROP TABLESPACE`, `CREATE SUBSCRIPTION` (slot oluşturuluyorsa), `DROP SUBSCRIPTION` (slot bağlıysa), `ALTER SUBSCRIPTION … REFRESH PUBLICATION`, `DETACH PARTITION … CONCURRENTLY` (PG 14+) `stmt_nt` ile; kısmi uygulama kuralı (ana spec `failed.created`) geçerlidir. |
| Salt okunur | R5 kuralı: `unsupported` doluysa `editable = false`. Ek gerekçeler türlere göre aşağıda. Eklentiye ait (`from_extension`) FDW/server/foreign table salt okunurdur. |
| Sürüm kapıları | Arayüzde gizlenmez; ipucu + arka uç alan hatası (Plan 13 ilkesi; arayüz modelinde sunucu sürümü yok). |

---

## 2. Grup A — Policy ve Tablespace

### 2.1 Policy (RLS politikası)

- **Explorer:** mevcut `…/tbl:T/policies` koleksiyonu ve `pol:P` düğümü (yalnız sıradan ve bölümlü tablo). Koleksiyonda **Oluştur…**, düğümde **Düzenle… / Yeniden adlandır… / Sil…**. Oluşturma bağlamı: `schemaOid`, `tableOid`.
- **Alanlar (`PolicyDef`):** `schema`, `table` (bağlamdan; değiştirilemez), `name`, `command` (`all|select|insert|update|delete`), `permissive` (`true` = PERMISSIVE, `false` = RESTRICTIVE; PG 10+), `roles` (boş liste = `PUBLIC`; öğeler rol adı, `public` ayrı öğe değil), `using` (serbest SQL, isteğe bağlı), `withCheck` (serbest SQL, isteğe bağlı), `comment`, `editable`, `unsupported`.
- **Doğrulama:** `insert` için `using` yasak; `select` ve `delete` için `withCheck` yasak (PG kuralı, alan hatası). `all`/`update` her ikisini kabul eder. En az biri olmayan politika geçerlidir (PG varsayılanı) ama önizleme uyarısı verir ("ifadesiz politika: PERMISSIVE → tüm satırlar, RESTRICTIVE → etkisiz").
- **Düzenleme:** `ALTER POLICY … RENAME TO`, `ALTER POLICY … TO roller`, `USING (…)`, `WITH CHECK (…)` (Safe; tek `ALTER POLICY` ifadesinde birleştirilir). `command` ya da `permissive` değişimi PG'de yapılamaz → aynı transaction'da `DROP POLICY` + `CREATE POLICY` (**Destructive** + not "aynı transaction içinde yeniden kurulur"; Plan 18 trigger kalıbı). Bir ifadeyi **kaldırmak** (`using` doluydu → boş) `ALTER POLICY` ile yapılamaz → aynı yeniden kurma.
- **RLS durumu:** yükleyici tablonun `relrowsecurity` / `relforcerowsecurity` değerlerini salt okunur `tableRls: { enabled, forced }` olarak döndürür; tabloda RLS kapalıyken önizleme uyarısı: "Tabloda satır güvenliği kapalı; politika etkili olmaz." 
- **Tablo diyaloğuna ek (Table):** `TableDef.rowSecurity: { enabled, forced }` (`#[serde(default)]`; yeni tabloda `false/false`). Alter: `ALTER TABLE … ENABLE/DISABLE ROW LEVEL SECURITY`, `FORCE/NO FORCE ROW LEVEL SECURITY`. Risk: ENABLE ve FORCE **Destructive** (politika yoksa sahip dışındaki herkes için tablo boş görünür: önizleme notu), DISABLE ve NO FORCE Safe + uyarı ("politikalar devre dışı kalır"). Bölüm tablosunda da düzenlenebilir.
- **Silme:** `DROP POLICY name ON tablo` — **Destructive** (erişimi genişletebilir ya da daraltabilir). CASCADE yoktur.
- **Salt okunur:** yok (tüm politikalar modellenebilir); tablo eklentiye aitse politika da salt okunurdur.
- **Kimlik:** politika adı tablo içinde tekildir; `created` yeni oid ile döner (yeniden kurmada oid değişir → sekme `object`'i güncellenir, ana spec kuralı).
- **Açılır listeler:** roller (`roles`, mevcut).

### 2.2 Tablespace

- **Explorer:** sunucu altındaki `tablespaces` koleksiyonu ve `ts:N` düğümü. Koleksiyonda **Oluştur…**, düğümde **Düzenle… / Yeniden adlandır… / Sil…** ve **Yetkiler…** (bkz. ACL).
- **Alanlar (`TablespaceDef`):** `name`, `owner`, `location` (sunucudaki mutlak dizin; yalnız oluşturmada; boş dizge = yerinde (`allow_in_place_tablespaces`) **desteklenmez** → alan hatası), `options` (`seq_page_cost`, `random_page_cost`, `effective_io_concurrency`, `maintenance_io_concurrency` (PG 13+); sayısal **metin**, boş = ayarsız), `comment`, `editable`, `unsupported`.
- **Doğrulama:** `location` mutlak yol olmalı (Windows sürücü harfi `C:\…` ya da `/` ile başlayan); NUL ve tek tırnak dışı karakter serbest, `quote_literal` ile yazılır; yükleyici `pg_tablespace_location()` döndürür. Ad `pg_` ile başlayamaz (PG kuralı, alan hatası). Seçenek değerleri: `seq_page_cost`/`random_page_cost` sonlu ≥ 0 ondalık; `*_io_concurrency` 0–1000 tamsayı.
- **İfadeler:** `CREATE TABLESPACE … OWNER … LOCATION '…' [WITH (…)]` (**transaction dışı**; ardından `COMMENT` ayrı ifade — kısmi uygulama kuralı), `ALTER TABLESPACE … RENAME TO`, `OWNER TO` (en sonda), `SET (…)` / `RESET (…)`, `COMMENT ON TABLESPACE`. `DROP TABLESPACE` **transaction dışı**, **Destructive** (boş değilse PG 55000 ile reddeder → ipucu: "Tablespace boş değil; önce içindeki nesneleri başka tablespace'e taşıyın (bu tablespace başka veritabanlarında da nesne içerebilir).").
- **Salt okunur:** `pg_default` ve `pg_global` (gerekçe "sistem tablespace'i"); yeniden adlandır/sil açık ret.
- **İzinler:** `CREATE TABLESPACE` süper kullanıcı ister → PG 42501 iletisi + ipucu "yalnızca süper kullanıcı". Arayüz önceden engellemez.
- **ACL:** Plan 20/22 yetki matrisi `tablespace` türüyle genişletilir (tek ayrıcalık `CREATE`; `GRANT … ON TABLESPACE`). Varsayılan yetkiler kapsam dışıdır (PG desteklemez).

### 2.3 Risk özeti (Grup A)

| Risk | İfadeler |
|---|---|
| Safe | `CREATE POLICY`, `ALTER POLICY` (ad/roller/ifadeler), `COMMENT`, `CREATE TABLESPACE`, tablespace `RENAME`/`OWNER TO`/`SET`/`RESET`, tablo `DISABLE`/`NO FORCE ROW LEVEL SECURITY` (+ uyarı) |
| Destructive | `DROP POLICY`, politika yeniden kurma, tablo `ENABLE`/`FORCE ROW LEVEL SECURITY`, `DROP TABLESPACE` |
| DataLoss | — |

---

## 3. Grup B — Bölümler (Partition)

### 3.1 Model

- **Yeni tür `partition`** yalnızca bölüm **sınırı ve üyeliği** içindir; bölüm tablosunun kendi özellikleri (ad, sahip, tablespace, yorum, fillfactor) mevcut **Table** diyaloğunda kalır (Plan 12/13 `isPartition` kuralı değişmez).
- **`PartitionDef`:** `parentSchema`, `parentTable` (bağlamdan; değiştirilemez), `strategy` (üst tablonun `range|list|hash`'i; yükleyici doldurur, salt okunur), `keyCount` (salt okunur), `mode` (`create` | `attach`; yalnız oluşturmada anlamlı), `schema`, `name` (create: yeni tablo; attach: bağlanacak **var olan** tablo), `bound` (aşağıda), `partitionBy` (yalnız create; isteğe bağlı alt bölümleme, mevcut `PartitionByDef`), `tablespace`, `owner`, `comment` (yalnız create; attach'te yok sayılır), `editable`, `unsupported`.
- **`PartitionBound`** (etiket `kind`): `range { from: BoundValue[], to: BoundValue[] }`, `list { values: string[] }`, `hash { modulus, remainder }`, `default` (PG 11+). `BoundValue` (etiket `kind`): `value { sql }` | `minvalue` | `maxvalue`. Değer ifadeleri serbest SQL'dir (sabit ifade; PG 10–11 yalnız literal kabul eder → PG hatası olduğu gibi). `list.values` içinde `NULL` serbesttir.
- **Doğrulama:** `range` için `from`/`to` uzunluğu = `keyCount`; `MINVALUE`/`MAXVALUE` sonrasında aynı tarafta yalnız aynı anahtar sözcük (PG kuralı); `list` en az bir değer; `hash` `modulus ≥ 1`, `0 ≤ remainder < modulus`; strateji uyuşmazlığı alan hatası (`bound`). `default` PG < 11 alan hatası; `hash` PG < 11 alan hatası.

### 3.2 Explorer ve eylemler

- **Bölümlü tablonun `partitions` koleksiyonu:** **Bölüm oluştur…** (`mode = create`) ve **Bölüm bağla…** (`mode = attach`; `name` seçimi için açılır liste: aynı veritabanındaki, bölüm olmayan, kalıtımsız sıradan/bölümlü tablolar — `attachable_tables` lookup'ı, en çok 5000).
- **Bölüm düğümü (`…/tbl:P/tbl:C`):** mevcut **Düzenle…** (Table) korunur; ek olarak **Bölüm sınırı…** (Partition diyaloğu yüklenir: `bound` düzenlenebilir) ve **Bölümü ayır…** (ayırma diyaloğu).
- **İfadeler:**
  - create: `CREATE TABLE s.n PARTITION OF ps.pt FOR VALUES … | DEFAULT [PARTITION BY …] [TABLESPACE …]`, sonra `ALTER TABLE … OWNER TO`, `COMMENT` (Safe).
  - attach: `ALTER TABLE ps.pt ATTACH PARTITION s.n FOR VALUES … | DEFAULT` (**Destructive**: tablo taranır, kısıt doğrulanır; üst tabloda PG 12+ `SHARE UPDATE EXCLUSIVE`, öncesinde `ACCESS EXCLUSIVE` — önizleme notu sürüme göre).
  - sınır değiştir: aynı transaction'da `DETACH` + `ATTACH` (**Destructive** + not "aynı transaction içinde yeniden bağlanır; tablo yeniden taranır").
  - ayır: `ALTER TABLE ps.pt DETACH PARTITION s.n` (**Destructive**: satırlar üst tablodan görünmez olur); PG 14+ seçenekli `CONCURRENTLY` (transaction dışı, DEFAULT bölüm varken PG reddeder → ipucu) ve yarım kalmış ayırmada `FINALIZE` (yükleyici `pg_inherits.inhdetachpending` PG 14+ → `unsupported` değil, `detachPending: true`; ayırma diyaloğu yalnız FINALIZE sunar).
- **Yükleme:** sınır `pg_get_expr(relpartbound)` metninden ayrıştırılır (`FOR VALUES FROM (…) TO (…)`, `IN (…)`, `WITH (modulus m, remainder r)`, `DEFAULT`); değer listeleri mevcut `sqlscan` ile üst düzey virgüllerden bölünür. Ayrıştırılamayan metin → `unsupported` (+ salt okunur). Sabit nokta: `alter(loaded, loaded)` boş plan.
- **Hedef:** `partitions` koleksiyonu create bağlamı `schemaOid` + `tableOid` (üst tablo); bölüm düğümü `object = { kind: partition, oid: C }` yalnız **Bölüm sınırı…/Bölümü ayır…** eylemlerinde (Düzenle Table'ı açmaya devam eder) — `ddl_target_of` yanında `ddl_partition_target_of` ya da `DdlTarget.partition: Option<ObjectRef>` alanı (Plan 36 seçer; arayüz kimlik ayrıştırmaz).
- **Yenileme:** create/attach/detach sonrası üst tablonun `partitions` koleksiyonu ve (attach/detach'te) kaynak tablonun eski koleksiyonu yenilenir.

### 3.3 Risk özeti (Grup B)

| Risk | İfadeler |
|---|---|
| Safe | `CREATE TABLE … PARTITION OF`, sahip/yorum |
| Destructive | `ATTACH PARTITION`, `DETACH PARTITION [CONCURRENTLY|FINALIZE]`, sınır değiştirme |
| DataLoss | — (bölüm silme mevcut Table `DROP` akışıdır: DataLoss) |

---

## 4. Grup C — FDW, Foreign Server, User Mapping, Foreign Table, Publication, Subscription

### 4.1 Explorer düğümleri (Plan 38)

Yeni `NodeKind` / `Seg` / `Coll` (etiketler):

| Düğüm | Yol | Liste kaynağı | Not |
|---|---|---|---|
| Foreign Data Wrappers (`fdws`) → `fdw:N` | `db:D/fdws/fdw:N` | `pg_foreign_data_wrapper` | detay: handler adı |
| Foreign Servers (`fservers`) → `fsrv:N` | `…/fdw:N/fservers/fsrv:S` | `pg_foreign_server` (`srvfdw`) | detay: tür/sürüm |
| User Mappings (`umaps`) → `um:N` | `…/fsrv:S/umaps/um:U` | `pg_user_mappings` (seçenekler **okunmaz**) | etiket: rol adı ya da `PUBLIC` |
| Foreign Tables (`ftables`) → `ftbl:N` | `…/sch:S/ftables/ftbl:T` (+ `columns`) | `pg_class relkind='f'` + `pg_foreign_table` | detay: sunucu adı; kolonlar mevcut kolon listesi |
| Publications (`pubs`) → `pub:N` | `db:D/pubs/pub:N` | `pg_publication` | detay: `all tables` ya da tablo sayısı |
| Subscriptions (`subs`) → `sub:N` | `db:D/subs/sub:N` | `pg_subscription` (`subdbid` = bu DB) | detay: etkin/devre dışı |

- Her yeni tür için ana spec'teki düğüm eylemleri: **Özellikler** (props), **DDL** (Inspector), arama (Plan 32 `FRAGMENTS`'e ekleme: foreign table, publication, subscription, server), ikon. `Tables` koleksiyonu foreign table'ları listelemez (bugünkü davranış korunur; bölümlü tablonun yabancı bölümleri Plan 32'deki gibi `partitions` altında kalır).
- **Subscription okuma izni:** `pg_subscription` yalnız süper kullanıcıya (PG 16+: `pg_create_subscription` üyelerine sütun düzeyinde) açıktır; okunamazsa koleksiyon boş döner ve **Özellikler**'de "Görüntülemek için yetki gerekir" notu; hata toast'u yoktur. `subconninfo` **hiçbir zaman** Özellikler/DDL'e ham yazılmaz: `password=` değeri `********` ile maskelenir (Inspector DDL dahil).
- **User mapping seçenekleri:** Özellikler ve DDL'de `password` seçeneğinin değeri maskelenir; diğer seçenekler (`user`) görünür.

### 4.2 Diyaloglar (Plan 39 arka uç, Plan 40 ön yüz)

- **FDW (`ForeignDataWrapperDef`):** `name`, `owner`, `handler` (fonksiyon; isteğe bağlı), `validator` (fonksiyon; isteğe bağlı), `options`, `comment`. Create/alter `HANDLER`/`NO HANDLER`, `VALIDATOR`/`NO VALIDATOR` (Destructive: mevcut seçenekleri geçersiz kılabilir), `OPTIONS`, `RENAME`, `OWNER TO`. Süper kullanıcı gerekir (ipucu). Eklentiye ait FDW (ör. `postgres_fdw`) salt okunur; altındaki server/mapping düzenlenebilir. Açılır liste: `fdw_handlers` (`fdw_handler` dönen), `fdw_validators` (`(text[], oid)` imzalı).
- **Foreign Server (`ForeignServerDef`):** `name`, `fdw` (bağlamdan; değiştirilemez), `serverType`, `version`, `owner`, `options` (gizli `password` kuralı), `comment`. Alter: `VERSION`, `OPTIONS`, `RENAME`, `OWNER TO`; `TYPE` değişimi yeniden kurma gerektirir → desteklenmez (alan hatası). Drop: Destructive, CASCADE seçeneği DataLoss (mapping ve foreign table'lar düşer).
- **User Mapping (`UserMappingDef`):** `server` (bağlamdan), `role` (rol adı ya da `PUBLIC`; `CURRENT_USER` yazılmaz, rol adına çözülür), `options` (`password` gizli; yükleyici `passwordSet`), kimlik (`role`) değiştirilemez. Ad yoktur: Yeniden adlandır menüsü gösterilmez. Drop: Destructive. Yükleme: `pg_user_mappings` görünümü; seçenekleri okuma yetkisi yoksa (`umoptions` NULL) `unsupported` + salt okunur.
- **Foreign Table (`ForeignTableDef`):** `schema`, `name`, `owner`, `server` (açılır liste), `columns[{name, typeName, notNull, default, collation, options, original}]`, `options`, `comment`, `editable`, `unsupported`. Alter: `ADD/DROP/RENAME COLUMN`, `ALTER COLUMN TYPE` (Destructive değil, yabancı veri değişmez → Safe + not), `SET/DROP NOT NULL`, `SET/DROP DEFAULT`, `ALTER COLUMN … OPTIONS`, tablo `OPTIONS`, `RENAME`, `SET SCHEMA`, `OWNER TO`. `server` değişimi yeniden kurma → alan hatası (PG desteklemez). CHECK kısıtları, kalıtım ve `PARTITION OF` → `unsupported` (salt okunur). Drop: Destructive (yerel veri yoktur). **IMPORT FOREIGN SCHEMA** bu planda yok (backlog).
- **Publication (`PublicationDef`):** `name`, `owner`, `allTables` (yalnız create; alter'da değiştirilemez → alan hatası), `tables[{schema, name, columns?: string[] (PG 15+), where?: sql (PG 15+)}]`, `schemas: string[]` (PG 15+, `TABLES IN SCHEMA`), `publish {insert, update, delete, truncate (PG 11+)}`, `viaPartitionRoot` (PG 13+), `comment`. Alter: `ADD/DROP TABLE`, değişen süzgeç/kolon listesi için `SET TABLE` yerine ilgili tabloyu `DROP` + `ADD` (aynı transaction; Safe + not), `ADD/DROP TABLES IN SCHEMA`, `SET (publish = …, publish_via_partition_root = …)`, `RENAME`, `OWNER TO`. Drop: Destructive (abonelikler kopar). Açılır liste: tablolar (mevcut referans verilebilir tablolar lookup'ı), şemalar. `FOR ALL TABLES` süper kullanıcı ister (ipucu). PG 18'deki `publish_generated_columns` → `unsupported` değil, okunur ve korunur alan (`publishGeneratedColumns: Option`; yalnız PG 18+ yazılır).
- **Subscription (`SubscriptionDef`):** `name`, `owner`, `connection` (gizli; yükleyici `password=` hariç bağlantı dizgesini `connectionMasked` olarak, parola varlığını `passwordSet` olarak döndürür; düzenlemede kullanıcı tam dizgeyi yeniden girer — kısmi düzenleme yok), `publications: string[]`, `enabled`, `slotName` (boş = abonelik adı; `NONE` ayrı bayrak `noSlot`), yalnız create: `createSlot`, `copyData`, `connect`; her ikisinde: `synchronousCommit`, `binary` (PG 14+), `streaming` (`off|on`, PG 16+ `parallel`), `twoPhase` (PG 15+, yalnız create), `disableOnError` (PG 15+), `origin` (PG 16+ `any|none`), `passwordRequired`/`runAsOwner` (PG 16+), `failover` (PG 17+), `comment`.
  - Create: `CREATE SUBSCRIPTION … CONNECTION '…' PUBLICATION … WITH (…)`; `createSlot = true` (varsayılan) → **transaction dışı**; önizlemede bağlantı `CONNECTION '********'` (yalnız `password` maskeli değil, **tüm dizge** maskelenir — kullanıcı adı/ana makine de sırdır kabul edilir).
  - Alter: `CONNECTION`, `SET PUBLICATION … WITH (refresh = false)` + ayrı isteğe bağlı **REFRESH PUBLICATION** eylemi (transaction dışı, Destructive: `copy_data` ile yeni tablolar kopyalanır), `ENABLE`/`DISABLE` (DISABLE Destructive: çoğaltma durur), `SET (…)`, `RENAME`, `OWNER TO`.
  - Drop: `DROP SUBSCRIPTION` — slot bağlıysa **transaction dışı**, **Destructive** (uzak slot silinir); bağlantı kurulamıyorsa PG hatası → ipucu: "Önce DISABLE edip `slot_name = NONE` ayarlayın (uzak slotu elle silmeniz gerekir)" ve diyalogda **"Slotu bırakarak sil"** seçeneği (aynı akışın üç ifadesi: `DISABLE`, `SET (slot_name = NONE)`, `DROP`).
  - Süper kullanıcı (PG 16+: `pg_create_subscription`) gerekir; 42501 ipucu.
- **Gizlilik testi:** her gizli alan için insta anlık görüntüsü önizlemede değerin bulunmadığını, `Debug`/`tracing` biçiminde bulunmadığını ve hata iletisinde bulunmadığını doğrular (Secret kalıbı).

### 4.3 Risk özeti (Grup C)

| Risk | İfadeler |
|---|---|
| Safe | Tüm `CREATE`'ler, `OPTIONS` değişikliği, `RENAME`, `OWNER TO`, `COMMENT`, foreign table kolon değişiklikleri, publication tablo/şema ekleme, subscription `ENABLE`, `SET (…)`, `CONNECTION` |
| Destructive | FDW `HANDLER`/`VALIDATOR` değişimi, tüm `DROP`'lar (CASCADE'siz), publication tablo/şema çıkarma, subscription `DISABLE`, `REFRESH PUBLICATION`, `SET PUBLICATION` |
| DataLoss | `DROP … CASCADE` (FDW/server) |

---

## 5. Arayüz

- Ana spec §4 aynen: sağ panelde sekme, SQL önizleme, risk rozeti, onay, kilit/üretim koruması, "Query Tool'da aç" (gizli değer içeren planlarda kapalı — Plan 15 parola kuralı).
- Yeni formlar tembel parçalardadır (`PolicyForm`, `TablespaceForm`, `PartitionForm`, `DetachPartitionDialog`, `FdwForm`, `ForeignServerForm`, `UserMappingForm`, `ForeignTableForm`, `PublicationForm`, `SubscriptionForm`); metinler `src/app/strings-*.ts` tembel modüllerinde. Ortak `OptionsEditor` (genel seçenek satır düzeyi; gizli anahtar için parola alanı).
- Serbest SQL alanları (Policy `USING`/`WITH CHECK`, bölüm sınır değerleri, publication `WHERE`) tek satır ya da küçük `textarea`; CodeMirror zorunlu değil.
- Gizli alanlar: parola alanı `type=password`, değer yalnız form yerel sinyali + denetleyici `secrets` haritası (Plan 15 kalıbı); sekme kapanınca silinir; `localStorage`'a yazılmaz.
- Ana paket: her ön yüz planı `ddl-kinds.ts` ve Explorer menü/ikon değişikliğini **aynı görevde** adı konmuş telafiyle karşılar; `__vite__mapDeps` ve preload listesi ölçülür.

## 6. Güvenlik

- Tanımlayıcılar `quote_ident`/`qualified`, değerler `quote_literal`; serbest SQL kapısı; gizli değerler `Secret`.
- Politika ifadeleri, sınır değerleri, seçenek değerleri, bağlantı dizgesi ve konumlar `tracing`'e yazılmaz; yalnız işlem/tür/ifade sayısı/süre/kod.
- Tablespace `location` ve subscription bağlantısı gibi sunucu tarafı yollar/adresler hata toast'unda gösterilmez (PG iletisi bunları içerirse ileti olduğu gibi yalnız sekmedeki hata alanında gösterilir; toast'ta özet).

## 7. Test stratejisi

- Saf üreticiler: insta anlık görüntüleri (create, alter varyantları, yeniden kurma, drop, hostile adlar/değerler, gizli değer maskeleme, sürüm kapıları).
- Docker PG 10–18 gidiş-dönüş (`scripts/test-matrix.ps1 -Versions 10,…,18 -SkipPerf`): `create → load → eşit`, `alter(loaded, loaded)` boş plan, `alter(old, new) → load → new`.
  - Policy: RESTRICTIVE, rol listesi, ifade kaldırma → yeniden kurma, tablo RLS bayrakları.
  - Tablespace: konteyner içinde `postgres` kullanıcısına ait geçici dizin (test önce `mkdir`); transaction dışı create + comment; boş olmayan drop → 55000 ipucu.
  - Partition: range/list/hash/default (11+), MINVALUE/MAXVALUE, alt bölümleme, attach/detach, sınır değiştirme, `CONCURRENTLY` (14+), sınır ayrıştırma sabit noktası.
  - FDW: `postgres_fdw` ile (eklentiye ait FDW salt okunur; kendi server/mapping/foreign table'ımız loopback'e), user mapping parolasının yükte dönmediği.
  - Publication: tablo/şema (15+), kolon listesi ve `WHERE` (15+), `publish` seçenekleri.
  - Subscription: aynı konteynerde ikinci veritabanına (`connect = false`, `create_slot = false` ile transaction içi create; slotlu varyant `wal_level = logical` gerektirir → matris betiği bu sürümlerde konteyneri `-c wal_level=logical` ile başlatır; Plan 39 betiği genişletir).
- Explorer düğümleri (Plan 38): her yeni koleksiyon için liste/props/DDL testleri ve Plan 32 arama zinciri testi (`search.rs`) genişletilir.
- Ön yüz: vitest model testleri (doğrulama, fark, gizli değer yaşam döngüsü), reaktivite testi (`designer-reactivity.test.ts` kalıbı); GUI elle kontrol `docs/smoke-test.md` `[—]` maddeleri.

## 8. Kapsam dışı (backlog)

- `IMPORT FOREIGN SCHEMA` diyaloğu; foreign table CHECK kısıtları ve kalıtım; FDW `HANDLER` için yeni C fonksiyonu yazımı.
- Subscription'da bağlantı dizgesinin parça parça (ana makine/port/kullanıcı) düzenlenmesi; `ALTER SUBSCRIPTION … SKIP` (PG 15+); çoğaltma durum izleme (Dashboard işi).
- Yerinde tablespace (`allow_in_place_tablespaces`); tablespace'teki nesneleri toplu taşıma (`ALTER … SET TABLESPACE` / `ALTER TABLESPACE … MOVE` yoktur, PG'de `ALTER TABLE ALL IN TABLESPACE … SET TABLESPACE`).
- Bölüm bölme/birleştirme (`SPLIT/MERGE PARTITION`; PG 17 geliştirme sürecinde geri çekildi); kalıtım (`INHERITS`) düzenleme; EXCLUDE kısıtları.
- Partition (Plan 36 sonrası, ileride açılabilir): ayrıştırılamayan sınırlı ya da bilinmeyen stratejili bölüm salt okunurdur ve ayırma da kapalıdır (gerekçede yalnız ad yazdığı hâlde); foreign table ve bölümü olan bölümlü tablo `attachable_tables` listesinde yer almaz; ATTACH/DETACH ipucu eşleşmesi ifade metni alt dizgesiyledir (tırnaklı adda yanlış ipucu çıkabilir, kozmetik).
- Event trigger, rule, collation, cast, operator, FTS nesneleri, language, aggregate (Explorer'da yok).

---

## 9. Plan 34 sözleşme notları (Plan 35 için)

Aşağıdaki maddeler **gönderilen** davranışı anlatır (kod ve Docker PG 10–18 testleriyle doğrulandı).

### 9.1 Model alanları (camelCase) ve salt okunurluk

- `ObjectDef` etiketi `kind`: `policy`, `tablespace`. `ObjectKind::Tablespace.server_scoped() = true` (ön yüzde `isServerScoped("tablespace") = true`).
- `PolicyDef`: `schema, table, name, command (all|select|insert|update|delete), permissive (true = PERMISSIVE), roles[] (boş = PUBLIC), using, withCheck (serbest SQL, isteğe bağlı), comment, editable, unsupported, tableRls`. `tableRls` **salt okunur** `{enabled, forced}` bilgisidir: üretici yok sayar, yalnız yükleyici ve `defaults` doldurur (`#[serde(default)]`; gönderilmezse `null`). Yükleyici `roles`'u **ada göre sıralı** döndürür; sıra farkı değişiklik sayılmaz.
- `TablespaceDef`: `name, owner, location, options{seqPageCost, randomPageCost, effectiveIoConcurrency, maintenanceIoConcurrency} (her biri sayısal metin ya da null), comment, editable, unsupported`.
- `TableDef.rowSecurity: {enabled, forced}` (`#[serde(default)]`; yeni tabloda `false/false`). Yükleyici `relrowsecurity`/`relforcerowsecurity` okur; bölüm tablosunda ve INHERITS çocuğunda da düzenlenebilir.
- **`editable` ve `unsupported` için serde varsayılanı YOKTUR** (iki yeni tür dahil): yeni tanım `editable: true, unsupported: []` ile gönderilmelidir (`ddl_defaults` bunu doldurur; arayüz alanları düşürmemeli).
- **R5:** `unsupported` doluysa yükleyici `editable = false` döndürür. Politika: eklentiye ait tablo, sistem şeması, sıradan/bölümlü dışı ilişki, bilinmeyen komut, geçersiz UTF-8. Tablespace: `pg_default`/`pg_global` (`["Sistem tablespace'i"]`, `location = ""`), bilinmeyen `spcoptions` anahtarı (`seçenek <anahtar>`), geçersiz UTF-8. Salt okunur kapısı `alter`/`drop`'u bağlantıdan önce reddeder (kodsuz `invalid`, ad/konum içermeyen sabit gerekçe); `create` etkilenmez. Arayüz `editable = false` nesneyi salt okunur gösterir.
- **Tablespace ACL'sinde yalnız `pg_global` salt okunurdur** (`pg_default`'a yetki verilebilir); DDL için ikisi de salt okunurdur.

### 9.2 Alan yolları (`FieldError.path`)

- **Policy:** `name`, `schema`, `table` (alter'da tablo değişimi), `roles[i]` (çıplak `roles` ve `command` yolu üretilmez; kural ihlalleri `using`/`withCheck` yoluna düşer), `using`, `withCheck`, `comment`, `object` (salt okunur), `old.*` (bayat/geçersiz yüklü tanım). Kurallar: `insert` → `using` yasak; `select`/`delete` → `withCheck` yasak; rol öğeleri geçerli ad, yinelenen yok, `public` öğe olarak reddedilir ("PUBLIC için listeyi boş bırakın"); `cascade` yok sayılır (drop modeli `cascade: false`, Plan 35 kutuyu göstermez).
- **Tablespace:** `name` (`pg_` öneki dahil), `location` (boş değil, NUL ve tek tırnak (`'`) yok, mutlak yol, ≤ 1024 bayt; alter'da değişim; PG tek tırnağı her zaman reddeder), `options.seqPageCost`, `options.randomPageCost` (sonlu ondalık ≥ 0), `options.effectiveIoConcurrency`, `options.maintenanceIoConcurrency` (0–1000 tamsayı; maintenance PG < 13'te sürüm kapısı alan hatası), `owner`, `comment`, `object`, `old.*`.
- **Tablo RLS:** `rowSecurity.enabled`/`rowSecurity.forced` iki boolean'dır ve doğrulanmaz; bu yollarda alan hatası **üretilmez** (Plan 35 tablo formu yollarına eklemesi gerekmez).
- **ACL (Tablespace):** ayrıcalık kümesi yalnız `{Create}`, nesne ifadesi `GRANT … ON TABLESPACE <ad>`; şema alanı yok. **Varsayılan yetkiler yapısal olarak tablespace'i hedefleyemez** (istek biçimi tür taşımaz; Plan 35 menüde göstermemeli).

### 9.3 Kurallar: yeniden kurma, risk, kapılar

- **Politika alter:** (1) ad değiştiyse `ALTER POLICY … RENAME TO`; (2) `command`/`permissive` değişti **ya da** `using`/`withCheck` `Some → None` oldu → aynı transaction'da `DROP POLICY` + `CREATE POLICY` (**Destructive**, not "Politika aynı transaction içinde yeniden kurulur.", yorum yeniden yazılır), aksi hâlde tek `ALTER POLICY … [TO] [USING] [WITH CHECK]` (Safe); (3) `COMMENT ON POLICY`. Yalnız ad değişimi tek `RENAME`; rol sırası farkı boş plan. `comment: Some("")` yorumsuz sayılır (`None` ile eşdeğer; Tablespace/Table ile tutarlı).
- **Bayat denetimi (policy):** nesne denetimi (`plan_changed`) yüklü tanımın **tamamını** karşılaştırır; salt okunur `tableRls` dahildir. Tablonun RLS bayrakları değişirse (ör. tablo sekmesinden `ENABLE`/`DISABLE`/`FORCE`) o tablonun açık policy sekmelerinin sonraki alter/drop'u `plan_changed` döner; **Plan 35 tablo RLS değişiminden sonra policy sekmesini yeniden yüklemelidir.**
- **Oid:** yeniden kurma yeni oid üretir; `created` yeni `pg_policy` oid'iyle döner (sekme `object`'i güncellenmeli). **Yeniden adlandırma da `created` döndürür.** Yalnız yorum/ifade değişimi `created` döndürmez.
- **Risk:** Safe: create, `ALTER POLICY`, rename, comment, tablespace create/rename/owner/SET/RESET/comment, tablo `DISABLE`/`NO FORCE ROW LEVEL SECURITY`. **Destructive:** policy drop ve yeniden kurma, tablo `ENABLE`/`FORCE ROW LEVEL SECURITY` (+ not "Politikası olmayan tabloda sahibi dışındakiler hiçbir satır görmez."), `DROP TABLESPACE`. DataLoss yok.
- **Onay kapısı (ledger kararı):** Destructive planlar yalnız `confirmation_required` ister. **Üretimde ek ad onayı yoktur**; `production_confirmation_required` mevcut kapıda yalnız DataLoss içindir (Policy/RLS/Tablespace hiçbiri DataLoss değil). Arayüz Destructive için yalnız onay kutusunu göstermelidir.
- **Transaction:** Policy ve tablo RLS ifadeleri transaction içinde. **Tüm Tablespace ifadeleri transaction dışıdır** (`stmt_nt`): create + comment arasında kısmi uygulama olabilir (`failed.created` dolu, `committed = 1`; "Önceki ifadeler uygulandı…" ipucu). Yerinde (boş `location`) tablespace desteklenmez. Alter sırası: `RENAME`, `SET`, `RESET`, `COMMENT`, `OWNER TO` (en sonda); `location` create-only.
- **Uyarılar:** politika `using` ve `withCheck` ikisi de boşsa "İfadesiz politika: PERMISSIVE tüm satırlara izin verir, RESTRICTIVE etkisizdir."; `tableRls.enabled = false` ise "Tabloda satır güvenliği kapalı; politika etkili olmaz."; tablo `DISABLE`/`NO FORCE` → "Tablonun politikaları devre dışı kalır.". **Alter'da politika uyarıları yalnız plan boş değilse** eklenir (sabit nokta: boş plan, boş uyarı). `tableRls` create'te `defaults`'tan, alter'da yükleyiciden gelir; üretici bunu yazmaz.

### 9.4 `defaults(kind)` ve hedefler

- `defaults(Policy)`: bağlam `tableOid`'inden `schema`/`table`, `command = all`, `permissive = true`, `roles = []`, ifadeler `null`, `tableRls` = tablonun **güncel** bayrakları. `tableOid` yoksa kodsuz `invalid`; tablo yok/görünümse `not_found`. `defaults(Tablespace)`: `owner = null`, `location = ""`, seçenekler boş; bağlam verilirse `invalid`.
- Hedef: `…/tbl:T/pol:P` → `object(Policy, P)`, `refreshNodeId = …/tbl:T/policies`; `…/tbl:T/policies` → `create(Policy, schemaOid, tableOid)` (bölüm tablosu dahil). `tablespaces` → `create(Tablespace)`, `ts:N` → `object(Tablespace, N)`; `databaseOid = null`, `refreshNodeId = srv:U/tablespaces`. Tablespace yükleme/uygulama/ACL bakım veritabanında çalışır.
- `identity_changed`: Policy için ad değişimi **ya da** yeniden kurma, Tablespace için ad.

### 9.5 İpuçları (SQLSTATE → ipucu)

- `55000` + `DROP TABLESPACE`: "Tablespace boş değil; önce içindeki nesneleri başka tablespace'e taşıyın (başka veritabanlarındaki nesneler de sayılır)." Hiçbir şey değişmez.
- `42501` + `CREATE TABLESPACE`: "Tablespace oluşturmak süper kullanıcı yetkisi ister; konum dizini de PostgreSQL hizmet kullanıcısına ait olmalı." (genel yetki ipucunun yerine; 42501 dizin sahipliğinden de gelebilir).
- `58P01`, `42P17` + `CREATE TABLESPACE`: "Konum sunucuda var olan, PostgreSQL hizmet kullanıcısına ait boş bir dizin olmalı."
- `55006` + `CREATE TABLESPACE`: "Bu konum zaten bir tablespace tarafından kullanılıyor; boş ve kullanılmayan bir dizin seçin."
- `22023` + `CREATE TABLESPACE` (çoğunlukla `WITH` seçenek sınırları): kural ipucu **yoktur**, PG iletisi olduğu gibi kalır.
- `42710` + `CREATE POLICY` (aynı ad): özel ipucu yoktur, PG iletisi geçerlidir.
- **Kural ipuçları yalnız PG kendi ipucunu vermediyse uygulanır**; PG ipucu varsa olduğu gibi kalır. Transaction dışı ifadelerden sonra hata → kısmi uygulama ipucu (yalnız başka ipucu yoksa).

### 9.6 Güvenlik, günlük ve test notları

- İfade, ad, konum (`location`) ve SQL `tracing`'e, hata iletisine ya da diske yazılmaz (yakalama testi: `logging.rs`, Policy `USING` + tablespace adı/konumu). Salt okunur gerekçeleri ad/konum içermez.
- Serbest SQL (`using`, `withCheck`) `check_free_sql` + `wrap` + `composed_is_clean` kapısından geçer; sıradan `'…'` içinde `\` → `E'…'`. Yüklenen ifade düz `\` içeriyorsa yalnız o ifadeyi yazan düzenleme reddedilir.
- Tablespace Docker testleri `PGT_TEST_TS_ROOT` ister (matris betiği sağlar; yoksa atlanır): ts1, ts2, ts3, ts5 `policy_roundtrip`, ts6 `acl_roundtrip`, ts7 `manager`, ts8 `logging`.
- Şema karşılaştırması tablo RLS bayraklarını **karşılaştırır**, politikaları karşılaştırmaz (backlog).

### 9.7 Ön yüz bütçe notu

- Plan 34 sonunda ana paket **126,582 B**, başlangıç **154,255 B** (tavanlarla birebir, değişmedi). Plan 35'in `ddl-kinds.ts` ve Explorer menü/ikon kancası ek bayt getirir; **adı konmuş bir telafi gerekir** (yalnız tembel kullanılan komutları `src/ipc/commands.ts`'ten tembel modüle taşımak). Tavanlar yükseltilmez.
- Plan 34'te yalnızca tembel dosyalar uyum için değişti (`src/features/schema-diff` **değişmedi**): geçici `formMissing` bileşeni (`DesignerView.tsx`) ve metni (`src/app/strings-designer.ts`; Plan 35 gerçek formlarla değiştirir), boş `POLICY_PATHS`/`TABLESPACE_PATHS` (`forms-model.ts`; FORM_PATHS bütünlük denetimi Plan 35'te yeni yollarla tamamlanmalı), `drop-model.ts` (`cascade=false`, `force=false`), `designer-model.ts` (`KIND_LABELS`, `isServerScoped` Tablespace'i de kapsar, `defName`).

---

## 10. Plan 35 notları (Grup A ön yüzü)

- **Bütçe telafisi ve ölçümler:** `ddl-kinds.ts` ek baytı yalnız `qtMore` taşımasıyla karşılanamadı (10 B eksik); `qtMore` ve `qtCancel` birlikte tembel `src/ipc/qt-more-commands.ts`'e taşındı. Tavanlar yalnız düştü: ana paket 126582 → 126553 B, başlangıç 154255 → 154226 B. PolicyForm 12514 B, TablespaceForm 6147 B; tablo RLS metinleri ortak tembel TypeInput parçasında.
- **Komut kuralı aynalaması:** `insert` → USING kapalı, `select`/`delete` → WITH CHECK kapalı; komut değişince yasak hâle gelen ifade temizlenir. Diğer kurallar arka ucun alan hatasıyla gösterilir.
- **Yeniden kurma notu:** komut/tür değişimi ya da ifade kaldırma istemcide hesaplanır ve yalnız bilgi notu olarak gösterilir; seçim kutusu yoktur (arka uç otomatik yeniden kurar, Yıkıcı onay mevcut kapıdan gelir).
- **Politika sekmesi yenileme:** tablo alter'ı RLS/ad/şemayı değiştirirse aynı sunucu + veritabanındaki o tablonun politika sekmeleri yenilenir; kirli ya da uygulamadaki sekmede taslak ezilmez, `needsReload` işaretlenir.
- **FORCE notu:** FORCE açılırken taslakta RLS kapalıysa (ve ENABLE açılmıyorsa) Yıkıcı notu yerine bilgi notu "FORCE yalnız satır güvenliği açıkken etkilidir." (`forceWithoutEnable`) gösterilir; arka uç risk sınıflaması değişmez.
- **Biçim uyarıları engellemez:** tablespace seçenek uyarıları (sayı değil, negatif, 0–1000 dışı) gönderimi durdurmaz; yetkili doğrulama arka uç alan hatasıdır. Konum yalnız create'te düzenlenir.
- **Backlog:** politika ifadeleri için CodeMirror (şimdilik `textarea`); şema karşılaştırmada politikalar.

---

## 11. Plan 36 sözleşme notları (Plan 37 için)

Aşağıdaki maddeler **gönderilen** davranışı anlatır (kod ve Docker PG 10–18 testleriyle doğrulandı); §3'teki taslaktan ayrıldığı yerde bu bölüm geçerlidir.

### 11.1 Model alanları (camelCase) ve salt okunurluk

- `ObjectDef` etiketi `kind`: `partition`. `PartitionDef`: `parentSchema, parentTable, strategy (range|list|hash), keyCount, mode (create|attach), schema, name, bound, partitionBy, tablespace, owner, comment, detachPending, editable, unsupported`.
- **Salt okunurlar:** `strategy`, `keyCount`, `detachPending` üst tablodan/katalogdan gelir; istemcinin gönderdiği değerler yetkili değildir (alter, sınırı **yüklü (`old`)** `strategy`/`keyCount` ile doğrular). `detachPending` için `#[serde(default)]` vardır.
- **`editable` ve `unsupported` için serde varsayılanı YOKTUR:** yeni tanım `editable: true, unsupported: []` ile gönderilmelidir (`ddl_defaults` doldurur; arayüz alanları düşürmemeli).
- `PartitionBound` (etiket `kind`): `range { from: BoundValue[], to: BoundValue[] }`, `list { values: string[] }`, `hash { modulus, remainder }`, `default`. `BoundValue` (etiket `kind`): `value { sql }` | `minvalue` | `maxvalue`.
- **R5:** yükleyici `unsupported` doluysa `editable = false` döndürür: eklentiye ait tablo (`EXTENSION … (eklentiye ait)`), bilinmeyen bölümleme stratejisi, ayrıştırılamayan sınır ifadesi, geçersiz UTF-8. Salt okunur kapısı `alter`/`drop`'u bağlantıdan önce reddeder (kodsuz `invalid`, ad/sınır içermeyen sabit gerekçe). **Yükleyici `mode = create` ve `partitionBy`/`tablespace`/`owner`/`comment = null` döndürür** (bu özellikler Tablo diyaloğundadır); alter'da bunlar **yazılamaz**.
- `detachPending` (PG 14+ `pg_inherits.inhdetachpending`) `unsupported` **değildir**; ayırma yalnız `FINALIZE` olarak yapılır.
- Hedef eşlemesi bölüm düğümünü hâlâ `Table` olarak verir (`object`); `Partition` yalnız `partition` alanındadır (§11.4).

### 11.2 Alan yolları (`FieldError.path`)

- `parentSchema`, `parentTable`, `schema`, `name` (geçerli ad), `bound`, `bound.from`, `bound.to` (uzunluk ≠ `keyCount`), `bound.from[i]`, `bound.to[i]`, `bound.values`, `bound.values[i]`, `bound.modulus`, `bound.remainder`, `partitionBy.strategy`, `partitionBy.keys`, `partitionBy.keys[j]`, `tablespace`, `owner`, `comment`, `concurrently`, `cascade`, `object` (salt okunur, yarım kalmış ayırma, sürüm kapısı), `old.*` (bayat/geçersiz yüklü tanım: `old.parentSchema`, `old.parentTable`, `old.schema`, `old.name`).
- **Sınır kuralları:** `range` için `from`/`to` uzunluğu = `keyCount`; `MINVALUE`/`MAXVALUE` sonrasında aynı tarafta yalnız aynı anahtar sözcük (`bound.<taraf>[i]`); `list` en az bir değer (`NULL` serbest); `hash` `modulus ≥ 1`, `remainder < modulus`; strateji–sınır uyuşmazlığı `bound` yolunda. **HASH üst tabloda `default` sınırı da `bound` uyuşmazlığıdır** (§3.1 taslağında yazılı değildi; PG zaten reddeder). `default` PG < 11 → `bound` sürüm hatası; `hash` PG < 11 → `bound` sürüm hatası; `partitionBy` HASH PG < 11 → `partitionBy.strategy`; PG < 10 → `object` sürüm hatası. Serbest SQL değerler `check_free_sql` ve nihai sınır metni `composed_is_clean` kapısından geçer.
- **PG 10–11 sınır değerleri ham yazılır:** bu sürümlerin sınır dilbilgisi yalnız sabit kabul eder (parantezli ifade yok). PG ≥ 12'de değer `(<sql>\n)` ile sarılır; PG < 12'de kırpılmış ham metin yazılır ve değer **üst düzeyde virgül içeremez** (`bound.from[i]` / `bound.to[i]` / `bound.values[i]`: "PG 12 öncesinde sınır değeri tek bir sabit olmalı."). `--` ile biten değer her sürümde reddedilir. **PG < 12'de değer yorum da içeremez** (`--` ve `/*`; tırnak içindeki `--` serbest): "PG 12 öncesinde sınır değeri yorum içeremez." (yorum, sonraki değeri ya da `)`'i yutabilir). Doğrulama, yazılacak kırpılmış (`trim()`) metne yapılır; doğrulanan ve yazılan metin birebir aynıdır. Nihai denetim sınır metninde değil **tam CREATE/ATTACH ifadesinde** yapılır (`composed_is_clean` + satır yorumuyla bitmeme; yol `bound`). **`MINVALUE`/`MAXVALUE`** (kırpılmış, büyük/küçük harf duyarsız) serbest SQL değeri olarak verilemez, o değerin yolunda alan hatası: range'de "MINVALUE/MAXVALUE için anahtar sözcük seçeneğini kullanın.", list'te "MINVALUE/MAXVALUE yalnız RANGE sınırında kullanılır.". `alter(loaded, loaded)` her sürümde boş plandır (sabit nokta).
- **Alter yasakları:** kimlik (`parentSchema`, `parentTable`, `schema`, `name`) değişimi → o yolda alan hatası ("Bölümün adı, şeması ve üst tablosu değiştirilemez; yeniden adlandırma Tablo diyaloğundadır."); `owner`, `comment`, `tablespace`, `partitionBy` dolu ya da değişmişse → o yolda alan hatası ("Bölüm tablosunun özellikleri Tablo diyaloğunda düzenlenir."). Yani **alter'a bu dört alan `null` gönderilmelidir**; arayüz Partition sekmesinde bunları alter'da göstermemeli.

### 11.3 Kurallar: eylemler, risk, kapılar

- **create (`mode = create`):** `CREATE TABLE s.n PARTITION OF ps.pt FOR VALUES … | DEFAULT [PARTITION BY …] [TABLESPACE …]` (Safe), sonra `COMMENT ON TABLE` (`Some("")` yorumsuz sayılır), `ALTER TABLE … OWNER TO` (**en sonda**). `partitionBy`/`tablespace`/`owner`/`comment` yalnız `create` modunda doğrulanır ve yazılır; `attach`'te yok sayılır.
- **attach (`mode = attach`):** tek `ALTER TABLE ps.pt ATTACH PARTITION s.n …` (**Destructive**). Not sürüme göre: PG ≥ 12 "Tablo taranır ve sınır doğrulanır; üst tabloda SHARE UPDATE EXCLUSIVE kilidi alınır.", PG < 12 aynı metin `ACCESS EXCLUSIVE` ile. `name` **var olan** tablodur; `schema` onun şemasıdır.
- **alter (sınır değiştirme):** yalnız `bound` farkı → aynı transaction'da `DETACH PARTITION` (Destructive, not "Bölüm aynı transaction içinde yeniden bağlanır; tablo yeniden taranır.") + `ATTACH PARTITION` (Destructive, sürüme göre kilit notu). Sınır aynıysa **boş plan** — **yalnız üretici düzeyinde** (salt okunur ya da `detachPending` eski tanımda da). Yönetici üzerinden: `editable = false` eski tanımda Alter/Drop salt okunur kapısında reddedilir (boş plan dönmez); boş plan yönetici üzerinden yalnız `detachPending` (düzenlenebilir) eski tanım için geçerlidir. Salt okunur eski tanım → `object` hatası ("Bu bölüm salt okunurdur; değiştirilemez ve ayrılamaz."); `detachPending` → `object` hatası ("Yarım kalmış ayırma var; önce ayırmayı tamamlayın (FINALIZE).").
- **drop (= ayırma; tablo silinmez):** `PlanRequest::Drop`'un partition anlamıdır. **`PlanRequest::Drop.concurrently`** (`serde(default)`, TS'de isteğe bağlı) yalnız Partition'da geçerlidir; diğer türlerde `concurrently` alan hatası ("CONCURRENTLY yalnızca bölüm ayırmada kullanılır."). `cascade` Partition'da `cascade` alan hatası ("Bölüm ayırmada CASCADE yoktur."); `force` `force` alan hatası. Normal ayırma: `ALTER TABLE ps.pt DETACH PARTITION s.n` (transaction içinde, Destructive, not "Satırlar üst tablodan görünmez olur; tablo silinmez."). `concurrently = true`: `… CONCURRENTLY` (**transaction dışı**; PG < 14 → `concurrently` sürüm hatası). `detachPending = true`: `… FINALIZE` (transaction dışı; `concurrently` yok sayılır; PG < 14 → `object` sürüm hatası). Tablo ve satırlar korunur; DataLoss yoktur.
- **Onay kapısı:** tüm Partition planları en çok Destructive'dir → yalnız `confirmation_required`; **üretimde ek ad onayı yoktur** (`production_confirmation_required` yalnız DataLoss içindir). Arayüz yalnız onay kutusunu göstermelidir.
- **Bayat denetimi:** alter/drop `old` tanımın **tamamını** karşılaştırır (`plan_changed`); `identity_changed(Partition, Partition) = false` (alter ad/şema değiştirmez).
- **`created`:** create ve attach `created = Some(çocuk tablonun oid'i)` döndürür (`find_created`: şema + ad, `relispartition`); alter ve drop `created` döndürmez.
- **Transaction dışı ifadeler** (`CONCURRENTLY`/`FINALIZE`) tek ifadedir; hata verirse `committed = 0`, hiçbir şey değişmemiştir.
- **Uyarılar:** Partition planları uyarı üretmez (`warnings` boş).

### 11.4 `defaults(kind)`, hedefler ve yenileme

- `defaults(Partition)`: bağlam `tableOid` (üst tablo) ister; yoksa kodsuz `invalid`; tablo yoksa `not_found`; bölümlenmemiş tabloda `invalid` ("Bölüm yalnızca bölümlenmiş bir tablo altında oluşturulabilir."). Dönen: `parentSchema`/`parentTable`, `schema = parentSchema`, `name = ""`, `mode = create`, `strategy`/`keyCount` üst tablodan, `bound` boş iskelet (`range` → `keyCount` adet boş `value`; `list` → `[]`; `hash` → `modulus 1, remainder 0`), `partitionBy/tablespace/owner/comment = null`, `detachPending = false`, `editable = true`, `unsupported = []`.
- **Hedef:** `…/tbl:P/partitions` → `create(Partition, schemaOid, tableOid = P)`, `refreshNodeId = …/tbl:P/partitions`. Bölüm düğümü `…/tbl:P/tbl:C` → `object = Table C` (Düzenle Tablo'yu açmaya devam eder) **ve** yeni `DdlTarget.partition = { kind: partition, oid: C }` ("Bölüm sınırı…" ve "Bölümü ayır…" eylemleri bunu kullanır); `refreshNodeId = …/tbl:P/partitions`. `partition` alanı yalnız gerçek bölüm düğümünde yazılır (aksi hâlde JSON'da yoktur; TS'de isteğe bağlı). Alt bölümde üst tablo o bölümdür. Arayüz kimlik ayrıştırmaz.
- **İkinci yenileme hedefi `tablesRefreshNodeId`** (isteğe bağlı): bölüm düğümünde ve `partitions` koleksiyonunda yoldaki en yakın şemanın `tables` koleksiyonudur. **Yenileme kuralı:** create/attach/detach sonrası `refreshNodeId` (üst tablonun `partitions` koleksiyonu) **ve** `tablesRefreshNodeId` yenilenir. **Bilinen sınır:** üst tablodan farklı şemaya bağlanan/ayrılan tablonun şema koleksiyonu yenilenmez (hedef yalnız üst tablonun şemasını bilir; kimlik ayrıştırma yasaktır).
- **`AttachableTables`:** `LookupRequest::AttachableTables { parent_oid }` (JSON `{"kind":"attachable_tables","parent_oid":N}`; `server_wide = false`). Dönüş `LookupItem` listesidir: `value` = tablo adı, `detail` = şema adı; şema ve ada göre sıralı, en çok 5000. Dahil: bölüm olmayan, kalıtım ilişkisi olmayan, sıradan ya da bölümlü tablolar (bölümsüz bölümlü tablo dahil). Hariç: üst tablonun kendisi ve ataları (alt bölümlemede), bölümler, `pg_inherits`'te çocuk ya da üst olanlar, `pg_*`/`information_schema` şemaları, eklentiye ait tablolar.
- **Yükleme:** sınır `pg_get_expr(relpartbound)` metninden ayrıştırılır (`FROM … TO …`, `IN (…)`, `WITH (modulus m, remainder r)`, `DEFAULT`); değerler `sqlscan` ile üst düzey virgüllerden bölünür. Yüklenen değerler **sunucunun kanonik sabit metnidir** (`pg_get_expr`; ör. `1`, `'2024-01-01'`), `wrap`'lı DEĞİL; Plan 37 wrap soymaya çalışmamalıdır. `wrap` yalnız üretilen ifadededir (PG ≥ 12: `(<sql>\n)`); MINVALUE/MAXVALUE, hash ve default tam sabit noktadır.

### 11.5 İpuçları (SQLSTATE → ipucu)

Sabitler `crates/pgt-ddl/src/manager.rs`'tedir (`PARTITION_*_HINT`); SQLSTATE'ler Docker'da PG 10–18'de gözlenip testte sabitlendi (tahmin yok).

- `23514` + ifadede ` ATTACH PARTITION ` (bağlanan tabloda sınır dışı satır; sınır değiştirmenin yeniden bağlamasında da): "Tablodaki bazı satırlar bölüm sınırının dışında; önce bu satırları taşıyın ya da sınırı genişletin."
- `42P17` + ` ATTACH PARTITION ` (çakışan sınır): "Sınır başka bir bölümün sınırıyla çakışıyor (ya da tablo bölüm sınırıyla uyumsuz)."
- `55000` + ` DETACH PARTITION ` ve ifade ` CONCURRENTLY` ile biter (üst tabloda DEFAULT bölüm varken): "CONCURRENTLY, üst tabloda DEFAULT bölüm varken kullanılamaz; normal ayırmayı seçin." Hiçbir şey değişmez.
- `42809`/`42P16` için özel ipucu **yoktur**; PG iletisi olduğu gibi kalır. Kural ipuçları yalnız PG kendi ipucunu vermediyse uygulanır. İpucu yalnız ATTACH ifadesine bağlıdır (`PARTITION OF` çakışması PG iletisiyle kalır).

### 11.6 Güvenlik, günlük ve test notları

- Sınır değeri, tablo adı, yorum ve SQL `tracing`'e, hata iletisine ya da diske yazılmaz (yakalama testi: `crates/pgt-ddl/tests/logging.rs`, `partition_logging_is_bound_name_free`; yalnız `23514` kodu günlükte). `build/partition.rs` içinde `tracing::` yoktur. Salt okunur gerekçeleri ad/sınır içermez.
- Docker testleri: `crates/pgt-ddl/tests/partition_roundtrip.rs` (5 test; ayrı `pgt_ddl_pt…` veritabanı), `tests/manager.rs` (`partition_defaults_created_gates_and_stale_old`), `tests/logging.rs`. `detachPending` testi katalogda `pg_inherits.inhdetachpending` elle kurularak yapılır (atılabilir veritabanı); eklentiye ait tablo yolu yalnız SQL'dedir (Docker testi yok).
- `pgt-diff` Bölüm türünü `normalize/script`'te tanır (kind_rank 16, etiket "Bölüm").

### 11.7 Ön yüz bütçe notu

- Plan 36 sonunda ana paket **126,553 B**, başlangıç **154,226 B** (tavanlarla birebir, değişmedi). Plan 37'nin `ddl-kinds.ts` ve Explorer menü/ikon kancası ek bayt getirir; **adı konmuş bir telafi gerekir** (tavanlar yükseltilmez). `PlanRequest.Drop.concurrently` TS'de isteğe bağlı olduğundan ana paket etkilenmez.
- Plan 36'da yalnızca tembel dosyalar uyum için değişti (`src/features/schema-diff` **değişmedi**): `DesignerView.tsx` geçici `formMissing` koruması (metin `tdes.view.formMissing`), `KIND_LABELS.partition`, boş `FORM_PATHS.partition` (Plan 37 yeni yollarla tamamlamalı; bütünlük denetimi 17 tür), `drop-model.ts` (Partition: `cascade`/`force` yok; `concurrently` seçeneğini Plan 37 ekler).

---

## 12. Plan 37 notları (Grup B ön yüzü)

- **Bütçe telafisi ve ölçümler:** Plan 37 menü kancası ana pakete bayt ekledi; adı konmuş telafi: `qtRun` → `src/ipc/qt-more-commands.ts`, `ddlTargetOf` → `src/ipc/ddl-commands.ts`, `settingsGet` → yeni `src/ipc/settings-commands.ts` (hepsi yalnız tembel tüketicili), hata kartı metinleri (`gone`/`retry`/`refreshParent`) → `src/features/explorer/error-badge-card-text.ts` (ErrorBadgeCard başlık/etiketi kendi hesaplar). `boundObject`/`detachObject` koşulu mevcut `underPartitions()` ile yazıldı. Tavanlar yalnız düştü: ana paket 126553 → 126415 B, başlangıç 154226 → 154088 B. PartitionForm 22712 B, DropDialog 7827 B.
- **Tek "Oluştur…" + kip seçimi (bilinçli sapma):** ayrı "Bölüm bağla…" menü öğesi yoktur; Partitions koleksiyonundaki "Oluştur…" formunda yeni oluştur / var olan tabloyu bağla radio grubu vardır (ana paket baytı gerekçesi). Bağlanabilir tablo listesi `attachable_tables` lookup'ındandır.
- **Eylemler:** `boundObject` (Bölüm sınırı…) `bound` kipiyle alter sekmesini açar (`findAlter` tekilliği); `detachObject` (Bölümü ayır…) `detach` kipiyle drop diyaloğunu açar. İkisi de `DdlTarget.partition` yoksa `tdes.open.none` döner; Düzenle Table'ı açmaya devam eder.
- **`createContext`:** designer-controller, create kipinde üst tablo/şema bağlamını (`schemaOid` + `tableOid`) yalnız formun `attachable_tables` lookup'ındaki `parent_oid` için taşır; oluşturma isteği bağlam taşımaz (üst tablo `def.parentSchema/parentTable`).
- **İkinci yenileme:** uygulama sonrası Partitions koleksiyonuna ek olarak `tablesRefreshNodeId` (şemanın Tables koleksiyonu) yenilenir (`OpenContext.tablesNodeId`, drop'ta `extraRefreshNodeIds`; her biri ayrı, hata yutulur). Farklı şemaya bağlanan tablonun şema listesi yenilenmez (bilinen sınır).
- **Ayırma diyaloğu:** `concurrently` seçeneği yalnız Partition drop isteğinde yazılır (`dropRequest(..., concurrently)`; kind kapısı, `detachPending` iken no-op); `FINALIZE` notu; Yıkıcı onay mevcut kapıdan gelir; ayırma metinleri ana pakette yoktur.
- **Alt bölümleme:** form Tablo düzenleyicisine bağlı olmadığından minimal bağımsız strateji/anahtar düzenleyicisi vardır (`partition-model.ts`).
- **Backlog:** DropDialog bileşen testi; `PartitionForm` erişilebilirlik ince ayarları (`aria-describedby` kimlikleri, ListEditor `listAdd`/`listRemove` kullanımı, hash 007 imleç); `ErrorBadgeCard` başlık yorumu; şema karşılaştırmada bölüm sınırları; farklı şemaya bağlanan tablonun şema listesi yenilemesi.


## 13. Plan 38 notları (Plan 39–40 için)

- **Düğüm kimlikleri (düzeltme):** §4.1 tablosu kimlikleri koleksiyon parçalarıyla yazmıştı (`db:D/fdws/fdw:N`); bu **yanlıştı**. Motor kuralı (`parent.child(seg(oid))`, tables/ext ile aynı) koleksiyon parçasını atlar. Gerçek kimlikler: `db:D/fdw:F`, `db:D/fdw:F/fsrv:S`, `db:D/fdw:F/fsrv:S/um:U`, `sch:N/ftbl:O` (kolonlar `…/ftbl:O/columns`), `db:D/pub:O`, `db:D/sub:O`. Koleksiyon düğümleri: `db:D/fdws`, `db:D/fdw:F/fservers`, `db:D/fdw:F/fsrv:S/umaps`, `sch:N/ftables`, `db:D/pubs`, `db:D/subs`. Plan 39 hedef/`ddl_target_of` çözümü ve Plan 40 menüleri bu biçimi kullanır.
- **Etiketler (`labels.ts`):** Foreign Data Wrapper, Foreign Server, User Mapping, Foreign Table, Publication, Subscription; koleksiyonlar tekil etiket + `s` (düzensizler `PLURAL` tablosunda). Ağaç sırası: veritabanı altında Schemas, Extensions, FDWs, Publications, Subscriptions; şema altında Materialized Views'ten sonra Foreign Tables. `Tables` foreign table listelemez; bölümlü tablonun yabancı bölümleri `partitions` altında kalır.
- **Maskeleme kuralları (`crates/pgt-catalog/src/mask.rs`):**
  - `mask_options` (FDW/server/user mapping/foreign table seçenekleri): yalnız anahtarı `password` ile **biten** seçeneklerin değeri `********` olur (büyük/küçük harf duyarsız; `password`, `sslpassword`; `password_required` maskelenmez). Bu **bilinçli bir sınırdır** (spec gereği yalnız `*password`): `passwd`, `secret`, `token` gibi diğer FDW sır anahtarları **olduğu gibi gösterilir**; kapsamı genişletmek ayrı bir karardır.
  - `mask_conninfo` (subscription): anahtar=değer biçiminde `password=********`, URI'de `kullanıcı:********@` ve sorgu `password=`. Ayrıştırılamayan ya da belirsiz dizge (kapanmamış tırnak, `=` yok, tanınmayan anahtar vb.) **tamamen** `********` olur.
  - Ham değer yalnız satır okunur okunmaz maskelenir; hiçbir günlük/özellik/DDL/arama çıktısına girmez (testler `tracing` çıktısını da yakalar).
- **Okuma izni davranışı:**
  - User mapping seçenekleri `pg_user_mappings` görünümünden okunur; görünüm koşulu sağlanmazsa Özellikler'de "görüntülemek için yetki gerekir" notu, DDL'de `OPTIONS` yok + `-- seçenekler okunamadı (yetki)`.
  - Subscription sütun kümesi çalışma anında `has_column_privilege` ile belirlenir; `subconninfo` okunamıyorsa Bağlantı satırında "görüntülemek için yetki gerekir" notu, DDL'de `CONNECTION '********'` + yetki yorumu. Hata toast'u yoktur.
  - PG 10–13'te `pg_subscription.oid` kısıtlı rol için görünür değildir: önce oid ile sorgulanır, **42501** gelirse oid'i herkese açık `pg_stat_subscription` üzerinden **ad eşlemesine** düşülür. **Güvenli varsayılan:** aynı ad başka veritabanında da varsa o abonelik gösterilmez (yalnız çakışan abonelik listeden çıkar, öbürleri görünür; özellik/DDL NotFound). Her durumda `subdbid` = bağlı veritabanı süzgeci uygulanır. PG 10–11'de `oid` sistem sütunu olduğundan okunabilirlik çıkarımı yapılmaz; doğrudan sorgulanır (süper kullanıcı her sürümde oid yolunu kullanır).
  - Arama aynı davranışı taşır: oid → 42501'de ad yedeği → yedek de reddedilirse yalnız subscription türü **atlanır**, öbür türler aranır (`SubSource::{Oid, Stats, Skip}`); `subconninfo` aramada hiç okunmaz.
- **Sürüm sütunları:** publication `publish_via_partition_root` 13+, `truncate` 11+, kolon listesi/`WHERE`/`TABLES IN SCHEMA` (`pg_publication_namespace`) 15+, `publish_generated_columns` 18+; subscription `binary`/`streaming` 14+ (`streaming` 16+ char, 18 varsayılan `parallel`), `two_phase`/`disable_on_error` 15+, `password_required`/`run_as_owner`/`origin` 16+, `failover` 17+. Foreign table sahibinin açık ACL satırında PG 17+ `MAINTAIN`.
- **Arama türleri:** `foreignTable`, `foreignServer` (sahip alanı FDW adı), `publication`, `subscription`. FDW ve user mapping aranmaz. **Foreign table kolonları aranmaz** (kolon parçasındaki `relkind='f' AND relispartition` süzgeci olduğu gibi kaldı); ağaçta vardır. `ALL_KINDS` 21 tür.
- **İkon tablosu ve bütçe telafisi:** `NodeIcon`'daki `switch` yerine `src/features/explorer/node-icon.ts` içinde `Partial<Record<NodeKind, …>>` tablosu (yeni lucide simgesi yok: Puzzle, Server, User, Table2, DatabaseZap, Database; koleksiyonlar Folder). Yalnız ikon tablosu yetmedi (+408 B); ek adı konmuş telafi: `labels.ts` koleksiyon etiketleri tekilden `+ "s"` ile türetilir. Ölçümler: ana paket **126,415 → 126,132 B**, başlangıç **154,088 → 153,805 B**; tavanlar yalnız düşürüldü.
- **Bilinen sınırlar:**
  - Subscription DDL'inde `create_slot`/`connect` yoktur: bağlantı maskeli olduğundan DDL olduğu gibi çalıştırılabilir değildir (Plan 39 oluşturma diyaloğu bunu ayrıca ele alır).
  - `user_mapping_owner` anlık görüntüsü sahip adını (`postgres`) doğrudan içerir (matris kapsayıcılarında sabit).
  - `scripts/test-matrix.ps1` bu makinede aynen çalışamaz: Windows 55333–55532 portlarını dışlamıştır (betiğin 55410–55418'i dahil). Matris port tabanı 55600 olan bir kopyayla koşuldu (yalnız port tabanı ve mutlak `Set-Location` farklı); betiğe port parametresi eklemek ayrı iş.
  - Foreign table için veri/Query Tool menüsü ve designer yoktur (backlog).
  - Foreign table kolonunda "Nitelikli adı kopyala" yoktur (`qualifiedParts` kolon dalı yalnız table/view/materializedView atası arar); ana paket tavanı ölçülen değerde olduğundan bilinçli sınır, ayrı iş.
  - `mask_options` anahtarı ilk `=`'ten böler: adında `=` geçen (tırnaklı) bir seçenek adının `password` ile biten kısmı maskelenmez — çok uç durum, `*password` sınırı içinde not edildi.

## 14. Plan 39a sözleşme notları (Plan 40 için)

Aşağıdaki maddeler **gönderilen** davranışı anlatır (kod ve Docker PG 10–18 testleriyle doğrulandı; son matris 2010 geçti / 0 başarısız); plan taslağından ayrıldığı yerde bu bölüm geçerlidir. Kapsam: Foreign Data Wrapper, Foreign Server, User Mapping, Foreign Table arka ucu. Publication ve Subscription Plan 39b'dedir (§14.8).

### 14.1 Model ve salt okunurluk

- `ObjectDef` etiketi `kind`: `foreign_data_wrapper`, `foreign_server`, `user_mapping`, `foreign_table`. Dördü de veritabanı kapsamlıdır. `ObjectRef.oid`: `pg_foreign_data_wrapper.oid`, `pg_foreign_server.oid`, `pg_user_mappings.umid`, foreign table'ın `pg_class.oid`'i.
- Alanlar (camelCase):
  - `ForeignDataWrapperDef`: `name, owner, handler (ProcRef|null), validator (ProcRef|null), options, comment, editable, unsupported`.
  - `ForeignServerDef`: `name, fdw, serverType, version, owner, options, password, passwordSet, comment, editable, unsupported`.
  - `UserMappingDef`: `server, role (null = PUBLIC), options, password, passwordSet, editable, unsupported`. **Ad, sahip ve yorum yoktur** (PG'de `COMMENT ON USER MAPPING` yok); `ObjectDef::name()` rol adı ya da `PUBLIC` verir.
  - `ForeignTableDef`: `schema, name, owner, server, columns, options, comment, editable, unsupported`. `ForeignColumnDef`: `attnum, name, typeName, notNull, default, collation, options, original`. `attnum` (`number | null`, `#[serde(default)]`; `TableColumn.attnum` kalıbı) **salt okunurdur**: yalnız yükleyici doldurur (`pg_attribute.attnum`), yeni kolonda `null`; üretici yok sayar ve fark ölçütüne girmez (sabit nokta bozulmaz). Ağaçtaki `…/ftbl:O/col:A` düğümünün `focus = Column { id: A }` değeri kolona **`attnum` ile** eşlenir (§14.5).
- **`editable` ve `unsupported` için serde varsayılanı YOKTUR** (dört türde de): yeni tanım `editable: true, unsupported: []` ile gönderilmelidir (`ddl_defaults` doldurur; arayüz alanları düşürmemeli).
- **Salt okunurlar:** foreign table kolonunda `attnum` (yalnız yükleyici doldurur), `passwordSet` (yalnız yükleyici doldurur; istemcinin değeri yetkili değildir, üretici `ADD`/`SET` seçimi için **yüklü (`old`)** tanımdan okur), `editable`, `unsupported`; alter'da değişimi alan hatası olan kimlik alanları: `fdw` (Server), `serverType` (Server), `server` (User Mapping ve Foreign Table), `role` (User Mapping); kolonda `original` arayüz satır kimliğidir.
- **`GenericOption { name, value, original }`:** yükleyici `original = Some(ad)` yazar (katalog sırasıyla), yeni satırda `null`. **Fark ada göre** hesaplanır (yalnız yeni listede → `ADD`, ikisinde farklı değer → `SET`, yalnız eskide → `DROP`); **sıra değişiklik değildir**; `original` yalnız arayüz satır kimliğidir (`original = x` ve `name ≠ x` ise sonuç `DROP x` + `ADD name`).
- **`ProcRef { schema, name }`:** ad ve şema ayrı gönderilir, birleşik metin ayrıştırılmaz. `handler`/`validator = null` → yan tümce yazılmaz (alter'da `NO HANDLER` / `NO VALIDATOR`).
- **`password` (`PasswordChange`):** `keep | set | clear` (Server ve User Mapping; `#[serde(default)]` → `keep`). Değer modele hiç girmez; `set` için değer `ApplyOptions.password` ile gelir (§14.4). `set` + `passwordSet = false` → `ADD password`, `passwordSet = true` → `SET password`; `clear` + `passwordSet = true` → `DROP password` (gizli değil); `clear` + `passwordSet = false` → alan hatası `password` ("Tanımlı parola yok."); create'te `clear` → "Yeni nesnede parola kaldırılamaz.". Yükleyici `password` anahtarını `options` listesine **hiç koymaz**; yalnız `passwordSet` döner.
- **Yalnız `password` anahtarı gizli düzenlenir.** `password` ile biten diğer her anahtar (`sslpassword` vb.; büyük/küçük harf ve sondaki boşluk/işaret duyarsız) nesneyi salt okunur yapar (`unsupported = ["gizli seçenek <anahtar>"]`, değer dönmez, anahtar `options` listesinde yoktur). Genel `options` listesinde böyle bir ad **yazılamaz**: Server/User Mapping'de "Parola için parola alanını kullanın.", FDW/Foreign Table/kolon seçeneklerinde "Gizli seçenekler buradan düzenlenemez." (`options[i].name`). **Yazılan seçenek adı `=` içeremez** ("Seçenek adı '=' içeremez.", `…[i].name`; dört tür ve foreign table kolon seçenekleri): PG genel seçenekleri `ad=değer` olarak saklar, `pg_options_to_table` ve doğrulayıcılar ilk `=`'den böler; `password=x` adlı seçenek aksi halde gizli sayılmadan düz metin yazılır ve `postgres_fdw` onu `password = "x=…"` olarak okur (aynı yol `sslpassword=…` ile Forbidden kuralını da atlatırdı; `a=b` gidiş-dönüşte `a` / `b=…` olurdu). Bu denetim gizli anahtar denetiminden önce yapılır. Yükleyici gizli değeri **SQL'de** `lower(o.option_name) ~ 'password[^[:alnum:]_]*$'` ile NULL'lar; bu desen Rust tarafındaki `trim` + `ends_with` kuralının **üst kümesidir** (sekme/NBSP gibi boşluklar dahil); fazladan NULL'lanan değer (ör. `password!`) yine `gizli seçenek <ad>` ile salt okunur olur, yani değer hiçbir yolla istemciye ulaşmaz.
- **R5 salt okunur durumları** (alter/drop bağlantıdan önce kodsuz `invalid` ile reddedilir; **gerekçe metinleri sabittir ve ad içermez**; `read_only_reason` `PREFIXES` tablosu):
  - eklentiye ait FDW/server/foreign table (`EXTENSION <e> (eklentiye ait)`; örn. `postgres_fdw`; altındaki server/mapping/foreign table etkilenmez);
  - seçenekleri okunamayan user mapping (`seçenekler okunamadı (yetki)`; **silinemez de**);
  - gizli anahtarlı seçenek (`gizli seçenek <ad>`);
  - foreign table: `INHERITS` (**hem alt hem üst tablo**; üst yönü Task 7'de eklendi), `PARTITION OF`, üretilmiş/identity kolon (`üretilmiş kolon <ad>`), `CHECK <ad>`; geçersiz UTF-8.
- **Bilinen boşluk (ayrı iş):** tek gerekçesi geçersiz UTF-8 olan salt okunur nesne de yönetici üzerinden **silinemez** (`read_only_refusal`); `droppable_despite_invalid_utf8` vardır ama yönetici yolunda kullanılmaz. Bu davranış Policy/Tablespace/Partition'dan öncesine dayanır ve ayrı bir işte ele alınacaktır.
- **Seçenekleri okunamayan user mapping:** `pg_user_mappings` görünüm koşulu (Plan 38 `options_readable` ifadesi) sağlanmazsa `options = []`, `passwordSet = false`, `unsupported = ["seçenekler okunamadı (yetki)"]`. Seçeneksiz eşlemede `umoptions` NULL olsa da koşul doğruysa eşleme düzenlenebilirdir.
- **Foreign table'da modellenmeyenler:** kolon yorumları (ne yüklenir ne yazılır; alter dokunmadığı için korunur), CHECK, kalıtım, bölüm, üretilmiş kolon (varsayılanı yüklenmez). **Kolon sırası değiştirilemez** (yeni kolonlar yalnız sona eklenir; aksi `columns`).

### 14.2 Alan yolları (`FieldError.path`)

- Ortak: `name`, `owner`, `comment`, `options`, `options[i].name`, `options[i].value`, `cascade`, `object` (salt okunur, durum kapıları), `old.*` (bayat/geçersiz yüklü tanım).
- FDW: `handler.schema`, `handler.name`, `validator.schema`, `validator.name`.
- Server: `fdw` ("Server başka bir FDW'ye taşınamaz."), `serverType` ("Server türü değiştirilemez; yeniden oluşturun."), `version`, `password`.
- User Mapping: `server`, `role` ("PUBLIC için rolü boş bırakın."; alter'da "Eşlemenin rolü değiştirilemez."), `password`, `cascade` ("User mapping silmede CASCADE yoktur.").
- Foreign Table: `schema`, `server` ("Foreign table başka bir server'a taşınamaz; yeniden oluşturun."), `columns` ("Kolon sırası değiştirilemez; yeni kolonlar sona eklenir."), `columns[j].name`, `columns[j].typeName`, `columns[j].default`, `columns[j].collation`, `columns[j].original`, `columns[j].options[i].name`, `columns[j].options[i].value`. Kolon adlarının **döngüsel** değişimi (a↔b takası) `columns[j].name` alan hatasıdır ("Kolon adları döngüsel olarak değiştirilemez (ör. a↔b takası); önce ara bir adla kaydedin.").
- **Seçenek doğrulaması:** ad `check_ident` (tırnaklanır), ad `=` içermez ("Seçenek adı '=' içeremez."; §14.1), aynı listede yinelenen ad yok (büyük/küçük harf duyarlı), değer NUL içermez ve ≤ 8192 bayt (`quote_literal` ile yazılır). Eski tarafın `DROP` adları gevşek (`check_old_ident`). Alter yalnız `ADD`/`SET` edilen seçenekleri doğrular.
- **`handler`/`validator` referanstır:** `pg_catalog` şeması **izinlidir** (yerleşik `pg_catalog.postgresql_fdw_validator` seçilebilmeli); diğer `pg_*` şemaları (`pg_toast`, `pg_temp_*` …) ve `information_schema` reddedilir (yol `handler.schema`/`validator.schema`: "Sistem şemaları (pg_catalog dışındaki pg_*, information_schema) kullanılamaz."; büyük/küçük harf duyarlı, `pg_Catalog` reddedilir).
- `serverType`/`version` metni NUL içermez, ≤ 1024 bayt. `default` serbest SQL kapısından geçer (`check_free_sql` + `wrap` + nihai `composed_is_clean`).

### 14.3 Kurallar: ifade sırası, risk, notlar

- **Her türde `OWNER TO` en sonda.** Create: tür ifadesi → (Server/User Mapping) gizli `ADD password` → `COMMENT` → `OWNER TO`. Alter: `RENAME` → türe özel → `OPTIONS` → gizli parola ifadesi (**RENAME'den sonra, yeni adla**) → `COMMENT` → `OWNER TO`. FDW alter: `RENAME`, `HANDLER`, `VALIDATOR`, `OPTIONS`, `COMMENT`, `OWNER TO`. Server alter: `RENAME`, `VERSION <lit>` / `VERSION NULL`, `OPTIONS`, parola, `COMMENT`, `OWNER TO`. Tek parça `OPTIONS (ADD …, SET …, DROP …)`; sıra ADD, SET (yeni liste sırası), DROP (eski liste sırası); fark yoksa yazılmaz.
- **Foreign table kolon sırası (Karar 11'den bilinçli sapma):** önce **her `DROP COLUMN`**, sonra **`RENAME COLUMN`** (`rename_order` sırasıyla; döngü alan hatasıdır), sonra kalan kolon ifadeleri (tip, `NOT NULL`, `DEFAULT`, kolon `OPTIONS`), yeni kolonlar (`ADD COLUMN`), tablo `OPTIONS`, `COMMENT`, `OWNER TO`. Gerekçe: silinen adın yeniden kullanılması ve zincirleme yeniden adlandırma tek geçişte çalışmalıdır. **Tip değişen kolonda varsayılan `DROP DEFAULT` / `SET DEFAULT` ile sarılır** (aksi PG eski varsayılanı yeni tipe dönüştüremeyip reddeder; integer → text + `'1'::text` Docker'da doğrulandı). Collation farkı `TYPE <tip> COLLATE <q>` ile birlikte yazılır.
- **Risk:**

| İşlem | Risk |
|---|---|
| FDW `HANDLER` / `NO HANDLER` değişimi (not: "Bu FDW'yi kullanan foreign table'ların davranışı değişir.") | Destructive |
| FDW `VALIDATOR` / `NO VALIDATOR` değişimi (not: "Mevcut seçenekler yeni doğrulayıcıyla yeniden denetlenmez; geçersiz kalabilir.") | Destructive |
| `DROP` (dört tür; CASCADE'siz) | Destructive |
| `DROP … CASCADE`: FDW, Server, Foreign Table | DataLoss |
| `DROP USER MAPPING … CASCADE` | Alan hatası `cascade` (ifade üretilmez) |
| `OPTIONS`, `RENAME`, `VERSION`, `COMMENT`, `OWNER TO`, parola, foreign table kolon ifadeleri (`DROP COLUMN`, `TYPE`, …) | Safe |

  Foreign table `DROP COLUMN` ve `TYPE` Safe'tir ama **not** taşır ("Yalnız yerel tanımdan çıkar; uzak veri etkilenmez." / "Uzak veri dönüştürülmez; yalnız yerel tanım değişir."); Foreign Table `DROP` notu "Yerel veri yoktur; uzak tablo etkilenmez.".
- **Notlar ve uyarılar:** gizli ifade notu `SECRET_NOTE` ("Gizli değer; uygulamada girilen değer kullanılır."); plan uyarısı `SECRET_PLAINTEXT_WARNING` ("Değer sunucuya düz metin olarak gider; sunucu günlüğüne (log_statement) ve pg_stat_statements'a düşebilir."), parola ifadesi olan planda gösterilir.
- **Boş plan:** `alter(loaded, loaded)` dört türde de boş plandır (sabit nokta; parolalı server dahil). Salt okunur eski tanım yönetici üzerinden boş plan değil `object` hatası döner.
- **`identity_changed`:** FDW/Server ad değişince, Foreign Table şema/ad değişince `true`; **User Mapping için her zaman `false`** (kimliği server + roldür, alter'da değişemez). **`created`** (yeni nesnenin bulunması): FDW `fdwname`, Server `srvname`, User Mapping `srvname` + rol (`umid` döner; PUBLIC `umuser = 0`), Foreign Table şema + ad + `relkind = 'f'`.

### 14.4 Gizli değer sözleşmesi

- Parola **her zaman kendi ayrı, `redacted = true` ifadesindedir** (create'te `CREATE …` ardından `ALTER … OPTIONS (ADD password ********)`; `transactional = true`, Safe, not `SECRET_NOTE`). Planda **en çok bir** gizli ifade vardır.
- Değer yalnız **`ApplyOptions.password`** ile gönderilir (alan adı rol parolasıyla ortaktır; anlamı "rol parolası ya da gizli seçenek değeri"). Yönetici önizlemedeki gizli ifadeyi `secret_forms` içindeki biçimlerle **birebir** eşleştirir ve çalıştırma metnini değerle yeniden kurar; eşleşmeyen ifade `INVALID_DEF`'tir. Değer kuralı: boş değil, NUL yok, ≤ 1024 bayt (iletilerde değer yankılanmaz). Önizleme/hash/`Debug`/JSON/günlük/hata yükü/anlık görüntülerde değer yoktur (testler her çıktıda işareti arar).
- **"Query Tool'da aç" planda herhangi bir `redacted` ifade varsa kapalıdır** (Plan 15 kuralı ifade düzeyindedir; ayrı plan bayrağı yoktur).
- **Ön yüz parola istemi (Plan 40 işi):** `designer-controller`'ın parola istemi bugün yalnız `kind === "role"` (ve `password === "set"`) koşuluna bağlıdır. Plan 40 bunu `foreign_server` ve `user_mapping` için `password === "set"` olacak biçimde **genişletmelidir**; aksi halde plan değersiz uygulanmaya çalışılır.
- Eksik değer: kod `role_password_missing` (ön yüz eşlemesi değişmedi; Plan 40 bunu "gizli değer eksik" okur), ileti `SECRET_MISSING` ("Bu plan gizli bir değer (parola) ayarlıyor; değer girilmedi."). Gizli ifadesi olmayan planda gelen değer `PASSWORD_NOT_USED` ile reddedilir.
- **Gizli ifade hatası:** hata iletisi her zaman **sabit** `SECRET_FAILURE_MESSAGE` ("Gizli değer içeren ifade uygulanamadı; ayrıntılar gizlendi."); PG'nin `detail`/`hint`'i silinir, **`sqlstate` korunur**, konum `None`; kural ipucu (§14.7) sonra eklenir. Sonucu belirsiz kolunda da aynı sabit ileti (ve "sonuç belirsiz" ipucu) kullanılır. **Kural plan geneldir** (NOTICE süzgeciyle tutarlı): rol dışı gizli değer planında (`secret_plan`) başarısız ifade gizli olmasa da ileti sabitlenir ve `detail`/`hint` silinir (konum yalnız gizli ifadede `None`); rol planları etkilenmez.
- **NOTICE/WARNING kaybı (bilinçli ödünleşim):** iletiler ifadeye bağlanamadığı için **gizli ifade içeren planın tüm sunucu iletilerinin metni sabittir** (`SECRET_MESSAGE_HIDDEN`: "Gizli değer içeren planda sunucu iletisi gizlendi."): severity ve SQLSTATE korunur, `detail`/`hint` silinir. Gerekçe: `current_query()` yazdıran bir event trigger değeri NOTICE ile **gerçekten yankılayabilir** (Docker'da gösterildi). Gizli ifadesi olmayan planlarda iletiler olduğu gibi gelir. Rol (SCRAM) yolu değişmedi.
- Günlük: `tracing` çağrıları ad, seçenek adı ya da değer yazmaz (`logging.rs`).

### 14.5 `defaults` ve hedefler

- **`CreateContext.parentOid`** (TS'de isteğe bağlı; mevcut çağrılar değişmez): **yalnız** Server (FDW oid'i) ve User Mapping (server oid'i) oluşturmada; başka türde dolu gelirse kodsuz `invalid`. `defaults`: FDW bağlamsız; Server `parentOid` zorunlu (yoksa "Server yalnızca bir FDW altında oluşturulabilir."; FDW yoksa `not_found`), `fdw` = FDW adı, `password = keep`; User Mapping `parentOid` zorunlu, `server` = server adı, `role = null`; Foreign Table `schemaOid` zorunlu, `server = ""`, `columns = []`. Hepsinde `editable = true`, `unsupported = []`.
- **Hedefler** (koleksiyon parçası kimlikten atlanır, §13):

| Düğüm | Hedef | `refreshNodeId` |
|---|---|---|
| `db:D/fdws` | create FDW | — |
| `db:D/fdw:F` | object FDW | `db:D/fdws` |
| `db:D/fdw:F/fservers` | create Server, `parentOid = F` | — |
| `db:D/fdw:F/fsrv:S` | object Server | `db:D/fdw:F/fservers` |
| `…/fsrv:S/umaps` | create User Mapping, `parentOid = S` | — |
| `…/fsrv:S/um:U` | object User Mapping | `…/fsrv:S/umaps` |
| `db:D/sch:N/ftables` | create Foreign Table, `schemaOid = N` | — |
| `db:D/sch:N/ftbl:O` | object Foreign Table | `db:D/sch:N/ftables` |
| `…/ftbl:O/col:A` (A > 0) | object Foreign Table + `focus = Column { id: A }` (A = `ForeignColumnDef.attnum`) | `…/ftbl:O` |

  `…/ftbl:O/columns` boş; geçersiz konumlar boştur (`db:D/fsrv:S`, `db:D/um:U`, `db:D/ftbl:O`, tek parça `fdw:F` …). `pubs`/`pub:O`/`subs`/`sub:O` bu planda boştur (Plan 39b).

### 14.6 Açılır listeler (`LookupRequest`)

- Veritabanı kapsamlı, en çok 5000, ad sırası `COLLATE "C"`:
  - `fdwHandlers`: dönüşü `fdw_handler`, argümansız fonksiyonlar; `value` = fonksiyon adı, `detail` = şema (→ `ProcRef { schema: detail, name: value }`).
  - `fdwValidators`: argümanları `(text[], oid)` olan fonksiyonlar (`proargtypes::text = '1009 26'`); `value`/`detail` aynı; yerleşik `postgresql_fdw_validator` (`pg_catalog`) listede çıkar.
  - `foreignServers`: `value` = server adı, `detail` = FDW adı (foreign table seçicisi).
- Roller (`roles`) ve şemalar mevcut isteklerdir. Veritabanı oid'i olmayan istek `Invalid`.

### 14.7 İpuçları (gerçek SQLSTATE'ler, PG 10–18'de aynı)

| SQLSTATE | Durum | İpucu |
|---|---|---|
| `42501` | `CREATE/ALTER FOREIGN DATA WRAPPER` (süper kullanıcı değil) | `FDW_SUPERUSER_HINT` |
| `42501` | `CREATE SERVER` (FDW'de USAGE yok) | `SERVER_USAGE_HINT` |
| `42501` | `CREATE/ALTER/DROP USER MAPPING` | `USER_MAPPING_PRIVILEGE_HINT` |
| `2BP01` | `DROP FOREIGN DATA WRAPPER` / `DROP SERVER` (bağlı nesne) | `FDW_DEPENDENTS_HINT` (PG ipucunun **yerine**) |
| `HV00D` | geçersiz seçenek adı (dört tür; `postgres_fdw` server'ında `password` dahil) | `FDW_OPTION_HINT` |
| `42710` | yinelenen server/FDW/mapping | özel ipucu yok |

- Kural ipuçları yalnız PG ipucu yokken eklenir; **istisna `2BP01`**: PG burada her zaman kendi İngilizce "Use DROP … CASCADE" ipucunu verir, bu yüzden `FDW_DEPENDENTS_HINT` `override_hint_for`'dadır ve PG ipucunun yerine geçer (Türkçe ipucu her zaman görünür; bağlı nesnelerin de silineceğini söyler). Gizli ifade hatasında PG ipucu silindiği için kural ipucu görünür.
- `HV00D` gizli ifadede (örn. `postgres_fdw` server'ında `password`) de oluşabilir: hata yükünde ileti sabit, `failed_index`/`committed` doğru, `position = None`.

### 14.8 Test, bütçe, bilinen sınırlar ve kalan iş

- **Testler:** Docker (`crates/pgt-ddl/tests/fdw_roundtrip.rs`, `load_in.rs`, `logging.rs`): dört tür için create/alter/drop/load PG 10–18'de sabit nokta; loopback `postgres_fdw` (127.0.0.1) ile somutlaştırılan parolanın doğru gittiği `SELECT` ile kanıtlanır; yönetici uçtan uca (`manager_defaults_created_and_secret_end_to_end`), kapılar (`fdw_family_gates`), `secret_key_test_matches_rust_rule`, SQLSTATE sabitleme (`fdw_sqlstates_are_pinned`). Birim: `manager.rs`, `build/*`, `target.rs`, `lookup.rs`.
- **Ölçüm:** tam matris (PG 10–18, `-SkipPerf`) Task 7'de `2d88849` üzerinde **2007 geçti / 0 başarısız**; Task 8 yalnız belge değiştirdiğinden matris yeniden koşulmadı. Son inceleme düzeltmelerinden (I1/I2, gizli plan hata yükü, FDW bağımlı ipucu) sonra tam matris yeniden koşuldu: **2010 geçti / 0 başarısız** (2 yok sayılan).
- **Matris betiği:** `scripts/test-matrix.ps1` bu makinede aynen çalışamaz (Windows 55333–55532 portlarını dışlar). `-PortBase` parametresi ayrı `fix/test-matrix-port-base` dalındadır (bu dalda betik değişmedi); matris port tabanı **55600** olan bir kopyayla koşuldu. **`wal_level=logical` (ve replikasyon slot ayarları) Plan 39b'ye taşındı**; 39b'den önce betiğe eklenmelidir.
- **Ana paket bütçesi:** ana paket/başlangıç baytları değişmedi (126,132 / 153,805); yalnız tembel designer dosyaları değişti. Plan 40'ın `ddl-kinds.ts`/menü kancası **adı konmuş telafi** ister.
- **Bilinen sınırlar:** foreign table kolon yorumları modellenmez; kolon sırası değiştirilemez; Server/FDW/rol değişimi yeniden oluşturma ister; `IMPORT FOREIGN SCHEMA` backlog'dadır; FDW/server/foreign table yetkileri (`GRANT USAGE …`) Plan 20 matrisinde yoktur; `password` dışındaki gizli anahtarlar (`sslpassword` vb.) düzenlenemez (salt okunur); parola sunucuya düz metin gider (`log_statement`, `pg_stat_statements`); foreign table CHECK/kalıtım/bölüm/üretilmiş kolon salt okunurdur.
- **Plan 39b kapsamı (Publication ve Subscription arka ucu; `feat/pub-sub-ddl-backend`, ~6 görev):**
  - `PublicationDef`: `all_tables` (yalnız create), tablolar (kolon listesi, satır süzgeci `WHERE`), şemalar, `publish` işlemleri, `via_partition_root`, `publish_generated_columns` (PG 18+); sürüm kapıları alan hatasıdır (PG < 15 kolon listesi/`WHERE`/`TABLES IN SCHEMA`, PG 10 `truncate`, PG < 13 `via_partition_root`, PG < 18 `publish_generated_columns`). `WHERE` serbest SQL kapısından geçer. Bir `publish` işleminin kapatılması Destructive.
  - `SubscriptionDef`: `connection: PasswordChange` (create'te `set` zorunlu), salt okunur `connection_masked` ve `password_set`; slot/`create_slot`/`copy_data`/`connect` ve sürüme bağlı `WITH` seçenekleri; create'in kendisi **tek gizli ifadedir** (önizlemede tüm bağlantı dizgesi maskeli); `REFRESH PUBLICATION` eylem niyeti; `DROP` için `keepSlot` ("Slotu bırakarak sil").
  - Gizli değer sözleşmesi (§14.4) aynen geçerlidir; `secret_forms` Subscription kolu eklenir; slot varyantı Docker testleri `wal_level=logical` ister (çalışma anında `SHOW wal_level` ile denetlenir, değilse atlanır). Ayrıntı: `docs/superpowers/plans/2026-11-21-object-dialogs-p39a-fdw-arka-uc.md` sonundaki "Plan 39b kapsam notu".

## 15. Plan 39b sözleşme notları (Plan 40 için)

Aşağıdaki maddeler **gönderilen** davranışı anlatır (kod ve Docker PG 10–18 testleriyle doğrulandı); plan taslağından ayrıldığı yerde bu bölüm geçerlidir. Kapsam: Publication ve Subscription arka ucu (`crates/pgt-ddl`: `build/{publication,subscription}.rs`, `load.rs`, `manager.rs`, `target.rs`, `secret.rs`; `crates/pgt-catalog/src/mask.rs`). Diyalog, menü ve ağaç kancaları Plan 40'tadır.

### 15.1 Model ve salt okunurluk

- `ObjectDef` etiketi `kind`: `publication`, `subscription`; ikisi de veritabanı kapsamlıdır. `ObjectRef.oid`: `pg_publication.oid`, `pg_subscription.oid`.
- `PublicationDef` (camelCase): `name, owner, allTables, tables, schemas, publish, viaPartitionRoot, publishGeneratedColumns, comment, editable, unsupported`. `PublicationTable { schema, name, columns (string[]|null), where (string|null) }` (Rust'ta `row_filter`, TS'de `where`). `PublishOps { insert, update, delete, truncate }`. `publishGeneratedColumns`: `none | stored | null` (PG 18 öncesi `null`; PG 18+ yükleyici her zaman dolu döner, `null` ile `none` eşdeğerdir).
- `SubscriptionDef` (camelCase): `name, owner, connection, connectionMasked, passwordSet, publications, enabled, slotName, noSlot, createSlot, copyData, connect, synchronousCommit (off|local|remote_write|remote_apply|on), binary, streaming (off|on|parallel), twoPhase, disableOnError, origin (any|none), passwordRequired, runAsOwner, failover, comment, editable, unsupported, refreshPublication?`.
- **`editable` ve `unsupported` için serde varsayılanı yoktur** (iki türde de; §14.1 kuralı): yeni tanım `editable: true, unsupported: []` ile gönderilir (`ddl_defaults` doldurur).
- **Salt okunurlar:** `connectionMasked` ve `passwordSet` (yalnız yükleyici doldurur; üretici ve istemci değeri yetkili değildir, nesne denetimi karşılaştırır), `editable`, `unsupported`. `slotName` yükte her zaman **gerçek ad** (`subslotname`; NULL → `null` + `noSlot = true`; adı abonelik adına eşit olsa da yazılır). `createSlot`, `copyData` ve `connect` **katalogda saklanmaz**: yükleyici üçünü `true` döndürür, alter'da yok sayılır (yazılmaz, doğrulanmaz, farkı sayılmaz).
- **`connection: PasswordChange`** (`keep | set | clear`, varsayılan `keep`): **create'te `set` zorunludur** (aksi `connection`: "Yeni abonelik için bağlantı dizgesi gerekir."); `clear` her yerde alan hatasıdır (`connection`: "Bağlantı dizgesi kaldırılamaz."). Alter'da `keep` ifade üretmez, `set` **tam** dizgeyi yeniden ister (kısmi düzenleme yoktur).
- **`connectionMasked` / `passwordSet`** (`conninfo_mask_state` → `(maske, Option<bool>)`): `passwordSet` yalnız anahtarı **birebir `password`** olan öğe (büyük/küçük harf duyarsız) ya da URI kullanıcı-parolası için `true` olur; `sslpassword` vb. yalnız maskelenir, sayılmaz. **Boş parola `Some(false)`** (`password=`, `password=''`, `postgresql://u:@h`, URI `?password=`); **anahtar yinelenirse son değer geçerlidir** (libpq; URI'de sorgu parametresi kullanıcı-parolasından sonra gelir). **Belirsiz dizge** (maske tümüyle `********`) → `None`. `subconninfo` okunamıyorsa (PG 14+ kısıtlı rol) ikisi de `None` olur ve abonelik **düzenlenebilir kalır**.
- **`refreshPublication`** `{ copyData }` bir **eylem niyetidir**: yükleyici döndürmez (`null`, TS'de isteğe bağlı), alter'da gönderilir; create'te alan hatasıdır (`refreshPublication`: "Yalnız düzenlemede kullanılır.").
- **`PlanRequest::Drop.keepSlot`** (TS'de isteğe bağlı, varsayılan `false`): yalnız Subscription; başka türde `keepSlot` alan hatasıdır.
- **`unsupported` biçimleri ve R5:** eklentiye ait yayın (`EXTENSION <e> (eklentiye ait)`), geçersiz UTF-8, `abonelik seçenekleri okunamadı (yetki)` (modellenen bir seçenek sütunu okunamıyor; bilinmeyen değerle `SET` farkı hesaplanamaz), `desteklenmeyen synchronous_commit değeri`, `desteklenmeyen streaming değeri`; tanınmayan `publish_generated_columns` / `two_phase` / `origin` değeri genel gerekçeye düşer. Gerekçe metinleri sabittir ve ad/değer içermez (`read_only_reason` `PREFIXES` 51 → 54). Okunamayan `subconninfo` salt okunur **yapmaz**; **`subconninfo`'daki geçersiz UTF-8 de yapmaz** (son düzeltme turu): UTF-8 sınaması `conninfo` dışındaki sütunlara uygulanır (`pgtext::is_utf8_except`), maske kayıplı dizgeden üretilir (geçersiz bayt → U+FFFD), ham baytlar yine sıfırlanır. Ad, sahip, yayın ve slot adındaki geçersiz UTF-8 `INVALID_UTF8_REASON` verir (Docker PG 14+: `subscription_read_permissions`).

### 15.2 Alan yolları (`FieldError.path`) ve iletiler

- Ortak: `name`, `owner`, `comment`, `cascade`, `object` (salt okunur ve durum kapıları), `old.*` (bayat/geçersiz yüklü tanım), `keepSlot`.
- Publication: `allTables` ("Tüm tablolar seçimi oluşturulduktan sonra değiştirilemez; yeniden oluşturun."), `tables`/`schemas` (FOR ALL TABLES ile birlikte olamaz), `tables[i].name` (yinelenen tablo), `tables[i].columns` (boş liste; yinelenen kolon; **herhangi bir `TABLES IN SCHEMA` ile birlikte kolon listesi**; PG < 15), `tables[i].columns[k]`, `tables[i].where` (serbest SQL kapısı; PG < 15), `schemas[k]`, `publish.truncate` (PG 10), `viaPartitionRoot` (PG < 13), `publishGeneratedColumns` (PG < 18).
- Subscription: `connection`, `publications` ("En az bir yayın gerekir."), `publications[i]`, `enabled` / `createSlot` / `copyData` (`connect = false` iken kapalı olmalı; slotsuzda `enabled`/`createSlot`), `slotName` (slot adı kuralı `[a-z0-9_]`, ≤ 63 bayt; "Slot yok" ile birlikte verilemez; alter'da boş bırakılamaz), `noSlot`, `failover`, `twoPhase` ("two_phase yalnız oluşturmada ayarlanır."), `refreshPublication`, `cascade`; sürüm kapıları ilgili alanın yolunda (`binary`, `streaming`, `twoPhase`, `disableOnError`, `origin`, `passwordRequired`, `runAsOwner`, `failover`).
- **Sürüm kapısı her zaman alan hatasıdır.** Alter yalnız **yazılan ya da değişen** alanları doğrular; çıkarılan öğeler gevşek denetlenir (`check_old_*`).
- **Durum kuralları (Subscription alter):** slot (`slotName`/`noSlot`) ya da `failover` değişimi **devre dışı abonelik** ister (etkin abonelik: "Bu değişiklik için aboneliği devre dışı bırakın."; aynı alter'da `DISABLE` varsa ya da devre dışıdan etkinleştirilirken serbest); `refreshPublication` etkin abonelik ister ("REFRESH PUBLICATION etkin abonelik ister."); PG 15+ `twoPhase` açıkken `copyData = true` ile REFRESH alan hatasıdır (`refreshPublication`: "two_phase açıkken copy_data ile yenileme yapılamaz; veri kopyalamayı kapatın.").
- **Failover:** PG 17+; slotsuz abonelikte (`noSlot`) ya da ifade anında etkin abonelikte alan hatası (`failover`); metinler `DISABLE_FIRST_MSG` ve "Slotsuz abonelikte failover ayarlanamaz.".

### 15.3 Kurallar

- **İfade sırası.** Publication alter: `RENAME`, çıkarılan tablolar `DROP TABLE ONLY`, kolon/süzgeci değişen tablonun `DROP`'u, **çıkarılan şemalar `DROP TABLES IN SCHEMA`**, eklenen/yeniden eklenen tablolar `ADD TABLE ONLY`, `ADD TABLES IN SCHEMA`, tek `SET (…)`, `COMMENT`, `OWNER TO`. **Şema DROP'ları tablo ADD'lerinden önce gelir** (Karar 8'den bilinçli sapma): şema yayından çıkarılırken kolon listeli tablo eklenirse, ADD şema hâlâ yayındayken PG 15–18'de reddedilirdi. Subscription alter: `RENAME`, gizli `CONNECTION` (yeni adla), `DISABLE`, `SET PUBLICATION … WITH (refresh = false)`, `SET (…)`, slot `SET`'inden sonra ayrı `SET (failover = …)`, `ENABLE`, `REFRESH PUBLICATION`, `COMMENT`, `OWNER TO` (REFRESH, sahiplik değişmeden önce çalışır). Create: tür ifadesi → `COMMENT` → `OWNER TO`.
- **Tablolar `ONLY` ile yazılır** (create ve alter; `pg_publication_rel` satırlarıyla birebir eşleşme, kalıtım çocukları kendi satırlarıyla yüklenir ve yeniden yazılır).
- **Sürüm tablosu:** `truncate` PG 11+, `publish_via_partition_root` PG 13+, kolon listesi / `WHERE` / `TABLES IN SCHEMA` PG 15+, `publish_generated_columns` PG 18+; Subscription: `binary`/`streaming` 14 (`streaming = parallel` 16), `two_phase`/`disable_on_error` 15, `origin`/`password_required`/`run_as_owner` 16, `failover` 17. **`publish_generated_columns = none/stored` tırnaksızdır** (PG 18'de doğrulandı). **PG 18'de `streaming` varsayılanı `parallel`'dir** (create → load → eşit, sabit nokta). **Kolon listesi ile herhangi bir `TABLES IN SCHEMA` birlikte alan hatasıdır** (PG ile aynı). Üretici yalnız **sürüm varsayılanından farklı** değeri `WITH`/`SET`'e yazar.
- **PG 10 `SKIP REFRESH` kaldırıldı.** PG 10 `SET PUBLICATION … SKIP REFRESH` sözdizimini tanımaz (42601, Docker); `WITH (refresh = false)` PG 10'da da kabul edilir ve transaction içinde çalışır. **Her sürümde `SET PUBLICATION <q>, … WITH (refresh = false)` yazılır** (plan Karar 13, Review Focus ve Kapanış bu yönde düzeltildi).
- **PG 16+ `password_required`:** sahibi süper kullanıcı olmayan aboneliğe parolasız bağlantı dizgesi `2F003` ile reddedilir. Alter'da `CONNECTION` ifadesi `SET (password_required = false)`'tan **önce** çalışır (Karar 13 sırası): aynı planda ikisi de verilirse CONNECTION yine `2F003` alır (Docker PG 16/17/18); önce `password_required = false`, sonra parolasız dizge ayrı iki planda çalışır.
- **Risk:**

| İşlem | Risk |
|---|---|
| Publication tablo ya da şema **çıkarma** (`DROP TABLE ONLY`, `DROP TABLES IN SCHEMA`) | Destructive |
| Publication `SET (publish = …)`: en az bir işlem `true → false` oluyorsa | Destructive |
| Publication `SET (publish = …)`: yalnız işlem açılıyorsa | Safe |
| Kolon listesi/süzgeç değişiminin `DROP` + `ADD` çifti (aynı transaction'da) | Safe (not `PUB_TABLE_REBUILD_NOTE`) |
| `publish_via_partition_root` / `publish_generated_columns` değişimi | Safe (via root için not) |
| Subscription `DISABLE`, `SET PUBLICATION`, `REFRESH PUBLICATION` | Destructive |
| Subscription slotundan **ayrılma** (başka ada ya da `NONE`'a `SET (slot_name = …)`) | Destructive (not `SLOT_CHANGE_NOTE`: eski slot yayıncıda kalır ve WAL biriktirir) |
| Slotsuz abonelikte `NONE → 'x'` | Safe (bırakılan slot yoktur) |
| `failover`, `CONNECTION`, `ENABLE`, `SET (…)`, `RENAME`, `COMMENT`, `OWNER TO`, `ADD TABLE`, `ADD TABLES IN SCHEMA` | Safe |
| `DROP PUBLICATION`, `DROP SUBSCRIPTION` (her biçim) | Destructive; `cascade = true` alan hatası (`cascade`) |
| DataLoss | Bu planda yok (üretim ad onayı istenmez) |

  `publish_via_partition_root` notu: "Bölüm değişiklikleri kök tablo adıyla ya da bölüm adıyla yayınlanır; abonedeki tablo eşlemesi etkilenir." (**Safe, notlu**).
- **Transaction dışı ifadeler** (`stmt_nt`; bunlardan önceki transaction bloğu kalıcılaşır, kısmi uygulama kuralı geçerlidir): (1) `CREATE SUBSCRIPTION` **slotla** (`connect && createSlot`); (2) `DROP SUBSCRIPTION` **slotla** (`!noSlot`); (3) `ALTER SUBSCRIPTION … REFRESH PUBLICATION`; (4) **failover** (PG 17+) `ALTER SUBSCRIPTION <q> SET (failover = …)`: **kendi ifadesi**, slot `SET`'inden **sonra**, ENABLE'dan önce, Safe; transaction içinde `25001`, etkin abonelikte ve slotsuzda `55000` verir (Docker PG 17/18 doğruladı), bu yüzden slotsuz ya da hâlâ etkin abonelikte alan hatasıdır. Aynı kümedeki yayıncıya `createSlot = true` ile CREATE askıda kalır (`SAME_CLUSTER_SLOT_WARNING` uyarısı); bu yol yalnız birim düzeyinde sınanır.
- **`keepSlot` üçlüsü** ("Slotu bırakarak sil"): `DISABLE` (yalnız etkinse), `SET (slot_name = NONE)`, `DROP SUBSCRIPTION` **transaction içinde** çalışır (Docker PG 10–18 doğruladı; Karar 17 yedeğine gerek kalmadı). Uzak slot silinmez (`KEEP_SLOT_NOTE`; tamamlanmamış tablo eşitleme slotları `pg_<oid>_sync_…` da kalabilir). `keepSlot` ile `noSlot` birlikte hata değil, sıradan slotsuz DROP'tur.
- **Uyarılar:** `SAME_CLUSTER_SLOT_WARNING`, `SUBSCRIPTION_REFRESH_WARNING` (yayın kümesi değişti, etkin abonelik, `refreshPublication` yok), `SECRET_PLAINTEXT_WARNING`, `KEEP_SLOT_NOTE`. Uyarılar yalnız plan boş değilse eklenir.
- **Boş plan:** `alter(loaded, loaded)` iki türde de boştur (sabit nokta); yayın sırası farkı fark sayılmaz (küme); `createSlot/copyData/connect` ve `connectionMasked/passwordSet` farkı yok sayılır; yalnız `refreshPublication` farkıyla yalnız REFRESH ifadesi üretilir.
- **`identity_changed`:** iki türde ad farkı. **`created`:** Publication `pubname`; Subscription `subname` + bağlı veritabanı (PG 10–13'te kısıtlı rolde `oid` okunamaz → 42501 → en iyi çaba `None`).

### 15.4 Gizli bağlantı sözleşmesi

- **`CREATE SUBSCRIPTION` ifadesinin kendisi** ve alter'daki **`ALTER SUBSCRIPTION <ad> CONNECTION …`** gizli ifadelerdir (planda en çok bir tane). Önizleme **tırnaklı** `CONNECTION '********'` gösterir (39a Server/User Mapping biçiminden bilinçli ayrılık: kopyalanan metin PG'nin conninfo denetiminden geçsin). Create metni `secret_forms`'ta `create_sql(d, ctx, v)` ile **birebir aynı işlevle** kurulur.
- Değer yalnız **`ApplyOptions.password`** ile gelir ve **tam bağlantı dizgesidir**; sınır **8192 bayt** (boş değil, NUL yok; iletiler `CONNINFO_EMPTY_MSG`, `CONNINFO_NUL_MSG`, `CONNINFO_TOO_LONG_MSG`, değer/uzunluk yankılanmaz). Eksik değer: kod `role_password_missing`, ileti `SECRET_CONNECTION_MISSING` ("Bu plan bir bağlantı dizgesi ayarlıyor; değer girilmedi."); gizli ifadesi olmayan planda gelen değer `PASSWORD_NOT_USED`.
- **Sürüme bağlılık:** create metni `WITH` listesi sürüme bağlıdır (PG 18 `streaming` varsayılanı), bu yüzden `secret_forms`/materializer `BuildCtx` alır; **`apply` sürümü bir kez okur** ve hem `plan_view` hem materializer'a aynı `BuildCtx`'i verir. Yanlış bağlamla somutlaştırma `INVALID_DEF`'tir.
- **Gizli plan sabitleri (§14.4 aynen):** hata iletisi `SECRET_FAILURE_MESSAGE`, `detail`/`hint` silinir, `sqlstate` korunur, gizli ifadede konum `None`; **sunucu iletileri (NOTICE/WARNING) ve `outcome_unknown` çıktısı gizli planda sabit metindir** (`SECRET_MESSAGE_HIDDEN`; severity ve SQLSTATE korunur). Docker'da `current_query()` yazdıran bir event trigger'ın hem create hem CONNECTION alter'ında değeri yankılayabileceği gösterildi; bu yüzden metin sabittir. Gizli olmayan Subscription planlarında (slotlu DROP, REFRESH, DISABLE …) PG iletisi olduğu gibi gelir ve **adres/kullanıcı içerebilir** → toast'ta yalnız özet gösterilir (spec §6).
- **"Query Tool'da aç"** planda herhangi bir `redacted` ifade varsa kapalıdır (create planı ve `connection = set` alter'ı).
- **Ön yüz (Plan 40 işi):** designer-controller parola istemi `kind === "subscription" && connection === "set"` için genişletilmelidir (alan etiketi "Bağlantı dizgesi", `type=password`, tek satır); eksik değer `role_password_missing` + `SECRET_CONNECTION_MISSING` olarak okunur.
- Ham `subconninfo` yükleyicide satır okunur okunmaz maskelenir ve `secret::zero` ile silinir; `connectionMasked` yalnız maske taşır. Günlük: `tracing` çağrıları ad, slot, süzgeç ya da dizge yazmaz (`logging.rs`: `pub_sub_logging_is_secret_name_free`). Dizge sunucuya düz metin gider (`log_statement`, `pg_stat_statements`).

### 15.5 `defaults`, hedefler, silme ve açılır listeler

- **`defaults`** bağlamsızdır (`schemaOid`/`tableOid`/`parentOid` dolu gelirse kodsuz `invalid`; bağlantı açılmadan) ve **sürüme göredir**. Publication: `allTables = false`, `tables = schemas = []`, `publish = { insert, update, delete: true, truncate: PG ≥ 11 }`, `viaPartitionRoot = false`, `publishGeneratedColumns = PG ≥ 18 ? none : null`. Subscription: `connection = set`, `connectionMasked = passwordSet = null`, `publications = []`, `enabled = createSlot = copyData = connect = true`, `slotName = null`, `noSlot = false`, `synchronousCommit = off`, `streaming = PG ≥ 18 ? parallel : off`, `origin = any`, `passwordRequired = true`, diğer bool'lar `false`. Hepsinde `editable = true`, `unsupported = []`.
- **Hedefler:**

| Düğüm | Hedef | `refreshNodeId` |
|---|---|---|
| `db:D/pubs` | create Publication | — |
| `db:D/pub:O` | object Publication | `db:D/pubs` |
| `db:D/subs` | create Subscription | — |
| `db:D/sub:O` | object Subscription | `db:D/subs` |

  Geçersiz konumlar boştur (`db:D/sch:N/pubs`, `db:D/sch:N/pub:O`, `db:D/fdw:F/sub:O`, `db:D/sch:N/subs`, tek parça `pub:O`, `sub:O`, `pubs`, `subs`).
- **Bulma:** `FIND_PUBLICATION_SQL` (`pubname`), `FIND_SUBSCRIPTION_SQL` (`subname` + `subdbid` = bağlı veritabanı).
- **Silme:** Subscription'da diyalog "Slotu bırakarak sil" kutusu gösterir (`keepSlot`); Publication ve Subscription'da CASCADE seçeneği yoktur.
- **Açılır listeler:** yeni istek yoktur. Publication tabloları `tables` (+ kolon listesi için `table_columns`), şemalar (`schemas`) ve roller mevcut isteklerdir; Subscription yayın adları uzak sunucudadır (serbest liste).

### 15.6 Yükleyiciler ve okuma izni

- Publication: `load` ve `load_in` desteklenir. **Subscription yalnız havuzlu `load`** (tek `mgr.run`; 42501 yedeği çağıranın transaction'ını bozabileceği için `load_in` desteklenmez: `Invalid(SUBSCRIPTION_LOAD_IN_MSG)`).
- Subscription sütunları `has_column_privilege` ile ölçülür; okunamayan zorunlu sütun varsa `Invalid(SUBSCRIPTION_PRIVILEGE_MSG)`. **PG 10–13'te kısıtlı rol** `subsynccommit` ve `oid`'i okuyamaz → diyalog **satır içi yetki hatası** gösterir (toast yok); **Plan 38 Inspector nesneyi yine gösterir** (istatistik yedeği). **PG 14+:** `oid` ve modellenen seçenekler okunur, `subconninfo` okunamıyorsa abonelik düzenlenebilir kalır (`connectionMasked`/`passwordSet = null`).
- `SUB_BY_STATS` yedeği (oid süzgeci 42501 verince `pg_stat_subscription` ad eşlemesi) yalnız sütun yetkileri **elle** verildiğinde devreye girer; Docker `subscription_read_permissions` ile `GRANT SELECT (subsynccommit)` + `REVOKE SELECT (oid)` senaryosunu sınar. Ad başka veritabanında da varsa eşleşme yoktur → `NotFound("subscription")`.

### 15.7 İpuçları (gerçek SQLSTATE'ler; kod her zaman hatadan okunur)

| SQLSTATE | Durum | İpucu |
|---|---|---|
| `42501` | `CREATE SUBSCRIPTION` | `SUBSCRIPTION_SUPERUSER_HINT` |
| `42501` | `CREATE PUBLICATION <ad> FOR ALL TABLES` / `FOR TABLES IN SCHEMA` (ifade başı, ad atlanarak), şemalı create isteği, `ALTER PUBLICATION <ad> ADD TABLES IN SCHEMA` | `PUBLICATION_SUPERUSER_HINT` (`FOR TABLE` ve `DROP TABLES IN SCHEMA` genel `PRIVILEGE_HINT`; tırnaklı ad ya da süzgeç metnindeki alt dize eşleşmez) |
| `42601` (PG 10–13) / `55000` (PG 14+) | **devre dışı** abonelikte `REFRESH PUBLICATION` | `SUBSCRIPTION_REFRESH_DISABLED_HINT` |
| `XX000` (PG 10–13) / `08006` (PG 14+) | bağlanamayan ya da uzak slotu silemeyen **slotlu** `DROP SUBSCRIPTION` | `SUBSCRIPTION_DROP_CONNECT_HINT` ("Yayıncıya bağlanılamadı ya da uzak slot silinemedi; …"): **`override_hint_for`** (spec §4.2: PG yeni sürümlerde kendi İngilizce ipucunu verir; XX000 genel kod olduğundan tür + ifade öneki birlikte aranır; çok satırlı libpq iletisinden kod ayrıştırılamaz) |
| `0A000` (PG 10–12) | bölümlenmiş tabloyu `ADD TABLE ONLY` | `PUBLICATION_PARTITIONED_HINT`: **`override_hint_for`** (PG kendi İngilizce ipucunu verir; plan Karar 19 bunu `hint_for`'a koymuştu) |
| `42710` | yinelenen yayın/abonelik, tablo zaten yayında | özel ipucu yok |

`keepSlot` ile silme bağlanamayan abonelikte başarılı olur (slot yoktur).

### 15.8 Test, bütçe, sınırlar ve kalan iş

- **Testler:** Docker `crates/pgt-ddl/tests/pub_sub_roundtrip.rs` (Publication create/load/alter sabit noktası; Subscription transaction içi varyant `connect = false`; slot varyantı `wal_level = logical` ile; REFRESH ve slotlu DROP transaction dışı; `keepSlot` üçlüsü; okuma izinleri; `pub_sub_sqlstates_are_pinned`; `manager_defaults_created_and_secret_end_to_end`; `pub_sub_gates`), `tests/load_in.rs` (Publication `load == load_in`, Subscription `Invalid`), `tests/logging.rs` (`pub_sub_logging_is_secret_name_free`). Abonelik testleri `SUB_LOCK` ile serileşir, `cleanup_replication` ile temizlenir. Birim: `build/{publication,subscription}.rs` (+ insta anlık görüntüleri), `secret.rs`, `mask.rs`, `manager.rs`, `target.rs`.
- **Ölçüm:** tam matris (PG 10–18, 9 sürüm, `-SkipPerf`, port tabanı 55600 kopyası) Task 7'de **`a335f7d` üzerinde 2075 geçti / 0 başarısız**; son düzeltme turundan sonra **`55dd667` üzerinde 2077 geçti / 0 başarısız** (2 yok sayılan; yeni M3 Docker adımı PG 14–18'de koştu).
- **Matris betiği:** `scripts/test-matrix.ps1`'e **`wal_level=logical`** (`max_replication_slots=20`, `max_wal_senders=20`) eklendi. **`-PortBase` hâlâ ayrı `fix/test-matrix-port-base` dalındadır**; matris bu makinede port tabanı 55600 olan bir kopyayla koşulur.
- **Ana paket bütçesi:** ana paket **126,132 B**, başlangıç **153,805 B** (değişmedi). Plan 40'ın `ddl-kinds.ts`/menü kancası **adı konmuş telafi** ister.
- **Son düzeltme turunda ele alındı** (önceki bilinen sınırlar; hepsi giderildi):
  - ~~`PARTIAL_APPLY_HINT` yalnız başarısız ifade transaction dışıysa eklenir~~ → **yapıldı**: `committed > 0` ve başarısız ifade ya da öncesinde transaction dışı ifade (§15.3).
  - ~~`2F003` için kural ipucu yok~~ → **yapıldı**: `SUBSCRIPTION_PASSWORD_REQUIRED_HINT` (§15.7).
  - ~~`XX000` ipucu metni yalnız bağlantıyı söyler~~ → **yapıldı**: "Yayıncıya bağlanılamadı ya da uzak slot silinemedi; …" (eylem önerisi aynı).
  - ~~`42501` + `FOR ALL TABLES` eşleşmesi metin aramasıdır~~ → **yapıldı**: ifade başı eşleşmesi (§15.7).
- **Diğer bilinen sınırlar:** `find_created` PG 10–13'te kısıtlı rol için `None` döner (en iyi çaba); REFRESH-devre-dışı ipucu Docker'da **ulaşılamaz** (üretici alan hatası ve nesne denetimi yönetici yolunu önce kapatır; yalnız birim düzeyinde sabit); tablo eşitleme (tablesync) slotları yayıncıda kalabilir; aynı kümede `createSlot = true` askıda kalır (uyarı vardır); bağlantı dizgesi kısmi düzenlenemez; `two_phase` yalnız create'te; `ALTER SUBSCRIPTION … SKIP` ve `ADD/DROP PUBLICATION` yoktur; yetkiler (`GRANT`) Plan 20 matrisinde yoktur; çoğaltma izleme backlog'dadır.


---

## 16. Plan 40a notları (Plan 40b için)

Aşağıdaki maddeler **gönderilen** ön yüz davranışını anlatır; plan taslağından ayrıldığı yerde bu bölüm geçerlidir. Kapsam: FDW, Foreign Server, User Mapping ve Foreign Table formları, menü, gizli değer altyapısı ve ortak seçenek düzenleyicisi. Publication ve Subscription formları Plan 40b'dedir.

### 16.1 Ana paket telafisi ve rolldown dersi

- **Telafi A kullanıldı:** sunucu silme onayı dizgeleri `ServerDeleteConfirmView` / `src/ui/server-delete-text.ts`'e taşındı (net −126 B). Tavanlar 126,132 → **126,006** ve 153,805 → **153,679**; `__vite__mapDeps` **44** girdi, açılış `modulepreload` yalnız `solid` + `web`. Pay artık **sıfırdır**; ana pakete dokunan her bayt telafi ister.
- **Telafi B 40b'ye kaldı:** menü etiketlerinin `menu-labels.ts`'e taşınması (≈ −800 B).
- **Rolldown dersi:** tembel bir denetleyici ile tembel bir görünüm aynı yeni modülü içe aktarırsa rolldown o modülü kendi ortak parçasına ayırır ve bu, ana paketin `__vite__mapDeps` dizisine bir girdi ekler (+37 B). Bu yüzden gizli değer modeli `designer-model.ts` içinde yaşar (`secret-model.ts` yalnız yeniden dışa aktarır) ve formlar `options-model`'i yalnız `OptionsEditor` üzerinden kullanır. Plan 40b'de yeni ortak modül eklerken aynı kural geçerlidir.

### 16.2 Gizli değer

- Tek alanlı `SecretField` (rol düzenleyicisi iki alanlı kalır). Kapı metni türe göre değişir (`secretKindOf` tek karar noktasıdır).
- "Kaldır" yalnız `passwordSet` doğruysa sunulur.
- Değer yalnız `createSecretInput` yerel sinyalinde ve denetleyicinin `secrets` haritasında yaşar. Başarılı uygulama, yeniden yükleme, kapatma, `markDown`, niyet değişimi ve `onCleanup`'ta temizlenir; **başarısız** uygulamada yeniden deneme için korunur. Alan `autocomplete=new-password`'tür.
- Redakte ifadeli planlarda "Query Tool'da aç" kapalıdır.
- Subscription `connection === "set"` kolu hazırdır (sınır 8192 bayt).
- **40b için:** ret iletisi (`role_password_missing`) ve seçim etiketleri ("Parola yok/ayarla/kaldır") bağlantı dizgesine uygun değildir; türe özgü metin gerekir.

### 16.3 OptionsEditor

- Uyarılar engellemez: boş ad, `=`, yinelenen ad, gizli anahtar, NUL, 8192 bayt. Gizli anahtarlı satırların değeri `type=password` ile maskelenir; ad gizli anahtar olunca model değeri boşaltır (`updateOption`) ve değer alanı kapanır, böylece gizli değer taslağa ve önizleme/uygulama isteğine hiç girmez (ara ad, örn. `pass`, gizli değildir; değeri normal gider).
- Modelin gizli kuralı (`password[^\p{L}\p{N}_]*$`, `iu`) arka uçtakinden biraz geniştir; güvenli yönde yanılır.

### 16.4 Formlar

- Handler/validator lookup'ları `ProcRef`'e eşlenir (`pg_catalog` yerleşik validator seçilebilir).
- Server: `fdw` salt okunur; `serverType` alter'da salt okunur.
- User Mapping: PUBLIC `null`'dır; rol alter'da salt okunur; açıcı yeniden adlandırmayı reddeder; CASCADE yoktur.
- Foreign Table: odak `attnum` ile (`data-attnum` sorgusu form köküne sınırlı); silinen kolon özgün konumuna döner; yeni kolonlar sona eklenir; yeniden sıralama yoktur; server alter'da salt okunur.
- Eklentiye ait, okunamayan, INHERITS, PARTITION OF, üretilmiş kolon ve CHECK içeren nesneler gerekçeli salt okunur olur.
- FDW/server/foreign table menüsünde Yetkiler yoktur (Plan 20 matrisi bunları kapsamaz).

### 16.5 Test sınırı ve son düzeltme turu

- jsdom/happy-dom olmadığından bileşen DOM testi yoktur. `SecretField` yaşam döngüsü DOM'suz `secret-input.ts` ile test edildi; odak, vurgu ve geri al elle doğrulanır (`docs/smoke-test.md`, Plan 40a).
- **Son düzeltme turunda (yapıldı):** user mapping rol listesi yalnız tam `public`/`none`'ı eler (büyük harfli `"PUBLIC"`/`"None"` rolleri seçilebilir); `strings-designer.ts`'teki `formMissing` yorumu yalnız Publication/Subscription'ı anlatır; gizli adlı seçenek satırının değeri taslağa/önizlemeye girmez (§16.3).
- Backlog: seçenek adı öneri listesi, foreign table veri menüsü, FDW/server/foreign table yetkileri, foreign table kolon yorumları.

### 16.6 Plan 40b kapsamı (Publication ve Subscription ön yüzü, ~6 görev)

1. **Ana paket:** `DDL_OBJECT_KINDS`'e `publication`, `subscription`; adı konmuş telafi B (menü etiketleri → tembel `ExplorerMenuPopup`/`menu-labels.ts`, ≈ −800 B); tavanlar ölçülene indirilir.
2. **Publication formu:** `allTables` yalnız create; tablo listesi (kolon listesi, `WHERE`), şemalar, `publish` onay kutuları, `viaPartitionRoot`, `publishGeneratedColumns`, sahip, yorum; Yıkıcı ve DROP+ADD notları; `PUBLICATION_PATHS` (§15.2); eklentiye ait yayın salt okunur.
3. **Subscription formu:** bağlantı dizgesi `SecretField kind="connection"` (create'te `set` zorunlu, alter'da `keep`/`set`, `clear` yok); yayın listesi, slot, create-yalnız seçenekler, `connect = false` kuralları, sürüm ipuçları, `refreshPublication`; `errors.ts`'te abonelik için ret metni.
4. **Silme `keepSlot`:** `dropOptionsFor` + denetleyici + istek + "Slotu bırakarak sil" kutusu ve ipucu.
5. **Okuma izni ve hatalar:** PG 10–13 kısıtlı rolde satır içi hata; `formMissing` korumasının kaldırılması (her `ObjectKind` için `FORM_PATHS` boş olmayan küme testi).
6. **Elle kontrol (`wal_level=logical` iki konteyner), spec §17 notları, bütünleşik doğrulama.**

---

## 17. Plan 40b notları (Grup C ön yüzü, Publication / Subscription)

Aşağıdaki maddeler **gönderilen** davranışı anlatır. Kapsam: Publication ve Subscription formları, abonelik silmede `keepSlot`, okuma izni, `formMissing` korumasının kaldırılması ve ana paket telafi B. Bununla her `ObjectKind` için form vardır (23 tür) ve Alt Proje 5c tamamlanmıştır.

### 17.1 Telafi B ve ölçümler

- Menü etiketleri (24 eylem) ve `Ctrl+Alt+Q` kısayolu `src/features/explorer/menu-labels.ts`'e taşındı; yalnız tembel `ExplorerMenuPopup` içe aktarır, `strings.ts`'ten etiketler ve `openQueryToolShortcut` silindi. Ayrı bir parça oluşmaz (popup parçası ≈ +800 B, boşta yüklenir).
- Ana paket 126,006 → **125,191 B** (−815 B); açılış kümesi 153,679 → **152,864 B**. Tavanlar aynı değerlere indirildi (`scripts/bundle-budget.json`); pay **0**. `__vite__mapDeps` **44**; açılış `modulepreload` yalnız `solid` + `web`. Sonraki görevlerin hiçbiri ana paketi değiştirmedi.
- `DDL_OBJECT_KINDS`'e `publication` ve `subscription` eklendi; menüde koleksiyonlarda Oluştur, düğümlerde Düzenle / Yeniden adlandır / Sil vardır. Yetkiler, Bakım, Yedekle ve REFRESH menü öğesi yoktur.

### 17.2 Rolldown yerleşimi

- `publication-model` ve `strings-publication` yalnız `PublicationForm`; `subscription-model` ve `strings-subscription` yalnız `SubscriptionForm` tarafından içe aktarılır. Böylece her biri kendi tembel form parçasına girer; ortak parça (ve `mapDeps` artışı) oluşmaz.
- Ortak seçimler (`secretChoices`) `designer-model.ts`'te kalır. Kapanış grep'i: bu modülleri yalnız ilgili form ve testler içe aktarır; `menu-labels` yalnız `ExplorerMenuPopup.tsx` ve testlerdedir.

### 17.3 Gizli bağlantı dizgesi

- `SecretField kind="connection"`: create'te tek seçim (`set`) olduğundan radio grubu çizilmez, girdi doğrudan görünür; alter'da `keep` / `set` vardır, **`clear` hiçbir zaman sunulmaz**. Girdi tek satırlık `type=password` alanıdır.
- Türe özgü etiketler, durum satırı ("Dizgede parola var/yok", "Bağlantı dizgesi gönderilmedi"), ipucu ve ret metni (`connectionMissing`) vardır; §16.2'deki "ret iletisi bağlantı dizgesine uygun değil" açığı kapandı.
- **Create niyet koruması:** `subscriptionCreateIntentFix(d, mode)` create'te `connection !== "set"` ise `{ connection: "set" }` döndürür; form her create yamasını bundan geçirir ve bir `createEffect` taslak `set` dışına düşerse düzeltir. Denetleyici testi `ddl_defaults` ve `reload` sonrası `set` kalmasını sabitler.
- **Maskeli gösterim:** alter'da sunucunun `mask_conninfo` çıktısı (`connectionMasked`) salt okunur bir alanda gösterilir; sunucu **yalnız parolayı** gizler. Önizleme ise dizgenin **tamamını** gizler (`CONNECTION '********'`). Fark, alanın altındaki ipucuyla anlatılır: "Sunucu yalnız parolayı gizler; önizlemede dizgenin tamamı gizlidir."
- Dizge okunamıyorsa (`None`; PG 10–13 kısıtlı rol, PG 14+ yetkisiz rol) maske yerine yetki notu gösterilir.
- Ham değer yalnız `SecretField`'in yerel sinyalinde ve denetleyicinin `secrets` haritasında yaşar; `ApplyOptions.password` dışında hiçbir isteğe girmez. Hata toast'unda ve sekme hata alanında dizge yoktur (sabit gizli ileti). `localStorage` / `sessionStorage` / `console.` kullanımı yoktur.

### 17.4 Publication formu

- Arayüz **sunucu sürümünü bilmez** (Karar 4): sürüme bağlı alanlar (kolon listesi / WHERE / şema için "PG 15+", `publish_generated_columns` için "PG 18+" vb.) gizlenmez, etikette ipucu taşır; eski sürümde reddi arka uç verir ve alan hatası ilgili alanın yanında görünür.
- `allTables` yalnız create'te vardır ve işaretlenince `tables` ve `schemas` listelerini boşaltır (arka uç birlikteliği reddeder); alter'da salt okunur kapsam satırıdır.
- Tablo satırlarının kimliği sabittir (silme/ekleme sırayı kaydırmaz); yüklü satır silinince "Çıkarılacak tablolar"a girer ve **Geri al** özgün kolon/süzgeçle sona döndürür. Kolon listesi `null` (tüm kolonlar) / `[]` (uyarı) ayrımına sahiptir; `WHERE` serbest SQL notu taşır, boş metin `null` olur.
- Uyarılar engellemez (boş kolon listesi, kolon listesi + `TABLES IN SCHEMA`, daralan `publish`, `viaRoot` değişimi, DROP + ADD çifti notu). `publish` onay kutuları `fieldset` içindedir. `FOR ALL TABLES` süper kullanıcı notu ve 42501 ipucu arka uçtandır.

### 17.5 Subscription formu

- **connect / noSlot yan etkileri:** `connect` kapanınca `enabled`, `createSlot`, `copyData` kapanır; `noSlot` açılınca `slotName` boşalır, `enabled` kapanır (create'te `createSlot` da). **`noSlot` kapatılınca özgün slot adı ve `enabled` geri gelir (alter)** (`subscriptionNoSlotPatch(d, noSlot, mode, original)`); slot adı beklemedeyken (`subSlotPending`: `!noSlot && slotName === null`) `disableFirst` ve `slotLeft` uyarıları gizlenir.
- Alter'da `createSlot`, `copyData` ve `connect` çizilmez (create-yalnız alanlar `fieldset` içinde yalnız create'te); `twoPhase` alter'da **salt okunur**.
- **REFRESH PUBLICATION** menü öğesi değil form alanıdır (§15.1 niyet sözleşmesi): bir onay kutusudur; alt kutu `copyData` varsayılanı `!twoPhase`'tir; kapatılınca `refreshPublication` anahtarı yapısal olarak silinir ve sekme kirli sayılmaz. Devre dışı abonelikte ve `copy_data` + `two_phase` birlikteliğinde uyarı çıkar.
- Etkin abonelikte slot adı değişimi "önce devre dışı bırakın" uyarısı verir ve aynı alter'da DISABLE ile geçer (Destructive not); eski slotun yayıncıda kaldığı notu çıkar.
- Yayın listesi çiplerdir (Enter / "Yayın ekle"; boş ve yinelenen eklenmez); çip başına `publications[i]` hatası görünür.

### 17.6 Silme

- `keepSlot` yalnız **subscription** silme isteğinde yazılır (`dropRequest(..., keepSlot)`; diğer türlerde alan yoktur). "Slotu bırakarak sil" kutusu ve ipucu uzak (yayıncı) slot ve tablesync slotları için not taşır; işaretlenince plan DISABLE → `SET (slot_name = NONE)` → DROP üçlüsüdür. Slotlu `DROP SUBSCRIPTION` satırında önizlemede **"transaction dışı"** rozeti görünür. Publication silmede hiçbir kutu yoktur; **CASCADE kutusu iki türde de yoktur**.
- DropDialog önizlemesindeki "transaction dışı" rozeti tüm türlerde gösterilir: tüm türlerde transaction dışı ifadeler işaretlenir (DROP DATABASE, DETACH CONCURRENTLY, slotlu DROP SUBSCRIPTION).
- Yayıncıya bağlanılamadığında hata şeridindeki arka uç ipucu kutuyu önerir (istemci hata kodu ayrıştırmaz).

### 17.7 Okuma izni

- PG 10–13'te `pg_subscription` okuma yetkisi olmayan rolde yükleme `Invalid` döner; bu mevcut `error` yoluyla **satır içi** gösterilir ("Aboneliği görüntülemek için yetki gerekir."), toast yoktur. Hem düzenleme sekmesi hem silme diyaloğu aynı yolu kullanır; denetleyici ve silme denetleyicisi testleri bunu sabitler (`invalid_def` reddi → `error`, ileti modelde, `notify` yok, `reload` → `ready`). PG 14+'ta form açılır; maske yerine "görüntülenemiyor" notu çıkar.

### 17.8 formMissing kaldırıldı

- `DesignerView.tsx`'teki geçici koruma ve `tdes.view.formMissing` silindi. `forms-model.test.ts` 23 türün hepsinin `FORM_PATHS` kümesinin boş olmadığını doğrular; `src` içinde `formMissing` yalnız "yok" testinde geçer.

### 17.9 Bilinen sınırlar ve kalanlar

- `keepSlot` kutusu `noSlot` aboneliğinde de görünür ama etkisizdir (silinecek slot yok); gizlenmedi.
- Yalnız boşluktan oluşan `WHERE` metni `null`'a çevrilir (süzgeç temizlenir). `addSubPublication` yalnız boşluktan oluşan adı "boş" sayar; ad kırpılmaz.
- Alter'da slot adı alanı boşaltılırsa `slotName = null` gider; bu durum beklemede sayılır (`subSlotPending`), `disableFirst`/`slotLeft` uyarısı çıkmaz; arka uç `slotName` alan hatası verir (§17.5).
- Bileşen DOM testi yoktur (jsdom/happy-dom yok): form davranışı model/denetleyici testleri ve elle smoke ile doğrulanır (`docs/smoke-test.md`, Plan 40b).
- **Durum:** dal `feat/pub-sub-forms` yerelde; `main`'e birleştirme ve push yapılmadı (kullanıcı onayı bekleniyor). Elle smoke bekliyor.
- Backlog: çoğaltma izleme (`pg_stat_subscription`), `SKIP`, ayrı `ADD/DROP PUBLICATION` eylemleri, uzak yayın adı öneri listesi, publication/subscription yetkileri, `CURRENT_SCHEMA`.

### 17.10 Alt Proje 5c özeti (Plan 34–40b)

- **Plan 34:** Policy ve Tablespace arka ucu (RLS politikası, tablo RLS bayrakları, tablespace DDL).
- **Plan 35:** Policy ve Tablespace formları ve menüsü.
- **Plan 36:** Bölüm arka ucu (oluştur / bağla / ayır / sınır değiştir).
- **Plan 37:** Bölüm arayüzü.
- **Plan 38:** Explorer düğümleri: FDW, Foreign Server, User Mapping, Foreign Table, Publication, Subscription.
- **Plan 39a:** FDW / Server / User Mapping / Foreign Table arka ucu.
- **Plan 39b:** Publication / Subscription arka ucu (Docker matrisi PG 10–18).
- **Plan 40a:** FDW / Server / User Mapping / Foreign Table formları, gizli değer altyapısı (`SecretField`), ortak seçenek düzenleyicisi.
- **Plan 40b:** Publication / Subscription formları, abonelik `keepSlot` silmesi, okuma izni, `formMissing` kaldırma, ana paket telafi B.
