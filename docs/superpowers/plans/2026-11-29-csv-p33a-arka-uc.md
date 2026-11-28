# CSV İçe/Dışa Aktarma — Arka Uç (Plan 33a) Uygulama Planı

> **Ajan çalıştırıcılar için:** ZORUNLU ALT-BECERİ: superpowers:subagent-driven-development (önerilen) ya da superpowers:executing-plans ile görev görev uygulayın. Adımlar `- [ ]` ile izlenir.

**Hedef:** Explorer tablo düğümünden CSV içe ve dışa aktarmanın **arka ucunu** teslim etmek. Bunun için yeni iç crate `crates/pgt-csv` kurulur. İçinde şunlar vardır: PG'nin CSV kurallarını birebir izleyen bayt düzeyinde akışlı bölücü; önizleme (`csv_inspect`) ve elle yazılmış tek baytlı kodlama tabloları; seçenek doğrulayıcı; kolon eşleme; COPY/TRUNCATE ifade üretici. Bunlara şunlar eklenir: tek transaction'lı içe aktarma yürütücüsü (özel bağlantı `SessionProfile::Transfer`, isteğe bağlı TRUNCATE, akışlı `copy_in`, ilerleme, geri almalı iptal, hatalı kaydın bulunması, SQLSTATE ipuçları) ve `COPY (SELECT …) TO STDOUT` dışa aktarma yürütücüsü. Ayrıca Tauri komutları ve iş/olay kanalı (pgt-backup kalıbı), kapılar (sunucu kilidi, onay, üretim sunucusunda TRUNCATE için sunucu adı onayı), ts-rs bindingleri ve PG 10–18 Docker gidiş-dönüş testleri. **Ön yüz bu planda değil** (Plan 33b). Ana paket **değişmez**.

**Mimari:** İstemci SQL göndermez; istek nesnesi gönderir (`CsvImportRequest`, `CsvExportRequest`). Arka uç kaynağı `pgt_ddl::data::load_source` ile yükler, `fingerprint` eşitliğini denetler, ifadeyi `quote_ident`/`quote_literal` ile kurar ve özel bağlantıda çalıştırır. **Yapıyı istemci, değeri PG ayrıştırır:** bölücü yalnız kayıt ve alan sınırlarını bulur. Seçili alanların **ham baytları** (tırnak ve kaçışlarıyla) değiştirilmeden COPY akışına yazılır. Tırnak çözümünü, NULL tanımayı, kodlama dönüşümünü (`ENCODING`) ve tip girişini PG yapar. Önizleme ve hatalı kaydın yeniden taranması da aynı bölücüyü kullanır; bu yüzden üçü aynı kayıtları görür. İş kaydı, olaylar ve iptal `pgt-backup` emsalini izler: `jobId` ön yüzde üretilir, `Channel<CsvEvent>` kullanılır ve `finished` her zaman son olaydır.

**Teknoloji:** Rust 2024, tokio-postgres 0.7 COPY API (`copy_in`/`copy_out`), `futures-util` `sink` özelliği (yeni indirme yok), ts-rs 12, insta, Docker matrisi (bu makinede scratchpad kopyası; aşağıda `MATRIX`).

