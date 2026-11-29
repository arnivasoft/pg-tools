# pg-tools — Bağımlılıklar / Bağımlı Nesneler Sekmeleri Tasarımı

- **Tarih:** 2026-11-29
- **Durum:** Tasarım (kullanıcı onayı bekliyor). Planlar: **Plan 41** (arka uç), **Plan 42** (ön yüz).
- **Kapsam:**
  - Inspector'a **"Bağımlılıklar"** (seçili nesnenin dayandığı nesneler) ve **"Bağımlı nesneler"** (seçili nesneye dayanan nesneler) sekmeleri. Bunlar pgAdmin'deki "Dependencies" / "Dependents" sekmelerinin karşılığıdır.
  - "Bağımlı nesneler" sekmesinde **"CASCADE etkisini göster"** seçeneği. Zinciri özyinelemeli izler, `DROP … CASCADE`'in sileceği nesneleri derinlikle listeler.
  - Satıra çift tıklayınca (ya da Enter) nesne **ağaçta gösterilir**. Bu, nesne aramasıyla aynı yoldur.
- **Kullanıcı kararları (2026-11-29):**
  - İki ayrı sekme.
  - Bağımlı nesnelerde derinlik: doğrudan ve isteğe bağlı CASCADE etkisi.
  - Çift tık ağaçta gösterir.
- **Bağlayıcı proje kuralları:**
  - Ana paket tavanları **yükseltilmez**. Ana pakete gelen her bayt, yalnız tembel parçaların kullandığı kodun ana paketten çıkarılmasıyla telafi edilir. Telafi yetmezse durulup sorulur.
  - Nesne adları kullanıcı verisidir. `tracing`'e yalnız sayılar ve süre gider; ad, kimlik metni ya da SQL gitmez.
  - Yeni dış bağımlılık yoktur.

---

## 1. Mevcut altyapı (yeniden kullanılır)

- **Düğüm kimliği:** `crates/pgt-catalog/src/node.rs`. `NodeId::parse` ve `Seg` son parçası nesneyi belirler. `Seg::oid()` OID'i verir. `Column(attnum)` OID taşımaz; üst tablosunun OID'i ve `attnum` kullanılır.
- **Katalog sorgusu:** `crates/pgt-catalog/src/db.rs`'deki `query` / `p!` ve `kinds/engine.rs`'deki `target(level, db)` (sunucu kapsamlı mı veritabanı kapsamlı mı).
- **Ağaç yolu üretimi:** `crates/pgt-catalog/src/search.rs` `to_hit(server, db, &RawHit, &chains)`.
  - `SearchHit { id, path, kind, … }` üretir. Bölüm zincirleri (`load_chains`) dahil, ağaçtaki her türün yolunu bilen tek yer burasıdır.
  - Bağımlılık satırları bu fonksiyonla düğüme bağlanır. Yol kuralı ikinci kez yazılmaz.
- **Ağaçta gösterme:** `src/features/search/search-reveal.ts` `revealNode(ctl, state, serverId, path, id)` (Plan 33b telafi A). Süzgeci temizler, sırayla açar, eksik düğümde durup bildirim verir, eskimiş listeyi bir kez yeniler.
- **Inspector:** `src/features/inspector/Inspector.tsx`.
  - Sekmeler `TabStrip` ile kurulur. DDL sekmesi `lazy(() => import("./DdlView"))` ile yüklenir ve kaynağı yalnız sekme açıkken ister.
  - `inspectorRevision()` uygulama sonrasında yenilemeyi tetikler.

## 2. Kararlar

### 2.1 Hangi düğümlerde

| Düğüm | Nesne kimliği | Kaynak |
|---|---|---|
| Şema, tablo, bölüm, view, MV, fonksiyon, procedure, trigger fonksiyonu, sequence, type, domain, index, constraint, trigger, policy, extension, foreign table, FDW, foreign server, user mapping, publication, subscription | `(classid, objid, 0)` | `pg_depend` |
| Kolon | `('pg_class', tablo OID, attnum)` | `pg_depend` (`objsubid` / `refobjsubid`) |
| Veritabanı, rol, tablespace (paylaşılan nesneler) | `(classid, objid, 0)` | `pg_shdepend` (§2.4) |
| Sunucu, grup, koleksiyon düğümleri | — | Sekmeler gösterilmez |

