# Nesne Diyalogları — FDW / Foreign Server / User Mapping / Foreign Table Arka Ucu (Plan 39a) Uygulama Planı

> **Ajan çalıştırıcılar için:** ZORUNLU ALT-BECERİ: superpowers:subagent-driven-development (önerilen) ya da superpowers:executing-plans ile görev görev uygulayın. Adımlar `- [ ]` ile izlenir.

**Hedef:** `pgt-ddl`'e Grup C'nin ilk dört türünün **arka ucunu** eklemek: **Foreign Data Wrapper**, **Foreign Server**, **User Mapping** ve **Foreign Table** — modeller, ortak genel seçenek (`OPTIONS`) farkı, saf üreticiler (create / alter farkı / drop), katalog yükleyicileri, Explorer hedef eşlemesi, açılır listeler, yönetici entegrasyonu ve **gizli değer altyapısının genelleştirilmesi** (Server / User Mapping `password` seçeneği; Plan 39b subscription `CONNECTION`'ı aynı altyapıya bağlar). Ek olarak test matrisi betiğine **`-PortBase`** parametresi ve **`wal_level=logical`** (Plan 39b slot varyantları için). **Publication ve Subscription bu planda değil** (Plan 39b; kapsam notu en sonda). **Ön yüz bu planda değil** (Plan 40); bu plan ön yüze yalnızca **tembel derleme uyumu** için dokunur (Task 2).

**Mimari:** Plan 10–18/34/36 kalıbı aynen: istemci SQL göndermez, `ObjectDef` gönderir; arka uç `build::{create, alter, drop_with}` ile planı üretir; `DdlManager` aynı kapılarla uygular (yeniden yükleme eşitliği, plan özeti, onay, üretim onayı, kilit). Yenilikler: (1) **ortak `GenericOption` listesi** — dört türün ve foreign kolonların `OPTIONS` farkı tek ifadede `OPTIONS (ADD …, SET …, DROP …)`; (2) **genel gizli değer** — Plan 15 rol parolası kalıbı (tanımda yalnız niyet `keep|set|clear`, değer yalnız `ApplyOptions.password` ile uygulamada gelir, önizleme `********` taşıyan `redacted` ifade, gerçek ifade yalnız çalıştırma listesinde somutlaşır) rol dışı türlere genişletilir: üreticiler gizli ifadeyi **belirlenimci bir biçim işlevinden** üretir, yönetici aynı işlevi değerle yeniden çağırıp somutlaştırır; (3) **bağlamlı oluşturma** — server bir FDW'nin, user mapping bir server'ın altında oluşturulur (`CreateContext.parentOid`); (4) **eklentiye ait FDW** (ör. `postgres_fdw`) salt okunur, altındaki server/mapping/foreign table düzenlenebilir.

**Teknoloji:** Rust 2024, tokio-postgres, ts-rs 12, insta, mevcut Docker matrisi (`scripts/test-matrix.ps1`, bu planda `-PortBase` ile).

**Spec:** `docs/superpowers/specs/2026-11-19-object-dialogs-remaining-design.md` (§1 kararlar, §4.2–§4.3 Grup C, §6 güvenlik, §7 test, **§13 Plan 38 notları**: düğüm kimlikleri, maskeleme, okuma izinleri). Temel spec'ler: `docs/superpowers/specs/2026-10-06-object-dialogs-design.md` (risk modeli; `DROP … CASCADE` DataLoss), `…/2026-10-16-object-dialogs-routines-types-design.md` (R5 kuralı, `editable`/`unsupported`, eklentiye ait nesneler, `OWNER TO` en sonda). Önceki planlar: `2026-11-19-object-dialogs-p34-policy-tablespace-arka-uc.md`, `2026-11-20-object-dialogs-p36-partition-arka-uc.md` — burada tekrarlanmayan **tüm Global Constraints ve Review Focus** maddeleri bağlayıcıdır.

## Bölme gerekçesi (39a / 39b)

Altı tür tek planda en az 12–13 görev eder (dört farklı katalog ailesi, iki ayrı gizli değer biçimi, iki ayrı sürüm kapısı tablosu, slotlu/slotsuz transaction dışı akışlar, matris betiği). Plan 34 (2 tür) 7, Plan 36 (1 tür) 5 görevdir. Bu nedenle: **Plan 39a** (bu belge, 8 görev) FDW ailesinin dört türünü **ve** iki planın paylaştığı altyapıyı (genel gizli değer, `parentOid` bağlamı, matris betiği) teslim eder; **Plan 39b** yalnız Publication ve Subscription'ı bu altyapının üstüne ekler. Bölme noktası doğaldır: FDW ailesi `pg_foreign_*` kataloglarını ve `GenericOption`'ı, 39b ise replikasyon kataloglarını ve `wal_level=logical`'ı kullanır; ortak dosyalar (`model.rs`, `target.rs`, `manager.rs`) iki planda ardışık değişir. Plan 40 (ön yüz) her iki planın birleşmesini bekler; gerekirse 40a/40b olarak bölünür (Plan 40'ın kararı).

## Kararlar

