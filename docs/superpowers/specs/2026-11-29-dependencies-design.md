# pg-tools — Bağımlılıklar / Bağımlı Nesneler Sekmeleri Tasarımı

- **Tarih:** 2026-11-29
- **Durum:** Plan 41 (arka uç, `docs/superpowers/plans/2026-11-29-deps-p41-arka-uc.md`) ve Plan 42 (ön yüz, `docs/superpowers/plans/2026-11-29-deps-p42-on-yuz.md`) uygulandı.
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
    pub type_label: String,       // pg_identify_object(...).type, ör. "table", "function", "table column"
    pub identity: String,         // pg_identify_object(...).identity, ör. "public.orders.customer_id"
    pub schema: Option<String>,   // pg_identify_object(...).schema
    pub deptype: DepType,         // §2.2 tablosu
    pub code: String,             // ham deptype kodu (Other için gösterilir)
    pub depth: u16,               // 1 = doğrudan; CASCADE görünümünde zincir derinliği
    pub hidden: bool,             // §2.6: varsayılan olarak gizlenen iç bağımlılık
    pub hit: Option<SearchHit>,   // ağaçta gösterilebiliyorsa düğüm kimliği + yol; yoksa None
    pub other_db: Option<String>, // §2.4: başka veritabanındaki paylaşılan bağımlılık özeti (veritabanı adı)
    pub count: Option<u32>,       // other_db satırında nesne sayısı
}
pub struct DepResult { pub rows: Vec<DepRow>, pub truncated: bool }
```

- **Tür ve ad:** `pg_identify_object(classid, objid, objsubid)` (PG 9.3+, desteklenen her sürümde var). Tür metni İngilizcedir; bu, "PostgreSQL nesne terimleri İngilizce" kuralına uyar. Ön yüz bilinen türleri `kindLabel` ile eşler, bilinmeyeni olduğu gibi gösterir. `identity` tam nitelenmiş ve tırnaklanmış addır; kopyalanan metin budur.
- **Bağımlılık türleri** (`DepType`, kaynak + kod → etiket):

  | Kaynak | Kod | `DepType` | Etiket |
  |---|---|---|---|
  | `pg_depend` | `n` | `normal` | Normal |
  | `pg_depend` | `a` | `auto` | Otomatik |
  | `pg_depend` | `i` | `internal` | İç |
  | `pg_depend` | `I` (PG ≤ 11) | `internalAuto` | İç (otomatik) |
  | `pg_depend` | `e` | `extension` | Eklenti |
  | `pg_depend` | `x` | `autoExtension` | Otomatik (eklenti) |
  | `pg_depend` | `P` | `partitionPri` | Bölüm (birincil) |
  | `pg_depend` | `S` | `partitionSec` | Bölüm (ikincil) |
  | `pg_shdepend` | `o` | `owner` | Sahip |
  | `pg_shdepend` | `a` | `acl` | Yetki |
  | `pg_shdepend` | `r` | `policy` | Politika rolü |
  | `pg_shdepend` | `i` | `initAcl` | İlk yetki |
  | `pg_shdepend` | `t` | `tablespace` | Tablespace |
  | — | diğer | `other` | ham kod |

  Yeni bir PG sürümü yeni kod eklerse çökme olmaz. §2.4'teki tablespace satırları (`reltablespace` / `dattablespace`) `tablespace` olarak işaretlenir.
- **`p` (pin) satırları:** PG ≤ 14'te sistem nesnelerinin `pg_depend`/`pg_shdepend`'de `p` satırı vardır, PG 15+'ta yoktur. Bu satırlar hiç döndürülmez.

### 2.3 Sorgular

- **Katalog OID'leri:** sorgular katalog OID'lerini sabit olarak kullanır. Bunlar PostgreSQL başlıklarında sabittir ve 10–18'de aynıdır:

  | Katalog | OID |
  |---|---|
  | `pg_class` | 1259 |
  | `pg_proc` | 1255 |
  | `pg_type` | 1247 |
  | `pg_namespace` | 2615 |
  | `pg_constraint` | 2606 |
  | `pg_trigger` | 2620 |
  | `pg_policy` | 3256 |
  | `pg_extension` | 3079 |
  | `pg_foreign_data_wrapper` | 2328 |
  | `pg_foreign_server` | 1417 |
  | `pg_user_mapping` | 1418 |
  | `pg_publication` | 6104 |
  | `pg_subscription` | 6100 |
  | `pg_database` | 1262 |
  | `pg_authid` | 1260 |
  | `pg_tablespace` | 1213 |
  | `pg_rewrite` | 2618 |
  | `pg_attrdef` | 2604 |

  Entegrasyon testi her sürümde `'<katalog>'::regclass::oid` ile doğrular.
- **Bağlantı hedefi:**
  - Yolunda veritabanı olan düğümler `Target::Database(db)` ile sorgulanır.
  - Veritabanı, rol ve tablespace düğümleri `Target::Maintenance` ile sorgulanır. Paylaşılan kataloglar her veritabanından okunur, `datallowconn = false` veritabanı da böylece çalışır.
- **İç parçalar:**
  - Bir view'ın tabloya bağımlılığı PG'de view'ın `_RETURN` kuralı (`pg_rewrite`) üzerinden kaydedilir. Bir kolon default'unun bağımlılıkları da `pg_attrdef` satırındadır.
  - Bu yüzden ilişki hedefinin "parçaları" hesaba katılır: `_RETURN` kuralı (yalnız `objsubid = 0` hedefte) ve default'lar (kolon hedefinde yalnız o kolonunki).
  - Çıktıda her `pg_rewrite` (`_RETURN`) satırı `('pg_class', ev_class, 0)` olarak, her `pg_attrdef` satırı `('pg_class', adrelid, adnum)` olarak **çevrilir**. Bu, pgAdmin'in davranışıdır. `_RETURN` dışındaki kurallar çevrilmez.
- **Bağımlılıklar (dayandıkları):**
  - Hedefin ve parçalarının `pg_depend` satırlarındaki `refclassid/refobjid/refobjsubid` alınır.
  - Hedefin kendi satırları `objsubid = hedef objsubid` ile süzülür. Tablo hedefinde kolonlarının bağımlılıkları dahil edilmez (§5).
  - Hedefin kendisine (aynı `classid/objid`) dönen satırlar atılır: view kuralının view'a, default'un kendi kolonuna bağı.
  - Buna hedefin `pg_shdepend` satırları eklenir: `dbid` 0 ya da bağlı veritabanı olan sahip, yetki ve politika rolü satırları.
- **Bağımlı nesneler (tek düzey adım):** "sınır" (frontier) dizisi `(classid[], objid[], objsubid[])` parametre olarak verilir ve tek sorgu koşar:
  - Ölçüt: `pg_depend.refclassid/refobjid` sınırdaki bir nesneye eşit. Sınır öğesi `objsubid = 0` ise o nesnenin tüm alt nesnelerine dayananlar da dahildir; `> 0` ise yalnız o kolona dayananlar.
  - Çıktı çevrilir. Çevrilmiş nesne sınır öğesinin kendisiyse satır atılır. Kolon sınırında, aynı tablonun başka bir kolonu (ör. üretilmiş kolon) atılmaz.
  - Her satır `keep` bayrağı taşır: bağımlı bir index ve dayanılan bir constraint (`pg_class` → `pg_constraint`). §2.6'daki gizleme istisnasıdır.
- **CASCADE etkisi:** aynı adım sorgusu Rust'ta düzey düzey (BFS) koşulur. Tek bir özyinelemeli SQL kullanılmaz; elmas biçimli bağımlılık graflarında satır sayısı patlar.
  - **Ziyaret kümesi:** anahtar `(classid, objid, objsubid)`. Hedef baştan ziyaret edilmiş sayılır.
  - **Yeni nesne:** ilk göründüğü (en kısa) derinlikle tutulur.
  - **Sonraki sınır:** o düzeyde yeni görülen nesnelerdir.
  - **Bitiş:** sınır boşalınca, derinlik 32'ye ulaşınca ya da toplam 1000 nesne aşılınca (`truncated = true`).
  - **Gidiş-dönüş:** en çok 32 adım sorgusu ve bir çözüm sorgusu.
- **Yaklaşıklık uyarısı:** CASCADE listesi `pg_depend`'den hesaplanan bir **tahmindir**.
  - Örnek fark: iç (`i`) bağımlılıklarda PG sahibi de siler.
  - Arayüz şu notu sabit gösterir: "Yaklaşık liste. PostgreSQL'in kesin sonucu için DROP'u bir transaction içinde deneyip geri alın."
- **Çözüm sorgusu:** toplanan nesneler dizi olarak verilir. Tek sorgu her biri için `pg_identify_object` ile tür, ad ve şemayı, §2.5'teki ağaç alanlarını ve bağlı veritabanının OID'ini (`current_database()`) döndürür. Bölüm zincirleri aramadaki `load_chains` ile ayrıca yüklenir.
- **Süre:** katalog oturumunun `statement_timeout`'u (30 sn) ve istemci süre sınırı geçerlidir; ayrıca sınır konmaz. Zaman aşımı mevcut sorgu hatası olarak gösterilir.
- **Sıralama** (Rust'ta): `depth`, `type_label`, `identity`. Doğrudan görünümde derinlik hep 1'dir.

### 2.4 Paylaşılan nesneler (veritabanı, rol, tablespace)

- **Rol ve tablespace, "Bağımlı nesneler":** kaynak `pg_shdepend WHERE refclassid = $1 AND refobjid = $2`. Tablespace'te buna ek olarak:
  - bağlı veritabanında `pg_class.reltablespace = ts` olan ilişkiler
  - `pg_database.dattablespace = ts` olan veritabanları

  Satırlar şöyle ayrılır:
  - `dbid` 0 ya da bağlı veritabanı olanlar tam satır olarak çözülür.
  - Başka veritabanlarındakiler, her veritabanı için **tek özet satıra** indirilir: `other_db = datname`, `count = N`, `hit = None`. Etiketi "`<veritabanı>` veritabanında N nesne" olur. O veritabanına bağlanılmaz.
- **Rol ve tablespace, "Bağımlılıklar":** `pg_shdepend WHERE classid = $1 AND objid = $2` satırları (çoğunlukla boştur).
  - Rol görünümünde not: "Rol üyelikleri bağımlılık değildir; Özellikler sekmesindedir." Üyelik `pg_auth_members` ile tutulur.
- **Veritabanı:**
  - "Bağımlılıklar": `pg_shdepend WHERE classid = 1262 AND objid = $2` (sahip rol).
  - "Bağımlı nesneler": istek atılmaz. Sabit bilgi satırı gösterilir: "Veritabanı silinince içindeki tüm nesneler silinir."
- **CASCADE seçeneği** yalnız veritabanı içi nesnelerde vardır. Rol, tablespace ve veritabanında `DROP … CASCADE` yoktur ya da anlamsızdır, bu yüzden onay kutusu gösterilmez. Arka uç bu hedeflerde `cascade = true`'yu `invalid` ile reddeder.
- Rol, tablespace ve veritabanı satırlarının `hit`'i `None`'dır. Bu türler arama yolunda (`SearchKind`) yoktur (§5).

### 2.5 Ağaçta gösterme (düğüm kimliği)

- Her satır için `RawHit` alanları (`kind`, `oid`, `attnum`, `schema_oid`, `rel_oid`, `rel_kind`, `owner`) SQL'de `classid`'e göre `CASE` ile hesaplanır. Ardından `search::to_hit` çağrılır.
  - **Eşleme:** `pg_class` + `relkind` → table/partition/view/matview/sequence/index/foreign table. `pg_proc` + `prokind`/`prorettype` → function/procedure/triggerFunction. `pg_type` + `typtype` → type/domain. Diğer kataloglar doğrudan eşlenir.
  - **Tablo alt nesneleri** (kolon, index, constraint, trigger, policy): `rel_oid` ve `rel_kind` üst ilişkiden gelir.
  - **Bölümler:** `load_chains` ile kök zinciri yüklenir. Arama ile aynıdır.
- **Ağaçta olmayan nesneler `hit = None` olur.** Ön yüzde soluk gösterilir ve çift tıklanamaz. Bunlar:
  - `SearchKind` dışında kalan türler: cast, operatör, dil, collation, rewrite rule, default değer (`pg_attrdef`), aggregate, FTS nesneleri, publication-relation (`pg_publication_rel`), statistics, event trigger, transform, access method, opclass/opfamily ve user mapping.
  - Kimlik sequence'ı ve iç trigger: arama ile aynı süzgeçler; ağaçta bulunmazlar.
- **Subscription:** ağaç alanları `pg_subscription`'a dokunmadan `objid`'den kurulur. Yetkisiz rol `pg_subscription`'ın bazı kolonlarını okuyamaz (Plan 32 notu). Bağımlılık satırları zaten bağlı veritabanına aittir.
- **Süzgeç eşitliği:** ağaç alanlarını üreten her parça, aramadaki (`search.rs` `FRAGMENTS`) ve listeleme SQL'lerindeki süzgeçlerle aynıdır: kimlik sequence'ı, iç trigger, eklentiye iç fonksiyon, dizi tipi, satır tipi. Süzgece uymayan nesnenin `hit`'i `None` olur.
- **Sistem nesneleri:** Explorer'da "sistem nesnelerini göster" kapalıyken ağaçta görünmezler. Satır yine listelenir, `hit` yine dolu olur. Gitme denemesi `revealNode`'un mevcut "Nesne ağaçta bulunamadı" bildirimine düşer.

### 2.6 İç bağımlılıkların gizlenmesi

- Tablonun satır tipi, dizi tipi, TOAST tablosu ve kimlik sequence'ı hedefe iç (`i`/`I`) bağla bağlıdır. Bunlar gürültüdür; pgAdmin de göstermez.
- Arka uç bu satırları `hidden = true` ile işaretleyip **hepsini** döndürür:
  - `pg_depend` kaynaklı olmalı.
  - Kodu `i` ya da `I` olmalı.
  - `keep` istisnasına girmemeli: constraint'in index'i her zaman gösterilir.
- Ön yüz varsayılan olarak bunları gizler ve sayısını gösterir: "N iç bağımlılık gizli · Göster". Aç/kapa yeni istek atmaz. Seçim sekme türü başına oturum boyunca modül düzeyinde hatırlanır (`localStorage` yok).
- `serial` sequence'ı (`a`), kolon default'u ve extension üyeliği (`e`) gizlenmez. Bunlar DROP'ta silinen ve kullanıcının görmesi gereken nesnelerdir.
- CASCADE görünümünde gizli satırlar zincire katılır, çünkü PG onları da siler. Gizleme yalnız gösterimi etkiler. `truncated` sınırı (1000) gizliler dahil toplam nesne sayısına uygulanır.

### 2.7 IPC

- `object_dependencies(id: String) -> DepResult`
- `object_dependents(id: String, cascade: bool) -> DepResult`
- `id` Inspector'ın düğüm kimliği metnidir (`get_properties` ile aynı).
- **Hatalar:**
  - Desteklenmeyen düğüm (§2.1'de sekmesi olmayan) ya da paylaşılan nesnede `cascade = true` → `invalid`. Ön yüz bunları göstermediği için bu bir programlama hatasıdır.
  - Hedef nesne bu arada silinmişse `NotFound` döner. Çözüm sorgusunda hedefin kendisi de denetlenir; boş `pg_identify_object` yanıtı silinmiş demektir. Inspector'ın mevcut `guarded`/`nodeGone` yolu işler.
  - Bağlantı yoksa `not_connected` döner. Inspector bu durumu zaten işler.
- Kilitli (salt okunur) sunucuda çalışır; yalnız katalog okur (oturum zaten `default_transaction_read_only`).
- İptal yoktur. Ön yüz yeni seçimde eski yanıtı `forNode` ile yok sayar.
- `tracing`'e yalnız satır sayısı, derinlik, adım sayısı ve süre gider.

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
- **Gizleme:** `hidden` satırlar istemcide süzülür; sayı üst şeritte.
- **Ağaçta gösterme:** satırın `hit`'i `revealNode(ctl, state, serverId, hit.path, hit.id)`'ye verilir. Sunucu kimliği seçili düğümünkidir.
  - **Rolldown kuralı:** `search-reveal.ts` arama diyaloğunun tembel parçasına aittir. `DepsView` onu doğrudan içe aktarırsa ortak bir parça oluşabilir ve `__vite__mapDeps` sayısı (44) değişebilir.
  - Plan bunu **ölçer**. Ortak parça bütçeyi bozarsa `revealNode`, parite testiyle `src/features/inspector/deps-reveal.ts`'e kopyalanır (`csv-visible.ts` emsali).
  - `ExplorerController` ve explorer durumu `DepsView`'a Inspector'dan prop olarak geçer. `Inspector` zaten `explorer` alır.
- **Yenileme:** `inspectorRevision()` değişince görünür sekme yeniden yükler (DDL ile aynı). Gizli sekme istek atmaz.
- **Metinler:** `src/features/inspector/strings-deps.ts` (tembel). Yalnız iki sekme etiketi ana `t.inspector` nesnesine eklenir.

## 3. Test

- **Rust birim:**
  - `NodeId` → hedef eşlemesi (her `Seg` varyantı; kolon; paylaşılan nesneler; `Coll`/sunucu/grup için `invalid`).
  - `(kaynak, kod)` → `DepType` (bilinmeyen kod → `Other`).
  - `hidden` kuralı ve `keep` istisnası.
  - BFS: bellek içi graf üzerinde en kısa derinlik, elmas, döngü, 32 düzey ve 1000 sınırı.
  - Başka veritabanı özetinin gruplanması ve sıralama.
  - SQL metninde yalnız `$n` parametreleri.
- **Rust entegrasyon (Docker PG 10–18, `scripts/test-matrix.ps1`).** Fikstür:
  - tablo → view (kolon bağımlılığı, `_RETURN` çevirisi) → view üstünde view (CASCADE derinlik 2)
  - FK ile iki tablo
  - serial/identity kolon (kimlik sequence'ı `hidden`; serial sequence `auto` ve görünür)
  - kolon default'unda fonksiyon (`pg_attrdef` → kolon çevirisi)
  - trigger fonksiyonu ← trigger
  - domain ← kolon
  - enum type ← kolon
  - index ← constraint (istisna, gösterilir)
  - bölümlü tablo ← bölüm (`a` Auto; `P`/`S` yalnız bölüm indeksi, kısıtı ve trigger'ında)
  - extension üyesi (`e`)
  - policy rolü (`pg_shdepend` `r`)
  - başka veritabanında nesnesi olan rol (özet satır)
  - tablespace'te tablo
  - döngü: iki view'ın birbirine dolaylı bağı mümkün değil, bunun yerine karşılıklı FK
  - 1001 bağımlı nesne (kırpma) birim testte kalır

  Ayrıca her sürümde katalog OID sabitleri `'<katalog>'::regclass::oid` ile doğrulanır.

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
- CASCADE görünümü < 1 sn (bir tabloya 200 view; en çok 32 adım sorgusu). Ölçüm plan uygulama notuna yazılır.

## 5. Bilinen sınırlar (ilk sürüm)

- "Bağımlılıklar" sekmesinde tablonun kolonlarının bağımlılıkları (ör. kolonun domain'i) tablo düğümünde değil, kolon düğümünde görünür.
- CASCADE listesi yaklaşıktır (§2.3). Kesin liste PG'nin kendi DROP çıktısıdır.
- Başka veritabanındaki paylaşılan bağımlılıklar yalnız sayı olarak gösterilir.
- Rol, tablespace, veritabanı, FDW ve user mapping satırları ağaçta gösterilemez (`hit = None`). Arama yolu bu türleri bilmez.
- Rol üyelikleri bağımlılık olarak gösterilmez.

## 6. Takip adayları

- Silme diyaloğunda (`DropDialog`) CASCADE seçilince bu listenin önizlemesi.
- Satır bağlam menüsü (Query Tool'da aç, DDL'i kopyala).
- Tablo düğümünde kolonların bağımlılıklarının da toplanması.
- Bağımlılık grafiği görünümü.

## 7. Plan 41 uygulama notları

Plan 41 (arka uç) `crates/pgt-catalog/src/deps.rs` içinde uygulandı. Spec taslağından ayrılan ve eklenen noktalar:

- **Adım sınırları:** `dependencies` ham satır sayısı 5000'i aşarsa `truncated` olur (`LIMIT 5001`). `dependents` adım sorgusu `LIMIT 20001` kullanır; ilk 20.000 satır tutulur, fazlası `truncated` bayrağını kaldırır.
- **Özet satırı alanları:** `type_label` `"database"`, `identity` veritabanı adı, `deptype` `Other`, `code` `""`, `depth` 1, `other_db` ve `count` dolu, `hit` yok.
- **Varlık denetimi:** hedefin kendisi `exists_sql` ile denetlenir; yoksa `NotFound`. Subscription için denetim atlanır (yetki). Çözüm sorgusu silinmiş nesneyi atlar.
- **`pub fn catalog_oids()`:** katalog OID tablosu (`cls::ALL`) entegrasyon testinin her sürümde `regclass::oid` ile doğrulaması için dışa açıktır.
- **Yinelenen satır:** paylaşılan bağımlılarda aynı nesne farklı `deptype` ile (ör. sahip + acl) iki kez listelenebilir; kabul edildi.
- **`hit` alanları:** `hit.name` / `hit.owner` bazı türlerde aramadakinden farklı olabilir (argümansız fonksiyon adı; bölüm ve yabancı sunucu sahibi `NULL`). Plan 42 satırları `identity` ile etiketlemelidir.
- **Bölüm bağlantısı düzeltmesi:** PostgreSQL bölüm TABLOSUNU üst tabloya 10–18 her sürümde `a` (Auto) ile bağlar. `P`/`S` yalnız bölüm indeksi, kısıtı ve trigger'ında görünür. §2.2 tablosundaki `P`/`S` kodları geçerlidir; ancak "bölümlü tablo ← bölüm" satırı `Auto` gelir.
- **Takip adayı:** aramanın bölüm parçası bölüm indekslerini de `partition` olarak etiketler (aramada değiştirilmedi).
- **Matris:** PG 10–18 (9 sürüm) yeşil; deps entegrasyon testleri 16/16. SQL'de düzeltme gerekmedi.
- **§4 performans ölçümü:** CASCADE ayrıca ölçülmedi (tüm deps test ikilisi 9 sunucuda yaklaşık 20 sn). Ölçüm Plan 42 smoke'unda yapılacak.

Son inceleme düzeltmeleri:

- **Kolon default'u yaprak (I1):** adım sorgusu `leaf` döndürür. `pg_attrdef`'ten kolona çevrilen satır yapraktır: listelenir ama CASCADE'de genişletilmez (`DROP SEQUENCE … CASCADE` yalnız default'u siler; kolona dayanan PK/FK/görünüm listelenmez). PG 12+ varyantı üretilmiş kolonun (`attgenerated <> ''`) default'unu yaprak saymaz. Matriste doğrulandı: PG 12–14 üretilmiş kolonun kaynak bağımlılığını kolonun kendisine yazar (`pg_class` kolon → kolon, `a`); PG 15–18 attrdef'e yazar (`pg_attrdef` → kolon, `n`). İki durumda da üretilmiş kolon genişletilir ve `DROP COLUMN … CASCADE` gerçekten üretilmiş kolonu ve ona dayanan görünümü düşürür. Aynı nesne önce yaprak, sonra gerçek bir bağımlılıkla gelirse yeni satır eklenmeden genişletilir.
- **Adım tekilleştirmesi (I2):** adım ve bağımlılık sorguları çeviri ve kendi-satır süzgecinden sonra `GROUP BY classid, objid, objsubid` ile tekilleştirir (`min(code)`, `bool_or(keep)`, `bool_and(leaf)`); `LIMIT` tekil satırlara uygulanır. Görünümün `_RETURN` kuralının kolon başına satırları sınırı yemez.
- **Üretilmiş kolon kaynağı (M3):** kolon hedefinde kendi-satır süzgeci yalnız tablonun kendisini ve hedef kolonu atar; aynı tablonun başka kolonu (`gen.b` → `gen.a`) görünür.
- **Tablespace çift satırı (M4):** paylaşılan nesnenin yerel satırları `(anahtar, kod)` başına bir kez listelenir (bölümlü tablo hem `pg_shdepend` hem `reltablespace` ile gelebilir). Tablespace testi `PGT_TEST_TS_ROOT/ts9` kullanır; eklenti üyesi (`language plpgsql`, `Extension`) testi eklendi.
- **Paylaşılan çoklu türler (M6):** `dependencies`'te `pg_depend` satırları anahtara, `pg_shdepend` satırları `(anahtar, kod)` çiftine göre tekilleşir; aynı rol sahip ve yetki olarak iki satır görünebilir (dependents ile tutarlı).
- **PG 10–13 yarışı (M5):** PG < 14'te `pg_identify_object` silinmiş nesnede hata verir; adım ile çözüm arasında nesne düşerse kullanıcı sorgu hatası görür (geçici; yeniden yükleme düzeltir). PG 14+'ta satır atlanır.

## 8. Plan 42 uygulama notları

Plan 42 (ön yüz) `src/features/inspector/` içinde uygulandı. Spec taslağından ayrılan ve eklenen noktalar:

- **`shownTab` (Karar 1):** desteklenmeyen düğümde (`hasDeps` false: sunucu, grup, koleksiyon) seçili bağımlılık sekmesi silinmez; gösterilen sekme Özellikler'e düşer (`shownTab`, etkisiz saf işlev). Kullanıcı desteklenen bir düğüme dönünce aynı sekme yeniden seçili gelir. §2.8'deki "Özellikler'e dönülür" ifadesi bu anlamda okunmalıdır.
- **`truncated` metni (Karar 5):** "Liste kırpıldı; ilk N nesne gösteriliyor." N satır sayısından gelir; §2.8'deki sabit "İlk 1000 nesne" yerine. `dependencies`'in 5000 sınırı da aynı bayrağı kaldırdığı için (§7) sabit sayı yanlış olurdu.
- **Reveal kopyası (Karar 7):** `DepsView`, `features/search/search-reveal.ts`'i içe aktarmaz. Ortak modül iki tembel parça arasında ayrı bir ortak parça doğurur ve ana paketin `__vite__mapDeps` dizisini büyütür; tavan payı sıfırdı. `deps-reveal.ts` `revealNode`'u birebir kopyalar (`serverIdOf` eklidir) ve `deps-reveal.test.ts` eşlik testiyle iki gerçeklemeyi karşılaştırır. Birleştirme backlog'dadır. Karar 8 denetimi: `rg -n 'from "\.\./(search|explorer)/' src/features/inspector/Deps* src/features/inspector/deps-*` üretim modüllerinde yalnız `import type` gösterir.
- **Ana paket, açılış ve mapDeps (Karar 9):** taban 124,734 / 152,407 / mapDeps 44 (pay 0); son 124,692 / 152,365 / mapDeps 45 (pay 42 B). `scripts/bundle-budget.json` tavanları değişmedi. Yeni tembel parça `inspector-views-*.js` (DepsView ve PropertiesView / PropertiesPanel); `deps-*`, `strings-deps-*`, `search-reveal-*` ve `copy-*` parçası yok.
- **Uygulanan telafi ("C1"):** Inspector sekmeleri ve `notify` ana paketi +410 B aştı (yalnız Aday A: `PropertiesView` `inspector-views.ts` ile tembel). Aday B brief biçimiyle (`Copy` simgesi `DdlView`'da) `copy-*` ortak parçası doğurdu ve hâlâ +66 B aşıyordu. Uygulanan: Aday A + Aday B varyantı (DDL "Kopyala" düğmesi `DdlCopy` olarak `DdlView` parçasına taşındı, lucide `Copy` simgesi Inspector'da kalır ve `children` olarak geçer) + Özellikler panelinin `Switch`'i tembel `PropertiesPanel`'e taşındı. Tavan yükseltilmedi.
- **CASCADE ve seçim değişimi (Karar 3):** sıfırlama etkisi yerine onay kutusu, işaretlendiği düğüm kimliğine bağlıdır (`cascadeFor`). Düğüm değişince kutu aynı turda kapalı görünür; yeni düğüm için CASCADE isteği atılmaz (rol / tablespace'te `invalid` önlenir) ve etkiden doğan yarış yoktur.
- **Bilinen küçük davranışlar:** DDL "Kopyalandı" geri bildirimi sekme değişince sıfırlanır; hata sonrası eski hata sonraki yükleme bitene dek kalır (Inspector ile aynı); `aria-activedescendant` kullanılmaz (odak tablo kabında, seçili satır `scrollIntoView` ile görünür tutulur).
- **Son inceleme turu:** (M1) `cascadeFor` düğüm kimliği değişince `createComputed(on(id, …, { defer: true }))` ile temizlenir; türetilmiş `cascadeOn` aynı turda zaten false olduğundan CASCADE isteği doğmaz, eski düğüme dönünce kutu kapalı gelir. (M2) Başarılı gösterimden sonra odak Explorer ağacına (`[role="tree"][tabindex="0"]`; odaklanamayan PlanView ağacı elenir) taşınır, arama diyaloğunun `onRevealed`'ı ile parite. (M4) Metin fareyle seçiliyken Ctrl+C tarayıcıya bırakılır. (M5) Inspector sekme dizileri modül düzeyinde sabit (`TABS` / `TABS_DEPS`): `For` düğmeleri seçim değişiminde yeniden kurmaz; ana paket +13 B (124,705 / 152,378; pay 29 B), uygulandı. (M6) `cascadeOn` ve `keyAction` saf işlevler olarak `deps-model.ts`'e çıkarıldı ve tablo testleriyle sınandı; `requestNeeded` / `cascadeAllowed` 53 türün tamamıyla (ortak `all-kinds.test-helper.ts`) sınanır. (M3) Kırpma metnindeki sayı gizliler dahil toplamdır, şerit sayısı görünür satırdır; davranış değişmedi, smoke notu eklendi.
- **GUI:** kod görevlerinde GUI elle denenmedi; `docs/smoke-test.md` "Bağımlılıklar (Plan 42)" bekliyor.