- **Classid eşlemesi** `Seg` türünden sabit tabloyla yapılır, katalogdan sorulmaz:
  - `pg_namespace`: şema
  - `pg_class`: tablo, view, MV, sequence, index, foreign table, kolon
  - `pg_proc`: fonksiyon, procedure, trigger fonksiyonu
  - `pg_type`: type, domain
  - `pg_constraint`, `pg_trigger`, `pg_policy`, `pg_extension`
  - `pg_foreign_data_wrapper`, `pg_foreign_server`, `pg_user_mapping`
  - `pg_publication`, `pg_subscription`
  - `pg_database`, `pg_authid`, `pg_tablespace`

  `'<katalog>'::regclass` biçimi SQL'de sabittir. Değer parametre değildir; kullanıcı girdisi değildir.
- **Subscription:** veritabanı kapsamlıdır ama `pg_subscription` paylaşılan bir katalogdur. Bağımlılıkları `pg_shdepend` (sahip) ve `pg_depend` birleşimidir.

### 2.2 Satır biçimi

```rust
pub struct DepRow {
    pub type_label: String,     // pg_identify_object(...).type, ör. "table", "function", "table column"
    pub identity: String,       // pg_identify_object(...).identity, ör. "public.orders.customer_id"
    pub schema: Option<String>, // pg_identify_object(...).schema
    pub deptype: DepType,       // Normal | Auto | Internal | Extension | AutoExtension | PartitionPri | PartitionSec | Owner | Acl | Policy | Tablespace | InitAcl | Other
    pub depth: u16,             // 1 = doğrudan; CASCADE görünümünde zincir derinliği
    pub hit: Option<SearchHit>, // ağaçta gösterilebiliyorsa düğüm kimliği + yol; yoksa None
    pub other_db: Option<String>, // §2.4: başka veritabanındaki paylaşılan bağımlılık özeti (veritabanı adı)
    pub count: Option<u32>,     // other_db satırında nesne sayısı
}
pub struct DepResult { pub rows: Vec<DepRow>, pub truncated: bool, pub hidden_internal: u32 }
```

- **Tür ve ad:** `pg_identify_object(classid, objid, objsubid)` (PG 9.3+, desteklenen her sürümde var) kullanılır.
  - Tür metni İngilizcedir. Bu, "PostgreSQL nesne terimleri İngilizce" kuralına uyar. Ön yüz bilinen türleri `kindLabel` ile eşler, bilinmeyeni olduğu gibi gösterir.
  - `identity` tam nitelenmiş ve tırnaklanmış addır. Kopyalanan metin budur.
- **Bağımlılık türü etiketleri** (ön yüz):

  | Kod | Etiket |
  |---|---|
  | `n` | Normal |
  | `a` | Otomatik |
  | `i` | İç |
  | `e` | Eklenti |
  | `x` | Otomatik (eklenti) |
  | `P` | Bölüm (birincil) |
  | `S` | Bölüm (ikincil) |
  | `o` | Sahip |
  | `a` (shdepend) | Yetki |
  | `r` | Politika rolü |
  | `t` | Tablespace |
  | `i` (shdepend) | İlk yetki (PG 14+) |

  Bilinmeyen kod `Other` olur ve ham kodu gösterir. Yeni PG sürümü yeni kod ekleyince çökme olmaz.
- **`p` (pin) satırları:** PG ≤ 14'te sistem nesnelerinin `pg_depend`'de `p` satırı vardır, PG 15+'ta yoktur. Bu satırlar hiç döndürülmez.

### 2.3 Sorgular