1. **Yeni `ObjectKind` değerleri** (snake_case): `foreign_data_wrapper`, `foreign_server`, `user_mapping`, `foreign_table`. Dördü de **veritabanı kapsamlıdır** (`server_scoped()` değişmez). `ObjectRef.oid`: `pg_foreign_data_wrapper.oid`, `pg_foreign_server.oid`, `pg_user_mapping.oid` (`pg_user_mappings.umid`), foreign table'ın `pg_class.oid`'i.
2. **`GenericOption { name: String, value: String, original: Option<String> }`** (serde camelCase): yükleyici `original = Some(name)` yazar, yeni satırda `None`. **Fark ada göre** hesaplanır (yalnız yeni listede → `ADD`, ikisinde farklı değer → `SET`, yalnız eskide → `DROP`); `original` yalnız arayüz satır kimliğidir — `original = Some(x)` ve `name ≠ x` ise sonuç ada göre farkla aynıdır (`DROP x` + `ADD name`). Liste **küme** olarak karşılaştırılır (sıra farkı değişiklik sayılmaz; yükleyici katalog sırasını `pg_options_to_table … WITH ORDINALITY` ile korur).
3. **Seçenek doğrulaması** (`validate_options(path, opts, errs)`, yollar `options[i].name` / `options[i].value`; foreign kolonda `columns[j].options[i].…`): ad `check_ident` (tırnaklanır: `quote_ident`), aynı liste içinde yinelenen ad yok (PG seçenek adları büyük/küçük harf duyarlıdır; karşılaştırma birebir), değer NUL içermez ve ≤ 8192 bayt (`MAX_OPTION_VALUE_BYTES`), değer `quote_literal` ile yazılır. **Gizli anahtar** (`pgt_catalog::mask::is_secret_key`: `password` ile biten, büyük/küçük harf duyarsız; Plan 38 kuralıyla aynı) genel listede **yazılamaz**: Server/User Mapping'de "Parola için parola alanını kullanın.", FDW/Foreign Table/kolon seçeneklerinde "Gizli seçenekler buradan düzenlenemez." (`options[i].name`). Eski tarafın `DROP` adları `check_old_ident`.
4. **`OPTIONS` ifadeleri:** create `OPTIONS (a 'x', b 'y')` (yeni liste sırası); alter tek parça `OPTIONS (ADD a 'x', SET b 'y', DROP c)` — sıra: `ADD` (yeni liste sırası), `SET` (yeni liste sırası), `DROP` (eski liste sırası). Fark yoksa parça yazılmaz. Risk **Safe** (spec §4.3).
5. **Gizli değer (Server / User Mapping `password`):** tanımda `password: PasswordChange` (mevcut `keep|set|clear` niyeti; `#[serde(default)]` → `keep`) ve **salt okunur** `password_set: bool` (`#[serde(default)]`; yalnız yükleyici doldurur, üretici yalnız `ADD`/`SET` seçimi için **eski** tanımdan okur). Değer modele hiç girmez; uygulamada `ApplyOptions.password` ile gelir (alan adı değişmez; belgesi "rol parolası ya da gizli seçenek değeri" olur). İfadeler:
   - `set` + eski tanımda parola yok (create ya da `password_set = false`) → `ALTER SERVER <q> OPTIONS (ADD password ********)` / `ALTER USER MAPPING FOR <rol> SERVER <q> OPTIONS (ADD password ********)`;
   - `set` + `password_set = true` → aynı biçim `SET password ********`;
   - `clear` + `password_set = true` → `… OPTIONS (DROP password)` (gizli değil, `redacted = false`); `clear` + `password_set = false` → alan hatası `password` ("Tanımlı parola yok.");
   - create'te `clear` → alan hatası `password` ("Yeni nesnede parola kaldırılamaz.").
   - Gizli ifade **her zaman ayrı bir ifadedir** (create'te `CREATE …` ardından), `redacted = true`, `transactional = true`, risk Safe, not `SECRET_NOTE` ("Gizli değer; uygulamada girilen değer kullanılır."), plan uyarısı `SECRET_PLAINTEXT_WARNING` ("Değer sunucuya düz metin olarak gider; sunucu günlüğüne (log_statement) ve pg_stat_statements'a düşebilir."). Yeniden adlandırmadan **sonra** yeni adla yazılır (Plan 15 kalıbı). Değiştirilmeyen gizli değer (`keep`) hiçbir ifadeye yazılmaz.
6. **Gizli ifadenin somutlaştırılması (genel):** `crate::secret`'e `pub(crate) enum SecretSql<'a> { Redacted, Value(&'a Secret) }` (`render()` → `REDACTED` ya da `quote_literal(expose())`) ve `pub(crate) struct SecretStatement(String)` (`Debug` → `SecretStatement(********)`, düşerken bayt sıfırlama; `role.rs`'teki `zero` buraya `pub(crate)` taşınır). `build::secret_forms(def: &ObjectDef, v: SecretSql) -> Vec<String>`: türün **tüm olası** gizli ifade biçimleri (Server/User Mapping: `[ADD, SET]` biçimleri, isteğin yeni tanımının kimliğiyle; diğer türler boş; Plan 39b Subscription'ı ekler). `manager::materialize_for` rol dışı türlerde: plandaki `redacted` ifade sayısı ≤ 1 (aksi `INVALID_DEF`); `secret_forms(def, Redacted)` içinde `s.sql`'e **birebir eşit** biçimin sırası `i` bulunur (yoksa `INVALID_DEF`), çalıştırma metni `secret_forms(def, Value(secret))[i]` → `ExecSql::Secret(SecretStatement)`. Değer kabul kuralı `check_secret_value(secret, max)`: boş değil, NUL yok, ≤ 1024 bayt (iletiler mevcut `SECRET_*_MSG` sabitleri; değer/uzunluk yankılanmaz). Rol yolu (`password_redacted` + SCRAM) **değişmez**.
7. **Parola kapısı ve iletiler:** `password_gate` aynı kural (gizli ifade ↔ `ApplyOptions.password`). Rol dışı planda eksik değer iletisi yeni sabit `SECRET_MISSING` ("Bu plan gizli bir değer (parola) ayarlıyor; değer girilmedi.") — **kod yine `role_password_missing`** (`DdlErrorCode` ve ön yüz eşlemesi değişmez; Plan 40 bu kodu "gizli değer eksik" olarak okur). Rol dışı türde **gizli ifade başarısız olursa** hata yükü her zaman sabit `SECRET_FAILURE_MESSAGE` ("Gizli değer içeren ifade uygulanamadı; ayrıntılar gizlendi.") olur, `detail`/`hint` silinir (PG iletisi seçenek/bağlantı parçalarını yankılayabilir), `sqlstate` korunur, kural ipucu (Karar 15) sonra eklenir; konum (`position`) mevcut kuralla `None`.
8. **`ForeignDataWrapperDef`:** `name`, `owner: Option<String>`, `handler: Option<ProcRef>`, `validator: Option<ProcRef>`, `options: Vec<GenericOption>`, `comment: Option<String>`, `editable: bool`, `unsupported: Vec<String>` (serde varsayılanı **yok**, R5). `ProcRef { schema: String, name: String }` (Plan 18 `TriggerFunctions` ilkesi: ad ve şema ayrı; birleşik metin ayrıştırılmaz).
   - create: `CREATE FOREIGN DATA WRAPPER <q> [HANDLER <qualified>] [VALIDATOR <qualified>] [OPTIONS (…)]`, ardından `COMMENT ON FOREIGN DATA WRAPPER <q> IS …`, `ALTER FOREIGN DATA WRAPPER <q> OWNER TO <q>` (en sonda). `None` → ilgili yan tümce yazılmaz (PG varsayılanı: yok).
   - alter sırası: (1) `RENAME TO`; (2) handler farkı → `ALTER FOREIGN DATA WRAPPER <q> HANDLER <qualified>` / `NO HANDLER` (**Destructive**, not "Bu FDW'yi kullanan foreign table'ların davranışı değişir."); (3) validator farkı → `VALIDATOR <qualified>` / `NO VALIDATOR` (**Destructive**, not "Mevcut seçenekler yeni doğrulayıcıyla yeniden denetlenmez; geçersiz kalabilir."); (4) `OPTIONS (…)`; (5) `COMMENT`; (6) `OWNER TO`. Ayrı ifadeler (risk ayrı sınıflanır), hepsi transaction içinde.
   - drop: `DROP FOREIGN DATA WRAPPER <q>` (**Destructive**), `cascade` → `… CASCADE` (**DataLoss**, not "Bağlı server, user mapping ve foreign table'lar da silinir.").
9. **`ForeignServerDef`:** `name`, `fdw: String` (bağlamdan; alter'da değişim alan hatası `fdw`: "Server başka bir FDW'ye taşınamaz."), `server_type: Option<String>`, `version: Option<String>`, `owner`, `options`, `password: PasswordChange`, `password_set: bool`, `comment`, `editable`, `unsupported`.
   - create: `CREATE SERVER <q> [TYPE <literal>] [VERSION <literal>] FOREIGN DATA WRAPPER <q> [OPTIONS (…)]`, gizli `ADD password` ifadesi (Karar 5), `COMMENT ON SERVER`, `ALTER SERVER <q> OWNER TO` (en sonda).
   - alter sırası: `RENAME TO`; `VERSION <literal>` / `VERSION NULL` (sürüm kaldırma); `OPTIONS (…)`; parola ifadesi (Karar 5); `COMMENT`; `OWNER TO`. `server_type` değişimi alan hatası `serverType` ("Server türü değiştirilemez; yeniden oluşturun."). `server_type`/`version` metni NUL içermez, ≤ 1024 bayt.
   - drop: `DROP SERVER <q>` (Destructive), `CASCADE` (DataLoss, not "Bağlı user mapping ve foreign table'lar da silinir.").
10. **`UserMappingDef`:** `server: String` (bağlamdan; alter'da değişim alan hatası `server`), `role: Option<String>` (`None` = `PUBLIC`; ad `check_ident`; `public` öğesi reddedilir: "PUBLIC için rolü boş bırakın."; alter'da değişim alan hatası `role`: "Eşlemenin rolü değiştirilemez."), `options`, `password`, `password_set`, `editable`, `unsupported`. **Ad, sahip ve yorum yoktur** (PG'de `COMMENT ON USER MAPPING` yok). `ObjectDef::name()` → `role` ya da `"PUBLIC"`.
    - create: `CREATE USER MAPPING FOR {PUBLIC | <q rol>} SERVER <q> [OPTIONS (…)]` + gizli `ADD password` ifadesi.
    - alter: `ALTER USER MAPPING FOR … SERVER … OPTIONS (…)` + parola ifadesi. Fark yoksa boş plan.
    - drop: `DROP USER MAPPING FOR … SERVER …` (Destructive); `cascade` → alan hatası `cascade` ("User mapping silmede CASCADE yoktur.").
11. **`ForeignTableDef`:** `schema`, `name`, `owner`, `server: String` (açılır liste; alter'da değişim alan hatası `server`: "Foreign table başka bir server'a taşınamaz; yeniden oluşturun."), `columns: Vec<ForeignColumnDef>`, `options`, `comment`, `editable`, `unsupported`. `ForeignColumnDef { name, type_name, not_null: bool, default: Option<String>, collation: Option<String>, options: Vec<GenericOption>, original: Option<String> }` (`type_name` → `typeName`; `original` = yüklü kolon adı, yeni kolonda `None`).
    - Doğrulama: `schema` `check_schema_ident`, `name`/kolon adı/`collation`/`owner`/`server` `check_ident`; `type_name` `type_syntax::validate_type` (yol `columns[j].typeName`); `default` serbest SQL (`check_free_sql("columns[j].default")` + `wrap` + nihai `composed_is_clean`); kolon adları tekil; `original` değerleri tekil ve eski tanımda var olmalı (yoksa `columns[j].original`). **Sıra kuralı:** eski kolonların göreli sırası korunmalı, yeni kolonlar (`original = None`) yalnız sonda (aksi `columns`: "Kolon sırası değiştirilemez; yeni kolonlar sona eklenir."). En az bir kolon zorunlu değildir (PG sıfır kolonlu foreign table'a izin verir).
    - create: `CREATE FOREIGN TABLE <qualified> (\n  <q kolon> <tip>[ OPTIONS (…)][ COLLATE <q>][ NOT NULL][ DEFAULT (<ifade>\n)], …\n) SERVER <q>[ OPTIONS (…)]` (PG kolon dilbilgisi sırası: tip, OPTIONS, COLLATE, kısıtlar), ardından `COMMENT ON FOREIGN TABLE`, `ALTER FOREIGN TABLE … OWNER TO` (en sonda).
    - alter sırası: (1) `ALTER FOREIGN TABLE <eski> RENAME TO <yeni>`; (2) `SET SCHEMA`; (3) kolonlar eski sırayla: kaldırılan → `DROP COLUMN <q>` (Safe, not "Yalnız yerel tanımdan çıkar; uzak veri etkilenmez."), ad değişimi → `RENAME COLUMN`, tip → `ALTER COLUMN <q> TYPE <tip>` (Safe, not "Uzak veri dönüştürülmez; yalnız yerel tanım değişir."), collation farkı tip ifadesiyle birlikte `TYPE <tip> COLLATE <q>` (yalnız collation değişse de), `SET NOT NULL` / `DROP NOT NULL`, `SET DEFAULT (…)` / `DROP DEFAULT`, `ALTER COLUMN <q> OPTIONS (…)`; (4) yeni kolonlar → `ADD COLUMN <kolon tanımı>`; (5) tablo `OPTIONS (…)`; (6) `COMMENT`; (7) `OWNER TO`. Her ifade ayrı, hepsi transaction içinde ve Safe.
    - drop: `DROP FOREIGN TABLE <qualified>` (Destructive, not "Yerel veri yoktur; uzak tablo etkilenmez."), `CASCADE` (**DataLoss**: bağımlı görünümler düşer — ana spec "`DROP … CASCADE` DataLoss" kuralı).
    - Modellenmeyen (yükleyici `unsupported` + salt okunur, R5): CHECK kısıtı (`CHECK <ad>`), kalıtım (`INHERITS`), bölüm (`PARTITION OF`; `relispartition`), üretilmiş/identity kolon (`üretilmiş kolon <ad>`), gizli anahtarlı seçenek (`gizli seçenek <anahtar>`), eklentiye ait (`EXTENSION <e> (eklentiye ait)`), geçersiz UTF-8. **Kolon yorumları modellenmez** (ne yüklenir ne yazılır; alter dokunmadığı için korunur — bilinçli sınır, smoke notu).
12. **Eklentiye ait ve yetki kaynaklı salt okunurluk:** FDW/Server/Foreign Table eklentiye aitse `unsupported = ["EXTENSION <e> (eklentiye ait)"]`; altındaki server/mapping/foreign table **etkilenmez**. User mapping: `pg_user_mappings` görünüm koşulu (`options_readable`, Plan 38 `user_mapping.sql` ile aynı ifade) sağlanmazsa `unsupported = ["seçenekler okunamadı (yetki)"]`, `options = []`, `password_set = false` (seçeneksiz eşlemede `umoptions` NULL olsa da koşul doğruysa düzenlenebilir — NULL tek başına ölçüt değildir). `password` dışındaki gizli anahtar (ör. `sslpassword`) → `unsupported = ["gizli seçenek <anahtar>"]` + değer döndürülmez. Salt okunur kapısının sabit gerekçe tablosuna (`read_only_reason` `PREFIXES`) eklenir: `seçenekler okunamadı` → "seçenekler okunamadı (yetki)", `gizli seçenek ` → "desteklenmeyen gizli seçenek", `INHERITS` → "kalıtım", `PARTITION OF` → "bölüm (PARTITION OF)", `üretilmiş kolon ` → "üretilmiş kolon" (`CHECK`, `EXTENSION ` mevcut).
13. **Hedefler (`target.rs`; §13 kimlikleri, koleksiyon parçası atlanır):**
    - `db:D/fdws` → `create(ForeignDataWrapper)`; `db:D/fdw:F` (önceki parça `Db`) → `object(ForeignDataWrapper, F)`, `refreshNodeId = db:D/fdws`.
    - `db:D/fdw:F/fservers` → `create(ForeignServer, parentOid = F)`; `db:D/fdw:F/fsrv:S` (önceki parça `ForeignDataWrapper`) → `object(ForeignServer, S)`, `refreshNodeId = db:D/fdw:F/fservers`.
    - `…/fsrv:S/umaps` → `create(UserMapping, parentOid = S)`; `…/fsrv:S/um:U` (önceki parça `ForeignServer`) → `object(UserMapping, U)`, `refreshNodeId = …/fsrv:S/umaps`.
    - `db:D/sch:N/ftables` → `create(ForeignTable, schemaOid = N)`; `db:D/sch:N/ftbl:O` (önceki parça `Schema`) → `object(ForeignTable, O)`, `refreshNodeId = db:D/sch:N/ftables`; `…/ftbl:O/col:A` (A > 0) → `object(ForeignTable, O)` + `focus = Column { id: A }`, `refreshNodeId = …/ftbl:O`; `…/ftbl:O/columns` boş.
    - Geçersiz konumlar boş: `db:D/fsrv:S`, `db:D/um:U`, `db:D/fdw:F/um:U`, `db:D/ftbl:O`, `db:D/sch:N/fdws`, `fdw:F` (tek parça).
    - `pubs`/`pub:O`/`subs`/`sub:O` **bu planda boş kalır** (Plan 39b).
14. **`CreateContext.parent_oid: Option<u32>`** (`#[serde(default, skip_serializing_if = "Option::is_none")]`, `#[ts(type = "number", optional)]` → TS'de isteğe bağlı; mevcut ön yüz çağrıları değişmez). Yalnız Server (FDW oid'i) ve User Mapping (server oid'i) oluşturmada kullanılır; diğer türlerde dolu gelirse `defaults` kodsuz `invalid`.
15. **İpuçları (`hint_for`; SQLSTATE'ler Task 6'da Docker'da gözlenip sabitlenir, tahmin yazılmaz):** `42501` + `CREATE/ALTER FOREIGN DATA WRAPPER ` → `FDW_SUPERUSER_HINT` "Foreign data wrapper oluşturmak ve değiştirmek süper kullanıcı yetkisi ister."; `42501` + `CREATE SERVER ` → `SERVER_USAGE_HINT` "Server oluşturmak için FDW üzerinde USAGE yetkisi gerekir (GRANT USAGE ON FOREIGN DATA WRAPPER …)."; `42501` + `CREATE/ALTER/DROP USER MAPPING ` → `USER_MAPPING_PRIVILEGE_HINT` "Kullanıcı eşlemesi için server'ın sahibi olmanız ya da kendi rolünüz için server üzerinde USAGE yetkiniz olmalı."; `2BP01` + `DROP FOREIGN DATA WRAPPER `/`DROP SERVER ` → `FDW_DEPENDENTS_HINT` "Bu nesneye bağlı server, user mapping ya da foreign table var; önce onları silin ya da CASCADE kullanın (bağlı nesneler de silinir)."; `HV00D` (FDW geçersiz seçenek adı; gerçek kod Docker'da doğrulanır) + dört türden herhangi biri → `FDW_OPTION_HINT` "Seçenek bu FDW'nin doğrulayıcısı tarafından tanınmıyor."; `42710` (yinelenen mapping/server/FDW) özel ipucu yok. Kural ipuçları yalnız PG ipucu yoksa (mevcut kural); gizli ifade hatasında PG ipucu Karar 7 gereği silindiği için kural ipucu uygulanır.
16. **Açılır listeler (`LookupRequest`, veritabanı kapsamlı, en çok 5000, ad sırası `COLLATE "C"`):** `FdwHandlers` (dönüşü `fdw_handler`, argümansız; value = fonksiyon adı, detail = şema), `FdwValidators` (`proargtypes = '1009 26'` yani `(text[], oid)`; value/detail aynı), `ForeignServers` (value = server adı, detail = FDW adı). Roller (`roles`) ve şemalar mevcut.
17. **Yönetici:** `find_created`: FDW `fdwname`; Server `srvname`; User Mapping `srvname` + rol (`umuser = CASE WHEN $2::text IS NULL THEN 0 ELSE (SELECT oid FROM pg_roles WHERE rolname = $2) END`); Foreign Table şema + ad + `relkind = 'f'`. `identity_changed`: FDW/Server ad; User Mapping her zaman `false`; Foreign Table şema/ad. `defaults`: Karar 18. Nesne denetimi (yeniden yükleme eşitliği) ve salt okunur kapısı (R5) dört türü kapsar.
18. **`defaults(kind)`:** FDW — bağlam boş olmalı, `owner/handler/validator/comment = None`, `options = []`; Server — `parentOid` zorunlu (yoksa kodsuz `invalid` "Server yalnızca bir FDW altında oluşturulabilir."; FDW yoksa `not_found`), `fdw` = FDW adı, `password = keep`, `password_set = false`; User Mapping — `parentOid` zorunlu (server), `server` = server adı, `role = None`; Foreign Table — `schemaOid` zorunlu, `tableOid`/`parentOid` yasak, `server = ""`, `columns = []`. Hepsinde `editable = true`, `unsupported = []`.
19. **Matris betiği:** `scripts/test-matrix.ps1`'e `[int]$PortBase = 55400` (varsayılan değişmez; port = `$PortBase + <sürüm>`) ve tüm kapsayıcılara `-c wal_level=logical -c max_replication_slots=20 -c max_wal_senders=20` (Plan 39b slot varyantları; Plan 39a testleri etkilenmez). Bu makinede matris `-PortBase 55600` ile koşulur (Windows 55333–55532'yi dışlar; spec §13); scratchpad kopyası artık gerekmez.
20. **Şema karşılaştırma etkisi:** `pgt-diff` yeni türleri karşılaştırmaz; yalnız derleme uyumu (`match` kolları, kind sırası/etiketi gerekiyorsa "FDW", "Foreign Server", "User Mapping", "Foreign Table"). `src-tauri` yalnız derleme uyumu.
21. **Kapsam dışı (backlog):** `IMPORT FOREIGN SCHEMA`; FDW/server/foreign table yetkileri (`GRANT USAGE ON FOREIGN DATA WRAPPER/SERVER`, foreign table ACL; Plan 20 matrisi genişletilmez); foreign table CHECK kısıtları, kalıtım ve kolon yorumları; `password` dışındaki gizli anahtarların düzenlenmesi; FDW için yeni C handler yazımı.

## Global Constraints

- Plan 10/12/14/18/34/36 Global Constraints aynen: PG **10–18** vanilla; tüm tanımlayıcı/değer yerleştirmeleri yalnızca `quote_ident`/`quote_literal`/`qualified`; ad alanlarında `check_ident`, yüklü taraf gevşek (`check_old_*`); alter yalnızca **değişen ya da ifadeye yazılan** alanları doğrular; `Statement.sql` sonda `;` taşımaz ve tek ifadedir (`assert_single_statements` her insta testinde).
- **Gizli değer:** değer yalnız `Secret` tipindedir ve yalnız `ApplyOptions.password` ile gelir; üreticiler ve `PlanView` değeri görmez; `redacted` ifade metni tırnaksız `********` taşır; gerçek metin yalnız `SecretStatement` içinde, kapılardan sonra çalıştırma listesinde kurulur. Değer **hiçbir zaman** `Debug`, `Serialize`, `tracing`, hata yükü, plan özeti (hash), `unsupported` gerekçesi ya da test anlık görüntüsüne girmez. Her gizli yol için insta + Docker testi ayırt edici işaret dizgesiyle (`pgt_gizli_parola_7f3`) önizlemede, `{:?}` çıktısında, yakalanan `tracing` çıktısında ve hata yükünde **bulunmadığını** doğrular.
- **Serbest SQL:** yalnız foreign kolon `default` → `check_free_sql` + `wrap()` + nihai ifadede `composed_is_clean`; sıradan `'…'` içinde `\` reddedilir (`E'…'`). Yüklenen (`pg_get_expr`) varsayılan düz `\` içerirse yalnız o varsayılanı yazan düzenleme reddedilir.
- **Risk sınıfları:** spec §4.3: tüm create'ler, `OPTIONS`, `RENAME`, `SET SCHEMA`, `OWNER TO`, `COMMENT`, foreign table kolon değişiklikleri, parola ifadeleri Safe; FDW `HANDLER`/`VALIDATOR` değişimi ve tüm CASCADE'siz `DROP`'lar Destructive; FDW/Server/Foreign Table `DROP … CASCADE` DataLoss. Destructive yalnız `confirmation_required`; üretim ad onayı yalnız DataLoss içindir (Plan 34 ledger kararı).
- **Transaction:** Plan 39a'nın tüm ifadeleri transaction içindedir (`stmt`); `stmt_nt` yok.
- **Günlük/gizlilik:** ad, seçenek adı/değeri, tip, varsayılan ifade, parola ve SQL asla `tracing`'e, hata iletisine ya da diske yazılmaz (yalnız işlem/tür/ifade sayısı/süre/kod). `build/{fdw,foreign_server,user_mapping,foreign_table,options}.rs` içinde `tracing::` yoktur. Salt okunur gerekçeleri sabit metindir (ad/değer içermez).
- **Docker:** yalnızca `scripts/test-matrix.ps1` (`pgt-matrix-<v>` geçici kapsayıcılar; bitince silinir); başka kapsayıcılara dokunulmaz; `PGT_TEST_URLS` yalnızca test komutunun ortamında; sır adlı dosya yazılmaz. **Bu makinede her matris komutu `-PortBase 55600` ile çalışır** (Task 1 sonrası depo betiği; scratchpad kopyası kullanılmaz). Test nesneleri ayrı test veritabanında (`common::db_name(ts, "fdw…")`) ve `guarded` temizliğiyle; test rolleri `role_name(...)` + `drop_test_role`. `postgres_fdw` resmi imajda vardır (`CREATE EXTENSION postgres_fdw` test veritabanında).
- **Ön yüz derleme uyumu (yalnızca Task 2):** yeni `ObjectKind`/`ObjectDef`/`LookupRequest`/`CreateContext` değerleri TS tiplerini değiştirir; uyum **yalnızca tembel designer/schema-diff dosyalarında** (Plan 34/36 kalıbı: `DesignerView.tsx` `FORMS` geçici `formMissing` koruması, `KIND_LABELS` — `foreign_data_wrapper: "Foreign Data Wrapper"`, `foreign_server: "Foreign Server"`, `user_mapping: "User Mapping"`, `foreign_table: "Foreign Table"` —, `defName`, `FORM_PATHS` boş kümeler, `drop-model.ts` tablosu: FDW/Server/Foreign Table cascade var, User Mapping cascade yok, hiçbirinde force/concurrently yok). `ddl-kinds.ts` ve `ACL_KINDS` **değişmez** (menü Plan 40'ta). Ana paket **tam 126,132 B**, başlangıç **153,805 B** kalmalı (`npm run bundle:check`; tavanlar `scripts/bundle-budget.json`); bayt artarsa durup raporla.
- `ts-rs`, `Box::pin`, git worktree yasağı; `cargo test` `src/ipc/bindings/*.ts`'i LF ile yeniden yazar → `git checkout -- src/ipc/bindings/` ile gürültü geri alınır, **yalnız yeni** ve **içeriği değişen** binding dosyaları CRLF'e çevrilerek commit edilir (depodaki diğer bindinglerle aynı satır sonu). Beklenen yeni dosyalar: `ForeignDataWrapperDef.ts`, `ForeignServerDef.ts`, `UserMappingDef.ts`, `ForeignTableDef.ts`, `ForeignColumnDef.ts`, `GenericOption.ts`, `ProcRef.ts`; içeriği değişenler: `ObjectKind.ts`, `ObjectDef.ts`, `CreateContext.ts`, `LookupRequest.ts`, belge yorumu değişirse `ApplyOptions.ts`. Dosyalar CRLF'dir; düzenlemeler satır sonunu korur. Crate geneli `cargo fmt` yok. Commit eki: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Yorumlar Türkçe, çevredeki yoğunlukta. `graphify-out/` ve `.superpowers/` commit edilmez.

## Review Focus

- **Gizli değerin hiçbir yere sızmaması:** önizleme/hash/`Debug`/`tracing`/hata yükü/insta anlık görüntüsü değer içermez; `keep` hiçbir ifade üretmez; `ADD` ↔ `SET` seçimi **eski** tanımın `password_set`'inden; materializer yalnız `secret_forms`'un birebir eşleşen biçimini somutlaştırır (başka gizli metin, iki gizli ifade ya da biçim dışı metin → `INVALID_DEF`); gizli ifade hatasında ileti sabit, `detail`/`hint` silinmiş, `position = None`.
- **Sabit nokta:** `alter(loaded, loaded)` dört türde **boş plan** — seçenek sırası, `password_set`, handler/validator `ProcRef` (şema nitelikli), server `TYPE`/`VERSION` (NULL ↔ `None`), foreign kolon tipi (`format_type`), collation (yalnız tipin varsayılanından farklıysa), varsayılan (`pg_get_expr`), `PUBLIC` mapping.
- **Kimlik ve bağlam:** server FDW'ye, mapping server'a ve role, foreign table server'a bağlıdır; bunların alter'da değişimi alan hatasıdır (yeniden kurma yok); `parentOid` yalnız Server/User Mapping oluşturmada; hedefler yalnız geçerli konumda (`fsrv` yalnız `fdw` altında, `um` yalnız `fsrv` altında, `ftbl` yalnız şema altında).
- **Salt okunurluk:** eklentiye ait FDW (`postgres_fdw`) alter/drop'u bağlantıdan önce reddedilir ama altındaki server/mapping düzenlenir; `options_readable = false` mapping salt okunur, seçeneksiz okunabilir mapping düzenlenebilir; `sslpassword` gibi anahtarlar değeriyle birlikte asla dönmez.
- **Risk:** HANDLER/VALIDATOR değişimi Destructive (+ not), CASCADE'li FDW/Server/Foreign Table drop DataLoss (üretimde ad onayı), User Mapping CASCADE alan hatası; foreign table kolon değişiklikleri Safe (+ not).

---

## Dosya Yapısı

| Dosya | Sorumluluk |
|---|---|
| `scripts/test-matrix.ps1`, `docs/testing.md` | `-PortBase`, `wal_level=logical`, belge |
| `crates/pgt-ddl/src/model.rs` | `ObjectKind` 4 değer, `GenericOption`, `ProcRef`, `ForeignDataWrapperDef`, `ForeignServerDef`, `UserMappingDef`, `ForeignTableDef`, `ForeignColumnDef`, `ObjectDef` kolları |
| `crates/pgt-ddl/src/manager.rs` | `CreateContext.parent_oid`, materializer genelleştirmesi, kapı iletileri, `find_created`, `defaults`, `identity_changed`, salt okunur kapısı, ipuçları |
| `crates/pgt-ddl/src/secret.rs` | `SecretSql`, `SecretStatement`, `zero`, `check_secret_value` |
| `crates/pgt-ddl/src/apply.rs` | `ExecSql::Secret` |
| `crates/pgt-ddl/src/error_codes.rs` | `SECRET_MISSING` (kod `role_password_missing`), `SECRET_FAILURE_MESSAGE` |
| `crates/pgt-ddl/src/build/options.rs` (yeni, + snapshots) | `validate_options`, `options_create_sql`, `options_diff_sql` |
| `crates/pgt-ddl/src/build/fdw.rs`, `foreign_server.rs`, `user_mapping.rs`, `foreign_table.rs` (yeni, + snapshots) | Üreticiler |
| `crates/pgt-ddl/src/build/mod.rs`, `build/role.rs` | Dispatch, `validate_identity`, `invalid_utf8_locked`, `droppable_despite_invalid_utf8`, `secret_forms`; `zero` taşıması |
| `crates/pgt-ddl/src/load.rs`, `src/sql/load_fdw.sql`, `load_foreign_server.sql`, `load_user_mapping.sql`, `load_foreign_table.sql`, `load_foreign_table_columns.sql` | Yükleyiciler (`load` ve `load_in`) |
| `crates/pgt-ddl/src/lookup.rs`, `src/sql/lookup_fdw_handlers.sql`, `lookup_fdw_validators.sql`, `lookup_foreign_servers.sql` | Açılır listeler |
| `crates/pgt-ddl/src/target.rs` | Karar 13 eşlemeleri ve `other_nodes_are_empty` güncellemesi |
| `crates/pgt-catalog/src/mask.rs` | Yalnız okunur kullanım (`is_secret_key`); değişiklik yok |
| `crates/pgt-ddl/tests/fdw_roundtrip.rs` (yeni), `manager.rs`, `json.rs`, `logging.rs`, `load_in.rs`, `common/mod.rs` | Docker gidiş-dönüş, kapılar, gizlilik |
| `crates/pgt-diff/src/*`, `src-tauri/src/*` | Yalnız derleme uyumu |
| `src/features/designer/*`, `src/features/schema-diff/*` (yalnız tembel, Task 2) | Derleme uyumu |
| `docs/smoke-test.md`, `docs/testing.md`, spec | Notlar, durum, §14 sözleşme notları |

---

### Task 1: Test matrisi betiği — `-PortBase` ve `wal_level=logical`

**Dosyalar:** Değiştir `scripts/test-matrix.ps1`, `docs/testing.md` ("Sürüm matrisi (Docker)" bölümü).

**Arayüzler:**
- `param(...)`'a `[int]$PortBase = 55400` eklenir; `.PARAMETER PortBase` belgesi: "Kapsayıcı host portu tabanı (port = PortBase + sürüm). Varsayılan 55400. Windows'un dışladığı port aralıklarıyla çakışırsa (ör. 55333–55532) başka taban verin (ör. 55600)." Doğrulama: `if ($PortBase -lt 1024 -or $PortBase -gt 65000) { throw "PortBase 1024–65000 aralığında olmalı" }`.
- `$port = $PortBase + [int]$v` (eski sabit 55400 yerine).
- `docker run` satırına `-c wal_level=logical -c max_replication_slots=20 -c max_wal_senders=20` (mevcut `-c max_connections=300` yanına); yorum: "Plan 39b: subscription slot varyantları mantıksal WAL ister; diğer testler etkilenmez."
- `Set-Location (Split-Path -Parent $PSScriptRoot)` **değişmez** (depo betiği kendi konumundan çalışır).

- [ ] **Adım 1:** Betiği değiştir (CRLF ve BOM korunur; `Get-Content -Raw` ile BOM'u kontrol et).
- [ ] **Adım 2: Doğrula.** `powershell -NoProfile -File scripts/test-matrix.ps1 -Versions 10 -SkipPerf -PortBase 55600` yeşil (yalnız PG 10; tam matris sonraki görevlerde). Ayrıca `docker exec pgt-matrix-10 psql -U postgres -tAc "SHOW wal_level"` → `logical` (kontrol için `-KeepContainers` ile bir kez çalıştırıp kapsayıcıyı `docker rm -f pgt-matrix-10` ile elle sil). Geçersiz taban (`-PortBase 80`) hemen hata verir.
- [ ] **Adım 3: `docs/testing.md`** — "Sürüm matrisi (Docker)" bölümüne `-PortBase` (bu makinede `55600`; Windows port dışlaması `netsh int ipv4 show excludedportrange protocol=tcp` ile görülür) ve `wal_level=logical` notu.
- [ ] **Adım 4: Commit** (`test(matrix): -PortBase parametresi ve wal_level=logical`).

---

### Task 2: Model, hedefler, bağlam alanı, lookup varyantları ve tembel derleme uyumu

**Dosyalar:**
- Değiştir: `crates/pgt-ddl/src/model.rs`, `build/mod.rs` (geçici `Invalid("henüz desteklenmiyor")` kolları), `load.rs` (geçici kollar), `lookup.rs` (yalnız enum varyantları + geçici `Invalid`), `manager.rs` (`CreateContext.parent_oid`, geçici kollar), `target.rs`; derleme hatası veren `pgt-diff`/`src-tauri` `match`'leri; `src/features/designer/{DesignerView.tsx, forms-model.ts, designer-model.ts, drop-model.ts}` ve TS hatası veren diğer **tembel** dosyalar; ilgili testler
- Test: `model.rs` serde testleri, `target.rs` birim testleri, `tests/json.rs`

**Arayüzler:**
- Üretir (`model.rs`; serde camelCase, enum'lar snake_case):

```rust
pub enum ObjectKind { /* mevcutlar */, ForeignDataWrapper, ForeignServer, UserMapping, ForeignTable }
pub struct GenericOption { pub name: String, pub value: String, pub original: Option<String> }
pub struct ProcRef { pub schema: String, pub name: String }
pub struct ForeignDataWrapperDef {
    pub name: String, pub owner: Option<String>,
    pub handler: Option<ProcRef>, pub validator: Option<ProcRef>,
    pub options: Vec<GenericOption>, pub comment: Option<String>,
    pub editable: bool, pub unsupported: Vec<String>,
}
pub struct ForeignServerDef {
    pub name: String, pub fdw: String,
    pub server_type: Option<String>, pub version: Option<String>,   // serverType
    pub owner: Option<String>, pub options: Vec<GenericOption>,
    #[serde(default)] pub password: PasswordChange,                 // niyet; yükleme her zaman keep
    #[serde(default)] pub password_set: bool,                       // salt okunur (yükleyici)
    pub comment: Option<String>, pub editable: bool, pub unsupported: Vec<String>,
}
pub struct UserMappingDef {
    pub server: String, pub role: Option<String>,                   // None = PUBLIC
    pub options: Vec<GenericOption>,
    #[serde(default)] pub password: PasswordChange,
    #[serde(default)] pub password_set: bool,
    pub editable: bool, pub unsupported: Vec<String>,
}
pub struct ForeignColumnDef {
    pub name: String, pub type_name: String, pub not_null: bool,
    pub default: Option<String>, pub collation: Option<String>,
    pub options: Vec<GenericOption>, pub original: Option<String>,
}
pub struct ForeignTableDef {
    pub schema: String, pub name: String, pub owner: Option<String>, pub server: String,
    pub columns: Vec<ForeignColumnDef>, pub options: Vec<GenericOption>,
    pub comment: Option<String>, pub editable: bool, pub unsupported: Vec<String>,
}
// ObjectDef'e: ForeignDataWrapper(..), ForeignServer(..), UserMapping(..), ForeignTable(..); kind()/name()
// (UserMapping: role.as_deref().unwrap_or("PUBLIC")).
```
- Üretir (`manager.rs`): `CreateContext { schema_oid, table_oid, #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(type = "number", optional)] parent_oid: Option<u32> }`.
- Üretir (`lookup.rs`): `LookupRequest::{FdwHandlers, FdwValidators, ForeignServers}` (`server_wide = false`; gövde Task 6).
- Üretir (`target.rs`): Karar 13 (create için `create_with_parent(kind, parent_oid)` yardımcısı).
- Ön yüz (yalnız tembel): Global Constraints maddesi.

- [ ] **Adım 1: Başarısız testler.**
  - Serde: dört tanımın camelCase şekli (`serverType`, `passwordSet`, `typeName`, `original`), `password`/`passwordSet` eksikken `keep`/`false`, `password: "p@ss"` → sabit `PASSWORD_INTENT_MSG` hatası (değer yankılanmaz), `editable`/`unsupported` eksikken **hata**, `ObjectKind` değerleri (`"foreign_data_wrapper"`, `"foreign_server"`, `"user_mapping"`, `"foreign_table"`), `ObjectDef::name()` mapping için `"PUBLIC"`; `CreateContext` JSON'unda `parentOid` yokken `None` ve `None` iken **yazılmaz**; `tests/json.rs` tür listesine dört tür.
  - `target.rs` (`U` sabit sunucu): `db:5/fdws` → `create(ForeignDataWrapper)`, refresh `db:5/fdws`; `db:5/fdw:1` → `object(FDW, 1)`, refresh `db:5/fdws`; `db:5/fdw:1/fservers` → `create(ForeignServer, parentOid 1)`; `db:5/fdw:1/fsrv:2` → `object(ForeignServer, 2)`, refresh `db:5/fdw:1/fservers`; `db:5/fdw:1/fsrv:2/umaps` → `create(UserMapping, parentOid 2)`; `db:5/fdw:1/fsrv:2/um:3` → `object(UserMapping, 3)`, refresh `db:5/fdw:1/fsrv:2/umaps`; `db:5/sch:2200/ftables` → `create(ForeignTable, schemaOid 2200)`; `db:5/sch:2200/ftbl:4` → `object(ForeignTable, 4)`, refresh `db:5/sch:2200/ftables`; `db:5/sch:2200/ftbl:4/col:1` → `object(ForeignTable, 4)` + `focus Column 1`, refresh `db:5/sch:2200/ftbl:4`; hepsinde `databaseOid = 5`. `other_nodes_are_empty` listesinden bu dokuz düğüm çıkarılır; `db:5/sch:2200/ftbl:4/columns`, `db:5/pubs`, `db:5/pub:5`, `db:5/subs`, `db:5/sub:6` kalır; geçersizler eklenir: `db:5/fsrv:2`, `db:5/um:3`, `db:5/fdw:1/um:3`, `db:5/ftbl:4`, `db:5/sch:2200/fdws`, `db:5/sch:2200/ftbl:4/col:0`, `fdw:1`, `fdws`.
- [ ] **Adım 2–3:** Başarısızlığı gör; uygula (üretici/yükleyici/yönetici/lookup kollarında geçici `Invalid`; derleme her yerde geçer).
- [ ] **Adım 4:** `cargo test -p pgt-ddl -p pgt-diff` (Docker'sız), `cargo clippy --workspace --all-targets -- -D warnings`; bindingler üretilir; `npm run typecheck`, `npm run test`, `npm run build`, `npm run bundle:check` (ana **126,132 B**, başlangıç **153,805 B**); `git checkout -- src/ipc/bindings/` gürültüsü; yeni/değişen binding dosyaları (CRLF) commit.
- [ ] **Adım 5: Commit** (`feat(ddl): FDW/server/user mapping/foreign table modelleri, parentOid bağlamı ve hedef eşlemeleri`).

---

### Task 3: Ortak seçenekler ve genel gizli değer altyapısı

**Dosyalar:** Oluştur `crates/pgt-ddl/src/build/options.rs` (+ snapshots); değiştir `secret.rs`, `apply.rs`, `build/role.rs` (`zero` taşıması, `check_secret` → `secret::check_secret_value` çağrısı), `build/mod.rs` (`secret_forms` iskeleti), `manager.rs` (`materialize_for`, `password_gate` iletisi, `failure_payload_with`), `error_codes.rs`.

**Arayüzler:**

```rust
// build/options.rs
pub(crate) const MAX_OPTION_VALUE_BYTES: usize = 8192;
pub(crate) enum SecretKeys { PasswordField, Forbidden }      // Karar 3'teki iki ileti
pub(crate) fn validate_options(path: &str, opts: &[GenericOption], secret: SecretKeys, errs: &mut Vec<FieldError>);
pub(crate) fn validate_old_option_names(path: &str, opts: &[GenericOption], errs: &mut Vec<FieldError>);
pub(crate) fn options_create_sql(opts: &[GenericOption]) -> Option<String>;          // "OPTIONS (a 'x', b 'y')"
pub(crate) fn options_diff_sql(old: &[GenericOption], new: &[GenericOption]) -> Option<String>; // Karar 4
pub(crate) fn options_equal(a: &[GenericOption], b: &[GenericOption]) -> bool;      // ada göre küme
// secret.rs
pub(crate) enum SecretSql<'a> { Redacted, Value(&'a Secret) }
impl SecretSql<'_> { pub(crate) fn render(&self) -> String }
pub(crate) struct SecretStatement(String);   // Debug maskeli, Drop sıfırlar; sql() yalnız sürücüye
pub(crate) fn zero(s: String);
pub(crate) fn check_secret_value(s: &Secret, max_bytes: usize) -> Result<(), &'static str>;
// build/mod.rs
pub(crate) fn secret_forms(def: &ObjectDef, v: SecretSql<'_>) -> Vec<String>;      // bu görevde tüm türlerde boş
pub(crate) const SECRET_NOTE: &str = "Gizli değer; uygulamada girilen değer kullanılır.";
pub(crate) const SECRET_PLAINTEXT_WARNING: &str = "Değer sunucuya düz metin olarak gider; sunucu günlüğüne (log_statement) ve pg_stat_statements'a düşebilir.";
// apply.rs
pub(crate) enum ExecSql<'a> { Plan(&'a str), Password(PasswordStatement), Secret(SecretStatement) }
// error_codes.rs
pub const SECRET_MISSING: &str = "Bu plan gizli bir değer (parola) ayarlıyor; değer girilmedi.";      // kod: role_password_missing
pub const SECRET_FAILURE_MESSAGE: &str = "Gizli değer içeren ifade uygulanamadı; ayrıntılar gizlendi.";
```
- `materialize_for(statements, req_def: Option<&ObjectDef>, role, secret)`: rol türü → mevcut yol; diğer türler Karar 6. `materialize(statements, req, secret)` istekten `Create.def` / `Alter.new`'i geçirir.
- `password_gate`: rol dışı planda eksik değer → `SECRET_MISSING`; `DdlErrorCode` eşlemesi `SECRET_MISSING`'i de `RolePasswordMissing`'e bağlar (`DDL_ERROR_CODES` değişmez).
- `failure_payload_with`: `failed.redacted && kind != Role` → Karar 7; rol yolu (`SCRAM-SHA-256$` taraması) değişmez.

- [ ] **Adım 1: Başarısız testler (insta + birim):**
  - `options.rs`: create metni (sıra korunur, değerde `'`, `\` → `E'…'`, Unicode ad tırnaklı); diff tablosu (yalnız ADD; yalnız SET; yalnız DROP; üçü birlikte → tek `OPTIONS (ADD …, SET …, DROP …)` sırası; sıra farkı → `None`; `original` farklı ad → DROP + ADD; değer aynı ad aynı → `None`); doğrulama (boş ad, NUL, 64 bayt ad, yinelenen ad (`a`, `a`) — büyük/küçük harf farklı (`A`, `a`) **kabul**, değerde NUL, 8193 bayt değer, `password`/`sslpassword`/`PassWord` her iki `SecretKeys` iletisiyle, `password_required` kabul).
  - `secret.rs`: `SecretSql::Redacted.render() == "********"`, `Value(Secret::new("x'y\\z")).render() == "E'x''y\\\\z'"`; `format!("{:?}", SecretStatement(..))` değer içermez; `check_secret_value` (boş, NUL, sınır+1) sabit iletiler.
  - `manager.rs`: test yardımcısı bir sahte `secret_forms` yerine **gerçek** User Mapping biçimiyle (Task 5'te gelir) değil, bu görevde `materialize_for`'un rol dışı dalını birim düzeyinde doğrudan biçim listesiyle sınar: eşleşen biçim somutlaşır (`ExecSql::Secret`, metin değeri içerir, `Debug` içermez); eşleşmeyen gizli metin → `INVALID_DEF`; iki gizli ifade → `INVALID_DEF`; değer yok → `SECRET_MISSING` (kod `role_password_missing`); değer var ama gizli ifade yok → `PASSWORD_NOT_USED`. `failure_payload_for(ForeignServer, "alter", Some(&redacted), 0, &q("42601", "pgt_gizli_parola_7f3 near …"))` → ileti `SECRET_FAILURE_MESSAGE`, `detail`/`hint` yok; aynı çağrı rol için mevcut davranış (yalnız SCRAM izi varsa maskeler).
  - Rol regresyonu: mevcut `materialize_*`/`password_gate_*`/`redacted_failure_never_echoes_a_verifier` testleri değişmeden geçer.
- [ ] **Adım 2–5:** uygula, `cargo test -p pgt-ddl`, clippy, commit (`feat(ddl): ortak OPTIONS farkı ve rol dışı gizli değer altyapısı`).

---

### Task 4: FDW ve Foreign Server üreticileri

**Dosyalar:** Oluştur `crates/pgt-ddl/src/build/fdw.rs`, `build/foreign_server.rs` (+ snapshots); değiştir `build/mod.rs` (dispatch, `validate_identity`, `invalid_utf8_locked`, `droppable_despite_invalid_utf8`, `drop_with` CASCADE kuralları, `secret_forms` Server kolu).

**Arayüzler:**

```rust
// fdw.rs
pub fn validate(ctx: &BuildCtx, d: &ForeignDataWrapperDef) -> Vec<FieldError>;
pub fn create(ctx: &BuildCtx, d: &ForeignDataWrapperDef) -> Result<Plan, Vec<FieldError>>;
pub fn alter(ctx: &BuildCtx, old: &ForeignDataWrapperDef, new: &ForeignDataWrapperDef) -> Result<Plan, Vec<FieldError>>;
pub fn drop(d: &ForeignDataWrapperDef, cascade: bool) -> Result<Plan, Vec<FieldError>>;
// foreign_server.rs
pub fn validate(ctx: &BuildCtx, d: &ForeignServerDef) -> Vec<FieldError>;
pub fn create(ctx: &BuildCtx, d: &ForeignServerDef) -> Result<Plan, Vec<FieldError>>;
pub fn alter(ctx: &BuildCtx, old: &ForeignServerDef, new: &ForeignServerDef) -> Result<Plan, Vec<FieldError>>;
pub fn drop(d: &ForeignServerDef, cascade: bool) -> Result<Plan, Vec<FieldError>>;
/// Gizli ifadenin biçimleri: [ADD, SET] (Karar 5/6); `name` isteğin yeni tanımındaki ad.
pub(crate) fn password_forms(name: &str, v: SecretSql<'_>) -> [String; 2];
```
- Karar 3–5, 8–9; yollar: `name`, `owner`, `handler.schema`/`handler.name`, `validator.schema`/`validator.name` (`check_schema_ident`/`check_ident`), `options[i].*`, `comment` (`check_text`), `fdw`, `serverType`, `version`, `password`, `object` (salt okunur: mevcut `routine::READ_ONLY_MSG`), `old.*`.
- `validate_identity`: FDW/Server `check_old_ident("name")`; Server ayrıca `check_old_ident("fdw")`.
- Salt okunur eski tanım (`editable = false`) alter/drop'ta `object` hatası; geçersiz UTF-8 tek gerekçeyse drop izinli (yalnız ad yazılır).

- [ ] **Adım 1: Başarısız testler (insta + birim):**
  - FDW create: yalın; HANDLER + VALIDATOR (`"pg_catalog"."x"` değil, `qualified` biçimi `public.pgt_h`), seçenekli, yorumlu, sahipli → sıra CREATE, COMMENT, OWNER TO; `password` seçeneği → alan hatası (Forbidden iletisi).
  - FDW alter: yalnız ad → tek RENAME; handler `Some → None` → `NO HANDLER` Destructive + not; validator değişimi Destructive + not; seçenek ADD/SET/DROP tek ifade Safe; yorum; sahip en sonda; ad + seçenek → RENAME sonra yeni adla OPTIONS; değişiklik yok → boş plan; salt okunur eski → `object`.
  - FDW drop: Destructive; `cascade` → DataLoss + not.
  - Server create: TYPE/VERSION literal'leri (`'it''s'`), seçenekler, `password = set` → `CREATE SERVER …` + `ALTER SERVER <q> OPTIONS (ADD password ********)` (`redacted = true`, not `SECRET_NOTE`, plan uyarısı `SECRET_PLAINTEXT_WARNING`); `password = clear` create'te alan hatası; `options` içinde `password` → PasswordField iletisi.
  - Server alter: `password_set = true` + `set` → `SET password ********`; `password_set = false` + `set` → `ADD`; `clear` + `password_set = true` → `OPTIONS (DROP password)` (`redacted = false`); `clear` + `password_set = false` → alan hatası; `keep` → parola ifadesi yok; ad değişimi + `set` → gizli ifade **yeni adla** RENAME'den sonra; `version` `Some → None` → `VERSION NULL`; `server_type` değişimi → `serverType` hatası; `fdw` değişimi → `fdw` hatası.
  - Server drop: Destructive; CASCADE DataLoss + not.
  - `secret_forms(ObjectDef::ForeignServer(d), Redacted)` iki biçim; plandaki gizli ifade bunlardan biriyle birebir aynı; `Value(secret)` biçiminde değer tırnaklı.
  - Gizlilik: her insta anlık görüntüsü ve `format!("{plan:?}")` `pgt_gizli_parola_7f3` içermez (değer zaten modele girmez; test, `Secret` değerinin üretici yoluna hiçbir biçimde ulaşmadığını belgeler).
  - Hostile: adlarda `"`, `;`, satır sonu; seçenek değerinde `'); DROP …; --`; `assert_single_statements` her planda.
- [ ] **Adım 2–5:** uygula, `cargo test -p pgt-ddl`, clippy, commit (`feat(ddl): FDW ve foreign server üreticileri — HANDLER/VALIDATOR, OPTIONS farkı, gizli parola`).

---

### Task 5: User Mapping ve Foreign Table üreticileri

**Dosyalar:** Oluştur `crates/pgt-ddl/src/build/user_mapping.rs`, `build/foreign_table.rs` (+ snapshots); değiştir `build/mod.rs` (dispatch, kimlik/UTF-8 kolları, `drop_with` User Mapping CASCADE reddi, `secret_forms` User Mapping kolu).

**Arayüzler:**

```rust
// user_mapping.rs
pub fn validate(ctx: &BuildCtx, d: &UserMappingDef) -> Vec<FieldError>;
pub fn create(ctx: &BuildCtx, d: &UserMappingDef) -> Result<Plan, Vec<FieldError>>;
pub fn alter(ctx: &BuildCtx, old: &UserMappingDef, new: &UserMappingDef) -> Result<Plan, Vec<FieldError>>;
pub fn drop(d: &UserMappingDef) -> Result<Plan, Vec<FieldError>>;
pub(crate) fn password_forms(server: &str, role: Option<&str>, v: SecretSql<'_>) -> [String; 2];
fn for_sql(role: Option<&str>) -> String;   // "PUBLIC" | quote_ident(rol)
// foreign_table.rs
pub fn validate(ctx: &BuildCtx, d: &ForeignTableDef) -> Vec<FieldError>;
pub fn create(ctx: &BuildCtx, d: &ForeignTableDef) -> Result<Plan, Vec<FieldError>>;
pub fn alter(ctx: &BuildCtx, old: &ForeignTableDef, new: &ForeignTableDef) -> Result<Plan, Vec<FieldError>>;
pub fn drop(d: &ForeignTableDef, cascade: bool) -> Result<Plan, Vec<FieldError>>;
pub(crate) fn column_sql(c: &ForeignColumnDef) -> String;   // create ve ADD COLUMN ortak
```
- Karar 10–11; yollar: User Mapping `server`, `role`, `options[i].*`, `password`, `cascade`, `object`, `old.*`; Foreign Table `schema`, `name`, `owner`, `server`, `columns`, `columns[j].name|typeName|default|collation|original`, `columns[j].options[i].*`, `options[i].*`, `comment`, `cascade`, `object`, `old.*`.
- `validate_identity`: User Mapping `check_old_ident("server")` + rol varsa `check_old_ident("role")`; Foreign Table `check_old_schema_ident("schema")`, `check_old_ident("name")`.

- [ ] **Adım 1: Başarısız testler (insta + birim):**
  - User Mapping create: `FOR PUBLIC`, `FOR "Ünï"` (tırnaklı), `user` seçeneği + `password = set` → `CREATE USER MAPPING … OPTIONS (user 'u')` + `ALTER USER MAPPING FOR … SERVER … OPTIONS (ADD password ********)` gizli; `role = Some("public")` reddi; `options` içinde `password` reddi.
  - User Mapping alter: yalnız seçenek; `set` ADD/SET seçimi `password_set`'ten; `clear`; `role`/`server` değişimi alan hatası; değişiklik yok → boş plan; salt okunur eski (`seçenekler okunamadı (yetki)`) → `object`.
  - User Mapping drop: Destructive; `cascade = true` → `cascade` alan hatası.
  - Foreign Table create: iki kolon (`integer NOT NULL`, `text COLLATE "C" DEFAULT ('x'\n)`), kolon seçeneği (`column_name 'id'`), tablo seçenekleri (`schema_name`, `table_name`), sıfır kolon, yorum + sahip → sıra CREATE, COMMENT, OWNER TO; geçersiz tip (`int(`), varsayılanda `--` sonu ve düz `\` reddi; yinelenen kolon adı.
  - Foreign Table alter: RENAME + SET SCHEMA sırası ve sonraki ifadelerin yeni nitelikli adı kullanması; kolon ad değişimi (`original`); tip değişimi Safe + not; yalnız collation değişimi → `TYPE <tip> COLLATE …`; NOT NULL aç/kapat; DEFAULT ekle/kaldır; kolon OPTIONS farkı; yeni kolon sonda → `ADD COLUMN`; yeni kolon ortada → `columns` hatası; eski iki kolonun yer değişimi → `columns` hatası; olmayan `original` → `columns[j].original`; kolon silme Safe + not; `server` değişimi alan hatası; değişiklik yok → boş plan.
  - Foreign Table drop: Destructive + not; CASCADE DataLoss.
  - `secret_forms(ObjectDef::UserMapping(..))` iki biçim, PUBLIC ve adlı rol için.
  - Hostile: kolon/seçenek adlarında `"`, `;`; varsayılanda `'); DROP TABLE x; --` reddi; `assert_single_statements`.
- [ ] **Adım 2–5:** uygula, `cargo test -p pgt-ddl`, clippy, commit (`feat(ddl): user mapping ve foreign table üreticileri`).

---

### Task 6: Yükleyiciler, açılır listeler ve Docker gidiş-dönüşü

**Dosyalar:** Değiştir `load.rs`, `lookup.rs`; oluştur `src/sql/load_fdw.sql`, `load_foreign_server.sql`, `load_user_mapping.sql`, `load_foreign_table.sql`, `load_foreign_table_columns.sql`, `lookup_fdw_handlers.sql`, `lookup_fdw_validators.sql`, `lookup_foreign_servers.sql`; oluştur `crates/pgt-ddl/tests/fdw_roundtrip.rs`; değiştir `tests/load_in.rs`, gerekirse `tests/common/mod.rs` (ör. `loopback_conninfo(ts, db) -> (host, port, dbname, user)` — parolayı **döndürmez**, test parolayı yalnız `TestServer`'dan doğrudan `Secret`'e aktarır).

- **SQL taslakları** (hepsi tek sürüm `VersionedSql(&[(10, …)])`, `$1 = oid`):
  - `load_fdw.sql`: `pg_foreign_data_wrapper w` → `fdwname`, `pg_get_userbyid(fdwowner)`, handler/validator şema+ad (`LEFT JOIN pg_proc ph ON ph.oid = w.fdwhandler LEFT JOIN pg_namespace nh …`; `0` → NULL), seçenekler `ARRAY(SELECT o.option_name … FROM pg_options_to_table(w.fdwoptions) WITH ORDINALITY o(option_name, option_value, n) ORDER BY n)` ve değer dizisi, `obj_description(w.oid, 'pg_foreign_data_wrapper')`, eklenti adı (`pg_depend deptype = 'e'`; Plan 38 `fdw.sql` ile aynı alt sorgu).
  - `load_foreign_server.sql`: `pg_foreign_server s JOIN pg_foreign_data_wrapper w` → ad, FDW adı, `srvtype`, `srvversion`, sahip, seçenekler (ad/değer dizileri), yorum, eklenti adı.
  - `load_user_mapping.sql`: `pg_user_mappings u JOIN pg_foreign_server s ON s.oid = u.srvid` → `s.srvname`, `u.umuser` (0 → PUBLIC), `u.usename`, Plan 38 `options_readable` ifadesinin aynısı, seçenekler (`COALESCE(u.umoptions, '{}')`) — **parola değeri SQL'de ayıklanır**: değer dizisi `ARRAY(SELECT CASE WHEN lower(o.option_name) LIKE '%password' THEN NULL ELSE o.option_value END …)`; böylece ham parola hiç istemciye gelmez; `password_set` = `password` anahtarının varlığı.
  - Server seçenekleri aynı `CASE` ile ayıklanır (FDW ve foreign table/kolon seçeneklerinde de: gizli anahtar → değer NULL + `unsupported` "gizli seçenek <anahtar>").
  - `load_foreign_table.sql`: `pg_class c (relkind = 'f') JOIN pg_namespace n JOIN pg_foreign_table ft JOIN pg_foreign_server s` → şema, ad, sahip, server adı, seçenekler, yorum, eklenti adı, `relispartition`, kalıtım var mı (`EXISTS pg_inherits WHERE inhrelid = c.oid`), CHECK adları (`ARRAY(SELECT conname FROM pg_constraint WHERE conrelid = c.oid AND contype = 'c' ORDER BY conname)`), sistem şeması bayrağı.
  - `load_foreign_table_columns.sql`: `pg_attribute a` (`attnum > 0`, `NOT attisdropped`, `attnum` sırası) → ad, `format_type(atttypid, atttypmod)`, `attnotnull`, `pg_get_expr(d.adbin, d.adrelid)` (`LEFT JOIN pg_attrdef`), collation adı yalnız `attcollation <> 0 AND attcollation <> t.typcollation` (`pg_collation` adı), `attidentity <> ''` / `attgenerated <> ''` (PG 12+ sütunu: PG 10–11 için `''` sabitli ayrı sürüm `load_foreign_table_columns.pg10.sql`), kolon seçenekleri (ad/değer dizileri, gizli ayıklamalı).
- **Yükleyici kuralları:** Karar 11–12; `original = Some(name)` (seçenek ve kolon); R5 (`unsupported` doluysa `editable = false`); geçersiz UTF-8 → `INVALID_UTF8_REASON` (`note_invalid_utf8`); sistem şemasındaki foreign table → `Invalid(SYSTEM_ERROR)`; yok → `NotFound("foreign data wrapper" | "foreign server" | "user mapping" | "foreign table")`. `load_in` dört türü de destekler.
- **Lookup SQL:** `lookup_fdw_handlers.sql` `WHERE p.prorettype = 'fdw_handler'::regtype AND p.pronargs = 0`; `lookup_fdw_validators.sql` `WHERE p.proargtypes::text = '1009 26'` (`text[]`, `oid`); `lookup_foreign_servers.sql` `pg_foreign_server s JOIN pg_foreign_data_wrapper w`; hepsi `LIMIT 5000`.

- [ ] **Adım 1: Başarısız testler (Docker, her sunucuda; ayrı test veritabanı):**
  - **Eklentiye ait FDW:** `CREATE EXTENSION postgres_fdw` → `postgres_fdw` yüklenir: `editable = false`, `unsupported = ["EXTENSION postgres_fdw (eklentiye ait)"]`, handler `public.postgres_fdw_handler` (eklentinin şeması), validator dolu.
  - **Kendi FDW'miz** (`pgt_fdw_nv`, handler/validator yok; her seçeneği kabul eder): create (seçenekli, yorumlu) → load → eşit; `alter(loaded, loaded)` boş; HANDLER/VALIDATOR olarak `postgres_fdw_handler`/`postgres_fdw_validator` ekle → load → eşit; NO HANDLER; seçenek ADD/SET/DROP; rename.
  - **Server** (`pgt_fdw_nv` altında): `password = set` + değer `pgt_gizli_parola_7f3` ile create → load: `password_set = true`, `options`'ta `password` **yok**, hiçbir yüklenen alanda işaret yok; `alter(loaded, loaded)` boş; `SET` (yeni değer) ve `clear` → load `password_set` doğru; VERSION ekle/kaldır (`VERSION NULL`); rename.
  - **Loopback** (`postgres_fdw` altında server `host '127.0.0.1', port '5432', dbname '<test db>'`): mapping `FOR PUBLIC` ve test rolü için; `user 'postgres'` + `password = set` ile **matris kapsayıcısının gerçek parolası** → foreign table (`schema_name`/`table_name` yerel bir tabloya) üzerinden `SELECT count(*)` beklenen satır sayısını döner (somutlaştırılan parolanın doğru gittiğinin kanıtı); mapping load: `password_set = true`, seçeneklerde `user` var, parola yok.
  - **Foreign table:** iki kolon + kolon seçeneği + tablo seçenekleri + collation + varsayılan ile create → load → eşit (seçenekler ada göre sıralanarak karşılaştırılır) ve `alter(loaded, loaded)` boş; kolon rename, tip değişimi, NOT NULL, DEFAULT, kolon OPTIONS, ADD COLUMN, DROP COLUMN, rename + SET SCHEMA → `alter(old, new) → load → new`; CHECK kısıtlı foreign table (`ALTER FOREIGN TABLE … ADD CONSTRAINT c CHECK (id > 0)` elle) → salt okunur (`CHECK c`); PG 12+'da üretilmiş kolonlu foreign table → salt okunur; kalıtımlı foreign table (`INHERITS`) → salt okunur; bölüm olarak bağlı foreign table (PG 11+) → salt okunur.
  - **Okuma izni:** süper kullanıcı olmayan test rolü (sunucuda USAGE'sız) ile ayrı bağlantıda PUBLIC dışı başka role ait mapping yüklenir → `unsupported = ["seçenekler okunamadı (yetki)"]`, `options = []`, `password_set = false`; seçeneksiz ve okunabilir mapping → `editable = true`.
  - **`sslpassword`:** server'a elle `OPTIONS (sslpassword 'pgt_gizli_parola_7f3')` → load `unsupported = ["gizli seçenek sslpassword"]`, değer hiçbir alanda yok.
  - **Lookup:** `fdw_handlers` `postgres_fdw_handler`'ı, `fdw_validators` `postgres_fdw_validator`'ı (detail şema) içerir; `foreign_servers` detail FDW adı.
  - **SQLSTATE sabitleme** (Task 7 ipuçları için; testte kod sabitlenir): `postgres_fdw` server'ına `password` seçeneği (`HV00D` beklenir — gerçek kod kaydedilir), bağlı server varken FDW drop (`2BP01`), süper kullanıcı olmayan rolle `CREATE FOREIGN DATA WRAPPER` (`42501`).
  - `load_in.rs`: dört tür `load` ile aynı sonucu verir.
- [ ] **Adım 2–4:** uygula; `cargo test --workspace` (Docker'sız), clippy, matris (`powershell -NoProfile -File scripts/test-matrix.ps1 -Versions 10,11,12,13,14,15,16,17,18 -SkipPerf -PortBase 55600`; kapsayıcılar silinir).
- [ ] **Adım 5: Commit** (`feat(ddl): FDW ailesi yükleyicileri, açılır listeler ve PG 10–18 gidiş-dönüş testleri`).

---

### Task 7: Yönetici entegrasyonu, gizli değer uçtan uca ve kapılar

**Dosyalar:** Değiştir `manager.rs`, `error_codes.rs` (+ `tests/manager.rs`, `tests/logging.rs`).

- Karar 15, 17–18: `find_created` (dört SQL sabiti `FIND_FDW_SQL`, `FIND_FOREIGN_SERVER_SQL`, `FIND_USER_MAPPING_SQL`, `FIND_FOREIGN_TABLE_SQL`), `defaults`, `identity_changed`, nesne denetimi, salt okunur kapısı (`read_only_refusal` dört kol + `read_only_reason` önekleri), `hint_for` (Task 6'da sabitlenen gerçek SQLSTATE'lerle), `materialize` istek tanımı aktarımı.
- [ ] **Adım 1: Başarısız testler (birim + Docker):**
  - birim: `read_only_refusal` dört tür (gerekçe sabit, ad/anahtar içermez: `gizli seçenek sslpassword` → "desteklenmeyen gizli seçenek"); `identity_changed` tablosu; `hint_for` tablosu (her kural + PG ipucu varken kural ipucu yok + gizli ifade hatasında kural ipucu var); `defaults` bağlam reddi (FDW'de `parentOid` dolu → `invalid`; Server'da `parentOid` yok → `invalid`).
  - Docker: `load_and_apply_targets_agree_for_every_kind` dört türle; `defaults(ForeignServer, parentOid = FDW)` → `fdw` adı; `defaults(UserMapping, parentOid = server)` → `server` adı; olmayan oid → `not_found`.
  - Docker uçtan uca: `DdlManager::preview` + `apply` ile server create (`password = set`, `ApplyOptions.password = pgt_gizli_parola_7f3`) → `Applied`, `created = Some(ForeignServer …)`; değer verilmezse `role_password_missing` kodu ve `SECRET_MISSING` iletisi; gizli ifadesiz planda değer verilirse `PASSWORD_NOT_USED`; `postgres_fdw` server'ına `password = set` → `Failed`, `sqlstate = HV00D` (Task 6'daki gerçek kod), ileti `SECRET_FAILURE_MESSAGE`, `position = None`, hata yükünün JSON'unda işaret yok; user mapping create → `created` doğru oid (PUBLIC ve adlı rol).
  - Docker kapılar: kilitli sunucuda dört tür `locked`; Destructive (handler değişimi, CASCADE'siz drop) `confirmation_required`; DataLoss (FDW/Server/Foreign Table CASCADE) üretimde `production_confirmation_required`; bayat `old` (başka oturumda seçenek değişmiş) → `plan_changed`; `postgres_fdw` alter/drop → salt okunur reddi (bağlantı açılmadan).
  - `logging.rs` (`fdw_logging_is_secret_name_and_option_free`): yakalanan `tracing` çıktısında `pgt_gizli_parola_7f3`, matris parolası, server/FDW/foreign table adı (ayırt edici `pgt_iz_ad_q9`), seçenek değeri (`pgt_iz_deger_k4`) yok; yalnız tür/işlem/sayı/kod.
  - Gizlilik birim: `format!("{:?}", ApplyOptions { password: Some(secret), .. })`, `format!("{:?}", exec_list)` ve `serde_json::to_string(&outcome)` işaret içermez.
- [ ] **Adım 2–4:** uygula; `cargo test --workspace`, clippy, matris (`-PortBase 55600`). **Adım 5: Commit** (`feat(ddl): FDW ailesi yönetici entegrasyonu — varsayılanlar, find_created, gizli değer, kapılar, ipuçları`).

---

### Task 8: Belgeler ve bütünleşik doğrulama

**Dosyalar:** Değiştir `docs/smoke-test.md`, `docs/superpowers/specs/2026-11-19-object-dialogs-remaining-design.md`, `docs/testing.md`.

- [ ] **Adım 1:** Tam Docker matrisi `powershell -NoProfile -File scripts/test-matrix.ps1 -Versions 10,11,12,13,14,15,16,17,18 -SkipPerf -PortBase 55600` — yeşil; atlanan test yok.
- [ ] **Adım 2: `docs/smoke-test.md`** — "Nesne diyalogları: FDW / Server / User Mapping / Foreign Table arka ucu (Plan 39a)" bölümü (GUI maddeleri Plan 40'ta `[—]`); bilinen sınırlar: yalnız `password` anahtarı gizli düzenlenir (`sslpassword` vb. salt okunur), parola sunucuya düz metin gider (log_statement / pg_stat_statements uyarısı), foreign table kolon yorumları modellenmez, kolon sırası değiştirilemez, server/FDW/rol değişimi yeniden oluşturma ister, yetkiler (USAGE) Plan 20 matrisinde yok.
- [ ] **Adım 3: Spec** — durum satırı "Plan 34–38 ve 39a uygulandı; Plan 39b ve 40 kalan"; **§14 Plan 39a sözleşme notları (Plan 40 için)**:
  - **14.1 Model ve salt okunurluk:** dört tanımın camelCase alanları; `GenericOption {name, value, original}` ve "fark ada göre, sıra değişiklik değildir"; `editable`/`unsupported` zorunlu (serde varsayılanı yok); `password` niyeti (`keep|set|clear`, varsayılan `keep`) ve salt okunur `passwordSet`; `ProcRef {schema, name}`; `unsupported` gerekçe biçimleri (Karar 11–12) ve R5.
  - **14.2 Alan yolları:** `name`, `owner`, `comment`, `fdw`, `serverType`, `version`, `server`, `role`, `password`, `handler.schema|name`, `validator.schema|name`, `options[i].name|value`, `columns`, `columns[j].name|typeName|default|collation|original`, `columns[j].options[i].name|value`, `cascade`, `object`, `old.*`; ileti metinleri (Karar 3, 5, 9–11).
  - **14.3 Kurallar:** ifade sırası (her türde `OWNER TO` en sonda; gizli ifade RENAME'den sonra yeni adla), risk (Destructive: HANDLER/VALIDATOR, CASCADE'siz drop; DataLoss: FDW/Server/Foreign Table CASCADE; User Mapping CASCADE alan hatası), notlar ve uyarılar (`SECRET_NOTE`, `SECRET_PLAINTEXT_WARNING`), boş plan kuralı, `identity_changed` ve `created`.
  - **14.4 Gizli değer sözleşmesi:** değer yalnız `ApplyOptions.password` ile gönderilir (tek plan = en çok bir gizli değer); gizli ifadeler `Statement.redacted = true` taşır → **"Query Tool'da aç" planda herhangi bir `redacted` ifade varsa kapalıdır** (Plan 15 kuralı ifade düzeyindedir, ayrı plan bayrağı yoktur); designer-controller'ın parola istemi bugün `kind === "role" && password === "set"` koşuluna bağlıdır → Plan 40 bunu `foreign_server`/`user_mapping` `password === "set"` için genişletmelidir; eksik değer `role_password_missing` koduyla (`SECRET_MISSING` iletisi), gizli ifade hatası sabit `SECRET_FAILURE_MESSAGE` iletisiyle ve kural ipucuyla döner (PG ayrıntısı gösterilmez).
  - **14.5 `defaults` ve hedefler:** `CreateContext.parentOid` (TS'de isteğe bağlı) yalnız `fservers`/`umaps` oluşturmada; hedef ve `refreshNodeId` tablosu (Karar 13); foreign table kolon düğümü `focus`.
  - **14.6 Açılır listeler:** `fdw_handlers`, `fdw_validators` (value = ad, detail = şema → `ProcRef`), `foreign_servers` (value = server, detail = FDW), roller/şemalar mevcut.
  - **14.7 İpuçları:** Task 6'da sabitlenen gerçek SQLSTATE'lerle Karar 15 tablosu.
  - **14.8 Test ve bütçe notu:** Docker testleri (`fdw_roundtrip.rs`, `manager.rs`, `logging.rs`); matris `-PortBase` (bu makinede 55600) ve `wal_level=logical`; ana paket **126,132 B**, başlangıç **153,805 B** (değişmedi); Plan 40'ın `ddl-kinds.ts`/menü kancası **adı konmuş telafi** ister.
- [ ] **Adım 4: Bütünleşik doğrulama.** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm run test`, `npm run typecheck`, `npm run build`, `npm run bundle:check` (ana **126,132 B**, başlangıç **153,805 B**).
- [ ] **Adım 5: Kapanış greps:** `rg "tracing::" crates/pgt-ddl/src/build/{fdw,foreign_server,user_mapping,foreign_table,options}.rs` boş; `rg "expose\(\)" crates/pgt-ddl/src` yalnız `secret.rs` ve `build/role.rs`'te; `rg "pgt_gizli_parola_7f3" crates/pgt-ddl/src/build/snapshots` boş.
- [ ] **Adım 6: Commit** (`docs(ddl): Plan 39a sözleşme notları, smoke ve bütünleşik doğrulama`).

---

## Kapanış kontrolü (Plan 39a bitişi)

- Dört tür için create/alter/drop/load PG 10–18'de yeşil; sabit nokta her türde; eklentiye ait FDW ve yetkisiz mapping salt okunur.
- Gizli parola: önizleme/hash/günlük/hata yükü/anlık görüntü değersiz; loopback `SELECT` somutlaştırılan parolanın doğru gittiğini kanıtladı; gizli ifade hatası sabit iletiyle.
- Matris betiği `-PortBase` ile depodan çalışıyor; `wal_level=logical` açık.
- Ana paket **126,132 B**, başlangıç **153,805 B** (değişmedi).
- Elle kontrol maddeleri Plan 40'tadır; `main`'e yerel birleştirme **yalnızca kullanıcı onayıyla**.

## Plan 39b kapsam notu (Publication ve Subscription arka ucu)

Plan 39a `main`'e birleştikten sonra ayrı dalda (`feat/pub-sub-ddl-backend`) yazılır ve uygulanır; aşağıdaki kararlar o planın girdisidir (spec §4.2–§4.3, §13 sürüm sütunları ve okuma izinleri bağlayıcıdır). Tahmini 6 görev: (1) model + hedefler (`pubs`/`pub:O`/`subs`/`sub:O`; `other_nodes_are_empty`'den çıkarılır) + `PlanRequest::Drop.keepSlot` + tembel derleme uyumu, (2) Publication üreticisi, (3) Subscription üreticisi + `secret_forms` Subscription kolu, (4) yükleyiciler + Docker (ikinci veritabanı; slot varyantı `wal_level=logical` çalışma anında `SHOW wal_level` ile denetlenir), (5) yönetici entegrasyonu + gizlilik, (6) belgeler (§15 sözleşme notları) ve bütünleşik doğrulama.

- **`PublicationDef`:** `name`, `owner`, `all_tables` (yalnız create; alter'da değişim alan hatası `allTables`; `all_tables` iken `tables`/`schemas` boş olmalı), `tables: Vec<PublicationTable { schema, name, columns: Option<Vec<String>>, #[serde(rename = "where")] row_filter: Option<String> }>`, `schemas: Vec<String>`, `publish: PublishOps { insert, update, delete, truncate }`, `via_partition_root: bool`, `publish_generated_columns: Option<PublishGeneratedColumns>` (`none|stored`; yükleyici PG 18+'da `Some`, altında `None`), `comment`, `editable`, `unsupported`.
- **Publication sürüm kapıları (alan hatası, yol `tables[i].columns`, `tables[i].where`, `schemas`, `publish.truncate`, `viaPartitionRoot`, `publishGeneratedColumns`):** PG 10–14 kolon listesi, `WHERE` ve `TABLES IN SCHEMA` yok; PG 10 `truncate = true` yok; PG < 13 `via_partition_root = true` yok; PG < 18 `publish_generated_columns = Some(_)` yok. `defaults` sürüm varsayılanlarını doldurur (PG 10'da `truncate = false`, diğerlerinde `true`).
- **Publication ifadeleri:** create `CREATE PUBLICATION <q> [FOR ALL TABLES | FOR TABLE …]` (PG < 15 `FOR TABLE a, b`; PG ≥ 15 her öğe `TABLE <q> [(kolonlar)] [WHERE (<ifade>\n)]` / `TABLES IN SCHEMA <q>`) `[WITH (publish = '…', publish_via_partition_root = true, publish_generated_columns = stored)]` (yalnız sürüm varsayılanından farklı olanlar), `COMMENT ON PUBLICATION`, `OWNER TO` (en sonda). Alter: `RENAME`; tablo başına `ALTER PUBLICATION … DROP TABLE <q>` (Destructive) ve `ADD TABLE <q> […]` (Safe); kolon listesi/`WHERE` değişimi aynı transaction'da DROP + ADD (Safe + not, spec); `ADD/DROP TABLES IN SCHEMA` (ekleme Safe, çıkarma Destructive); `SET (…)` yalnız değişen parametreler — **bir `publish` işlemi kapatılıyorsa Destructive** (not "Abonelere bu işlem türü artık gönderilmez."), aksi Safe; `COMMENT`; `OWNER TO`. Drop Destructive; `cascade` alan hatası. Tablo/kolon karşılaştırması küme; `WHERE` yükleyicinin `pg_get_expr(prqual, prrelid)` metnine göre. **`WHERE` serbest SQL kapısından geçer** (`check_free_sql("tables[i].where")` + `wrap` + nihai `composed_is_clean`). İpucu: `42501` + `FOR ALL TABLES` → süper kullanıcı.
- **`SubscriptionDef`:** `name`, `owner`, `connection: PasswordChange` (niyet; create'te `set` zorunlu, `clear` her zaman alan hatası), salt okunur `connection_masked: Option<String>` ve `password_set: Option<bool>` (`None` = `subconninfo` okunamadı; `pgt_catalog::mask`'e eklenecek `conninfo_mask_state(&str) -> (String, Option<bool>)` ile, belirsiz dizge tümüyle `********` ve `None`), `publications: Vec<String>`, `enabled`, `slot_name: Option<String>`, `no_slot: bool`, yalnız create: `create_slot`, `copy_data`, `connect` (alter'da yok sayılır; yükleyici `true` yazar), `synchronous_commit` (`off|local|remote_write|remote_apply|on`), `binary` (14+), `streaming` (`off|on` 14+, `parallel` 16+; PG 18 varsayılanı `parallel`), `two_phase` (15+, yalnız create; alter'da değişim alan hatası), `disable_on_error` (15+), `origin` (`any|none`, 16+), `password_required`/`run_as_owner` (16+), `failover` (17+), `comment`, `editable`, `unsupported`, eylem niyeti `#[serde(default)] refresh_publication: Option<RefreshPublication { copy_data: bool }>` (yükleyici `None`).
- **Subscription sürüm kapısı ilkesi:** alanlar düz değerdir; yükleyici desteklemeyen sürümde PG varsayılanını yazar; üretici yalnız **sürüm varsayılanından farklı** değeri `WITH (…)`/`SET (…)`'e yazar; desteklemeyen sürümde varsayılandan farklı değer → o alanın yolunda sürüm hatası.
- **Subscription ifadeleri:** create `CREATE SUBSCRIPTION <q> CONNECTION ******** PUBLICATION <q>, … WITH (…)` — **tek gizli ifade** (önizlemede **tüm dizge** maskeli; `secret_forms` bu create metnini `SecretSql` ile yeniden kurar), `create_slot = true` → `stmt_nt` (sonraki COMMENT/OWNER kısmi uygulama kuralıyla), `connect = false` → `create_slot`/`copy_data`/`enabled` false olmalı (alan hatası), `no_slot` → `slot_name = NONE` (`enabled = false` ve `create_slot = false` ister). Alter sırası: `RENAME`; `ALTER SUBSCRIPTION <yeni> CONNECTION ********` (gizli, Safe); `DISABLE` (Destructive, not "Çoğaltma durur."); `SET PUBLICATION … WITH (refresh = false)` — **PG 10'da `SKIP REFRESH`** (Destructive); `SET (…)` (Safe; slot değişimi ve `failover` değişimi devre dışı abonelik ister → alan hatası); `ENABLE` (Safe); `REFRESH PUBLICATION WITH (copy_data = …)` (`refresh_publication` dolu ise; `stmt_nt`, Destructive, etkin abonelik ister); `COMMENT`; `OWNER TO`. Drop: slot bağlıysa (`no_slot = false`) `stmt_nt`, Destructive (not "Uzak replikasyon slotu da silinir."); `PlanRequest::Drop.keepSlot = true` (TS'de isteğe bağlı; yalnız Subscription, aksi `keepSlot` alan hatası) → aynı transaction'da `DISABLE` (etkinse), `SET (slot_name = NONE)`, `DROP SUBSCRIPTION` (not "Uzak slot silinmez; yayıncıda pg_drop_replication_slot ile elle silin."; transaction içi davranış Docker'da doğrulanır, PG reddederse üç ifade `stmt_nt` olur); `cascade` alan hatası. Gizli değer üst sınırı bağlantı için 8192 bayt.
- **Subscription okuma:** Plan 38 `load_subscription` kalıbı: okunabilir sütun kümesi (`subscription_columns.sql`), önce oid süzgeci, `42501`'de `pg_stat_subscription` ad eşlemesi (yinelenen ad → `NotFound`), `subdbid` = bağlı veritabanı; zorunlu sütun okunamıyorsa `Invalid("Aboneliği görüntülemek için yetki gerekir.")`; `subconninfo` okunamıyorsa salt okunur **değil**, yalnız `connection_masked = None` (`keep` ile düzenlenebilir). Ham `subconninfo` yalnız satır okunur okunmaz maskelenir. Subscription `load_in`'de desteklenmez (`42501` yedeği transaction'ı bozabilir; `Invalid`).
- **Docker:** yayıncı ikinci test veritabanında (publication + tablo); transaction içi varyant `connect = false, create_slot = false, slot_name = NONE` (bağlantıda işaret `pgt_gizli_parola_7f3`); slot varyantı (`SHOW wal_level = logical` değilse atlanır, çıktıda not): slot yayıncıda `pg_create_logical_replication_slot` ile **önceden** açılır, abonelik `create_slot = false, slot_name = '<slot>'`, gerçek parolayla oluşturulur (aynı kümede `create_slot = true` CREATE SUBSCRIPTION PG belgesine göre askıda kalır → bu yol yalnız birim düzeyinde `stmt_nt` olarak sınanır), ardından `REFRESH PUBLICATION` (`stmt_nt`) ve slotlu `DROP` (`stmt_nt`, slot silinir) ile "Slotu bırakarak sil" akışı.
- **İpuçları (gerçek kodlar Docker'da):** `42501` + `CREATE SUBSCRIPTION` → "Abonelik oluşturmak süper kullanıcı (PG 16+: pg_create_subscription üyeliği) ister."; bağlantı hatası (`08xxx`) + `DROP SUBSCRIPTION` → "Yayıncıya bağlanılamadı; 'Slotu bırakarak sil' seçeneğini kullanın (uzak slotu elle silmeniz gerekir)."; `55000` + `REFRESH PUBLICATION` → "REFRESH PUBLICATION etkin abonelik ister.".

## Öz inceleme (plan yazımı sonrası)

- **Spec kapsamı (39a payı):** §1 gizli değerler (Karar 5–7 → T3/T4/T5/T7), genel `OPTIONS` (Karar 2–4 → T3), salt okunur ve eklentiye ait (Karar 11–12 → T6/T7), sürüm kapısı ilkesi (39a türlerinde sürüm farkı yalnız yükleyicide: üretilmiş kolon PG 12+, foreign bölüm PG 11+); §4.2 FDW/Server/User Mapping/Foreign Table alanları (T2), ifadeleri (T4/T5), açılır listeler (T6); §4.3 risk (T4/T5); §6 güvenlik ve günlük (Global Constraints, T7 `logging.rs`); §7 test (FDW `postgres_fdw` + kendi loopback server'ımız, parolanın yükte dönmediği → T6; insta gizlilik → T4/T5; matris betiği genişletmesi → T1); §13 kimlikler (T2), maskeleme kuralının yeniden kullanımı (`is_secret_key` → T3, yükleyicide SQL düzeyinde ayıklama → T6), mapping okuma izni (T6). Publication/Subscription → Plan 39b kapsam notu.
- **Bilinçli kararlar:** gizli ifade create'te ayrı `ALTER … OPTIONS (ADD password ********)` (somutlaştırma biçimi küçük ve belirlenimci; Subscription'da CREATE'in kendisi gizli ifadedir, 39b); kod `role_password_missing` yeniden kullanılır (ön yüz ve ana paket değişmez); gizli ifade hatasında PG iletisi her zaman gizlenir (bağlantı/seçenek parçası yankısı riski); yalnız `password` anahtarı düzenlenir, diğer `*password` anahtarları salt okunur; Foreign Table CASCADE DataLoss (ana spec kuralı); kolon yorumları modellenmez, kolon sırası sabittir; `CreateContext.parentOid` genel bağlam alanı (yeni istek türü yerine).
- **Yer tutucu taraması:** Task 2'deki geçici `Invalid` kolları Task 4–7'de kalkar (açıkça belirtilmiş ara durum). İpucu SQLSTATE'leri (`HV00D`, `2BP01`, `42501`) Task 6'da Docker'da sabitlenir; gözlenen kod farklıysa gerçek kod yazılır (tahmin yok). Task 3'teki materializer testi biçim listesini doğrudan verir; gerçek biçimler Task 4–5'te `secret_forms`'a bağlanır ve Task 7'de uçtan uca sınanır.
- **Tip tutarlılığı:** `GenericOption` (T2) → `options.rs` (T3) → dört üretici (T4/T5) → yükleyiciler (T6, `original = Some(name)`); `PasswordChange` + `password_set` (T2) → `password_forms` (T4/T5) → `secret_forms` (T4/T5) → `materialize_for` (T3) → uçtan uca (T7); `SecretSql`/`SecretStatement`/`ExecSql::Secret` (T3) → `apply.rs` (T3); `CreateContext.parent_oid` (T2) → hedefler (T2) → `defaults` (T7); `ProcRef` (T2) → FDW üreticisi (T4) → yükleyici (T6) → `fdw_handlers`/`fdw_validators` (T6); `-PortBase` (T1) → tüm matris komutları (T6–T8).