**Spec:** `docs/superpowers/specs/2026-11-28-csv-import-export-design.md` (bağlayıcı): §2 kararlar tablosu, §3 arka uç (§3.1–§3.10), §5 risk özeti, §6 güvenlik ve gizlilik, §7 performans, §8 test stratejisi, §9 açık riskler. **Kullanıcı kararı (2026-11-29, spec'in tek açık noktası):** üretim sunucusunda TRUNCATE onayı **sunucu adının yazılmasıyla** verilir; bu, yedekleme ve designer'daki emsal kuralla aynıdır (`confirmedProduction`). Emsal planlar: `2026-11-21-object-dialogs-p39a-fdw-arka-uc.md`, `2026-11-23-object-dialogs-p39b-pub-sub-arka-uc.md`, `2026-10-18-backup-p26-arka-uc.md` (iş kaydı, olaylar, kapı sırası). Bu planlarda olup burada tekrarlanmayan Global Constraints ve Review Focus maddeleri de bağlayıcıdır.

**`MATRIX` (bu makinedeki her Docker matris komutu):**

```
powershell -NoProfile -File "C:/Users/Kadir/AppData/Local/Temp/claude/2ccfeb4fe000c2b4/3ef6f2c7-5c62-421a-9996-3e4c0b2694c1/scratchpad/test-matrix-port55600.ps1" -Versions 10,11,12,13,14,15,16,17,18 -SkipPerf
```

Depo betiği (`scripts/test-matrix.ps1`) bu makinede çalışmaz. Windows 55333–55532 portlarını dışlar; `-PortBase` ayrı `fix/test-matrix-port-base` dalındadır ve birleşmedi. Kopyanın port tabanı 55600'dür; depo dışındadır ve commit edilmez. Bu plan betiğe dokunmaz.

## Kararlar

Spec §2 tablosu bağlayıcıdır. Aşağıdaki maddeler onu somut adlara, alan yollarına ve sınırlara çevirir. Spec'te açık bırakılan ya da birden çok okumaya açık yerlerin hükmü de burada verilir (Öz inceleme "Belirsizlik hükümleri").

1. **Crate ve bağımlılıklar.**
   - Yeni üye `crates/pgt-csv`; kök `Cargo.toml` `members` listesine ve `[workspace.dependencies]`'e (`pgt-csv = { path = "crates/pgt-csv" }`) eklenir.
   - Bağımlılıklar: `pgt-core`, `pgt-ddl`, `pgt-query`, `tokio`, `tokio-postgres`, `futures-util = { workspace = true, features = ["sink"] }`, `serde`, `ts-rs`, `tracing`, `uuid`.
   - Geliştirme bağımlılıkları: `pgt-core` (`testing`), `tempfile`, `insta`, `serde_json`, `tokio` (`test-util`).
   - **Yeni indirme yoktur.** `csv`, `encoding_rs` ve doğrudan `bytes` eklenmez. `copy_in` parça tipi `std::io::Cursor<Vec<u8>>`'dir.
   - `Cargo.lock` farkı yalnız `pgt-csv` paket girdisi ve `src-tauri` bağımlılık satırıdır; `futures-sink` zaten kilittedir. Task 1 bunu `git diff Cargo.lock` ile doğrular. Başka bir paket eklenirse **durulur ve raporlanır**.
   - `pgt-query/src/export.rs`: `tmp_path` ve `check_target` `pub(crate)` → `pub` olur (modül zaten `pub mod export`). Davranış değişmez.
   - `check_target`'ın `Error::Config` iletisi yol içerir. `pgt-csv` bu iletiyi **asla aktarmaz**: hata kendi sabit iletisine çevrilir (Karar 17).
2. **`SessionProfile::Transfer { read_only: bool, lock_timeout_ms: u32 }`** (`pgt-core/src/connection.rs`).
   - `TRANSFER_APPLICATION_NAME = "pg-tools csv"`.
   - `options` değeri: `-c default_transaction_read_only={on|off} -c statement_timeout=0 -c lock_timeout={ms} -c standard_conforming_strings=on`.
   - `read_only = true` (yalnız dışa aktarma) ek olarak `-c DateStyle=ISO -c IntervalStyle=postgres -c extra_float_digits=3 -c bytea_output=hex` taşır.
   - `profile_session_sets` aynı değerleri `SET` biçiminde üretir (pgbouncer yedek yolu; mevcut kural: iki işlev aynı değerleri taşımalı).
   - `validate_profile`: `lock_timeout_ms > 600_000` → `Error::Invalid("lock_timeout en fazla 600000 ms olabilir.")`. Spec §3.7 sınırı 0–600000'dir; diğer profillerin sınırı değişmez.
   - İçe aktarma `Transfer { read_only: false, lock_timeout_ms: req.lock_timeout_ms }` kullanır.
   - Dışa aktarma `Transfer { read_only: true, lock_timeout_ms: EXPORT_LOCK_TIMEOUT_MS }` kullanır (`= 5000`; istekte kilit alanı yoktur).
3. **Model** (`model.rs`; serde camelCase, `#[ts(export)]`; sayılar `TS_RS_LARGE_INT = number`).
   - `CsvEncoding`: `#[serde(rename_all = "UPPERCASE")]`, değerler `Utf8 | Latin1 | Latin5 | Latin9 | Win1250 | Win1251 | Win1252 | Win1254`. TS'deki dizeler `"UTF8" | "LATIN1" | … | "WIN1254"`. `pg_name(self) -> &'static str` aynı dizeyi döner.
   - `CsvFormat { delimiter: String, quote: String, escape: String, header: bool, null_string: String, encoding: CsvEncoding }` (TS'de `nullString`). `Default`: `","`, `"\""`, `"\""`, `true`, `""`, `Utf8`.
   - `FileStamp { size: u64, modified_ms: i64 }`. `modified_ms` = `metadata.modified()` UNIX ms; okunamazsa `0`.
   - `CsvSuggestion { encoding: CsvEncoding, delimiter: String }`.
   - Önizleme türleri:
     - `CsvPreviewCell { text: String, null: bool, quoted: bool, truncated: bool }`
     - `CsvPreviewRow { record: u32, line: u32, cells: Vec<CsvPreviewCell> }`
     - `CsvShapeError { record: u32, line: u32, expected: u32, found: u32 }`
   - `CsvPreview { file_size: u64, file_stamp: FileStamp, suggested: CsvSuggestion, bom: bool, field_count: u32, header: Option<Vec<String>>, rows: Vec<CsvPreviewRow>, shape_errors: Vec<CsvShapeError>, invalid_bytes: bool, truncated: bool, empty_lines_skipped: u32 }`.
   - `CsvTarget { source: DataSource, production: bool, rls_active: bool, can_truncate: bool }`.
   - `CsvImportRequest { path: String, file_stamp: FileStamp, object: ObjectRef, fingerprint: String, format: CsvFormat, mapping: Vec<Option<String>>, truncate: bool, lock_timeout_ms: u32 }`.
     - `lock_timeout_ms` için `#[serde(default = "default_lock_timeout")]` = 5000 ve `#[ts(optional)]` kullanılır. TS'de isteğe bağlıdır; 0 = sınırsızdır.
   - `CsvExportRequest { path: String, object: ObjectRef, fingerprint: String, columns: Option<Vec<String>>, format: CsvFormat, bom: bool }`.
   - `CsvPlan { statements: Vec<String>, risk: Risk, notes: Vec<String>, errors: Vec<FieldError> }`.
   - Olay ve sonuç enumları:
     - `CsvPhase` (snake_case): `Truncate | Copy | Commit`.
     - `CsvOutcome` (snake_case): `Success | Failed | Cancelled | Unknown`.
   - `CsvDbError { sqlstate: Option<String>, message: String, detail: Option<String>, hint: Option<String> }`.
   - `CsvFailedRecord { record: u64, line: u64, raw: String, raw_truncated: bool, column: Option<String> }`. `raw_truncated` spec'e eklenen tek alandır (Karar 16).
   - `CsvSummary { outcome: CsvOutcome, records: u64, rows: Option<u64>, bytes: u64, elapsed_ms: u64, truncated: bool, error: Option<CsvDbError>, failed_record: Option<CsvFailedRecord>, hint: Option<String>, notes: Vec<String>, output_path: Option<String> }`.
   - `CsvEvent`: `#[serde(tag = "event", rename_all = "camelCase", rename_all_fields = "camelCase")]`. Varyantlar: `Started`, `Phase { phase: CsvPhase }`, `Progress { bytes: u64, total_bytes: Option<u64>, records: u64 }`, `Finished(CsvSummary)`.
     - `Finished(CsvSummary)` iç etiketli yeni tip varyanttır. JSON'u `{"event":"finished", …CsvSummary alanları}` olur (spec §3.10: "CsvSummary ile aynı alanlar").
     - ts-rs bu biçimi üretemezse Task 1'de `BackupEvent::Finished` gibi alanlar açıkça yazılır ve `From<&CsvSummary>` eklenir. Bu fark §13'e yazılır.
   - **`Debug` elle yazılır.** `CsvPreview`, `CsvPreviewRow`, `CsvPreviewCell`, `CsvSummary`, `CsvFailedRecord`, `CsvDbError`, `CsvImportRequest` ve `CsvExportRequest` sayı/bayrak dışında hiçbir şey yazdırmaz: yol, hücre, başlık, eşleme, ham kayıt, ileti ve kolon adı yoktur. Örnek: `CsvImportRequest { mapping: 3 alan, truncate: true, .. }`.
4. **Bölücü** (`split.rs`; spec §3.2 birebir).
   - `pub(crate) struct Dialect { d: u8, q: u8, e: u8 }`. Doğrulanmış `CsvFormat`'tan `Dialect::from_format` ile kurulur.
   - `pub(crate) trait Visitor`:
     - `fn bytes(&mut self, field: u32, data: &[u8])`: alanın ham içerik parçası; tırnak ve kaçış baytları dahil, ayırıcı ve tırnak dışı satır sonu hariç.
     - `fn field_end(&mut self, field: u32, quoted: bool)`.
     - `fn record_end(&mut self, r: &RecordEnd)`.
   - `RecordEnd { fields: u32, start_line: u64, empty: bool }`. `empty` = tek alan, 0 bayt, tırnaksız.
   - `pub(crate) struct Splitter`. Durumlar: `FieldStart | Unquoted | Quoted | QuotedEsc | QuotedQuote | AfterCr`.
   - Yöntemler:
     - `new(Dialect)`.
     - `feed(&mut self, input: &[u8], v: &mut impl Visitor)`.
     - `finish(&mut self, v) -> Result<(), Unterminated { start_line: u64 }>`.
     - `line(&self) -> u64` (1 tabanlı fiziksel satır).
   - Fiziksel satır sayacı tırnak içinde de `\n`'i ve ardından `\n` gelmeyen `\r`'ı sayar.
   - Tek baytlık ileri bakış (`QuotedEsc`, `QuotedQuote`, `AfterCr`) parça sınırını aşar.
   - Bölücü kayıt biriktirmez; kayıt kuralları (K, boş satır, BOM, başlık) bölücüde değil, ziyaretçilerde uygulanır.
   - **K ilk kayıttan alınır**: başlık varsa başlık kaydından, yoksa ilk veri kaydından; ilk kayıt boş satır olsa bile (K = 1).
   - Boş satır kuralı ve `csv_shape` iletileri spec §3.2'deki gibidir. Bunları `RecordRules` uygular. `RecordRules`, ortak durum olarak `k: Option<u32>`, `header_pending`, `sent: u64` ve `empty_skipped: u32` alanlarını taşır ve önizleme, izdüşüm ve sayım ziyaretçilerinin hepsi onu kullanır.
   - **BOM:** `strip_bom(first_chunk, encoding) -> (bool, usize)`. `EF BB BF` yalnız dosya başında ve yalnız `Utf8` iken atlanır. `bom` bayrağı her kodlamada raporlanır; ön yüz `bom && encoding != UTF8` iken uyarır.
5. **İzdüşüm ve çıkış sınırları** (`split.rs` `Projector`).
   - `Projector { selected: Vec<bool>, out: Vec<u8>, rules: RecordRules, .. }`.
   - Seçili alanın baytları akarken `out`'a yazılır. İkinci ve sonraki seçili alanların önüne `d`, kayıt sonuna `\n` konur. Boş satır atlanırsa hiçbir şey yazılmaz.
   - Seçili alan sayısı K'yi aşan kayıtta fazla alanlar yazılmaz; kayıt sonunda `csv_shape` döner. O ana dek gönderilmiş baytlar zararsızdır, çünkü COPY iptal edilir ve geri alınır.
   - **`\.` koruması:** yalnız **tam bir seçili alan** varken, o alanın ilk 3 baytı bekletilir (`pending: [u8; 3]`). Kayıt sonunda çıkış kaydı tam `\.` ise ve alan tırnaksızsa `quote_raw(b"\\.")` yazılır. `quote_raw` şunu yapar: önce `q`; sonra her bayt için, bayt `q` ya da `e` ise önüne `e`; sonunda `q`. Örnek: `e = '.'` için `"\.."`.
     - `q == b'\\'` ya da `q == b'.'` iken tırnaksız `\.` kaydı oluşamaz (o bayt tırnak açar). Bu yüzden koruma doğrudur.
     - Değer aynıdır: NULL dizgesi `\.` olamaz (Karar 9).
   - **Bellek sınırı:** okuma tamponu `READ_BUF = 256 KiB`. Okunan parça bölücüye `IN_SLICE = 64 KiB`'lık dilimlerle verilir. Her dilimden sonra `out.len() >= FLUSH_AT (128 KiB)` ise gönderilir. Çıkış girdinin en çok 2 katı + 1'dir (`\.` → `"\."`); bu yüzden `out.len() ≤ OUT_MAX = 256 KiB` her zaman tutar. Sayaç testi bunu sabitler (Task 6).
6. **Kayıt numaralandırması (önizleme, hata satırı ve `csv_shape` için tek kural).**
   - `record`, **gönderilen** veri kaydının 1 tabanlı sırasıdır. Başlık ve atlanan boş satırlar sayılmaz. Bu, PG'nin `line N`'iyle aynı sayıdır (spec §3.8).
   - `line`, kaydın başladığı 1 tabanlı fiziksel satırdır.
   - Önizleme satırları da aynı `record`'u taşır. Bu yüzden `failedRecord.record ≤ 50` ise önizlemedeki o satır doğrudan bulunur.
7. **Önizleme** (`inspect.rs`, `csv_inspect`; spec §3.3).
   - İlk `PREVIEW_BYTES = 1 MiB` okunur. `PREVIEW_ROWS = 50` sabittir ve komut parametresi değildir.
   - `PreviewCollector` her alanın ham baytlarını `CELL_RAW_MAX = 4 KiB`'a kadar tutar. Gösterim kırpması 200 karakterdir (`truncated`).
   - `unquote(raw, &Dialect) -> Vec<u8>` PG değer çözümünü taklit eder. `null = !quoted && raw == null_string` (PG CSV: tırnaksız ve NULL dizgesine birebir eşit).
   - Başlık adları da `unquote` + çözücüden geçer ve kırpılmaz.
   - 1 MiB içinde biten kayıtlar gösterilir. Yarım kalan son kayıt gösterilmez ve `truncated = true` olur. 50 kayıt dolunca da `truncated = true` olur.
   - `shape_errors` ilk 5 uyuşmazlığı tutar.
   - **Öneri:** BOM ya da geçerli UTF-8 → `Utf8`, aksi `Win1254`. Geçerlilik `std::str::from_utf8` ile denetlenir; 1 MiB sınırında yarım kalan çok baytlı dizi (`error_len() == None`) geçerli sayılır. Ayırıcı önerisi ilk fiziksel kaydın tırnak dışı `,` `;` `\t` `|` sayımıdır; eşitlik ya da sıfır → `,`. Tırnak olarak istekteki `format.quote` kullanılır.
   - Komut sunucu açmaz ve kilitten bağımsızdır.
8. **Çözücüler** (`decode.rs`).
   - `decode(bytes, CsvEncoding) -> (String, bool /*invalid*/)`.
     - `Utf8` için `String::from_utf8_lossy` kullanılır; geçersiz bayt varsa `invalid = true`.
     - Tek baytlı kodlamalarda 0x00–0x7F ASCII'dir. 0x80–0xFF için `static TABLE_<ENC>: [Option<char>; 128]` kullanılır; `None` → U+FFFD ve `invalid = true`. `Latin1` özdeşliktir (tablo yok).
   - Tablolar: `LATIN5` (= LATIN1 + D0 Ğ, DD İ, DE Ş, F0 ğ, FD ı, FE ş), `LATIN9`, `WIN1250`, `WIN1251`, `WIN1252`, `WIN1254`.
   - **Tanımsız girdiler PG'ye göre yazılır.** Task 3 Docker testi 0x80–0xFF'nin her baytını `convert_from` ile karşılaştırır: hata ↔ `None`, aksi karakter eşit. Tablo PG'den farklıysa **tablo PG'ye göre düzeltilir**. Sürümler arasında fark çıkarsa durulur ve raporlanır.
9. **Doğrulayıcı** (`validate.rs`; spec §3.4 tablosu birebir).
   - `pub fn validate_format(f: &CsvFormat) -> Vec<FieldError>`. Yollar: `format.delimiter`, `format.quote`, `format.escape`, `format.nullString`, `format.encoding`. İletiler spec tablosundaki metinlerin aynısıdır.
   - `validate_import(req, &DataSource, k: Option<u32>) -> Vec<FieldError>` şunları ekler:
     - `lockTimeoutMs > 600000` → "Kilit bekleme süresi en çok 600000 ms olabilir.".
     - `path`: mutlak değil → "Dosya yolu mutlak olmalı.".
     - `mapping` kuralları (Karar 10).
   - `validate_export(req, &DataSource) -> Vec<FieldError>` şunları ekler:
     - `bom && encoding != Utf8` → `format.encoding` "BOM yalnız UTF8 ile yazılabilir.".
     - `columns`: `Some([])` → "En az bir kolon seçilmeli.".
     - `columns[i]`: bulunamayan kolon → "Kolon bulunamadı."; yineleme → "Kolon yineleniyor.".
     - `path`: mutlak değil.
   - **PG ile karşılaştırma (Task 4 Docker):** kurallar iki sınıfa ayrılır.
     - `PG_MIRRORED`: PG'nin de reddettiği kurallar. Bunlar: ayırıcı = tırnak; ayırıcı CR/LF; çok karakterli ayırıcı, tırnak ya da kaçış; NULL dizgesi ayırıcıyı ya da tırnağı içeriyor. Her biri PG'de de 22023 ya da 42601 vermelidir; gözlenen kod sabitlenir.
     - `CLIENT_ONLY`: istemcinin PG'den daha sıkı olduğu kurallar. Bunlar: yazdırılabilir aralık, boşluk tırnağı, 64 bayt, `\.` ve TAB dışı denetim karakteri. Bunlar PG'de denenmez.
     - Kabul edilen her kombinasyon PG'de geçmelidir.
10. **Eşleme** (`mapping.rs`; spec §3.5).
    - `pub fn target_columns(src: &DataSource) -> Vec<&DataColumn>`: `insertable` kolonlar, attnum sırasıyla (üretilmiş kolonlar zaten `insertable = false`).
    - `pub fn auto_map_by_name(header: &[String], cols) -> AutoMap { mapping: Vec<Option<String>>, ambiguous: Vec<u32> }`. Üç kademe uygulanır: birebir, ASCII boşluk kırpılmış ve `to_lowercase` eşitliği. Bir tablo kolonu en çok bir CSV kolonuna verilir; aynı aday iki başlığa düşerse ikisi de `None` olur ve `ambiguous` listesine girer.
    - `pub fn map_by_order(k, cols) -> AutoMap`.
    - Bu iki işlev komutlarda çağrılmaz; ön yüz modelinin (33b `csv-mapping-model.ts`) **başvuru gerçeklemesidir**. Ortak vaka tablosu `crates/pgt-csv/tests/fixtures/mapping_cases.json`'dadır; Rust testi okur, 33b vitest'i de aynı dosyayı okur (sözleşme §13.3).
    - `validate_mapping(mapping, src, k)`. Yollar: `mapping` ("En az bir kolon eşlenmeli." / "Eşleme kolon sayısı dosyayla uyuşmuyor; önizlemeyi yenileyin.") ve `mapping[i]` ("Kolon bulunamadı." / "Üretilmiş kolona yazılamaz." / "Bu kolona yazma yetkiniz yok." / "Bu kolon başka bir CSV kolonuna da eşlendi.").
    - Ad karşılaştırması **birebirdir**. Eşleme kolon adları yalnız `load_source` kolonlarıyla eşleşirse kabul edilir (spec §6).
    - `k = None` (ilk kayıt 1 MiB'ta bitmedi) ise uzunluk denetimi atlanır. Akış ilk kayıtta K ≠ `mapping.len()` görürse `csv_shape` döner (Karar 16).
11. **Hedef** (`target.rs`, `csv_target`).
    - `load_source` havuzdaki katalog bağlantısında çalışır (DataManager `source` kalıbı). `locked` registry'den doldurulur.
    - Ek sorgu `src/sql/csv_target_extra.sql` (`$1 = oid`; PG 10–18 tek sürüm):
      ```sql
      SELECT c.relrowsecurity
               AND NOT (r.rolsuper OR r.rolbypassrls)
               AND (c.relforcerowsecurity OR NOT pg_has_role(c.relowner, 'USAGE')) AS rls_active,
             has_table_privilege(c.oid, 'TRUNCATE') AS can_truncate,
             c.relhastriggers AS has_triggers,
             c.relhasrules AS has_rules
      FROM pg_class c JOIN pg_roles r ON r.rolname = current_user
      WHERE c.oid = $1
      ```
    - `has_triggers`/`has_rules` iç `TargetExtra`'da kalır ve yalnız notlar için kullanılır; `CsvTarget`'a girmez.
    - Ret (`CsvError::InvalidRequest { path: "object" }`):
      - `relkind ∉ {Table, Partitioned}` → `CSV_ONLY_TABLE_MSG` "CSV yalnız tabloya içe aktarılabilir.".
      - Sistem şeması (`DataSource.read_only_reason == SystemObject`) → `SYSTEM_TABLE_MSG` "Sistem şemasındaki tablolar CSV ile aktarılamaz.".
      - Bu iki kural dışa aktarmada da geçerlidir (Belirsizlik hükmü B5).
12. **SQL üretici** (`sql.rs`, saf, insta; spec §3.6).
    - `copy_from_sql(src, cols: &[&str], f: &CsvFormat) -> String`. Biçim: `COPY <qualified> (<q>, …) FROM STDIN WITH (FORMAT csv, DELIMITER <lit>, QUOTE <lit>, ESCAPE <lit>, NULL <lit>, ENCODING <lit>)`. `HEADER` yoktur.
    - `truncate_sql(src)`: `r` → `TRUNCATE TABLE ONLY <qualified>`, `p` → `TRUNCATE TABLE <qualified>`.
    - `copy_to_sql(src, cols, f)`: `COPY (SELECT <q>, … FROM [ONLY ]<qualified>) TO STDOUT WITH (FORMAT csv, HEADER {true|false}, DELIMITER …, QUOTE …, ESCAPE …, NULL …, ENCODING …)`. `ONLY` yalnız `r`'dedir.
    - Bütün sabitler `quote_literal` ile yazılır: TAB ham karakterdir, `'` → `''''`, `\` → `E'\\'`. Adlar `quote_ident`/`qualified` ile yazılır. İfade sonunda `;` yoktur.
    - `COPY … PROGRAM` ve sunucu dosyası **üretilemez**: işlevlerde dosya parametresi yoktur.
13. **Plan** (`plan.rs`, `csv_import_plan`).
    - Sıra: kayıtsız sunucu → `validate_format` → kaynak + `fingerprint` (fark → komut hatası `plan_changed`) → `probe_field_count(path, format) -> Result<Option<u32>, CsvError>` → `validate_import` → ifadeler, risk ve notlar.
      - `probe_field_count` en çok 1 MiB okur; BOM ve ilk kayıt işlenir. Dosya hatası `invalid_source` döner.
    - Alan hatası varsa `statements = []`, `risk = Safe`, `notes = []`.
    - Risk: `truncate` ise `Destructive`, aksi `Safe`.
    - Notlar sabit sırayla gelir. Metinler `NOTE_*` sabitleridir; kolon adı yalnız ön yüze gider, günlüğe gitmez.
      1. `NOTE_NOT_NULL_UNMAPPED` "NOT NULL ve varsayılansız kolon eşlenmedi: {ad}". Kolon başına bir not; `not_null && !has_default && identity == None && eşlenmemiş`.
      2. `NOTE_IDENTITY_ALWAYS` "GENERATED ALWAYS kimlik kolonuna ({ad}) değer yazılıyor; sequence ilerlemez, sonraki INSERT'ler çakışabilir.".
      3. `NOTE_TRIGGERS` "Tetikleyiciler çalışır, kurallar (RULE) çalışmaz." (yalnız `has_triggers || has_rules`).
      4. `NOTE_RLS` "Tabloda satır düzeyi güvenlik (RLS) etkin; COPY ile yükleme sunucuca reddedilecek.".
      5. `NOTE_NO_TRUNCATE_PRIV` "TRUNCATE yetkiniz yok; boşaltma başarısız olur." (`truncate && !can_truncate`).
      6. `NOTE_TRUNCATE_LOCK` "TRUNCATE tabloyu yükleme bitene dek ACCESS EXCLUSIVE kilitler; okuyucular da bekler." (`truncate`).
      7. `NOTE_SINGLE_TX` "Yükleme tek transaction'dır; büyük dosyada WAL büyür." (her zaman).
    - Plan kilitte de üretilir (salt okunur katalog bağlantısı). Kilit yalnız `start`'ı reddeder; ön yüz `source.locked`'ı zaten bilir.
14. **Kapılar** (`gate.rs`, saf `import_gate`; spec §3.7 sırası, kullanıcı kararı).
    - İmza: `pub fn import_gate(locked: bool, errors: &[FieldError], fingerprint_ok: bool, stamp_ok: bool, truncate: bool, production: bool, confirmed: bool, confirmed_production: bool) -> Result<(), CsvError>`.
    - Sıra: `locked` → `invalid_request` (ilk alan hatası, `detail` = yol) → `plan_changed` → `file_changed` → `!confirmed` → `confirmation_required` → `truncate && production && !confirmed_production` → `production_confirmation_required`.
    - **Onay her zaman istenir** (TRUNCATE'siz de). Üretim adı onayı **yalnız TRUNCATE ile** istenir. Ad yazdırma ön yüz bileşenidir; arka uç yalnız `confirmedProduction` bayrağını denetler (yedekleme/designer emsali).
    - `import_start` çağrı sırası:
      1. `guard(server)`: `UnknownServer` → `unknown_server`.
      2. `locked` denetimi: dosya açılmaz, bağlantı açılmaz.
      3. Doğrulama (format + istek; `probe` yalnız kilit geçtikten sonra).
      4. Kaynak ve `fingerprint`.
      5. `FileStamp` (`tokio::fs::metadata`; hata → `invalid_source`).
      6. Onaylar.
      7. `jobs.register(job_id)` (yinelenen → `invalid`).
      8. Yürütme.
    - `locked` kontrolünden önce yalnız registry okunur; `probe`, `metadata` ve `load_source` kilitten **sonra** gelir. Test bunu "kilitli sunucuda var olmayan yol + bağlı olmayan sunucu → yine `locked`" ile sabitler.
15. **İçe aktarma yürütme ve iş durumu** (`import.rs`, `jobs.rs`).
    - `JobCtl { state: AtomicU8 /* Running=0, Cancelled=1, Committing=2 */, late_cancel: AtomicBool, cancel: Mutex<Option<CancelHandle>>, notify: Notify }`.
      - `cancel()`: `Running → Cancelled` CAS başarılıysa `CancelHandle::cancel()` arka planda gönderilir (`tokio::spawn`) ve `notify_waiters` çağrılır. `Committing` görülürse yalnız `late_cancel = true` olur; COMMIT'e iptal isteği **gönderilmez**.
      - Yürütücü COMMIT'ten önce `Running → Committing` CAS yapar. CAS başarısızsa iptal yoluna gider.
    - `JobTable { jobs: Mutex<HashMap<Uuid, Arc<JobCtl>>> }`. Yöntemler: `register(id) -> Result<(Arc<JobCtl>, JobGuard), CsvError>`, `cancel(id) -> bool`, `cancel_all() -> usize`. `JobGuard` düşerken kaydı siler.
    - Yürütme `started` olayından **önce** iki adım yapar. Bunların hataları komut hatasıdır (ilk olaydan önce):
      1. `tokio::fs::File::open` (`invalid_source`).
      2. `open_dedicated(server, Target::Database(oid), Transfer { read_only: false, .. })`.
    - Sonrası her zaman `CsvSummary` + `finished` olayıdır.
    - Adımlar:
      1. `started` olayı. `BEGIN`.
      2. `truncate` ise `phase(truncate)` olayı + `truncate_sql`.
      3. `phase(copy)` olayı. `let sink = client.copy_in::<_, Cursor<Vec<u8>>>(&copy_from_sql(..))`; sink `std::pin::pin!` ile sabitlenir.
      4. `pump(reader, &mut Projector, &mut ChunkSink, &ctl, &mut progress)`: BOM, başlık tüketimi, `IN_SLICE` dilimleri ve `FLUSH_AT`'te `sink.send(Cursor::new(out))`.
      5. Her `await` `select!(biased; ctl.cancelled(), fut)` ile sarılır.
      6. İlerleme en çok `PROGRESS_EVERY = 250 ms`'de bir gönderilir: `progress { bytes: tüketilen girdi, totalBytes: Some(dosya boyutu), records: gönderilen }`.
      7. Dosya sonu: `Splitter::finish` (kapanmamış tırnak → `csv_shape`) → kalan `out` gönderilir → `sink.finish()` → `rows`.
      8. CAS `Running → Committing` → `phase(commit)` + `COMMIT`.
    - **Hata ya da iptal:** sink düşürülür (`CopyFail`); `ROLLBACK` `ROLLBACK_TIMEOUT = 2 s` ile denenir; bağlantı her durumda düşürülür.
    - **Sonuç kuralları:**
      - `cancelled`: bayrak kuruluyken gelen her hata, 57014 dahil.
      - `failed`: bayraksız 57014, yani başka oturumun iptali. İpucu verilmez (Belirsizlik hükmü B8).
      - `unknown`: `COMMIT` SQLSTATE'siz hatayla biter. İleti `UNKNOWN_OUTCOME_MSG` "Sonuç bilinmiyor; tabloyu denetleyin." (veri düzenleyici emsali).
      - `success` + `NOTE_LATE_CANCEL` "İptal geç kaldı; veri kaydedildi.": iptal COMMIT'ten sonra geldi (`late_cancel`).
    - `rows != records` (yalnız success) → `NOTE_ROWS_MISMATCH` "Gönderilen {N} kayıttan {M}'i eklendi; tetikleyiciler satır atlamış olabilir.".
    - `truncated = truncate && outcome == Success`.
    - Kanal: `EventSink::send` `false` dönerse `ctl.cancel()` çağrılır (yedekleme emsali).
    - Okuma hatası (akış ortası) → `failed`, `error = { sqlstate: None, message: READ_FAILED_MSG "Dosya okunurken hata oluştu." }`.
16. **Hata eşleme** (`errors.rs`; spec §3.8).
    - `pub(crate) fn parse_copy_context(where_: &str, relname: &str, columns: &[String]) -> Option<(u64, Option<String>)>`.
      - Satırlar arasında `COPY {relname}, ` önekiyle başlayan **ilk** satır bulunur. Önekten sonraki ilk ondalık sayı N'dir.
      - Kalan metin `, <tek sözcük> <kolon>` biçiminde başlıyor ve kolonun ardından `:` ya da satır sonu geliyorsa kolon alınır. Aday kolonlar bilinen listeden, uzun ad önce denenir.
      - Dil bağımsızdır; değer kısmı (`: "…"`) okunmaz ve saklanmaz.
    - `rescan_record(path, format, n, &ctl) -> Option<CsvFailedRecord>`. Aynı bölücü ve aynı `RecordRules` ile n'inci gönderilen kayıt bulunur.
      - Kaydın ham baytları `RAW_MAX = 4 KiB`'a kadar toplanır. Kesilirse `raw_truncated = true` olur.
      - Ham baytlar `decode` ile çözülür. Görünür kılma (`⟦U+202E⟧`) **ön yüzün** işidir ve önizlemeyle aynı işlevdir (Belirsizlik hükmü B4).
      - Tarama iptal bayrağını her dilimde denetler; olay göndermez.
    - `csv_shape` (alan sayısı ya da kapanmamış tırnak) istemcide yakalanır.
      - `error = { sqlstate: None, message: SHAPE_FIELDS_MSG | SHAPE_UNTERMINATED_MSG }`. İletiler spec §3.2 metinleridir ve yalnız sayı içerir.
      - `failed_record` aynı `rescan_record` ile doldurulur. İstemci kaydı bildiği için `column` yoktur.
    - **İpucu:** `pub(crate) fn hint_for(op: Op /*Import|Export*/, phase: Option<CsvPhase>, sqlstate: &str) -> Option<&'static str>`.
      - İçe aktarma tablosu spec §3.8'in aynısıdır: `HINT_22P02` … `HINT_25006`.
      - 0A000 evreye göre ayrılır: `Truncate` → `HINT_TRUNCATE_FK`, `Copy` → `HINT_RLS`.
      - Dışa aktarma: 42501 → `HINT_EXPORT_SELECT`; 22P05 → `HINT_EXPORT_ENCODING`.
      - İleti metni ayrıştırılmaz.
17. **Dışa aktarma yürütme** (`export.rs`; spec §3.9).
    - Kapılar: kayıtsız sunucu → doğrulama → kaynak + `fingerprint` → `check_target(path)` + `.tmp` oluşturma → `register(job_id)`. Kilit kapısı ve onay yoktur.
    - Hedef ya da `.tmp` hatası → komut hatası `config` + `EXPORT_TARGET_MSG` "Dosya yazılamadı; başka bir uygulamada açık olabilir.". Bu sabit ileti yolsuzdur; `check_target`'ın yol içeren iletisi atılır.
    - Akış:
      1. `open_dedicated(.., Transfer { read_only: true, lock_timeout_ms: 5000 })`.
      2. `started` → `phase(copy)`.
      3. `bom` ise `EF BB BF` yazılır.
      4. `copy_out(&copy_to_sql(..))` akışının her `Bytes` parçası `BufWriter<File>`'a yazılır.
      5. Aynı parça `Counter` ziyaretçisiyle (`Splitter` sayım kipi) kayıt sayılır. `rows = kayıtlar − (header ? 1 : 0)`.
      6. İlerleme: `progress { bytes: yazılan, totalBytes: None, records }`.
      7. Akış sonu: `flush` → `sync_all` → `rename(tmp, path)`.
    - Hata ya da iptal: akış düşürülür; `.tmp` silinir; hedefe dokunulmaz. Yazma ya da `rename` hatası → `failed`, `error = { sqlstate: None, message: EXPORT_WRITE_MSG "Dosya yazılırken hata oluştu; hedef dosyaya dokunulmadı." }`.
    - Sonuç: `CsvSummary { records = rows, rows: Some(rows), output_path: Some(path), failed_record: None, truncated: false }`.
    - **Satır sonu `\n`'dir** (COPY). Bu §13'e yazılır; ön yüz ipucu 33b'dedir.
18. **Komutlar ve hata kodları** (`src-tauri/src/csv.rs`; spec §3.10 tablosu birebir).
    - Komutlar: `csv_inspect(path, format)`, `csv_target(server_id, database_oid, object)`, `csv_import_plan(server_id, database_oid, request)`, `csv_import_start(server_id, database_oid, request, job_id, confirmed, confirmed_production, on_event: Channel<CsvEvent>)`, `csv_export_start(server_id, database_oid, request, job_id, on_event)` ve `csv_cancel(job_id)`.
    - `csv_cancel` bilinmeyen kimliği yok sayar.
    - Her gövde `Box::pin(state.csv.<yöntem>(…)).await.map_err(ErrorPayload::from)` kalıbını izler.
    - `CsvError` (`error.rs`): `Core(pgt_core::Error)` | `Locked` | `InvalidRequest { path: String, message: String }` | `PlanChanged` | `FileChanged` | `ConfirmationRequired` | `ProductionConfirmationRequired` | `InvalidSource { hint: Option<&'static str> }` | `DuplicateJob` | `Config(&'static str)`.
    - `impl From<&CsvError> for ErrorPayload`:
      - `Core` mevcut dönüşüme gider: `not_connected`, `unknown_server`, `not_found`, ….
      - Diğerleri: `locked`, `invalid_request` (`detail` = yol), `plan_changed`, `file_changed`, `confirmation_required`, `production_confirmation_required`, `invalid_source` (Windows paylaşım ihlali `raw_os_error() == Some(32 | 33)` → `hint = "Dosya başka bir uygulamada açık olabilir."`), `invalid`, `config`.
      - İletiler sabittir: yol, ad ve değer içermez.
    - `AppState.csv: Arc<CsvManager>`. `cancel_all` hem `on_page_load` hem `RunEvent::Exit` kancalarına eklenir; çıkıştaki 500 ms bekleme koşulu `csv_cancels > 0`'ı da kapsar.
19. **Günlük ve gizlilik** (spec §6).
    - Her komut en çok bir `tracing::debug!` satırı yazar; iş sonunda bir `tracing::info!` yazılır.
    - Alanlar: `kind = "csv_inspect" | "csv_target" | "csv_import_plan" | "csv_import" | "csv_export"`, `outcome`, `sqlstate`, `bytes`, `records`, `elapsed_ms`, hata `code`.
    - Yol, dosya adı, tablo/kolon adı, hücre, başlık, ham kayıt, PG `message`/`detail`/`CONTEXT` ve SQL **asla** yazılmaz.
    - `split.rs`, `decode.rs`, `validate.rs`, `mapping.rs`, `sql.rs`, `errors.rs` ve `inspect.rs` içinde `tracing::` yoktur; yalnız `lib.rs` (yönetici), `import.rs` ve `export.rs` yazar.
    - Dosya içeriği diske (ön bellek, geçici dosya) yazılmaz. Dışa aktarmanın `.tmp`'si hedefin kendisidir.
20. **Bindingler ve ön yüz.**
    - Beklenen yeni dosyalar: `CsvEncoding.ts`, `CsvFormat.ts`, `FileStamp.ts`, `CsvSuggestion.ts`, `CsvPreview.ts`, `CsvPreviewRow.ts`, `CsvPreviewCell.ts`, `CsvShapeError.ts`, `CsvTarget.ts`, `CsvImportRequest.ts`, `CsvExportRequest.ts`, `CsvPlan.ts`, `CsvPhase.ts`, `CsvOutcome.ts`, `CsvDbError.ts`, `CsvFailedRecord.ts`, `CsvSummary.ts`, `CsvEvent.ts`.
    - İçeriği değişen dosya beklenmez (`DataSource.ts`, `ObjectRef.ts`, `FieldError.ts`, `Risk.ts` aynı kalır). Değişirse durulur ve nedeni raporlanır.
    - Hiçbir `.ts`/`.tsx` dosyası bu planda değişmez. Yeni bindingler hiçbir yerden içe aktarılmaz; bu yüzden **tembel derleme uyumu** kendiliğinden korunur.
    - Ana paket **tam 125,191 B**, başlangıç **152,864 B** kalır (`npm run bundle:check`); `__vite__mapDeps` 44.
21. **Kapsam dışı (spec §11 + bu plan):** spec §11'in tamamı geçerlidir. Ek olarak şunlar 33a'da yoktur:
    - Performans ölçümü (§7). Yalnız `tauri build` exe'si ile yapılır, GUI'yi ister ve 33b smoke'undadır.
    - Ön yüz modelleri, menü ve ana paket telafisi (33b).

## Global Constraints

- PG **10–18** vanilla.
- Tanımlayıcı ve değer yerleştirmeleri yalnız `quote_ident`/`quote_literal`/`qualified` ile yapılır.
- COPY parametre almaz. Bu yüzden Karar 9 (seçenek izin kuralları) ve Karar 10 (kolon adı birebir `load_source` eşleşmesi) **tek savunmadır**.
- İnsta testleri düşmanca adlarla (`a"b`, `x'); DROP`, `İ`, boşluklu, ters bölü) ve sabitlerle üretilen ifadeleri sabitler.
- Üretilen her ifade tek ifadedir ve sonunda `;` yoktur.
- **Transaction:** içe aktarma tek transaction'dır: `BEGIN` → [`TRUNCATE`] → `COPY` → `COMMIT`. `COMMIT` yalnız `finish` başarılıyken ve iş durumu `Running → Committing` geçişi başarılıysa gönderilir. Diğer her yolda `ROLLBACK` denenir ve bağlantı kapanır. Parçalı commit yoktur.
- **Koruma:**
  - Kilitli sunucuda içe aktarma, dosya ve bağlantı açılmadan `locked` ile reddedilir.
  - Onay her zaman istenir.
  - TRUNCATE + üretim sunucusunda `confirmedProduction` (sunucu adı yazılarak; kullanıcı kararı) gerekir.
  - Onaylar arka uçta yeniden denetlenir; ön yüz güvenilmez.
  - Dışa aktarma kilitte serbesttir; oturum salt okunurdur.
- **Gizlilik (Karar 19):**
  - Dosya içeriği, önizleme hücreleri, başlık adları, hatalı kayıt metni, PG `message`/`detail`/`CONTEXT`, yol, tablo ve kolon adları ile SQL `tracing`'e, `ErrorPayload`'a (kendi kodlarımız), diske, insta anlık görüntülerine (yalnız SQL ve sabit iletiler girer) ve `Debug` çıktısına **girmez**.
  - Günlük testi (Task 9) ayırt edici işaretlerle bunu doğrular: dosya değeri `pgt_csv_deger_k4`, tablo adı `pgt_csv_ad_q9`, kolon adı `pgt_csv_kolon_z2`, dosya yolu parçası `pgt_csv_yol_m7`.
  - **Gizli değer kaydı:** parola ya da bağlantı dizgesi bu planda hiç işlenmez. `open_dedicated` oturum parolasını kendisi kullanır; değer `pgt-csv`'ye girmez.
- **Bellek:** içe aktarmada `out.len() ≤ OUT_MAX` ve okuma tamponu `READ_BUF` olur; kayıt biriktirilmez. Önizleme en çok 1 MiB + 50 × K × 4 KiB hücre tutar. Dışa aktarma parçaları doğrudan `BufWriter`'a gider.
- **Docker:**
  - Yalnız `MATRIX` kullanılır (scratchpad kopyası, `-SkipPerf`). Yalnız **`pgt-matrix-*`** geçici kapsayıcılarına dokunulur; bitince silinir. Başka kapsayıcılara dokunulmaz.
  - `PGT_TEST_URLS` yalnız test komutunun ortamındadır.
  - Test nesneleri ayrı test veritabanlarında (`pgt_csv_<ana sürüm>_<etiket>`, `ENCODING 'UTF8' TEMPLATE template0`) ve `guarded` temizliğiyle (veritabanları → test rolleri) tutulur.
  - Geçici dosyalar `tempfile::TempDir`'dedir.
  - Büyük dosyalı testler (iptal ~200 MB) dosyayı kendisi üretir ve siler; depoya fikstür girmez. Küçük fikstürler (çok satırlı tırnak, LATIN1/WIN1254 baytları) testte bayt dizisi olarak üretilir; ikili dosya commit edilmez.
- `ts-rs`, `Box::pin` (Tauri komut gelecekleri kutulanır) ve git worktree yasağı geçerlidir.
- **Bindingler:** `cargo test`, `src/ipc/bindings/*.ts`'i LF ile yeniden yazar. Gürültü `git checkout -- src/ipc/bindings/` ile geri alınır. **Yalnız yeni** ve **içeriği değişen** binding dosyaları CRLF'e çevrilerek commit edilir. Beklenen liste Karar 20'dedir.
- Depodaki dosyalar CRLF'dir; düzenlemeler satır sonunu korur. Yeni `.rs`/`.sql`/`.toml`/`.json` dosyaları çevre kuralını izler: CRLF ise CRLF; Task 1 `crates/pgt-backup` dosyalarına bakıp aynısını yapar.
- Crate geneli `cargo fmt` çalıştırılmaz; yalnız yeni crate `cargo fmt -p pgt-csv` ile biçimlenebilir.
- Commit eki: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Yorumlar Türkçedir ve çevredeki yoğunluktadır.
- `graphify-out/` ve `.superpowers/` commit edilmez.
- `main`'e birleştirme **yalnız kullanıcı onayıyla** yapılır.

## Review Focus

- **Bölücünün PG'ye sadakati:**
  - Tırnak alanın ortasında da açılır.
  - `e ≠ q` kaçışı yalnız `q`/`e` önünde geçerlidir.
  - `\r\n`/`\r`/`\n` ve tırnak içi satır sonları doğru işlenir.
  - Tek baytlık ileri bakış her parça sınırında aynı sonucu verir (özellik testi).
  - Karşılaştırmalı Docker testinde istemci izdüşümü ile ham `copy_in` aynı satırları verir.
- **İzdüşümün ham dilimi koruması:** baytlar değişmez. `\.` koruması yalnız tek seçili alanlı tam `\.` kaydında ve değeri koruyarak çalışır. `out.len() ≤ OUT_MAX`.
- **Hep ya da hiç:** hata, iptal, `csv_shape` ve kanal kopması her durumda `ROLLBACK` + bağlantı kapanışıyla sonuçlanır. Durum makinesi (`Running/Cancelled/Committing`) COMMIT ile iptal arasındaki yarışı kapatır. `unknown` yalnız SQLSTATE'siz COMMIT hatasıdır. TRUNCATE'li başarısız yükleme eski satırları geri getirir.
- **Kapı sırası:** kilit her şeyden önce gelir (dosya, bağlantı ve katalog yok). Onay TRUNCATE'siz de istenir. Üretim adı onayı yalnız TRUNCATE ile istenir. `fingerprint`/`fileStamp` denetlenir.
- **SQL güvenliği:** yalnız `load_source` kolon adları kabul edilir. Seçenek izin kuralları uygulanır. Sabitler `quote_literal` ile yazılır (TAB, `'`, `\`). `ONLY` kuralı (`r` evet, `p` hayır). `PROGRAM`/dosya yolu üretilemez.
- **Hata satırı:** `CONTEXT` ayrıştırıcısı dil bağımsızdır ve virgüllü tablo adını kaldırır. PG'nin N'i gönderilen kayıttır (çok satırlı alan Docker fikstürü). Yeniden tarama aynı kuralları (BOM, başlık, boş satır) uygular.
- **Kodlama tabloları:** her bayt PG `convert_from` ile karşılaştırılır; tanımsız bayt PG hatasıyla eşleşir.
- **Gizlilik:** `Debug` elle yazılır. Günlükte ad, yol ve değer yoktur. `check_target` iletisi aktarılmaz. PG iletisi yalnız `CsvSummary.error` içinde, kullanıcıya gider.
- **Ana paket:** bayt değişmez. Yeni TS dosyası yalnız bindinglerdir.

---

## Dosya Yapısı

| Dosya | Sorumluluk |
|---|---|
| `Cargo.toml` (kök), `Cargo.lock` | Üye ve çalışma alanı bağımlılığı |
| `crates/pgt-csv/Cargo.toml` (yeni) | Karar 1 |
| `crates/pgt-csv/src/lib.rs` | `CsvManager`, `EventSink`, yeniden dışa aktarımlar, günlük |
| `crates/pgt-csv/src/model.rs` | Karar 3 türleri, elle `Debug` |
| `crates/pgt-csv/src/error.rs` | `CsvError`, `ErrorPayload` dönüşümü, sabit iletiler |
| `crates/pgt-csv/src/split.rs` | `Dialect`, `Splitter`, `Visitor`, `RecordRules`, `Projector`, `Counter`, `quote_raw`, `unquote`, `strip_bom` |
| `crates/pgt-csv/src/decode.rs` | Çözücüler, 6 tablo, öneriler |
| `crates/pgt-csv/src/inspect.rs` | `csv_inspect`, `probe_field_count`, `FileStamp` okuma |
| `crates/pgt-csv/src/validate.rs` | Karar 9 |
| `crates/pgt-csv/src/mapping.rs` | Karar 10 |
| `crates/pgt-csv/src/target.rs`, `src/sql/csv_target_extra.sql` | Karar 11 |
| `crates/pgt-csv/src/sql.rs` (+ `snapshots/`) | Karar 12 |
| `crates/pgt-csv/src/plan.rs`, `src/gate.rs` | Karar 13–14 |
| `crates/pgt-csv/src/jobs.rs` | `JobCtl`, `JobTable`, `JobGuard` |
| `crates/pgt-csv/src/import.rs` | Karar 15 (`pump`, `ChunkSink`) |
| `crates/pgt-csv/src/errors.rs` | Karar 16 (`parse_copy_context`, `rescan_record`, `hint_for`) |
| `crates/pgt-csv/src/export.rs` | Karar 17 |
| `crates/pgt-csv/tests/common/mod.rs` | `servers()`, `guarded`, `db_name`, `manager(locked, label)`, `admin`, dosya üreticileri |
| `crates/pgt-csv/tests/{decode_tables,validate_pg,import,export,matrix_extra,logging}.rs`, `tests/fixtures/mapping_cases.json` | Docker ve sözleşme testleri |
| `crates/pgt-core/src/connection.rs` | `SessionProfile::Transfer` |
| `crates/pgt-query/src/export.rs` | `tmp_path`/`check_target` → `pub` |
| `src-tauri/Cargo.toml`, `src-tauri/src/{csv.rs (yeni), main.rs, state.rs}` | Komutlar, kayıt, `AppState.csv`, `cancel_all` |
| `src/ipc/bindings/Csv*.ts`, `FileStamp.ts` (yeni) | ts-rs çıktısı |
| `docs/smoke-test.md`, `docs/testing.md`, spec | Notlar, durum, §13 sözleşme notları |

---

### Task 1: Crate iskeleti, model, hata türü, `SessionProfile::Transfer`

**Dosyalar:**
- Oluştur: `crates/pgt-csv/{Cargo.toml, src/lib.rs, src/model.rs, src/error.rs, src/jobs.rs}`. Diğer modüller boş `//!` başlıklı dosyalardır.
- Değiştir: kök `Cargo.toml`, `crates/pgt-core/src/connection.rs`, `crates/pgt-query/src/export.rs` (iki `pub`).

**Arayüzler:**

```rust
// pgt-core connection.rs
pub enum SessionProfile { /* mevcutlar */, Transfer { read_only: bool, lock_timeout_ms: u32 } }
const TRANSFER_APPLICATION_NAME: &str = "pg-tools csv";
pub const MAX_TRANSFER_LOCK_TIMEOUT_MS: u32 = 600_000;
// pgt-csv lib.rs
pub struct CsvManager { mgr: Arc<ConnectionManager>, registry: Arc<RwLock<Registry>>, jobs: JobTable }
impl CsvManager {
    pub fn new(mgr: Arc<ConnectionManager>, registry: Arc<RwLock<Registry>>) -> Self;
    pub fn cancel(&self, job_id: Uuid) -> bool;
    pub fn cancel_all(&self) -> usize;
}
pub trait EventSink: Send { fn send(&mut self, e: CsvEvent) -> bool; }
// jobs.rs
pub(crate) struct JobCtl { /* Karar 15 */ }
impl JobCtl { pub fn cancel(&self); pub fn is_cancelled(&self) -> bool; pub fn begin_commit(&self) -> bool;
              pub fn late_cancel(&self) -> bool; pub fn set_cancel_handle(&self, h: CancelHandle); pub async fn cancelled(&self); }
pub(crate) struct JobTable; pub(crate) struct JobGuard;
// error.rs
pub enum CsvError { /* Karar 18 */ }
impl From<&CsvError> for ErrorPayload; impl From<CsvError> for ErrorPayload; impl From<pgt_core::Error> for CsvError;
```

- [ ] **Adım 1: Başarısız testler.**
  - `connection.rs` birim testleri:
    - `profile_session_options(Transfer { read_only: false, lock_timeout_ms: 5000 })` metni yazma ayarlarını, `lock_timeout=5000`'i ve `standard_conforming_strings=on`'u içerir, `DateStyle` içermez.
    - `read_only: true` olunca dört ek ayar gelir (`DateStyle=ISO`, `IntervalStyle=postgres`, `extra_float_digits=3`, `bytea_output=hex`) ve `default_transaction_read_only=on` olur.
    - `profile_session_sets` aynı ayarları aynı değerlerle verir. Tablo testi her ayarın iki işlevde de bulunduğunu karşılaştırır.
    - `application_name` = `pg-tools csv`.
    - `validate_profile`: 600000 kabul edilir; 600001 → `Invalid` (ileti `600000` içerir); 0 kabul edilir.
  - `model.rs` serde/ts testleri:
    - `CsvFormat::default()` JSON'u `{"delimiter":",","quote":"\"","escape":"\"","header":true,"nullString":"","encoding":"UTF8"}` olur.
    - `CsvEncoding` sekiz değerin dizeleri doğrudur; bilinmeyen `"SJIS"` seri çözümde hata verir.
    - `CsvImportRequest`'te `lockTimeoutMs` eksikse değer 5000 olur.
    - `CsvEvent::Finished(summary)` JSON'unun `event` alanı `"finished"`'dir ve `outcome`, `records`, `failedRecord` en üst düzeydedir. `Progress`'te `totalBytes: null` olur.
    - `CsvPhase`/`CsvOutcome` snake_case'tir.
  - `Debug` testleri: `format!("{:?}")` çıktısında `pgt_csv_deger_k4` (hücre, ham kayıt, başlık, ileti) ve `pgt_csv_yol_m7` (yol) yoktur; sayılar vardır.
  - `error.rs`: her varyantın `code` değeri spec §3.10 listesiyle eşleşir. `InvalidRequest` → `detail = Some(path)`. `InvalidSource { hint: Some(..) }` → `hint` doludur. İletilerde yol yoktur.
  - `jobs.rs` (tokio testleri):
    - `cancel` → `is_cancelled`; ardından `begin_commit()` → `false`.
    - `begin_commit()` → `true`; sonra `cancel()` → `late_cancel() == true` ve CancelHandle gönderilmez (sahte gönderim sayacı, `#[cfg(test)]` kancası).
    - Yinelenen `register` → `DuplicateJob`.
    - `JobGuard` düşünce kayıt silinir.
    - `cancel_all` sayısı doğrudur.
    - `cancelled().await` iptalden sonra döner.
- [ ] **Adım 2–3:** Başarısızlığı gör; uygula. `pgt-query`'de `tmp_path`/`check_target` `pub` yapılır; mevcut testler değişmez.
- [ ] **Adım 4: Doğrula.**
  - `cargo test -p pgt-csv -p pgt-core -p pgt-query` (Docker'sız) ve `cargo clippy --workspace --all-targets -- -D warnings` geçer.
  - `git diff Cargo.lock` yalnız `pgt-csv` girdisini gösterir (Karar 1). Başka paket girerse durulur.
  - Bindingler üretilir. `git checkout -- src/ipc/bindings/` ile gürültü geri alınır. Yeni dosyalar (Karar 20) CRLF'e çevrilir.
  - `Finished` ts çıktısı `{ "event": "finished" } & CsvSummary` biçimindedir. Değilse Karar 3'teki yedek uygulanır.
- [ ] **Adım 5: Commit** (`feat(csv): pgt-csv iskeleti, model ve hata türü, Transfer oturum profili`).

---

### Task 2: Bölücü (`split.rs`)

**Dosyalar:** Değiştir `crates/pgt-csv/src/split.rs`.

**Arayüzler:**

```rust
pub(crate) struct Dialect { pub d: u8, pub q: u8, pub e: u8 }
pub(crate) trait Visitor { fn bytes(&mut self, field: u32, data: &[u8]); fn field_end(&mut self, field: u32, quoted: bool); fn record_end(&mut self, r: &RecordEnd); }
pub(crate) struct RecordEnd { pub fields: u32, pub start_line: u64, pub empty: bool }
pub(crate) struct Unterminated { pub start_line: u64 }
pub(crate) struct Splitter;
impl Splitter { pub fn new(d: Dialect) -> Self; pub fn feed(&mut self, input: &[u8], v: &mut impl Visitor);
                pub fn finish(&mut self, v: &mut impl Visitor) -> Result<(), Unterminated>; pub fn line(&self) -> u64; }
pub(crate) enum RecordVerdict { Header, Skip, Data { record: u64 }, Shape { record: u64, expected: u32, found: u32 } }
pub(crate) struct RecordRules { header: bool, k: Option<u32>, sent: u64, empty_skipped: u32 }
impl RecordRules { pub fn new(header: bool, k_hint: Option<u32>) -> Self; pub fn judge(&mut self, r: &RecordEnd) -> RecordVerdict; }
pub(crate) struct Projector { /* selected, out, rules, dot guard */ }
impl Projector { pub fn new(d: Dialect, header: bool, selected: Vec<bool>) -> Self; pub fn take_out(&mut self) -> Vec<u8>;
                 pub fn out_len(&self) -> usize; pub fn records(&self) -> u64; pub fn error(&self) -> Option<ShapeFailure>; }
pub(crate) struct Counter { /* yalnız kayıt ve satır; isteğe bağlı hedef kayıt n için ham bayt (≤ RAW_MAX) */ }
pub(crate) fn quote_raw(raw: &[u8], d: &Dialect) -> Vec<u8>;
pub(crate) fn unquote(raw: &[u8], d: &Dialect) -> Vec<u8>;
pub(crate) fn strip_bom(head: &[u8], enc: CsvEncoding) -> (bool /*bom*/, usize /*atla*/);
pub(crate) const READ_BUF: usize = 256 * 1024; pub(crate) const IN_SLICE: usize = 64 * 1024;
pub(crate) const FLUSH_AT: usize = 128 * 1024; pub(crate) const OUT_MAX: usize = 256 * 1024; pub(crate) const RAW_MAX: usize = 4096;
```

- Karar 4–6. `ShapeFailure { record: u64, line: u64, kind: Fields { expected, found } | Unterminated }`.
- Örnek beklenen çıktı: `ab"c,d"e` tek alandır, `unquote` → `abc,de`. `e = '\\'`, `q = '"'` için `"a\"b"` → `a"b` ve `"a\b"` → `a\b`. `"a""b"` (e = q) → `a"b`.

- [ ] **Adım 1: Başarısız testler (saf).** Kayıt ziyaretçisi `Collect`, `(alan ham baytları, quoted)` listelerini ve `start_line`'ı toplar.
  - **RFC 4180 tabanı:** düz alanlar, tırnaklı ayırıcı, `""`, boş tırnaklı alan `""` (`quoted = true`, 0 bayt değil: ham `""`), sonda satır sonu yok.
  - **PG farkları:**
    - Tırnak alan ortasında açılır (`ab"c,d"e`).
    - `e ≠ q`: `\"` ve `\\` veridir, `\x` iki bayt veridir.
    - Tırnak dışı kaçış düz veridir.
    - `'` tırnak ve `\` ayırıcı seçimleri çalışır.
    - TAB ayırıcı çalışır.
  - **Satır sonları:**
    - LF, CRLF ve yalnız CR kayıt bitirir.
    - Karışık satır sonlu dosyada her biri kayıt bitirir ve gönderilen çıktı `\n`'dir.
    - Tırnak içi CR/LF veridir ve fiziksel satır sayacını artırır (`start_line` doğrudur).
    - `\r` parça sonunda kalırsa ardından gelen `\n` yutulur.
  - **`RecordRules`:**
    - K başlıktan ya da ilk kayıttan alınır; ilk kayıt boşsa K = 1.
    - K > 1 iken boş satır `Skip` olur ve sayılır.
    - K = 1 iken boş satır `Data` olur (tek boş tırnaksız alan).
    - Alan sayısı uyuşmazlığı → `Shape { record, expected, found }`. İleti `SHAPE_FIELDS_MSG` "Kayıt {R} (satır {L}): {K} alan bekleniyordu, {M} bulundu.".
    - Kapanmamış tırnak → `finish` `Err` döner. İleti `SHAPE_UNTERMINATED_MSG` "Kayıt {R} (satır {L}'de başlayan) kapanmamış tırnakla bitiyor.".
    - `record` başlığı ve atlanan satırları saymaz (Karar 6).
  - **BOM:**
    - `strip_bom` UTF8'de `(true, 3)`, WIN1254'te `(true, 0)` döner; BOM yoksa `(false, 0)`.
    - BOM yalnız dosya başında atlanır; ikinci parça başındaki `EF BB BF` veridir.
  - **Parça sınırı özellik testi:**
    - Girdi kümesi: yukarıdaki her vaka ve birleşik bir zor fikstür (çok satırlı tırnak, `e ≠ q`, CR, CRLF, boş satırlar, `\.`).
    - Her girdi **her bayt konumundan** iki parçaya bölünür. Ayrıca 1 baytlık parçalarla beslenir.
    - Toplanan alanlar, `quoted` bayrakları, `start_line`'lar, kayıt ve satır sayıları ve `finish` sonucu tek parçalı beslemeyle aynıdır.
  - **İzdüşüm:**
    - Tüm alanlar seçiliyken çıkış alanlarının ham baytları girdiyle aynıdır (tırnak ve kaçışlar dahil).
    - Kayıt sonları `\n`'dir.
    - Seçili alt küme `[false, true, true]` ise yalnız 2. ve 3. alan `d` ile birleşir.
    - Atlanan boş satır çıkışa hiçbir şey yazmaz.
    - Başlık çıkışa girmez.
  - **`\.` koruması:**
    - K = 1 ve tırnaksız `\.` → `"\."`.
    - `e = '.'` → `"\.."`; `unquote` sonucu `\.` olur.
    - Tırnaklı `"\."` olduğu gibi kalır.
    - `\.x` ve `a\.` korunmaz.
    - K = 2 ve tek seçili alan `\.` → korunur; iki seçili alan `\.,x` → korunmaz.
    - Parça sınırı `\` ile `.` arasına düşse de doğru çalışır.
  - **Bellek sınırı (saf):** 8 MiB ve 64 MiB'lık üretilmiş akışlar Karar 5 döngüsüyle (`IN_SLICE` dilimleri, `FLUSH_AT`) işlenir. Akışlar karışık kayıtlıdır ve en kötü durum olarak her satırı `\.` olan dosyayı içerir. Her dilimden sonra `out_len() ≤ OUT_MAX` tutar ve iki boyutta en büyük `out` aynıdır (dosya boyutundan bağımsız).
  - **`Counter`:** n'inci gönderilen kaydın `start_line`'ı ve ham baytları alınır; 5000 baytlık kayıt 4096'da kesilir ve `truncated` bayrağı kurulur. Çok satırlı tırnaklı alanlardan sonra satır numarası doğrudur.
- [ ] **Adım 2–4:** Uygula; `cargo test -p pgt-csv`, clippy.
- [ ] **Adım 5: Commit** (`feat(csv): PG uyumlu akışlı CSV bölücü, izdüşüm ve sayım kipleri`).

---

### Task 3: Çözücüler, öneriler ve `csv_inspect`

**Dosyalar:**
- Değiştir: `crates/pgt-csv/src/{decode.rs, inspect.rs, lib.rs}`.
- Oluştur: `crates/pgt-csv/tests/common/mod.rs`, `tests/decode_tables.rs`.

**Arayüzler:**

```rust
pub(crate) fn decode(bytes: &[u8], enc: CsvEncoding) -> (String, bool);
pub(crate) fn table(enc: CsvEncoding) -> Option<&'static [Option<char>; 128]>;   // Utf8/Latin1 → None
pub(crate) fn suggest_encoding(head: &[u8], bom: bool) -> CsvEncoding;
pub(crate) fn suggest_delimiter(head: &[u8], q: u8) -> char;
pub(crate) async fn file_stamp(path: &Path) -> Result<FileStamp, CsvError>;            // InvalidSource
pub(crate) async fn read_head(path: &Path, max: usize) -> Result<Vec<u8>, CsvError>;
pub(crate) async fn probe_field_count(path: &Path, f: &CsvFormat) -> Result<Option<u32>, CsvError>;
impl CsvManager { pub async fn inspect(&self, path: &str, format: &CsvFormat) -> Result<CsvPreview, CsvError>; }
#[doc(hidden)] pub fn decode_table_for_test(enc: CsvEncoding) -> Vec<Option<char>>;   // Docker testi için
```

- Karar 7–8. `inspect` sırası:
  1. `validate_format` (Task 4'te tamamlanır; bu görevde geçici olarak yalnız `Dialect` kurulabilirliği denetlenir).
  2. Yol mutlak değil → `InvalidRequest { path: "path" }`.
  3. `metadata` (klasör → `InvalidSource`).
  4. `read_head(PREVIEW_BYTES)`.
  5. `strip_bom`, `Splitter` + `PreviewCollector`, `decode`.
- `io::ErrorKind` sınıflaması: `NotFound`, `PermissionDenied` ve Windows paylaşım ihlali (32/33) → `InvalidSource` (paylaşım ihlalinde ipucuyla).

- [ ] **Adım 1: Başarısız testler (saf + tempfile).**
  - `decode`:
    - LATIN5 ve WIN1254'te `ğüşıöçİĞŞ` baytları doğru çözülür.
    - LATIN1 özdeştir.
    - LATIN9 0xA4 → `€`.
    - WIN1252 0x80 → `€`, 0x81 → `None` ve `invalid` olur.
    - WIN1251 0xC0 → `А`.
    - WIN1250 0x8A → `Š`.
    - UTF-8 geçersiz bayt → U+FFFD ve `invalid` olur.
  - `suggest_encoding`: BOM → UTF8; geçerli UTF-8 → UTF8; WIN1254 Türkçe baytları → WIN1254; 1 MiB sınırında yarım kalan çok baytlı dizi → UTF8.
  - `suggest_delimiter`: `a;b;c` → `;`; tırnak içindeki `;` sayılmaz; eşitlik → `,`; TAB → `\t`; `|` doğru önerilir.
  - `inspect` (tempfile):
    - Query Tool dışa aktarma biçimi (BOM, `;`, CRLF, başlık) → `bom = true`, `suggested = {UTF8, ";"}`, başlık adları doğru (BOM başlığa girmez), `field_count = K`.
    - NULL ile `""` ayrımı: tırnaksız boş → `null = true`; `""` → `null = false, quoted = true`.
    - NULL dizgesi `\N` → eşleşen tırnaksız alan `null` olur.
    - 60 kayıtlık dosya → 50 satır ve `truncated` olur.
    - 1 MiB'ı aşan dosyada yarım kayıt gösterilmez ve `truncated` olur.
    - Alan sayısı uyuşmayan 7 kayıt → ilk 5 `shape_errors`.
    - Boş satırlar `empty_lines_skipped` ile sayılır.
    - 300 karakterlik hücre 200 karakterde kesilir ve `truncated` olur.
    - BOM + WIN1254 seçili → `bom = true` ve ilk başlık BOM baytlarını içerir (U+FFFD + `invalid_bytes`).
    - Var olmayan yol → `invalid_source`; klasör → `invalid_source`; göreli yol → `invalid_request` (`path`). İletilerde yol yoktur.
    - `file_stamp` sonucu `metadata`'yla eşittir.
  - `probe_field_count`: başlıklı → başlık K'si; başlıksız → ilk kayıt; 1 MiB'ta bitmeyen ilk kayıt → `None`.
- [ ] **Adım 2:** Docker testi (`tests/decode_tables.rs`, `encoding_tables_match_pg_convert_from`, her sunucuda).
  - Test veritabanı UTF8'dir.
  - `CREATE FUNCTION pg_temp.try_conv(b int, enc text) RETURNS text LANGUAGE plpgsql AS $$ BEGIN RETURN convert_from(decode(lpad(to_hex(b), 2, '0'), 'hex'), enc); EXCEPTION WHEN OTHERS THEN RETURN NULL; END $$`
  - `SELECT b, pg_temp.try_conv(b, $1) FROM generate_series(128, 255) b ORDER BY b` sorgusu 7 kodlamanın her biri için çalıştırılır (LATIN1 dahil).
  - Sonuç `decode_table_for_test` (LATIN1 için özdeşlik) ile **bayt bayt** karşılaştırılır: NULL ↔ `None`, aksi tek karakter eşit.
  - Fark, sürüm + kodlama + bayt (değer değil) olarak raporlanır.
  - Ek: ASCII 0x01–0x7F her kodlamada özdeştir (aynı işlev, `generate_series(1, 127)`).
- [ ] **Adım 3–4:** Uygula. Tablolar PG'ye göre düzeltilir (Karar 8). `cargo test -p pgt-csv`, clippy, `MATRIX` (matris tüm test ikililerini koşar).
- [ ] **Adım 5: Commit** (`feat(csv): önizleme, kodlama tabloları ve öneriler; PG convert_from ile bayt bayt doğrulama`).

---

### Task 4: Doğrulayıcı, eşleme ve `csv_target`

**Dosyalar:**
- Değiştir: `crates/pgt-csv/src/{validate.rs, mapping.rs, target.rs, lib.rs}`.
- Oluştur: `src/sql/csv_target_extra.sql`, `tests/fixtures/mapping_cases.json`, `tests/validate_pg.rs`, `tests/import.rs` (yalnız `csv_target` vakaları; Task 6 genişletir).

**Arayüzler:**

```rust
pub fn validate_format(f: &CsvFormat) -> Vec<FieldError>;
pub(crate) fn validate_import(req: &CsvImportRequest, src: &DataSource, k: Option<u32>) -> Vec<FieldError>;
pub(crate) fn validate_export(req: &CsvExportRequest, src: &DataSource) -> Vec<FieldError>;
pub(crate) fn validate_mapping(mapping: &[Option<String>], src: &DataSource, k: Option<u32>) -> Vec<FieldError>;
pub fn target_columns(src: &DataSource) -> Vec<&DataColumn>;
pub struct AutoMap { pub mapping: Vec<Option<String>>, pub ambiguous: Vec<u32> }
pub fn auto_map_by_name(header: &[String], src: &DataSource) -> AutoMap;
pub fn map_by_order(k: u32, src: &DataSource) -> AutoMap;
pub(crate) struct TargetExtra { pub rls_active: bool, pub can_truncate: bool, pub has_triggers: bool, pub has_rules: bool }
impl CsvManager { pub async fn target(&self, server: Uuid, db_oid: u32, object: ObjectRef) -> Result<CsvTarget, CsvError>;
                  async fn load_target(&self, server: Uuid, db_oid: u32, object: ObjectRef) -> Result<(DataSource, TargetExtra), CsvError>; }
pub const CSV_ONLY_TABLE_MSG: &str; pub const SYSTEM_TABLE_MSG: &str;
```

- Karar 9–11. `load_target` `load_source` ile ek sorguyu **aynı** `mgr.run` kapanışında çalıştırır (tek havuz bağlantısı).
- `production` registry'deki `ServerConfig::is_production()`'dan gelir.

- [ ] **Adım 1: Başarısız testler (saf).**
  - `validate_format` tablosu (spec §3.4'ün her satırı; yol + ileti birebir):
    - Kabul edilenler: `,` `;` `\t` `|` `'` `\`.
    - Reddedilenler: `""`, `,,`, `\r`, `\n`, `\0`, `ş` (çok bayt), 0x7F.
    - Tırnak: boşluk reddedilir (0x21–0x7E); ayırıcıyla aynı tırnak reddedilir.
    - Kaçış tırnakla aynı olabilir.
    - NULL dizgesi: 64 bayt kabul, 65 ret; TAB ret; ayırıcı ya da tırnak içeren ret; `\.` ret; `\N` kabul.
  - `validate_import`/`validate_export`:
    - `lockTimeoutMs` 600001 ret.
    - Göreli `path` ret.
    - `bom` + WIN1254 → `format.encoding`.
    - `columns` boş, bilinmeyen ya da yinelenen ret.
  - `validate_mapping`:
    - Uzunluk ≠ K → `mapping`; `k = None` iken uzunluk denetlenmez.
    - Hepsi `None` → `mapping`.
    - Bilinmeyen ad → `mapping[i]` "Kolon bulunamadı.".
    - Üretilmiş kolon → "Üretilmiş kolona yazılamaz.".
    - `insertable = false` (yetki) → "Bu kolona yazma yetkiniz yok.".
    - Yinelenen hedef → iki konumda da "Bu kolon başka bir CSV kolonuna da eşlendi.".
    - Büyük/küçük harf farklı ad (`ID` / `id`) → "Kolon bulunamadı." (birebir eşleşme).
  - `auto_map_by_name`/`map_by_order`, `mapping_cases.json` tablosuyla sınanır. Vakalar:
    - Birebir eşleşme.
    - `" ad "` kırpılmış eşleşme.
    - `AD` harf duyarsız eşleşme.
    - `İl`/`il` (`to_lowercase` ile `i̇l` ≠ `il` → eşleşmez; belgelenen davranış).
    - Belirsiz: `Ad` ve `ad` iki başlık + tek `ad` kolonu → ikisi de `None`, `ambiguous = [0, 1]`.
    - Üretilmiş kolon atlanır.
    - Sıraya göre fazla CSV kolonu → `None`.
    - Eksik CSV kolonu → kalan tablo kolonları eşlenmez.
    - JSON biçimi: `[{ "name", "header": [...] | null, "k", "columns": [{ "name", "insertable", "generated" }], "expected": [...], "ambiguous": [...] }]`.
- [ ] **Adım 2: Başarısız testler (Docker).**
  - `tests/validate_pg.rs` `validate_format_agrees_with_pg` (kilitsiz):
    - Her `PG_MIRRORED` reddi için `COPY t FROM STDIN WITH (FORMAT csv, …)` ifadesi `sql.rs` üretimi yerine testte elle kurulan `quote_literal`'lı sabitlerle yazılır ve `copy_in` açılışında PG hatası gelir.
    - Gözlenen SQLSTATE (beklenen 22023 ya da 42601) sürüm başına sabitlenir. Gerçek kod yazılır.
    - Kabul edilen kombinasyon matrisi (ayırıcı × tırnak × kaçış × NULL, 40 temsilci) PG'de COPY açılışını geçer (`finish` boş akışla 0 döner).
  - `tests/import.rs` `csv_target_*`:
    - Yalın tablo (`can_truncate = true`, `rls_active = false`, `production` etiketsiz `false` / `production` etiketli `true`).
    - Bölümlü tablo (`relkind p`); bölüm (`r`).
    - Görünüm, MV ve yabancı tablo → `invalid_request` (`object`, `CSV_ONLY_TABLE_MSG`).
    - `pg_catalog.pg_class` → `SYSTEM_TABLE_MSG`.
    - RLS etkin tablo:
      - Sahip olmayan, giriş yapabilen test rolü (ayrı `ConnectionManager`, `data_manager.rs` kalıbı) → `rls_active = true`.
      - Sahip → `false`; `FORCE ROW LEVEL SECURITY` ile sahip → `true`.
    - TRUNCATE yetkisiz rol → `can_truncate = false`.
    - PG 12+'da üretilmiş kolon `insertable = false` olur ve `target_columns`'ta yoktur.
    - Var olmayan oid → `not_found`.
- [ ] **Adım 3–4:** Uygula; `cargo test -p pgt-csv`, clippy, `MATRIX`.
- [ ] **Adım 5: Commit** (`feat(csv): seçenek doğrulayıcı, kolon eşleme başvuru gerçeklemesi ve csv_target`).

---

### Task 5: SQL üretici, plan, kapılar ve hata eşleme (saf)

**Dosyalar:** Değiştir `crates/pgt-csv/src/{sql.rs (+ snapshots), plan.rs, gate.rs, errors.rs, lib.rs}`.

**Arayüzler:**

```rust
pub(crate) fn copy_from_sql(src: &DataSource, cols: &[&str], f: &CsvFormat) -> String;
pub(crate) fn truncate_sql(src: &DataSource) -> String;
pub(crate) fn copy_to_sql(src: &DataSource, cols: &[&str], f: &CsvFormat) -> String;
pub(crate) fn import_columns(mapping: &[Option<String>]) -> (Vec<bool> /*selected*/, Vec<&str> /*CSV sırasıyla hedef adlar*/);
pub(crate) fn build_plan(req: &CsvImportRequest, src: &DataSource, extra: &TargetExtra, k: Option<u32>) -> CsvPlan;
impl CsvManager { pub async fn import_plan(&self, server: Uuid, db_oid: u32, req: &CsvImportRequest) -> Result<CsvPlan, CsvError>; }
pub fn import_gate(locked: bool, errors: &[FieldError], fingerprint_ok: bool, stamp_ok: bool, truncate: bool,
                   production: bool, confirmed: bool, confirmed_production: bool) -> Result<(), CsvError>;
pub(crate) fn parse_copy_context(where_: &str, relname: &str, columns: &[String]) -> Option<(u64, Option<String>)>;
pub(crate) enum Op { Import, Export }
pub(crate) fn hint_for(op: Op, phase: Option<CsvPhase>, sqlstate: &str) -> Option<&'static str>;
pub(crate) fn db_error(e: &tokio_postgres::Error) -> CsvDbError;   // sqlstate/message/detail/hint; where_ hariç
pub const NOTE_NOT_NULL_UNMAPPED: &str; /* … Karar 13 sabitleri … */ pub const HINT_22P02: &str; /* … Karar 16 … */
```

- SQL taslakları:
  - `COPY "public"."t" ("k1", "k3") FROM STDIN WITH (FORMAT csv, DELIMITER ',', QUOTE '"', ESCAPE '"', NULL '', ENCODING 'WIN1254')`
  - `COPY "public"."t" ("a""b") FROM STDIN WITH (FORMAT csv, DELIMITER '	', QUOTE '''', ESCAPE E'\\', NULL '\N', ENCODING 'UTF8')`. İkinci örnekte ayırıcı TAB'dır. `\N` sıradan dizgede düzdür; `quote_literal` `\` gördüğünde `E'\\N'` yazar ve sonuç PG'de aynıdır. İnsta bu çıktıyı sabitler.
  - `TRUNCATE TABLE ONLY "public"."t"` · `TRUNCATE TABLE "public"."pt"`
  - `COPY (SELECT "id", "v" FROM ONLY "public"."t") TO STDOUT WITH (FORMAT csv, HEADER true, DELIMITER ',', QUOTE '"', ESCAPE '"', NULL '', ENCODING 'UTF8')`

- [ ] **Adım 1: Başarısız testler (insta + birim).**
  - **SQL:**
    - Düşmanca adlar (`a"b`, `x'); DROP`, `İ`, boşluklu, `\` içeren şema/tablo/kolon) doğru tırnaklanır.
    - Sabitler: `'` tırnak, `\` kaçış, TAB ayırıcı, `\N` ve `\` içeren NULL dizgesi doğru yazılır.
    - Kodlama adları sekiz değerde doğrudur.
    - `ONLY` kuralı: `r` evet, `p` hayır; TRUNCATE ve dışa aktarma ikisinde de.
    - Kolon sırası CSV sırasıdır (`mapping = [Some("c"), None, Some("a")]` → `("c", "a")`, `selected = [true, false, true]`).
    - `HEADER` yalnız dışa aktarmada yazılır.
    - Her ifade tek ifadedir; `;` yoktur.
  - **`build_plan`:**
    - TRUNCATE'siz plan → `[COPY]`, `Safe`, notlar yalnız `NOTE_SINGLE_TX`.
    - TRUNCATE'li plan → `[TRUNCATE, COPY]`, `Destructive`, `NOTE_TRUNCATE_LOCK`.
    - NOT NULL + varsayılansız + eşlenmemiş kolon notu gelir; identity `ByDefault` kolon için not gelmez.
    - `Always` kimliğe eşleme notu gelir.
    - `has_triggers` → tetikleyici notu.
    - `rls_active` → RLS notu.
    - `truncate && !can_truncate` → yetki notu.
    - Not sırası sabittir.
    - Alan hatasında `statements = []` olur.
  - **`import_gate` sıra tablosu** (her kapı bir öncekini geçince; backup `gate_order_is_locked_plan_confirm_production` kalıbı):
    - Kilit, tüm diğer kusurlar varken bile `locked` döner.
    - Alan hatası → ilk hatanın yolu `detail`'e girer.
    - `plan_changed`, ardından `file_changed`.
    - TRUNCATE'siz ve onaysız → `confirmation_required`.
    - TRUNCATE + üretim + `confirmed` + `!confirmed_production` → `production_confirmation_required`.
    - TRUNCATE + üretim değil → ad onayı istenmez.
    - TRUNCATE'siz + üretim → ad onayı istenmez.
  - **`parse_copy_context`:**
    - İngilizce `COPY t, line 1234, column v: "x"` → `(1234, Some("v"))`.
    - Türkçe yerelleştirilmiş metin (sözcükler farklı, `COPY t, satır 7, sütun v: "x"`) → `(7, Some("v"))`.
    - `COPY t, line 5` → `(5, None)`.
    - Virgüllü tablo adı `a, b` → `COPY a, b, line 3` → `(3, None)`.
    - Kolon adı boşluklu ve `:` içerir (`"x: y"`); bilinen kolonlarla en uzun eşleşme kazanır.
    - PL/pgSQL çok satırlı bağlam (`PL/pgSQL function f() line 3 at RAISE` + `COPY t, line 9`) → `(9, None)`.
    - Başka tablonun `COPY u, line 2` satırı yok sayılır.
    - Önek yoksa `None`.
  - **`hint_for`:**
    - Spec §3.8 tablosunun her satırı.
    - 0A000 + `Truncate` → FK ipucu; 0A000 + `Copy` → RLS ipucu.
    - 57014 → `None`.
    - Bilinmeyen kod → `None`.
    - Dışa aktarma 42501/22P05.
  - **`db_error`:** `where_` ve `position` aktarılmaz; `Debug` iletiyi yazmaz.
- [ ] **Adım 2–4:** Uygula; `cargo test -p pgt-csv`, clippy.
- [ ] **Adım 5: Commit** (`feat(csv): COPY/TRUNCATE ifade üretici, plan, kapı sırası ve hata eşleme`).

---

### Task 6: İçe aktarma yürütücüsü (`copy_in`, TRUNCATE, ilerleme, iptal, hata satırı)

**Dosyalar:** Değiştir `crates/pgt-csv/src/{import.rs, errors.rs (rescan_record), lib.rs}`, `tests/import.rs`, `tests/common/mod.rs`.

**Arayüzler:**

```rust
pub(crate) trait ChunkSink { async fn send(&mut self, chunk: Vec<u8>) -> Result<(), tokio_postgres::Error>; }
pub(crate) struct PumpStats { pub bytes_in: u64, pub records: u64, pub max_out: usize }
pub(crate) async fn pump<R: AsyncRead + Unpin, S: ChunkSink>(reader: R, proj: &mut Projector, sink: &mut S, ctl: &JobCtl,
                                                             progress: &mut impl FnMut(u64, u64)) -> Result<PumpStats, PumpError>;
pub(crate) enum PumpError { Cancelled, Shape(ShapeFailure), Read, Db(tokio_postgres::Error) }
pub(crate) async fn rescan_record(path: &Path, f: &CsvFormat, n: u64, ctl: &JobCtl) -> Option<CsvFailedRecord>;
impl CsvManager {
    pub async fn import_start(&self, server: Uuid, db_oid: u32, req: CsvImportRequest, job_id: Uuid, confirmed: bool,
                              confirmed_production: bool, events: &mut impl EventSink) -> Result<CsvSummary, CsvError>;
}
pub const UNKNOWN_OUTCOME_MSG: &str; pub const NOTE_LATE_CANCEL: &str; pub const NOTE_ROWS_MISMATCH: &str; pub const READ_FAILED_MSG: &str;
pub(crate) const PROGRESS_EVERY: Duration = Duration::from_millis(250); pub(crate) const ROLLBACK_TIMEOUT: Duration = Duration::from_secs(2);
```

- Karar 14–16. `CopyInSink` `ChunkSink`'e ince bir sarmalayıcıyla bağlanır (`SinkExt::send`).
- `pump` saf test edilebilirdir: üretilmiş `AsyncRead` + sayan sahte `ChunkSink`.
- Hata sırasında `relname` = `DataSource.name`'dir. `columns` = eşlenen hedef adlardır.

- [ ] **Adım 1: Başarısız testler (saf).**
  - `pump` + sahte sink:
    - Gönderilen parçaların birleşimi beklenen izdüşüme eşittir.
    - Hiçbir parça `OUT_MAX`'ı aşmaz.
    - 8 MiB ve 128 MiB'lık üretilmiş akışlarda `max_out` aynıdır ve ≤ `OUT_MAX` (Belirsizlik hükmü B7).
    - İlerleme geri çağrısı `bytes_in` ile monoton artar.
    - `ctl.cancel()` sonrasında → `Cancelled`.
    - Kapanmamış tırnak → `Shape`.
    - Sink hatası → `Db`.
  - `rescan_record` (tempfile):
    - BOM, başlık, 2 boş satır ve çok satırlı tırnaklı alanlar sonrasında 1234. kayıt doğru bulunur (`line` fiziksel satırdır).
    - 5000 baytlık kayıt 4096'da kesilir ve `raw_truncated` olur.
    - WIN1254 çözümü doğrudur.
    - İptal → `None`.
- [ ] **Adım 2: Başarısız testler (Docker, `tests/import.rs`, her sunucuda).** Yardımcılar:
  - `manager(locked, label)` geçici registry'li `CsvManager` kurar (`data_manager.rs` `manager` kalıbı).
  - `RecSink` olayları toplar ve isteğe bağlı olarak n'inci `progress`'te `CsvManager::cancel` çağırır.
  - `write_csv(dir, rows)` dosya üretir.
  - `stamp(path)` dosya damgasını okur.
  - `source(..)` hedef kaynağı yükler.
  - **Temel yükleme:**
    - Tablo `t (id int PRIMARY KEY, v text, d date DEFAULT current_date, s serial)`.
    - Başlıklı CSV `v,id,fazla`; `fazla` atlanır.
    - Sonuç `success`, `rows == records == 3`. Eşlenmeyen `d` ve `s` varsayılanlarını alır.
    - Olay sırası: `started`, `phase(copy)`, `progress`*, `phase(commit)`, `finished` (son olay, `finished` alanları özetle eşit).
  - **`GENERATED ALWAYS` kimlik:** değer yazılır (`success`) ve plan notu gelir. Üretilmiş kolon (12+) eşlemesi `invalid_request` (`mapping[i]`) döner.
  - **Hata satırı:**
    - 1234. kayıtta `id = 'x'` var. Öncesinde başlık, çok satırlı tırnaklı `v` alanları ve atlanan boş satırlar bulunur.
    - Sonuç: `failed`, `error.sqlstate == "22P02"`, `hint == HINT_22P02`, `failed_record = { record: 1234, line: <fiziksel>, column: Some("id"), raw içerir "x" }`.
    - Tablo boş kalır.
    - **Bu test PG'nin `line N`'inin gönderilen kayıt olduğunu sabitler** (spec §9.1). Tutmazsa yeniden tarama sayacı fiziksel satıra çevrilir ve §13'e yazılır.
  - **Diğer SQLSTATE'ler:**
    - 23505 (yinelenen PK; ipucu `HINT_23505`, `column` yok).
    - 23502 (NOT NULL kolon eşlenmemiş; plan notu ve ipucu).
    - Alan sayısı uyuşmazlığı: istemci `csv_shape`, `sqlstate: None`, `failed_record.record` doğru, tablo boş.
    - 22P04: istemci bölücüyle başarılı geçip PG'de tırnak hatası veren dosya. Örnek: e ≠ q kipinde `"a\"` sonrası satır sonu. Bu kombinasyon gerçek PG davranışıyla Task'ta belirlenir. Kurulamazsa 22P04 testi yerine istemci `csv_shape` testinin yeterli olduğu §13'e yazılır.
  - **TRUNCATE:**
    - Başarıda yalnız yeni satırlar kalır (`truncated = true`).
    - Yükleme son kayıtta başarısız olursa eski satırlar aynen geri gelir (`EXCEPT ALL` iki yön boş) ve `truncated = false`.
    - Kalıtımlı üst tabloda çocuk satırları kalır (`ONLY`).
    - Bölümlü tabloda bölümler boşalır ve yeni satırlar yönlendirilir.
    - FK ile başvurulan tabloda 0A000 → `HINT_TRUNCATE_FK` (Truncate evresi) ve tablo değişmez.
  - **İptal:**
    - Yaklaşık 200 MB üretilmiş dosya (3 M kayıt) kullanılır. İlk `progress`'te `bytes > 8 MiB` olunca `cancel(job_id)` çağrılır.
    - Sonuç `cancelled` olur; iptal çağrısından özet dönüşüne geçen süre < 3 s'dir.
    - Satır sayısı değişmez.
    - 5 s içinde `pg_stat_activity`'de `application_name = 'pg-tools csv'` ve test veritabanı için oturum kalmaz.
    - Aynısı TRUNCATE ile de denenir: eski satırlar durur.
  - **Kanal kopması:** `RecSink.send` ikinci `progress`'te `false` döner → `cancelled` ve tablo değişmez.
  - **Kapılar:**
    - Kilitli sunucu + var olmayan yol + bağlantısız sunucu → `locked`; dosya ve bağlantı açılmaz (bağlantı sayacı: `pg_stat_activity`'de yeni oturum yok).
    - `confirmed = false` → `confirmation_required`.
    - `production` etiketli sunucu + TRUNCATE + `confirmed_production = false` → `production_confirmation_required`; TRUNCATE'siz geçer.
    - Başka oturumda `ALTER TABLE t ADD COLUMN z int` → `plan_changed`.
    - Dosyaya bayt eklenir → `file_changed`.
    - Yinelenen `job_id` (aynı anda iki iş) → `invalid`.
    - Bağlı olmayan sunucu → `not_connected`.
  - **`unknown` sonucu:** Docker'da güvenilir üretilemez. Saf testle sabitlenir: `commit_outcome(Err(SQLSTATE'siz))` → `Unknown` + `UNKNOWN_OUTCOME_MSG`. `commit_outcome` `import.rs`'te ayrı saf işlevdir.
  - **Geç iptal:** saf `JobCtl` testi (Task 1) + `finish_summary(late_cancel = true)` → `success` + `NOTE_LATE_CANCEL`.
- [ ] **Adım 3–4:** Uygula; `cargo test -p pgt-csv` (Docker'sız), clippy, `MATRIX`.
- [ ] **Adım 5: Commit** (`feat(csv): tek transaction'lı içe aktarma — copy_in akışı, TRUNCATE, ilerleme, geri almalı iptal ve hata satırı`).

---

### Task 7: Dışa aktarma yürütücüsü ve gidiş-dönüş

**Dosyalar:** Değiştir `crates/pgt-csv/src/{export.rs, lib.rs}`; oluştur `tests/export.rs`.

**Arayüzler:**

```rust
impl CsvManager {
    pub async fn export_start(&self, server: Uuid, db_oid: u32, req: CsvExportRequest, job_id: Uuid,
                              events: &mut impl EventSink) -> Result<CsvSummary, CsvError>;
}
pub const EXPORT_TARGET_MSG: &str; pub const EXPORT_WRITE_MSG: &str; pub(crate) const EXPORT_LOCK_TIMEOUT_MS: u32 = 5000;
struct TmpFile { out: Option<BufWriter<std::fs::File>>, tmp: PathBuf, target: PathBuf }   // Drop: commit edilmediyse tmp silinir
```

- Karar 17. `columns = None` → `DataSource.columns` attnum sırası (üretilmiş kolonlar dahil; SELECT edilebilir).

- [ ] **Adım 1: Başarısız testler (saf + tempfile).**
  - `TmpFile`: düşürülünce `.tmp` silinir ve hedef değişmez; `commit` → hedef yeni içeriktedir ve `.tmp` yoktur.
  - Var olan hedefin üzerine yazılır (kaydet diyaloğu onay verdi).
  - `check_target` hatası → `config` + `EXPORT_TARGET_MSG`; ileti yol içermez.
  - BOM yalnız UTF8'de yazılır (doğrulayıcı, Task 4).
- [ ] **Adım 2: Başarısız testler (Docker, `tests/export.rs`).**
  - **Gidiş-dönüş fikstürü.** Tablo `rt` şu kolonları içerir: `int`, `bigint`, `numeric(30,10)`, `float8`, `text`, `bytea`, `jsonb`, `int[]`, `timestamptz`, `interval`, `bool`, `uuid`. Satırlar:
    - `float8`: `1e308`, `-0`, `5e-324`, `NaN`, `Infinity`.
    - `text`: virgül, `"`, CR, LF, CRLF, `\.`, `ğüşİı`, bidi `U+202E`, boş dizge `''`.
    - Her kolonda NULL.
  - **Akış:** `export_start` (UTF8, başlıklı, BOM) → `rt_copy` (boş kopya) içine `import_start` (başlık eşlemesi, `confirmed`) → `(SELECT * FROM rt EXCEPT ALL SELECT * FROM rt_copy)` ve tersi boş.
    - NULL ile `''` ayrımı korunur.
    - `float8` PG 10–11'de de kayıpsızdır (`extra_float_digits=3`).
  - **Seçenek matrisi:** ayırıcı `,` `;` TAB `|`; tırnak `"` `'`; kaçış = tırnak ve `\`; NULL `''` ve `\N`; başlıklı ve başlıksız. Toplam 2 × 4 × 2 × 2 × 2'den temsilci 12 kombinasyon, her sunucuda. Her kombinasyonda aynı `EXCEPT ALL` denetimi yapılır.
  - **Kodlama:** WIN1254 dışa aktarma → dosya baytları `ğ` için `F0`'dır; geri içe aktarma (WIN1254) eşittir. Temsil edilemeyen karakter (`€` LATIN5'te) → `failed`, 22P05, `HINT_EXPORT_ENCODING`; `.tmp` silinir ve hedef yoktur.
  - **Kayıt sayımı:** `rows` = tablo satır sayısı (çok satırlı alanlara rağmen); başlıksızda da aynıdır; 0 satırlı tabloda başlıklı dosya 1 satırdır ve `rows = 0`.
  - **Satır sonu:** dosyada kayıt sonları `\n`'dir; `\r\n` yalnız veri içindedir (tırnaklı).
  - **`ONLY`:** kalıtımlı üstten dışa aktarmada çocuk satırları yoktur. Bölümlü tablo tüm bölümleri verir.
  - **Üretilmiş kolon (12+):** `columns = None` iken dışa aktarılır. İçe aktarmada atla eşlemesiyle gidiş-dönüş yapılır ve üretilmiş değer yeniden hesaplanır.
  - **Kolon alt kümesi ve sırası:** `columns = ["v", "id"]` → başlık `v,id`.
  - **İptal:** 2 M satırlık tablo kullanılır. İlk `progress`'te `cancel` → `cancelled`; `.tmp` yoktur; var olan hedef dosya **değişmemiştir** (önceden yazılmış içerik aynıdır).
  - **Kilitli sunucu:** dışa aktarma serbesttir ve `success` olur.
  - **Yetki:** SELECT yetkisiz rol → `failed`, 42501, `HINT_EXPORT_SELECT`.
  - **Bayat `fingerprint`** → `plan_changed`.
  - **Oturum:** iş sırasında (`RecSink` ilk `progress`'te yönetici bağlantısından sorgular) `pg_stat_activity`'de `application_name = 'pg-tools csv'` görünür; bitince yoktur. Oturumun salt okunurluğu başka bağlantıdan okunamaz; bunu Task 1'deki `profile_session_options` birim testi sabitler.
- [ ] **Adım 3–4:** Uygula; `cargo test -p pgt-csv`, clippy, `MATRIX`.
- [ ] **Adım 5: Commit** (`feat(csv): COPY TO STDOUT dışa aktarma — atomik dosya, BOM, sayım, iptal; PG 10–18 gidiş-dönüş`).

---

### Task 8: Tauri komutları, `AppState.csv`, kancalar ve bindingler

**Dosyalar:**
- Oluştur: `src-tauri/src/csv.rs`.
- Değiştir: `src-tauri/Cargo.toml` (`pgt-csv.workspace = true`), `src-tauri/src/main.rs` (`mod csv;`, `generate_handler!` altı komut, `on_page_load` ve `RunEvent::Exit` `cancel_all`), `src-tauri/src/state.rs` (`csv: Arc<CsvManager>`, kurulum, mevcut `cancel_all` testi).

**Arayüzler:**

```rust
// src-tauri/src/csv.rs
struct ChannelSink(Channel<CsvEvent>);
impl pgt_csv::EventSink for ChannelSink { fn send(&mut self, e: CsvEvent) -> bool { self.0.send(e).is_ok() } }
#[tauri::command] pub async fn csv_inspect(state: State<'_, AppState>, path: String, format: CsvFormat) -> CmdResult<CsvPreview>;
#[tauri::command] pub async fn csv_target(state: State<'_, AppState>, server_id: Uuid, database_oid: u32, object: ObjectRef) -> CmdResult<CsvTarget>;
#[tauri::command] pub async fn csv_import_plan(state: State<'_, AppState>, server_id: Uuid, database_oid: u32, request: CsvImportRequest) -> CmdResult<CsvPlan>;
#[tauri::command] pub async fn csv_import_start(state: State<'_, AppState>, server_id: Uuid, database_oid: u32, request: CsvImportRequest,
                                               job_id: Uuid, confirmed: bool, confirmed_production: bool, on_event: Channel<CsvEvent>) -> CmdResult<CsvSummary>;
#[tauri::command] pub async fn csv_export_start(state: State<'_, AppState>, server_id: Uuid, database_oid: u32, request: CsvExportRequest,
                                               job_id: Uuid, on_event: Channel<CsvEvent>) -> CmdResult<CsvSummary>;
#[tauri::command] pub async fn csv_cancel(state: State<'_, AppState>, job_id: Uuid) -> CmdResult<()>;
```

- Gövdeler `Box::pin(state.csv.<yöntem>(…)).await.map_err(ErrorPayload::from)` kalıbını izler. Mantık `pgt-csv`'dedir; komut katmanı yalnız sarar.
- `main.rs` Exit kancası:
  ```rust
  let csv_cancels = state.csv.cancel_all();
  // …
  if ddl_cancels > 0 || backup_cancels > 0 || csv_cancels > 0 { /* 500 ms */ }
  ```
  Yorum: "CSV işleri iptal edilir: sunucuda transaction geri alınır, dışa aktarmanın geçici dosyası silinir."
- `on_page_load`: `state.csv.cancel_all();`. Yorum: "CSV içe/dışa aktarma işlerinin sahibi gitti: iptal (geri alma)."

- [ ] **Adım 1: Başarısız testler.**
  - `state.rs` mevcut testi: `assert_eq!(state.csv.cancel_all(), 0)`.
  - `csv.rs` birim: `ErrorPayload::from(&CsvError::…)` kod tablosu (komut katmanında yeniden; spec §3.10 listesi).
  - `ChannelSink` derlenir (davranış Tauri'siz sınanamaz; `pgt-csv` `EventSink` testleri yeterlidir).
- [ ] **Adım 2–3:** Uygula.
- [ ] **Adım 4: Doğrula.**
  - `cargo test --workspace` (Docker'sız) ve `cargo clippy --workspace --all-targets -- -D warnings` geçer.
  - **Bindingler:** `git status src/ipc/bindings/` yalnız Karar 20 listesindeki yeni dosyaları gösterir. Gürültü `git checkout -- src/ipc/bindings/` ile geri alınır. Yeni dosyalar CRLF'e çevrilir. İçeriği değişen dosya varsa durulur ve raporlanır.
  - `npm run typecheck`, `npm run test`, `npm run build` ve `npm run bundle:check` geçer: ana **125,191 B**, başlangıç **152,864 B**, `__vite__mapDeps` 44. Bayt değişirse durulur ve raporlanır.
  - Tembel derleme uyumu doğrulanır: `rg -l "bindings/Csv|bindings/FileStamp" src --glob '!src/ipc/bindings/**'` boştur.
- [ ] **Adım 5: Commit** (`feat(csv): Tauri komutları, iş kaydı kancaları ve ts-rs bindingleri`).

---

### Task 9: Docker matrisi — yetki, RLS, kilit, kodlama, `\.`, hedef türleri, karşılaştırmalı bölücü, günlük

**Dosyalar:** Oluştur `crates/pgt-csv/tests/matrix_extra.rs`, `tests/logging.rs`. Kod değişikliği yalnız bulgu çıkarsa yapılır ve bulgu §13'e yazılır.

- [ ] **Adım 1: Başarısız testler (Docker, her sunucuda).**
  - **Yetki:**
    - INSERT yetkisiz giriş rolü → `failed`, 42501, `HINT_42501`.
    - TRUNCATE yetkisiz rol + `truncate` → 42501 (Truncate evresi), aynı ipucu, tablo değişmez.
  - **RLS:** sahip olmayan rol (politika `USING (true) WITH CHECK (true)`) → `failed`, 0A000, `HINT_RLS` (Copy evresi). Plan notu `NOTE_RLS` gelir.
  - **Kilit bekleme:**
    - Yönetici bağlantısında `BEGIN; LOCK TABLE t IN ACCESS SHARE MODE` açık tutulur.
    - TRUNCATE'li içe aktarma `lock_timeout_ms = 500` ile çalıştırılır → `failed`, 55P03, `HINT_55P03`.
    - Süre < 5 s'dir.
    - Kilit bırakılınca aynı iş `success` olur.
  - **Salt okunur:** `ALTER DATABASE … SET default_transaction_read_only = on` (test veritabanı) altında içe aktarma `Transfer` oturumu `off` ayarlar ve başarılı olur. Bunun nedeni oturum ayarının veritabanı varsayılanını ezmesidir; bu, profilin uygulandığının kanıtıdır. 25006 ipucu yalnız saf testte kalır (gerçek salt okunur yedek sunucu matriste yoktur).
  - **Kodlama:**
    - LATIN1 dosyası (`çöü`) ve WIN1254 dosyası (`ğüşıöçİĞŞ`) UTF8 veritabanında doğru metne dönüşür.
    - WIN1254 dosyası + UTF8 seçimi → 22021, `HINT_22021`, tablo boş.
    - WIN1252 tanımsız bayt (0x81; Task 3 tablosu `None` ise) → 22P05 ya da gerçek kod (sabitlenir) + kodlama ipucu.
  - **`\.` satırı:**
    - K = 1 dosya: `a`, `\.`, `b`, `\.` (son satır, satır sonu yok) → PG 10–18'in **hepsinde** 4 satır yüklenir. Değerler `\.` dizgesidir (NULL değil).
    - K = 2 dosya, tek kolon seçili, o kolonda `\.` → yine tüm satırlar yüklenir.
  - **Hedef türleri:**
    - Bölümlü tabloya yönlendirme (iki bölüm, satırlar doğru bölümde).
    - Bölüme doğrudan yükleme; bölüm aralığı dışı satır → PG hatası (gerçek kod) ve tablo boş.
  - **Karşılaştırmalı bölücü (spec §9.2):**
    - Zor fikstür kullanılır: alan ortasında tırnak, `e ≠ q` kaçışları, tırnak içi LF, `""`, boş alanlar, NULL dizgesi `\N`, tek tip LF satır sonu.
    - İki tablo `cmp_a`, `cmp_b` tüm kolonları `text` olarak kurulur.
    - (a) `import_start` ile tüm kolonlar seçili yükleme yapılır.
    - (b) Test, dosyanın ham baytlarını doğrudan `copy_in` ile `COPY cmp_b FROM STDIN WITH (FORMAT csv, HEADER true, DELIMITER …, QUOTE …, ESCAPE …, NULL …)` ifadesine gönderir.
    - `EXCEPT ALL` iki yönde boştur. NULL sayıları eşittir.
    - Aynı karşılaştırma `\` kaçışlı ve `;` ayırıcılı bir ikinci fikstürle tekrarlanır.
- [ ] **Adım 2: Günlük testi** (`tests/logging.rs`, ayrı ikili, tek test `csv_logging_is_name_and_value_free`). Süreç genelinde `tracing` yakalayıcısı kullanılır (`pgt-backup/tests/roundtrip_log.rs` `Capture` kalıbı). Test şu adımları sırayla çalıştırır:
  - `inspect`.
  - `target`.
  - `import_plan`.
  - Başarılı `import_start`. Tablo adı `pgt_csv_ad_q9`, kolon adı `pgt_csv_kolon_z2`, dosya yolu `…/pgt_csv_yol_m7/…csv`, hücre değeri `pgt_csv_deger_k4`.
  - Başarısız `import_start` (23505; PG `DETAIL`'i değeri içerir).
  - `csv_shape` hatası.
  - `export_start`.
  - İptal edilmiş iş.
  - Beklenen sonuç: yakalanan metinde dört işaretin hiçbiri ve SQL parçası `COPY ` yoktur. `kind=csv_import`, `outcome=`, `sqlstate=23505`, `records=` ve `elapsed_ms=` vardır.
- [ ] **Adım 3:** Bulgulara göre uygula: gerçek SQLSTATE'leri sabitle; gerekirse tablo ya da kural düzelt. `cargo test -p pgt-csv` ve clippy geçer. `MATRIX` tam koşu yeşildir; geçen, başarısız ve yok sayılan sayıları kaydedilir.
- [ ] **Adım 4: Commit** (`test(csv): PG 10–18 yetki, RLS, kilit, kodlama, \. ve karşılaştırmalı bölücü testleri; günlük gizliliği`).

---

### Task 10: Belgeler, 33b sözleşme notları ve bütünleşik doğrulama

**Dosyalar:** Değiştir `docs/superpowers/specs/2026-11-28-csv-import-export-design.md`, `docs/smoke-test.md`, `docs/testing.md`.

- [ ] **Adım 1: Spec durum satırı ve §0.**
  - **Durum:** "Plan 33a (arka uç) uygulandı (`feat/csv-import`); Plan 33b (ön yüz) kalan."
  - §0 tablosundaki 33a dosya adı gerçek adla değiştirilir: `2026-11-29-csv-p33a-arka-uc.md`. 33b satırı yazıldığında kendi adını alır.
  - §2'deki "Risk ve onay" satırına kullanıcı kararının tarihi eklenir: "üretimde TRUNCATE: sunucu adı (2026-11-29)".
- [ ] **Adım 2: §13 Plan 33a sözleşme notları (Plan 33b için).** Bunlar gönderilen davranıştır; taslaktan ayrıldığı yerde bu bölüm geçerlidir.
  - **13.1 Komutlar ve türler:**
    - Altı komutun gerçek imzaları (camelCase bağımsız değişkenler).
    - Karar 3 türleri ve TS adları; `lockTimeoutMs` isteğe bağlıdır (varsayılan 5000).
    - `CsvEvent` gerçek biçimi (`finished` düz alanlar ya da yedek).
    - `rawTruncated` eki.
    - Kayıt numaralandırması (Karar 6): `record` gönderilen sıradır ve önizleme ile `failedRecord` aynı sayıyı kullanır.
  - **13.2 Hata kodları ve iletiler:**
    - `ErrorPayload.code` listesi ve her kodun sabit iletisi.
    - `invalid_source` paylaşım ihlali ipucu.
    - `invalid_request.detail` alan yolları (Karar 9–10 tablosu).
    - Komut hatası ile `CsvSummary.failed` ayrımı: ilk olaydan önceki dosya ve bağlantı hataları komut hatasıdır. Dışa aktarma hedef/`.tmp` hatası `config`'tir.
  - **13.3 Eşleme sözleşmesi:**
    - `mapping_cases.json` 33b vitest'inin de okuyacağı tablodur; dosya yolu ve biçimi.
    - Birebir/kırpılmış/harf duyarsız kademeleri, belirsizlik ve `İ` davranışı.
    - Arka uç yalnız birebir ad kabul eder.
  - **13.4 Kapılar:** Karar 14 sırası. Onay her zaman istenir; `confirmedProduction` yalnız TRUNCATE + üretimde. Ad yazdırma yedekleme/designer bileşen davranışıdır.
  - **13.5 Olaylar ve sonuç:**
    - Evre sırası; ilerleme sıklığı (≤ 4/sn); `totalBytes` yalnız içe aktarmada.
    - `outcome` anlamları (bayraksız 57014 = `failed`).
    - Notların sabit metinleri ve sırası (Karar 13, 15).
    - İpucu tablosu: Task 9'da sabitlenen gerçek SQLSTATE'ler.
  - **13.6 Davranış notları:**
    - Dışa aktarma satır sonu LF'dir.
    - `\.` koruması.
    - Boş satır kuralı.
    - Karışık satır sonu hoşgörüsü.
    - BOM yalnız UTF8'de atlanır.
    - Kodlama tablolarının PG ile doğrulandığı ve tanımsız baytlar.
    - Görünür kılmanın (`⟦U+…⟧`) ön yüzün işi olduğu.
    - Hatalı kayıt metni ≤ 4 KiB.
  - **13.7 Gerçekleşen sapmalar:** Task 6 (PG `line N` = kayıt mı), Task 3 (tablo düzeltmeleri), Task 4 (PG doğrulayıcı SQLSTATE'leri), Task 9 (gözlenen kodlar) bulguları. Sapma yoksa "yok" yazılır.
  - **13.8 Bütçe ve test:**
    - Ana paket **125,191 B**, başlangıç **152,864 B** değişmedi; 33b menü kancası adı konmuş telafi ister (spec §4.1).
    - Docker test ikilileri ve matris sayıları.
    - Performans ölçümü 33b'de exe ile yapılır.
- [ ] **Adım 3: `docs/smoke-test.md`.** "CSV içe/dışa aktarma arka ucu (Plan 33a)" bölümü eklenir.
  - Spec §8 elle maddeleri 33b'de `[—]` olarak yer alır; bu bölüm yalnız arka uç sınırlarını listeler.
  - Bilinen sınırlar:
    - Tek transaction ve büyük dosyada WAL.
    - TRUNCATE kilidi.
    - RLS'li tabloya COPY yok.
    - İstemci-yalnız çok baytlı kodlamalar yok.
    - Dışa aktarma LF.
    - `GENERATED ALWAYS` kimlikte sequence ilerlemez.
    - `FORCE_NULL` yok.
    - Hatalı satır atlama yok.
- [ ] **Adım 4: `docs/testing.md`.** "CSV içe/dışa aktarma testleri (Plan 33a)" bölümü eklenir:
  - Test ikilileri (`decode_tables`, `validate_pg`, `import`, `export`, `matrix_extra`, `logging`) ve her birinin kapsamı.
  - Bellek sayacı (saf, 8/128 MiB).
  - Büyük dosyaların test içinde üretildiği.
  - Matris kopyası (port 55600) ve `-PortBase`'in ayrı dalda olduğu.
- [ ] **Adım 5: Bütünleşik doğrulama.**
  - `cargo test --workspace` (Docker'sız) ve `cargo clippy --workspace --all-targets -- -D warnings`.
  - `MATRIX` (tam) yeşil; sayılar §13.8'e yazılır.
  - `npm run test`, `npm run typecheck`, `npm run build` ve `npm run bundle:check` (ana **125,191 B**, başlangıç **152,864 B**).
- [ ] **Adım 6: Kapanış taramaları (Grep).**
  - `crates/pgt-csv/src/{split,decode,validate,mapping,sql,errors,inspect,gate,plan}.rs` içinde `tracing::` yoktur.
  - `crates/pgt-csv` içinde `PROGRAM` ve `FROM '`/`TO '` (sunucu dosyası) üretimi yoktur.
  - `copy_in`/`copy_out` yalnız `import.rs`/`export.rs`'tedir.
  - `snapshots/` içinde `pgt_csv_deger_k4` yoktur.
  - `check_target` iletisi `pgt-csv`'den dışarı aktarılmaz: `map_err` yalnız `EXPORT_TARGET_MSG` üretir.
  - `src/` altında `bindings/Csv` içe aktaran dosya yoktur.
  - `git diff main --stat -- src/ ':!src/ipc/bindings'` boştur.
- [ ] **Adım 7: Commit** (`docs(csv): Plan 33a sözleşme notları, smoke ve bütünleşik doğrulama`).

---

## Kapanış kontrolü (Plan 33a bitişi)

- Bölücü PG'ye sadıktır: parça sınırı özellik testi ve karşılaştırmalı Docker testi (istemci izdüşümü = ham `copy_in`) yeşildir.
- İçe aktarma hep ya da hiçtir: hata, iptal, `csv_shape` ve kanal kopmasında tablo değişmez; TRUNCATE'li başarısızlıkta eski satırlar geri gelir; iptalden sonra sunucuda `pg-tools csv` oturumu kalmaz.
- Hata satırı PG `line N` → gönderilen kayıt eşlemesiyle doğrudur (çok satırlı alanlar, başlık, boş satırlar).
- Dışa → içe gidiş-dönüş PG 10–18'de kayıpsızdır (float, bytea, interval, NULL/`''` dahil), tüm seçenek temsilcileriyle.
- Kodlama tabloları PG `convert_from` ile bayt bayt eşittir.
- Kapı sırası doğrudur: kilit önce gelir; onay her zaman istenir; üretimde TRUNCATE sunucu adıyla onaylanır.
- Günlükte yol, ad ve değer yoktur.
- Ana paket **125,191 B**, başlangıç **152,864 B** değişmedi; ön yüz kaynağı değişmedi (yalnız yeni bindingler).
- Elle kontrol maddeleri Plan 33b'dedir. `main`'e yerel birleştirme **yalnız kullanıcı onayıyla** yapılır.

## Öz inceleme (plan yazımı sonrası)

- **Spec kapsamı (33a payı):**
  - §2 kararlar tablosu:
    - Bağımlılık → Karar 1 / T1.
    - Crate → T1.
    - Ayrıştırma bölüşümü ve atlanan kolonlar → Karar 4–5 / T2.
    - Başlık → Karar 4 / T2, T6.
    - Kodlama ve önizleme çözücüleri → Karar 8 / T3.
    - Öneriler → Karar 7 / T3.
    - Seçenekler → Karar 9 / T4.
    - İşlem sırası → Karar 15 / T6.
    - Eşlenmeyen kolonlar → Karar 13 / T5, T6.
    - Hedef tablo → Karar 11 / T4.
    - TRUNCATE → Karar 12 / T5, T6.
    - Risk ve onay → Karar 14 / T5, T6 (kullanıcı kararı).
    - Hata satırı → Karar 16 / T5, T6.
    - SQLSTATE ipuçları → T5, T9.
    - Dışa aktarma ifadesi ve tutarlılığı → Karar 12, 17 / T7.
    - Önizleme sınırı → Karar 7 / T3.
    - Bellek → Karar 5 / T2, T6.
    - İlerleme ve iptal → Karar 15 / T6, T7.
    - Dosya kararlılığı → Karar 14 / T6.
    - Gizlilik → Karar 19 / T1, T9.
    - Arayüz girişi ve telafi 33b'dedir.
  - §3.1–§3.10 → T1–T8.
  - §5 risk → T5.
  - §6 güvenlik → Global Constraints, T5, T9.
  - §8 test stratejisi:
    - Saf testler → T2–T5.
    - Docker gidiş-dönüş → T7.
    - Atlanan kolonlar → T6.
    - Hata satırı → T6.
    - TRUNCATE → T6.
    - İptal → T6, T7.
    - Kodlama → T3, T9.
    - `\.` → T9.
    - Kapılar → T6.
    - Yetki/RLS/kilit → T9.
    - Hedef türleri → T6, T7, T9.
    - Bellek sayacı → T2, T6.
    - Günlük → T9.
  - §9 açık riskler: 1 → T6, 2 → T9, 3 → not (§13.6), 5 → T6 saf.
- **Belirsizlik hükümleri** (spec'ten ayrılan ya da spec'in açık bıraktığı yerler; §13.7'ye de yazılır):
  - **B1.** Plan dosyası adı spec §0'da `2026-11-28-…`'dir; kullanıcı `2026-11-29-csv-p33a-arka-uc.md` istedi. §0 T10'da düzeltilir.
  - **B2.** Görev sayısı spec §12'deki 9 yerine 10'dur: Docker ek matrisi (T9) belge görevinden (T10) ayrıldı.
  - **B3.** `check_target` iletisi yol içerir; spec "ileti yolsuz" der. İleti aktarılmaz, `EXPORT_TARGET_MSG`'e çevrilir.
  - **B4.** Hatalı kayıt metninde "denetim ve bidi karakterleri görünür" kuralını arka uç değil ön yüz uygular; önizleme hücreleriyle aynı işlevdir.
  - **B5.** Sistem şeması ve `r`/`p` dışı ret dışa aktarmaya da uygulanır; menü zaten göstermez.
  - **B6.** `CsvFailedRecord.rawTruncated` alanı eklenir.
  - **B7.** Bellek sayacı 1 GB yerine 8/128 MiB'lık saf akışlarla yapılır; aynı `max_out` dosya boyutundan bağımsızlığı kanıtlar. 1 GB × 9 sunucu Docker'da pratik değildir.
  - **B8.** Bayraksız 57014 (başka oturumun iptali) `cancelled` değil `failed` sayılır.
  - **B9.** Dışa aktarmanın `lock_timeout`'u sabit 5000 ms'dir; istekte alan yoktur.
  - **B10.** `Transfer { read_only: true }` dört dışa aktarma ayarını da taşır; ayrı bayrak yoktur.
  - **B11.** Doğrulayıcı–PG karşılaştırması yalnız `PG_MIRRORED` kurallarda red eşitliği arar; istemcinin daha sıkı kuralları PG'de denenmez.
  - **B12.** Komut hatası ile `CsvSummary.failed` sınırı ilk olaydır (`started`).
  - **B13.** Plan ve başlatma, alan sayısını en çok 1 MiB okuyarak bulur (`probe_field_count`); bulunamazsa uzunluk denetimi akışa bırakılır.
  - **B14.** Performans hedefleri (§7) 33a'da ölçülmez; exe ve GUI 33b'dedir.
- **Yer tutucu taraması:**
  - Gözlenmeden yazılmayan SQLSTATE'ler: Task 4 doğrulayıcı redleri, Task 9 WIN1252 tanımsız bayt ve bölüm aralığı.
  - Task 6'daki 22P04 fikstürü gerçek PG davranışıyla kurulur; kurulamazsa yedek açıkça yazılıdır.
  - `Finished` ts biçiminin yedeği Karar 3'tedir.
  - Bunun dışında açık yer tutucu yoktur.
- **Tip tutarlılığı:**
  - `CsvFormat` (T1) → `Dialect::from_format` (T2) → `validate_format` (T4) → `copy_*_sql` (T5) → yürütücüler (T6, T7).
  - `RecordRules`/`Projector`/`Counter` (T2) → `inspect`/`probe` (T3), `pump` (T6), `rescan_record` (T6), export sayımı (T7).
  - `JobCtl`/`JobTable` (T1) → `import_start`/`export_start` (T6, T7) → `CsvManager::cancel{,_all}` (T1) → Tauri kancaları (T8).
  - `DataSource` + `TargetExtra` (T4) → `build_plan` (T5) → `import_gate` (T5) → `import_start` (T6).
  - `parse_copy_context`/`hint_for` (T5) → yürütücü hata yolu (T6, T7) → gerçek kodlar (T9).
  - `CsvError` (T1) → `ErrorPayload` (T1, T8).