- **Bağımlılıklar (dayandıkları):**

  ```sql
  SELECT refclassid, refobjid, refobjsubid, deptype
  FROM pg_depend
  WHERE classid = $1 AND objid = $2 AND objsubid = $3 AND deptype <> 'p'
  ```

  Kolon düğümünde `objsubid = attnum`. Tablo düğümünde `objsubid = 0`. Tablonun kolonlarının bağımlılıkları da istenirse `objsubid` süzgeci kalkar; bu ilk sürümde yoktur (§5).
- **Bağımlı nesneler (doğrudan):**

  ```sql
  SELECT classid, objid, objsubid, deptype
  FROM pg_depend
  WHERE refclassid = $1 AND refobjid = $2 AND ($3 = 0 OR refobjsubid = $3) AND deptype <> 'p'
  ```

  Tablo düğümünde (`$3 = 0`) kolonlara dayanan nesneler de gelir. Bir view tabloya değil, kolonlarına dayanır; bu yüzden bu satırlar gereklidir.
- **CASCADE etkisi (özyinelemeli):**

  ```sql
  WITH RECURSIVE r(classid, objid, objsubid, deptype, depth, seen) AS (
    -- başlangıç: doğrudan bağımlılar (yukarıdaki süzgeç), depth 1, seen = ARRAY[(classid, objid)]
    UNION ALL
    SELECT d.classid, d.objid, d.objsubid, d.deptype, r.depth + 1, r.seen || (d.classid, d.objid)
    FROM r JOIN pg_depend d ON d.refclassid = r.classid AND d.refobjid = r.objid
    WHERE d.deptype <> 'p' AND NOT (d.classid, d.objid) = ANY (r.seen) AND r.depth < 32
  )
  SELECT DISTINCT ON (classid, objid, objsubid) … ORDER BY classid, objid, objsubid, depth
  ```

  Nesne başına en kısa derinlik tutulur. Sınırlar:
  - **Döngü koruması:** `seen` dizisi.
  - **Derinlik:** en çok 32.
  - **Satır:** dış sorguda `LIMIT 1001`. 1000'i aşarsa `truncated = true` döner ve ilk 1000 satır gösterilir.
  - **Zaman aşımı:** sorgu `SET LOCAL statement_timeout = '10s'` içinde koşar. Aşılırsa "CASCADE etkisi 10 sn'de hesaplanamadı; nesnenin çok fazla bağımlısı var." iletisi gösterilir.
- **Yaklaşıklık uyarısı:** CASCADE listesi `pg_depend`'den hesaplanan bir **tahmindir**. Arayüz şu notu sabit gösterir: "Yaklaşık liste. PostgreSQL'in kesin sonucu için DROP'u bir transaction içinde deneyip geri alın."
  - Örnek fark: iç (`i`) bağımlılıklarda PG sahibi de siler. Kolon bağımlılığı tüm tabloyu değil, yalnız kolonu düşürür.
  - Kolon düzeyindeki bağımlılar (`objsubid > 0`, ör. kolon default'u) listelenir. Zinciri yalnız `objsubid = 0` nesnelerden ilerler.
- **Tür ve ad çözümü:** tek dış `SELECT` içinde `pg_identify_object(…)` yapılır. Ağaç yolu için gereken alanlar aynı sorguda hesaplanır (§2.5). Satır başına ek gidiş-dönüş yoktur.
- **Sıralama:** doğrudan görünümde `type_label, identity`. CASCADE görünümünde `depth, type_label, identity`.

### 2.4 Paylaşılan bağımlılıklar (veritabanı, rol, tablespace)

- **Rol ve tablespace:** `pg_shdepend WHERE refclassid = $1 AND refobjid = $2`.
  - `dbid` bağlı veritabanının OID'i olan satırlar (bakım veritabanı, ya da düğümün yolunda veritabanı varsa o) tam satır olarak çözülür. Bunlarda `pg_identify_object` çalışır.
  - `dbid = 0` satırları da tam çözülür. Bunlar paylaşılan nesnelerdir, ör. bir veritabanının sahibi.
  - Başka veritabanlarındaki satırlar her veritabanı için **tek özet satıra** indirilir: `other_db = datname`, `count = N`, `hit = None`. Etiketi "`<veritabanı>` veritabanında N nesne" olur. O veritabanına bağlanmak gerekmez.
- **Veritabanı:**
  - "Bağımlılıklar" sekmesi `pg_shdepend WHERE classid = 'pg_database' AND objid = $2` sorgusunu kullanır (sahip rol, tablespace).
  - "Bağımlı nesneler" sekmesi bu veritabanının içindeki nesneleri listelemez; sayısı belirsiz ve gereksizdir. Yerine sabit bir bilgi satırı gösterilir: "Veritabanı silinince içindeki tüm nesneler silinir." CASCADE seçeneği gösterilmez.
- **Rol görünümünde** "Bağımlılıklar" sekmesi rolün üyesi olduğu rolleri **göstermez**. Üyelik `pg_auth_members` ile tutulur, bağımlılık değildir. "Bilgi: rol üyelikleri Özellikler sekmesindedir." notu gösterilir.

### 2.5 Ağaçta gösterme (düğüm kimliği)

- Her satır için `RawHit` alanları (`kind`, `oid`, `attnum`, `schema_oid`, `rel_oid`, `rel_kind`, `owner`) SQL'de `classid`'e göre `CASE` ile hesaplanır. Ardından `search::to_hit` çağrılır.
  - **Eşleme:** `pg_class` + `relkind` → table/partition/view/matview/sequence/index/foreign table. `pg_proc` + `prokind`/`prorettype` → function/procedure/triggerFunction. `pg_type` + `typtype` → type/domain. Diğer kataloglar doğrudan eşlenir.
  - **Tablo alt nesneleri** (kolon, index, constraint, trigger, policy): `rel_oid` ve `rel_kind` üst ilişkiden gelir.
  - **Bölümler:** `load_chains` ile kök zinciri yüklenir. Arama ile aynıdır.
- **Ağaçta olmayan nesneler `hit = None` olur.** Ön yüzde soluk gösterilir ve çift tıklanamaz. Bunlar:
  - `SearchKind` dışında kalan türler: cast, operatör, dil, collation, rewrite rule, default değer (`pg_attrdef`), aggregate, FTS nesneleri, publication-relation (`pg_publication_rel`), statistics, event trigger, transform, access method, opclass/opfamily ve user mapping.
  - Kimlik sequence'ı ve iç trigger: arama ile aynı süzgeçler; ağaçta bulunmazlar.
- **Rewrite rule ve default değer satırları:**
  - Bir view'ın tabloya bağımlılığı, PG'de view'ın `_RETURN` kuralı (`pg_rewrite`) üzerinden kaydedilir.
  - Kullanıcı satırda kural yerine **view'ı** görmek ister. Bu yüzden `pg_rewrite` satırı `ev_class` ilişkisine, `pg_attrdef` satırı `adrelid`/`adnum` kolonuna çevrilir. Tür ve ad da buna göre değişir.
  - Bu, pgAdmin'in davranışıdır.
  - `_RETURN` dışındaki kurallar (kullanıcı `CREATE RULE`) çevrilmez, kural olarak listelenir.
- **Sistem nesneleri:** Explorer'da "sistem nesnelerini göster" kapalıyken ağaçta görünmezler. Satır yine listelenir, `hit` yine dolu olur. Gitme denemesi `revealNode`'un mevcut "Nesne ağaçta bulunamadı" bildirimine düşer.

### 2.6 İç bağımlılıkların gizlenmesi

- Tablonun satır tipi (`pg_type`, `typrelid`), dizi tipi, TOAST tablosu ve kimlik/serial sequence'ının iç (`i`) ya da otomatik (`a`) bağları gürültüdür. pgAdmin de bunları göstermez.
- **Varsayılan:** `deptype = 'i'` satırları gizlenir ve sayıları `hidden_internal` alanında döner. Sekme üstünde "N iç bağımlılık gizli · Göster" bağlantısı vardır. Seçim sekme başına ve oturum boyunca modül düzeyinde hatırlanır (`localStorage` yok).
- **Bir istisna:** bir constraint'in index'i (`pg_class` index → `pg_constraint`, `i`) ve bölümün üst tabloya bağı (`P`/`S`) her zaman gösterilir. Bunlar kullanıcının aradığı bilgidir.
- CASCADE görünümünde iç satırlar da zincire katılır, çünkü PG onları da siler. Gizleme yalnız gösterimi etkiler.

### 2.7 IPC

- `object_dependencies(id: String, internal: bool) -> DepResult`
- `object_dependents(id: String, internal: bool, cascade: bool) -> DepResult`
- `id` Inspector'ın düğüm kimliği metnidir (`get_properties` ile aynı).
- **Hatalar:**
  - Desteklenmeyen düğüm (§2.1'de sekmesi olmayan) `invalid` döner. Ön yüz o düğümlerde sekmeyi göstermediği için bu bir programlama hatasıdır.
  - Nesne bu arada silinmişse `NotFound` döner. Inspector'ın mevcut `guarded`/`nodeGone` yolu işler.
  - Bağlantı yoksa `not_connected` döner. Inspector bu durumu zaten işler.
- Kilitli (salt okunur) sunucuda çalışır, yalnız katalog okur. `SET LOCAL` için okuma transaction'ı kullanılır.
- İptal yoktur. Ön yüz yeni seçimde eski yanıtı `forNode` ile zaten yok sayar.

### 2.8 Ön yüz

- **Sekmeler:** Inspector'da `Özellikler · DDL · Bağımlılıklar · Bağımlı nesneler`.
  - §2.1'de sekmesi olmayan düğümde son iki sekme gizlenir. Seçili sekme gizlenirse "Özellikler"e dönülür.
  - Görünürlük `node.kind` üzerinden saf bir yardımcıyla belirlenir (`deps-kinds.ts`, ana pakette ama küçük).
- **Görünüm (tembel):** `src/features/inspector/DepsView.tsx`, `lazy(() => import("./DepsView"))`.
  - Kaynağı kendisi ister: `nodeId`, `revision`, `mode: "dependencies" | "dependents"`. Komut sarmalayıcısı tembel `deps-commands.ts`'tedir. Böylece Inspector ana paketine yalnız iki sekme etiketi ve `lazy` kancası eklenir.
  - **Tablo düzeni:** sütunlar Tür, Ad, Bağımlılık türü; CASCADE açıkken bunlara ek olarak Derinlik.
  - **Satır seçimi ve klavye:** satır seçilebilir. ↓/↑ ile gezilir. Enter ve çift tık ağaçta gösterir. Ctrl+C seçili satırın `identity` metnini kopyalar.
  - Ağaçta gösterilemeyen satırlar soluk gösterilir; `title` "Bu nesne ağaçta gösterilmez." olur.
  - **Üst şerit:**
    - satır sayısı
    - "N iç bağımlılık gizli · Göster/Gizle"
    - yalnız "Bağımlı nesneler"de, veritabanı düğümü dışında: "CASCADE etkisini göster" onay kutusu
    - CASCADE açıkken yaklaşıklık notu (§2.3)
    - `truncated` ise "İlk 1000 nesne gösteriliyor."
  - **Durumlar:** "Yükleniyor…", "Bağımlılık yok." / "Bağımlı nesne yok.", hata metni (`ErrorView` ile aynı biçim).
  - **Sanal liste:** gerekmez (≤ 1000 satır, düz tablo).
- **Ağaçta gösterme:** satırın `hit`'i `revealNode(ctl, state, serverId, hit.path, hit.id)`'ye verilir. Sunucu kimliği seçili düğümünkidir.
  - **Rolldown kuralı:** `search-reveal.ts` arama diyaloğunun tembel parçasına aittir. `DepsView` onu doğrudan içe aktarırsa ortak bir parça oluşabilir ve `__vite__mapDeps` sayısı (44) değişebilir.
  - Plan bunu **ölçer**. Ortak parça bütçeyi bozarsa `revealNode`, parite testiyle `src/features/inspector/deps-reveal.ts`'e kopyalanır (`csv-visible.ts` emsali).
  - `ExplorerController` ve explorer durumu `DepsView`'a Inspector'dan prop olarak geçer. `Inspector` zaten `explorer` alır.
- **Yenileme:** `inspectorRevision()` değişince görünür sekme yeniden yükler (DDL ile aynı). Gizli sekme istek atmaz.
- **Metinler:** `src/features/inspector/strings-deps.ts` (tembel). Yalnız iki sekme etiketi ana `t.inspector` nesnesine eklenir.

## 3. Test

- **Rust birim:**
  - `Seg` → classid eşleme tablosu (her `Seg` varyantı, `Coll`/sunucu için `None`).
  - `deptype` kod → `DepType` (bilinmeyen kod → `Other`).
  - Satır kırpma (`cap`, 1000/1001).
  - `pg_shdepend` özetinin veritabanına göre gruplanması.
  - İç satır gizleme ve istisnaları.
- **Rust entegrasyon (Docker PG 10–18, `scripts/test-matrix.ps1`).** Fikstür:
  - tablo → view (kolon bağımlılığı, `_RETURN` çevirisi) → view üstünde view (CASCADE derinlik 2)
  - FK ile iki tablo
  - serial/identity kolon (iç sequence gizli, `hidden_internal` > 0)
  - kolon default'unda fonksiyon (`pg_attrdef` → kolon çevirisi)
  - trigger fonksiyonu ← trigger
  - domain ← kolon
  - enum type ← kolon
  - index ← constraint (istisna, gösterilir)
  - bölümlü tablo ← bölüm (`P`/`S`)
  - extension üyesi (`e`)
  - policy rolü (`pg_shdepend` `r`)
  - başka veritabanında nesnesi olan rol (özet satır)
  - tablespace'te tablo
  - döngü: iki view'ın birbirine dolaylı bağı mümkün değil, bunun yerine karşılıklı FK
  - 1001 bağımlı nesne (kırpma) birim testte kalır

  Her `hit` için `path` zincirinin her adımı bir önceki düğümün `list_children` çıktısında bulunur. Bu, Plan 32 ile aynı denetimdir. PG 10'da procedure yoktur. PG ≤ 14'te `p` satırları dönmez.
- **Ön yüz (vitest):**
  - sekme görünürlüğü (`deps-kinds.ts`, her `NodeKind`)
  - gizli sekmenin istek atmaması
  - seçim değişince eski yanıtın yok sayılması
  - iç bağımlılık aç/kapa hafızası
  - CASCADE onay kutusunun yalnız uygun düğümde görünmesi
  - klavye gezinmesi ve Enter/çift tık → `revealNode`
  - `hit = None` satırın tıklanamaması
  - Ctrl+C → `identity`
  - kopya alınırsa `deps-reveal.ts` parite testi
- **Elle:** `docs/smoke-test.md` "Bağımlılıklar (Plan 42)" bölümündeki `[—]` maddeleri.

## 4. Performans hedefi

- Doğrudan görünüm < 100 ms (yerel sunucu, 10.000 tablolu veritabanında tek tablo).
- CASCADE görünümü < 1 sn (bir tabloya 200 view zinciri). Hedef tutmazsa sınır 10 sn zaman aşımıdır. Plan uygulama notunda ölçüm kayda geçer.

## 5. Bilinen sınırlar (ilk sürüm)

- "Bağımlılıklar" sekmesinde tablonun kolonlarının bağımlılıkları (ör. kolonun domain'i) tablo düğümünde değil, kolon düğümünde görünür.
- CASCADE listesi yaklaşıktır (§2.3). Kesin liste PG'nin kendi DROP çıktısıdır.
- Başka veritabanındaki paylaşılan bağımlılıklar yalnız sayı olarak gösterilir.
- Rol üyelikleri bağımlılık olarak gösterilmez.

## 6. Takip adayları

- Silme diyaloğunda (`DropDialog`) CASCADE seçilince bu listenin önizlemesi.
- Satır bağlam menüsü (Query Tool'da aç, DDL'i kopyala).
- Tablo düğümünde kolonların bağımlılıklarının da toplanması.
- Bağımlılık grafiği görünümü.
