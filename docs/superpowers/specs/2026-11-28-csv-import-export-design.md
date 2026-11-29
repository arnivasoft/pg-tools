# pg-tools — CSV İçe Aktarma ve Tablo Düzeyinde CSV Dışa Aktarma Tasarımı

- **Tarih:** 2026-11-28
- **Durum:** Tasarım. Plan 33a (arka uç) ve Plan 33b (ön yüz) henüz yazılmadı. Dal: `feat/csv-import` (`main` 2f3b5d5'ten).
- **Kapsam:**
  - Explorer'da tablo düğümünden **"CSV'den içe aktar…"**: bir CSV dosyasını **var olan** bir tabloya, tek transaction içinde `COPY … FROM STDIN` ile yüklemek. Ya hepsi yüklenir ya hiçbiri.
  - Aynı düğümden **"CSV'ye aktar…"**: tablonun tamamını `COPY … TO STDOUT` ile dosyaya yazmak. Query Tool'daki sonuç dışa aktarması (`qt_export_csv`) olduğu gibi kalır; bu, ona ek ikinci bir yoldur.
  - Biçim ayarları, ilk 50 kaydın önizlemesi, kolon eşleme, isteğe bağlı "Önce tabloyu boşalt" (aynı transaction'da `TRUNCATE`), ilerleme ve iptal.
- **Kullanıcı kararları (2026-11-28; bağlayıcı):**
  - İçe aktarma yalnız **var olan tabloya** yapılır (tablo oluşturma yok).
  - **Tek transaction, `COPY … FROM STDIN`, hep ya da hiç.** Hata olursa PG'nin `CONTEXT: COPY t, line N` bilgisiyle hatalı satır gösterilir.
  - **Kolon eşleme:**
    - Başlık satırı varsa CSV kolonları tablo kolonlarına ada göre kendiliğinden eşlenir.
    - Kullanıcı her CSV kolonunu elle bir tablo kolonuna ya da "atla"ya atayabilir.
    - Başlık yoksa eşleme sıraya göredir.
  - **Biçim ayarları:** ayırıcı, tırnak, kaçış karakteri, başlık var/yok, NULL dizgesi, kodlama (UTF8/LATIN1/WIN1254/…).
  - **Önizleme:** ilk 20–50 satır ızgarada, geçerli ayarların etkisiyle gösterilir; eşleme orada yapılır.
  - **"Önce tabloyu boşalt":** isteğe bağlı, aynı transaction'da `TRUNCATE`. Yıkıcıdır; üretim sunucusunda ad yazarak onay ister.
  - **Dışa aktarma:** Explorer'da tablo için "CSV'ye aktar" (`COPY … TO STDOUT`). Query Tool CSV dışa aktarması da kalır.
  - **Ana paket tavanı asla yükseltilmez:** 125,191 / 152,864 B, pay 0. Her menü/IPC kancası **adı konmuş bir telafiyle** karşılanır (§4.1).
- **Teslim:** Plan 33a (arka uç: yeni `pgt-csv` crate'i, bölücü, önizleme, eşleme, COPY yürütücü, Tauri komutları, Docker PG 10–18) → Plan 33b (ön yüz: tembel diyaloglar, menü, ana paket telafisi, smoke). Numaralandırma için §0'a bakın.

---

## 0. Plan numaralandırması

| Plan | Dosya (yazılacak) | İçerik | Yaklaşık görev |
|---|---|---|---|
| **Plan 33a** | `docs/superpowers/plans/2026-11-28-csv-p33a-arka-uc.md` | `pgt-csv` crate'i, CSV bölücü, önizleme ve kodlama çözücüleri, seçenek doğrulayıcı, eşleme, COPY ifade üretici, içe/dışa aktarma yürütücüleri, Tauri komutları, Docker matrisi, sözleşme notları (§13) | 9 |
| **Plan 33b** | `docs/superpowers/plans/2026-11-28-csv-p33b-on-yuz.md` | Menü eylemleri ve ana paket telafisi, `features/csv/*` modelleri, içe aktarma diyaloğu (3 adım), dışa aktarma diyaloğu, ilerleme/iptal/sonuç, smoke listesi, uygulama notları | 7 |

- **Gerekçe:**
  - Plan 33, Alt Proje 5c belgesinde (`2026-11-19-object-dialogs-remaining-design.md`, başlık) CSV için ayrılmıştı. 34–40b doldu.
  - Arka uç / ön yüz bölmesi için mevcut emsal harf sonekidir (39a/39b, 40a/40b). Bu yüzden 33a/33b seçildi. 41 gelecekteki alt projeye boş kalır.
  - Plan 33b, 33a `main`'e birleştikten sonra başlar. Ortak dosyalar: `src/ipc/bindings/*`, `src-tauri/src/main.rs`.

---

## 1. Mevcut altyapı (yeniden kullanılır)

- **Query Tool CSV yazıcısı** (`crates/pgt-query/src/export.rs`):
  - Alan kuralları: `NULL` → boş ve tırnaksız, boş dizge → `""`; ayırıcı, `"`, CR ya da LF içeren alan tırnaklanır.
  - Kayıtlar `\r\n` ile biter. BOM varsayılan olarak açıktır.
  - Dosya `tmp_path` (`<hedef>.<pid>-<n>.tmp`) olarak yazılır, başarıda `rename` ile hedefe taşınır. `check_target` hedef dizini denetler.
  - Akış: `session.rs` `export_run` → ikinci sunucu imleci `pgt_x`, 5.000 satırlık `FETCH`. İlerleme `Channel<u64>` (satır) ile akar. İptal oturumun iptal belirtecidir.
  - Ön yüz: `src/features/query/export.ts` + `ExportUi.tsx`. Üzerine yazma onayını Windows kaydet diyaloğu verir (`FOS_OVERWRITEPROMPT`); ayrı onay yoktur. Varsayılan dosya adı `defaultFileName` (`<tablo>-YYYYMMDD-HHmm.csv`, `sanitizeFileBase`).
- **`tokio-postgres` COPY API'si:** `copy_in` / `copy_out` depoda **hiç kullanılmıyor** (`rg copy_in|copy_out` boş). Query Tool `COPY … FROM STDIN / TO STDOUT` ifadelerini açıkça reddeder (`pgt-query/src/exec.rs` `unsupported`). Bu özellik COPY akışının ilk kullanıcısıdır.
  - `Client::copy_in(&stmt) -> CopyInSink<U: Buf>`: `Sink::send` geri basınçlıdır. `finish()` eklenen satır sayısını döner. `finish` çağrılmadan düşürülen sink `CopyFail` gönderir ve COPY iptal olur.
  - `Client::copy_out(&stmt) -> CopyOutStream` (`Bytes` parçaları).
- **Bağlantı** (`crates/pgt-core/src/connection.rs`):
  - `ConnectionManager::open_dedicated(server, Target, SessionProfile) -> DedicatedConn { client, info, notices, cancel: CancelHandle }`.
  - `SessionProfile::Data { lock_timeout_ms }`: yazılabilir, `statement_timeout=0`, `standard_conforming_strings=on`.
  - `CancelHandle::cancel()` TLS'li iptal isteği gönderir.
- **Koruma** (`pgt-core/src/config.rs`): `ServerConfig.read_only_lock` ve `ServerConfig::is_production()`. Kapı emsalleri:
  - `pgt-ddl/src/data/manager.rs` `Guard { locked, production }`.
  - Yedekleme `restore_start` sırası: kilit → plan → onay → üretim onayı.
- **Kaynak yükleme** (`pgt-ddl/src/data/source.rs` `load_source`): `DataSource` şunları verir:
  - Kolonlar: `attnum`, `name`, `type_display`, `not_null`, `has_default`, `identity`, `generated`, `insertable`.
  - `relkind`, `can_select`, `can_insert`, `locked`, `fingerprint`.
  - Hedef çözümü `ddl_target_of` ile yapılır (düğüm → `ObjectRef` + `databaseOid`).
- **Kaçırma** (`pgt-ddl/src/quote.rs`): `quote_ident`, `quote_literal` (`\` varsa `E'…'`, `'` ikilenir; NUL `debug_assert`).
- **İş emsalleri:**
  - `pgt-backup`: `jobId` ön yüzde üretilir, `Channel<…Event>`, `…_cancel(jobId)`, sonuç `outcome: success|failed|cancelled`, `hint`, `FieldError`/`JobPlan`.
  - `cancel_all` hem `on_page_load` hem `RunEvent::Exit` kancalarındadır (`src-tauri/src/main.rs`).
  - Pencere kapanırsa (kanal gönderimi başarısız) iş iptal edilir.
- **Ön yüz:**
  - Menü: `src/features/explorer/actions.ts`. Etiketler tembel `menu-labels.ts`'tedir (Plan 40b telafi B).
  - Yedekleme diyalogları `App.tsx`'te tek `backupJob` sinyali + `lazy(BackupDialogs)` + `everOpened` ile açılır. `BackupDialogs` boşta ısıtılır (`prefetchIdle`). Dosya seçici `makePicker` ile yapılır (`@tauri-apps/plugin-dialog` `open`/`save`). "Klasörü göster" `backup_reveal` ile yapılır.
- **Ana paket bütçesi** (`scripts/bundle-budget.json`): `mainMaxBytes` 125,191, `startupMaxBytes` 152,864, pay 0. §16.1 rolldown dersi: tembel bir denetleyici ile tembel bir görünüm aynı yeni modülü içe aktarırsa o modül ortak parçaya ayrılır ve ana paketin `__vite__mapDeps` dizisine girdi ekler (+37 B).

## 2. Kararlar

| Konu | Karar |
|---|---|
| Yeni bağımlılık | **Yok.** Bölücü ve önizleme kod çözücüleri elle yazılır. `csv` ve `encoding_rs` gerekmez (§3.1). `futures-util`'e `sink` özelliği eklenir; bu özellik `tokio-postgres` üzerinden zaten derlenir (`Cargo.lock`'ta `futures-sink` var), indirme yoktur. `copy_in` parçası `std::io::Cursor<Vec<u8>>`'dir (`bytes::Buf` uygular); `bytes` doğrudan bağımlılık olmaz. |
| Crate | Yeni iç crate **`crates/pgt-csv`**. Bağımlılıkları: `pgt-core`, `pgt-ddl` (`load_source`, `quote_*`, `FieldError`, `Risk`), `pgt-query` (yalnız `export::{tmp_path, check_target}`; bunlar `pub` yapılır), `tokio-postgres`, `futures-util`, `tokio`, `serde`, `ts-rs`, `tracing`, `uuid`. Döngü yoktur: hiçbiri `pgt-csv`'ye bağlı değildir. |
| Ayrıştırma bölüşümü | İstemci (Rust) yalnız **yapıyı** ayırır: kayıt ve alan sınırları, PG'nin CSV kurallarıyla birebir (§3.2). **Değeri PG ayrıştırır:** tırnak/kaçış çözümü, NULL tanıma, kodlama dönüşümü, tip girişi. İstemci alanların **ham baytlarını** değiştirmeden iletir. Önizleme de aynı bölücüyü kullanır, bu yüzden önizleme ile yükleme aynı kayıtları görür. |
| Atlanan CSV kolonları | **İstemci tarafı izdüşüm:** bölücü atlanan alanların baytlarını göndermez; seçili alanların ham dilimleri aynı ayırıcıyla birleştirilir. **Geçici tablo + `INSERT … SELECT` reddedildi:** iki kat G/Ç, `TEMP` yetkisi ve `temp_buffers`/disk gerektirir, ve tip hatalarında `CONTEXT: COPY …, line N` kaybolur (kullanıcı kararı satır numarası ister). |
| Başlık | Başlık kaydı istemcide okunur ve **PG'ye gönderilmez**; COPY'de `HEADER` yoktur. Bu yüzden `HEADER MATCH` (PG 15+) gerekmez ve sürüm farkı çıkmaz. Eşleme istemcide yapılır. |
| Kodlama | Dönüşümü PG yapar: `COPY … WITH (ENCODING '<ad>')`. Bu seçenek `STDIN` akışına da uygulanır; `client_encoding` UTF8 kalır. İzin listesi yalnız **ASCII-güvenli** (sunucu tarafı) kodlamalardır: `UTF8`, `LATIN1`, `LATIN5`, `LATIN9`, `WIN1250`, `WIN1251`, `WIN1252`, `WIN1254`. Bu kodlamalarda ayırıcı/tırnak/CR/LF baytı çok baytlı dizinin içinde geçemez, bu yüzden bayt düzeyindeki bölücü doğrudur. İstemci-yalnız kodlamalar (SJIS, BIG5, GBK, UHC, GB18030, JOHAB) desteklenmez (backlog). |
| Önizleme çözücüleri | UTF-8 (`from_utf8_lossy` + geçersiz bayt uyarısı) ve 7 tek baytlı kodlama için elle yazılmış 128 girdilik tablolar (0x80–0xFF → `Option<char>`; LATIN1 özdeşliktir). Tablolar Docker'da PG'nin `convert_from` çıktısıyla bayt bayt doğrulanır (§8). Tanımsız bayt → U+FFFD + uyarı. |
| Kodlama önerisi | Dosya UTF-8 BOM ile başlıyorsa `UTF8`; ilk 1 MiB geçerli UTF-8 ise `UTF8`; değilse `WIN1254` önerilir (kurum varsayılanı). Bu yalnız bir öneridir; kullanıcı değiştirir. BOM önizlemede ve akışta atlanır (Query Tool dışa aktarması BOM yazar). |
| Ayırıcı önerisi | İlk açılışta, ilk kaydın tırnak dışı `,` `;` TAB `|` sayılarına göre en sık olan önerilir; eşitlikte `,`. |
| Seçenekler | Ayırıcı, tırnak ve kaçış karakteri: tek ASCII bayt; CR, LF ve NUL olamaz; ayırıcı tırnakla aynı olamaz. NULL dizgesi: ≤ 64 bayt yazdırılabilir ASCII; ayırıcıyı ve tırnağı içeremez; `\.` olamaz. Hepsi `quote_literal` ile yazılır (§3.4). |
| İşlem sırası | Özel bağlantı (`SessionProfile::Transfer`, §3.7) → `BEGIN` → [`TRUNCATE`] → `COPY … FROM STDIN` akışı → `finish` → iptal bayrağı denetimi → `COMMIT`. Hata ya da iptalde `ROLLBACK` yapılır. `COMMIT` SQLSTATE'siz başarısız olursa `outcome: unknown` döner (veri düzenleyici emsali). |
| Eşlenmeyen tablo kolonları | COPY kolon listesine girmez ve **varsayılan değerlerini** alır. NOT NULL + varsayılansız + eşlenmemiş kolon bir **uyarıdır**, engellemez (tetikleyici doldurabilir); hata PG'den 23502 olarak gelir. |
| Hedef tablo | `relkind` `r` (bölüm dahil) ve `p` (bölümlü tablo; PG yönlendirir). Sistem şeması, view, MV ve yabancı tablo yoktur. Üretilmiş kolonlar (PG 12+) eşleme hedefi olamaz. `GENERATED ALWAYS` kimlik kolonuna COPY değeri doğrudan yazar (`OVERRIDING SYSTEM VALUE` gibi); bu durumda sequence ilerlemez notu gösterilir. |
| TRUNCATE | `TRUNCATE TABLE ONLY <t>` (`relkind r`; kalıtım çocuklarına dokunmaz, veri düzenleyicinin `ONLY` kuralı) ya da `TRUNCATE TABLE <t>` (`p`; bölümleri de boşaltır). `CASCADE` ve `RESTART IDENTITY` yoktur. Aynı transaction'dadır; yükleme başarısız olursa mevcut satırlar geri gelir. |
| Risk ve onay | Ekleme: risk `safe`, ama **her zaman onay ister** (`confirmed`; kullanıcı kararı). TRUNCATE ile: risk `destructive` + onay kutusu. **Üretim sunucusunda TRUNCATE**: ayrıca sunucu adı yazılarak onay (`confirmedProduction`). Ad yazdırma emsal kuralla aynı bileşen davranışıdır (yedekleme/designer, sunucu adı). Kilitli sunucuda içe aktarma `locked` ile reddedilir. Dışa aktarma kilitte de serbesttir ve onay istemez. |
| Hata satırı | PG `DbError::where_()` içinde `COPY <tabloadı>, ` önekli satır aranır ve ilk tamsayı alınır (dile bağımsız; "line"/"satır"). Gönderilen kayıt `N`, istemcide aynı bölücü ve aynı kurallarla dosya yeniden taranarak **kaynak kayıt no + fiziksel satır no + kayıt metni (≤ 4 KiB)** bulunur (§3.8). Kayıt önizlemedeyse önizleme satırı vurgulanır. |
| SQLSTATE ipuçları | Arka uçta (`CsvSummary.hint`), §3.8 tablosu. Ön yüz kod ayrıştırmaz. |
| Dışa aktarma ifadesi | Her zaman `COPY (SELECT <kolonlar> FROM [ONLY] <t>) TO STDOUT WITH (FORMAT csv, HEADER …, DELIMITER …, QUOTE …, ESCAPE …, NULL …, ENCODING …)`. `ONLY` yalnız `relkind r`'dedir. `COPY t TO` bölümlü tabloda PG 10–18'de çalışmaz; üretilmiş kolonların varsayılan listeden düşme kuralı da sürüme göre değişir. Bu yüzden tek, açık kolon listeli biçim kullanılır. Görünüm/MV dışa aktarması backlog'dadır. |
| Dışa aktarma tutarlılığı | Query Tool ile aynıdır: NULL boş ve tırnaksız, boş dizge `""`, başlık ve BOM varsayılan açık, `.tmp` + `rename`, kaydet diyaloğu üzerine yazmayı sorar, varsayılan dosya adı aynı biçimdedir. **Fark:** COPY satır sonu `\n`'dir (Query Tool `\r\n`); bu belgelenir, CRLF seçeneği backlog'dadır. Dışa aktarma oturumu `DateStyle=ISO`, `IntervalStyle=postgres`, `extra_float_digits=3`, `bytea_output=hex` ayarlar; böylece dışa → içe gidiş-dönüş kayıpsız olur (PG 10–11'de float dahil). |
| Önizleme sınırı | En çok **50 kayıt** ve **1 MiB** okunur. Hücre metni gösterimde 200 karakterde kısaltılır. Kayıt 1 MiB'ı aşarsa önizleme kesilir ve not düşer. |
| Bellek | İçe aktarma: 256 KiB okuma tamponu + 256 KiB çıkış parçası. Bölücü kayıt biriktirmez (alan baytları akarken yazılır). Belleğin dosya boyutundan bağımsız olduğu bir sayaç testiyle sabitlenir. Dışa aktarma: `CopyOutStream` parçaları doğrudan `BufWriter`'a gider. |
| İlerleme ve iptal | İçe aktarma `bytes / totalBytes` + gönderilen kayıt sayısı, dışa aktarma bayt + kayıt sayısı (toplam yok) bildirir; en çok 4 olay/sn. İptal = bayrak + `CancelHandle::cancel()` + sink'in düşürülmesi (`CopyFail`) + `ROLLBACK`. `COMMIT` yalnız bayrak temizken gönderilir. |
| Dosya kararlılığı | Önizleme `fileStamp { size, modifiedMs }` döner. Başlatmada farklıysa `file_changed` hatası döner ve önizleme yenilenmelidir. Tablo tanımı için `fingerprint` farkı `plan_changed` döner. |
| Gizlilik | Dosya içeriği, önizleme hücreleri, başlık adları, hatalı kayıt metni, PG `CONTEXT`/`DETAIL` (değer içerir), yol, tablo ve kolon adları **`tracing`'e yazılmaz**; diske ve `localStorage`'a da yazılmaz. Günlüğe yalnız iş türü, sonuç, SQLSTATE, bayt/kayıt sayısı ve süre gider. |
| Arayüz girişi | Tablo düğümünde (sistem dışı) iki eylem: `csvImport` ("CSV'den içe aktar…"; kilitli sunucuda gerekçeyle kapalı) ve `csvExport` ("CSV'ye aktar…"), grup 3, yedeklemenin ardından. Açma, **mevcut `openBackup` kancası ve `backupJob` sinyali** üzerinden olur: yeni App sinyali, `lazy` ya da `Show` eklenmez. `BackupDialogs` bu iki kipte tembel `CsvDialogs` parçasını yükler (§4.1). |
| Ana paket telafisi | Aday A: `ExplorerController.reveal` → arama parçası. Aday B: `App.openSearch` hedef kurulumu → `SearchDialog` (§4.1). Ölçülür; yetmezse durulur ve sorulur. Tavanlar ölçülen değere indirilir. |

## 3. Arka uç (Plan 33a)

### 3.1 Crate yerleşimi ve bağımlılık değerlendirmesi

```
crates/pgt-csv/src/
  lib.rs        CsvManager (iş kaydı, cancel_all), yeniden dışa aktarımlar
  model.rs      CsvFormat, CsvEncoding, CsvPreview, CsvTarget, CsvImportRequest, CsvExportRequest, CsvPlan, CsvEvent, CsvSummary
  split.rs      PG uyumlu akışlı bölücü (durum makinesi; izdüşüm ve sayım kipleri)
  decode.rs     önizleme çözücüleri (UTF-8 + 7 tablo) ve kodlama/ayırıcı önerisi
  validate.rs   seçenek doğrulayıcı → Vec<FieldError>
  mapping.rs    başlık/sıra eşlemesi, eşleme doğrulaması
  sql.rs        COPY / TRUNCATE ifade üretici (saf; insta)
  import.rs     içe aktarma yürütücü (transaction, akış, ilerleme, iptal, hata eşleme)
  export.rs     dışa aktarma yürütücü (copy_out, BOM, atomik dosya)
  errors.rs     kodlar, SQLSTATE → ipucu, CONTEXT ayrıştırıcı
src-tauri/src/csv.rs   Tauri komutları
```

- **`csv` crate'i gerekmez.** RFC 4180 tek başına yetmez: PG'nin CSV kuralları ondan ayrılır (tırnak alanın ortasında da açılır, kaçış tırnaktan farklı olabilir). Bölücünün PG'yi birebir izlemesi gerekir. Bu yüzden 300 satırlık bir durum makinesi daha güvenlidir. `csv` crate'i ham alan dilimlerini ve tırnaklı/tırnaksız bilgisini PG anlamıyla vermez.
- **`encoding_rs` gerekmez.** Yüklemede dönüşümü PG yapar (`ENCODING`). İstemci yalnız önizlemeyi ve hata kaydını gösterirken çözer. Bunun için UTF-8 (std) ve 7 tek baytlı tablo (7 × 128 girdi) yeter. Kodlama listesi genişletilmek istenirse (`WIN1256`, `KOI8R`, …) yeni tablo eklemek yeter; istemci-yalnız çok baytlı kodlamalar için `encoding_rs` gerekir (backlog, onay ister).
- `src-tauri/Cargo.toml`'a `pgt-csv` eklenir. `AppState.csv: Arc<CsvManager>`. `cancel_all` hem `on_page_load` hem `RunEvent::Exit` kancalarına eklenir; çıkıştaki 500 ms bekleme koşulu `csv_cancels > 0`'ı da kapsar.

### 3.2 Bölücü (PG `CopyReadLineText` + `CopyReadAttributesCSV` uyumu)

- **Girdi:** bayt akışı, `d` (ayırıcı), `q` (tırnak), `e` (kaçış). Kurallar PG'nin CSV yolunun yazıya dökülmüş hâlidir:
  - **Tırnak dışında:**
    - `d` alanı bitirir.
    - `\n` kaydı bitirir. `\r` de kaydı bitirir; ardından `\n` gelirse o bayt da tüketilir.
    - `q` tırnağı açar. Bu yalnız alan başında değil, **alanın her yerinde** olur (PG: `ab"c,d"e` tek alandır, değeri `abc,de`).
    - Diğer baytlar veridir.
  - **Tırnak içinde:**
    - `e ≠ q` ise: `e` ardından `q` ya da `e` gelirse iki bayt da veridir (kaçış). Ardından başka bir bayt gelirse `e` düz veridir.
    - `q` için: `e = q` ve sonraki bayt `q` ise iki bayt veridir (`""`). Değilse tırnak kapanır.
    - CR ve LF veridir.
  - Tek baytlık ileri bakış parça sınırlarını aşar: durum makinesi "bekleyen kaçış" ve "bekleyen tırnak" durumlarını taşır. Parça sınırının her bayt konumuna düştüğü özellik testi aynı çıktıyı doğrular.
- **Kayıt kuralları:**
  - Alan sayısı `K`: başlık varsa başlık kaydından, yoksa ilk veri kaydından alınır. Sonraki her kaydın tam `K` alanı olmalıdır. Aksi `csv_shape` hatası olur: "Kayıt R (satır L): K alan bekleniyordu, M bulundu."
  - Tamamen boş fiziksel satır (tırnak dışında iki satır sonu arası 0 bayt):
    - `K > 1` iken atlanır ve sayılır (not: "N boş satır atlandı").
    - `K = 1` iken PG anlamı korunur: tek boş tırnaksız alan, yani NULL ya da NULL dizgesi.
  - Dosya sonunda kapanmamış tırnak `csv_shape` hatası olur: "Kayıt R (satır L'de başlayan) kapanmamış tırnakla bitiyor."
  - Son kaydın satır sonu olmayabilir.
  - Satır sonları **normalleştirilir:** gönderilen her kayıt `\n` ile biter. PG karışık satır sonunu reddederdi ("unquoted carriage return found in data"); istemci bu konuda bilerek daha hoşgörülüdür.
  - UTF-8 BOM (`EF BB BF`) yalnız dosya başında ve yalnız kodlama `UTF8` iken atlanır. Diğer kodlamalarda BOM görülürse önizlemede "Dosya UTF-8 BOM ile başlıyor; kodlama UTF8 olmalı" uyarısı çıkar.
- **Kipler:**
  - **Önizleme:** her alan için `{ raw: &[u8], quoted: bool }` ve kaydın başladığı fiziksel satır numarası. PG değer çözümü önizleme için istemcide taklit edilir: tırnaklar kaldırılır, kaçışlar çözülür, tırnaksız alan NULL dizgesine birebir eşitse NULL sayılır.
  - **İzdüşüm (yükleme):** seçili alanların ham baytları (tırnak ve kaçışlarıyla birlikte, değiştirilmeden) çıkışa yazılır. Seçili alanlar arasına `d`, kayıt sonuna `\n` konur. Kayıt biriktirilmez.
  - **Sayım/arama:** yalnız kayıt ve fiziksel satır sayar. Hata sonrası `N`'inci gönderilen kaydı bulur ve kaydın ham baytlarını en çok 4 KiB toplar.
- **`\.` koruması:** PG 10–17'de `COPY FROM STDIN` CSV kipinde yalnız `\.` içeren satır veri sonu sayılır; kalan satırlar **sessizce yüklenmez**. Gönderilecek kayıt tam olarak `\.` (2 bayt, tırnaksız tek alan) ise `q\.q` olarak gönderilir. Değer aynıdır: NULL dizgesi `\.` olamaz (§3.4) ve tırnaklı `\.` PG 18'de de dizgedir. Docker testi PG 10–18'de satır sayısını doğrular.
- **Üst sınır yok:** alan ya da kayıt uzunluğu istemcide sınırlanmaz (bellek akışlıdır). PG'nin kendi sınırı geçerlidir (1 GB'a yakın satır; hata 54000).

### 3.3 Önizleme (`csv_inspect`) ve kodlama çözücüleri

- **Girdi:** `path`, `format` (§3.4), `previewRows` (sabit 50).
- **Akış:** dosyanın ilk 1 MiB'ı okunur → BOM denetlenir → bölücü önizleme kipinde çalışır → alanlar seçili kodlamayla çözülür.
- **Çıktı (`CsvPreview`):**
  - `fileSize`, `fileStamp`.
  - `suggested { encoding, delimiter }`: yalnız ilk çağrıda kullanılır; ön yüz kullanıcı değiştirince yok sayar.
  - `bom`, `fieldCount`.
  - `header: string[] | null` (çözülmüş, kırpılmamış).
  - `rows: { record, line, cells: { text, null, quoted, truncated }[] }[]`.
  - `shapeErrors: { record, line, expected, found }[]` (ilk 5).
  - `invalidBytes: bool` (UTF-8 hatası ya da tanımsız tek baytlı kod), `truncated: bool` (1 MiB ya da 50 kayıt sınırı), `emptyLinesSkipped`.
- **Sunucu gerekmez.** Komut bağlantı açmaz ve kilitten bağımsızdır.
- **Hatalar:**
  - `invalid_source`: dosya yok, klasör, okunamıyor ya da başka uygulama kilitli. İletide yol yoktur. Sınıf `std::io::ErrorKind`'den çıkar; Windows paylaşım ihlali ipucu: "Dosya başka bir uygulamada açık olabilir."
  - `invalid_request`: biçim alan hataları.
- **Tablolar** (`decode.rs`): `LATIN1` (özdeş), `LATIN5` (ISO-8859-9 = LATIN1 + D0 Ğ, DD İ, DE Ş, F0 ğ, FD ı, FE ş), `LATIN9` (ISO-8859-15), `WIN1250`, `WIN1251`, `WIN1252`, `WIN1254`. Her tablo 0x80–0xFF için `Option<char>` verir. Tanımsız girdiler (ör. WIN1252/WIN1254'te 0x81, 0x8D, 0x8F, 0x90, 0x9D) `None`'dır. PG'nin bu baytlar için ne yaptığı (hata ya da eşleme) Docker testinde tabloya yazılır ve tablo PG ile aynı olur.

### 3.4 Seçenek doğrulayıcı (`validate.rs`)

`CsvFormat { delimiter: String, quote: String, escape: String, header: bool, nullString: String, encoding: CsvEncoding }`. Varsayılanlar: `,`, `"`, `"` (tırnakla aynı), `header: true`, `""` (PG CSV varsayılanı: tırnaksız boş alan NULL'dır), `UTF8`.

| Alan yolu | Kural | İleti |
|---|---|---|
| `format.delimiter` | Tam olarak 1 karakter; `\t` ya da 0x20–0x7E; `\r`, `\n` ya da NUL değil | "Ayırıcı tek bir ASCII karakter olmalı (satır sonu olamaz)." |
| `format.quote` | 1 karakter, 0x21–0x7E | "Tırnak tek bir yazdırılabilir ASCII karakter olmalı." |
| `format.quote` | ayırıcıdan farklı | "Ayırıcı ile tırnak aynı olamaz." |
| `format.escape` | 1 karakter, 0x21–0x7E (tırnakla aynı olabilir) | "Kaçış karakteri tek bir yazdırılabilir ASCII karakter olmalı." |
| `format.nullString` | ≤ 64 bayt; 0x20–0x7E | "NULL dizgesi en çok 64 yazdırılabilir ASCII karakter olabilir." |
| `format.nullString` | ayırıcıyı ya da tırnağı içermez | "NULL dizgesi ayırıcıyı ya da tırnak karakterini içeremez." |
| `format.nullString` | `\.` değil | "NULL dizgesi `\.` olamaz." |
| `format.encoding` | izin listesinde (serde enum; bilinmeyen değer seri çözümde reddedilir) | — |

- Bütün değerler ASCII'dir ve `quote_literal` ile yazılır. `'` tırnak ya da ayırıcı olarak `''''`'e, `\` `E'\\'`'ye çevrilir. TAB ham sekme karakteriyle `'⇥'` olarak gider (PG kabul eder). Kodlama adı `quote_literal` ile verilir (`ENCODING 'WIN1254'`).
- Saf testler bu kuralları PG'nin kendi reddiyle karşılaştırır: Docker'da her reddedilen kombinasyon PG'de de 22023/42601 vermelidir. Kabul edilenlerin PG'de geçmesi gerekir.

### 3.5 Eşleme (`mapping.rs`)

- **Hedef** (`csv_target`):
  - `load_source` ile kaynak yüklenir ve `CsvTarget` döner: `{ source: DataSource, production, rlsActive, canTruncate }`.
  - `rlsActive` = `relrowsecurity` ve rol RLS'yi atlamıyor: sahip değil ya da `relforcerowsecurity` açık, süper kullanıcı değil, `BYPASSRLS` yok.
  - `canTruncate` = `has_table_privilege(oid, 'TRUNCATE')`.
  - `relkind` `r`/`p` dışındaysa `invalid_request` (`object`) döner: "CSV yalnız tabloya içe aktarılabilir."
- **Hedef olabilecek kolonlar:** `insertable` (INSERT yetkisi ∧ üretilmemiş) ve silinmemiş kolonlar.
- **Otomatik eşleme (başlık var):** her CSV başlığı için sırayla:
  1. Birebir ad eşitliği.
  2. Baştaki/sondaki ASCII boşluk kırpılmış birebir eşitlik.
  3. Büyük/küçük harf duyarsız eşitlik (Unicode `to_lowercase`; `İ`/`ı` için ek kural yok).
  - Bir tablo kolonu en çok bir CSV kolonuna verilir. Aynı aday iki başlığa düşerse ikisi de eşlenmez ve "belirsiz" uyarısı çıkar.
  - Eşleşmeyen başlık "atla" olur.
- **Sıraya göre (başlık yok):** CSV kolonu `i` → `i`'nci hedef olabilecek kolon (attnum sırası; üretilmiş kolonlar atlanır). Fazla CSV kolonları "atla" olur ve uyarı çıkar. Eksikse kalan tablo kolonları varsayılan değerini alır.
- **İstek biçimi:** `mapping: (string | null)[]`. Uzunluk `fieldCount`'tur; `i`'nci öğe hedef kolon **adı** ya da `null` (atla) olur. Ad kullanılır; kolon sırası değişse de `fingerprint` farkı `plan_changed` ile yakalanır.
- **Doğrulama (alan hataları):**
  - `mapping`: "En az bir kolon eşlenmeli." / "Eşleme kolon sayısı dosyayla uyuşmuyor; önizlemeyi yenileyin."
  - `mapping[i]`: "Kolon bulunamadı." / "Üretilmiş kolona yazılamaz." / "Bu kolona yazma yetkiniz yok." / "Bu kolon başka bir CSV kolonuna da eşlendi."
- **Uyarılar (`CsvPlan.notes`; engellemez):**
  - NOT NULL + varsayılansız + eşlenmemiş kolon.
  - `GENERATED ALWAYS` kimlik kolonuna değer yazılıyor; sequence ilerlemez, sonraki INSERT'ler çakışabilir.
  - Tetikleyiciler çalışır, kurallar (`RULE`) çalışmaz.
  - `rlsActive` (yükleme 0A000 ile reddedilecek; §3.8).
  - `truncate && !canTruncate`.
  - TRUNCATE tabloyu yükleme bitene dek `ACCESS EXCLUSIVE` kilitler; okuyucular da bekler.

### 3.6 COPY ifadesi ve sürüm farkları (`sql.rs`)

- **İçe aktarma:**

  ```sql
  COPY "şema"."tablo" ("k1", "k3") FROM STDIN WITH (FORMAT csv, DELIMITER ',', QUOTE '"', ESCAPE '"', NULL '', ENCODING 'WIN1254')
  ```

  - Kolon listesi seçili CSV alanlarının **CSV sırasıyla** hedef adlarıdır (izdüşümün yazdığı sırayla aynı).
  - Şema, tablo ve kolon adları `quote_ident` ile yazılır; sabitler `quote_literal` ile.
  - `HEADER` yoktur (§2).
- **TRUNCATE:** `TRUNCATE TABLE ONLY "şema"."tablo"` (`r`) ya da `TRUNCATE TABLE "şema"."tablo"` (`p`).
- **Dışa aktarma:**

  ```sql
  COPY (SELECT "k1", "k2" FROM ONLY "şema"."tablo") TO STDOUT WITH (FORMAT csv, HEADER true, DELIMITER ',', QUOTE '"', ESCAPE '"', NULL '', ENCODING 'UTF8')
  ```

- **Önizleme metni:** `CsvPlan.statements` bu ifadeleri **veri içermeden** gösterir. Diyalog bunları salt okunur gösterir; "Query Tool'da aç" yoktur.
- **PG 10–18 farkları:**

| Özellik | Sürüm | Bu tasarımda |
|---|---|---|
| `WITH ( … )` seçenek listesi, `FORMAT csv`, `ENCODING`, `FORCE_NULL` | 9.x+ (`FORCE_NULL` 9.4+) | `FORMAT`/`ENCODING` kullanılır; `FORCE_NULL` backlog'da ("tırnaklı boşu NULL say") |
| `HEADER MATCH` | 15+ | Kullanılmaz (başlık istemcide) |
| `DEFAULT '<dizge>'` | 16+ | Kullanılmaz (backlog) |
| `ON_ERROR ignore`, `LOG_VERBOSITY` | 17+ | Kullanılmaz (hep ya da hiç) |
| `REJECT_LIMIT` | 18+ | Kullanılmaz |
| CSV'de `\.` veri sonu | ≤ 17 STDIN'de veri sonu; 18'de değil | İstemci tırnaklar (§3.2) |
| Bölümlü tabloya `COPY FROM` | 10+ | Desteklenir (`p`) |
| Üretilmiş kolon | 12+ (18'de `VIRTUAL`) | Eşleme hedefi olamaz; dışa aktarmada SELECT listesi açıktır |
| RLS'li tabloya `COPY FROM` | Tümü: 0A000 (RLS etkinse) | İpucu; INSERT yedek yolu backlog'da |

### 3.7 İçe aktarma yürütme (`import.rs`)

- **Oturum profili:** `pgt-core`'a `SessionProfile::Transfer { read_only: bool, lock_timeout_ms: u32 }` eklenir.
  - `application_name = 'pg-tools csv'`; Dashboard'da işi ayırt etmek için kullanılır.
  - `statement_timeout=0`.
  - `default_transaction_read_only` `read_only`'den gelir. İçe aktarmada `off`'tur; kilitli sunucuda bağlantı hiç açılmaz.
  - `lock_timeout` ve `standard_conforming_strings=on`.
  - Dışa aktarmada ek olarak `DateStyle=ISO`, `IntervalStyle=postgres`, `extra_float_digits=3`, `bytea_output=hex`.
  - `validate_profile` sınırları: `lock_timeout_ms` 0–600000.
- **Kapı sırası (`csv_import_start`):**
  1. Kayıtsız sunucu.
  2. `read_only_lock` → `locked`. Bu her şeyden önce gelir; dosya bile açılmaz.
  3. İstek doğrulaması (§3.4, §3.5) → `invalid_request` (ilk alan hatası).
  4. Kaynak yükleme + `fingerprint` eşitliği → `plan_changed`.
  5. `fileStamp` eşitliği → `file_changed`.
  6. `confirmed` yok → `confirmation_required`.
  7. `truncate` ∧ üretim ∧ `!confirmedProduction` → `production_confirmation_required`.
  8. `jobId` kaydı (yineleniyorsa `invalid`).
  9. Yürütme.
- **Yürütme:**
  1. `open_dedicated(server, Target::Database(oid), Transfer { read_only: false, lock_timeout_ms })`.
  2. `BEGIN`. `truncate` ise `phase: truncate` olayı + `TRUNCATE …`.
  3. `phase: copy` + `client.copy_in(<COPY>)` → sink.
  4. Dosya okunur (`BufReader`, 256 KiB): BOM → başlık kaydı tüketilir → bölücü izdüşüm kipinde çıkış tamponuna yazar. Tampon ≥ 256 KiB olunca `sink.send(Cursor::new(buf))` çağrılır; bu geri basınçla bekler.
  5. Her gönderimden sonra iptal bayrağı denetlenir. İlerleme en çok 250 ms'de bir gönderilir (`progress { bytes, totalBytes, records }`).
  6. Dosya sonunda kalan tampon gönderilir → `sink.finish()` → `rows` (PG'nin saydığı eklenen satır).
  7. Bayrak temizse `phase: commit` + `COMMIT`.
  8. Gönderilen kayıt ile `rows` farklıysa not: "Gönderilen N kayıttan M'i eklendi; tetikleyiciler satır atlamış olabilir."
- **İptal (`csv_cancel(jobId)`):** bayrak kurulur ve `CancelHandle::cancel()` çağrılır (sunucuda süren COPY ya da TRUNCATE 57014 ile biter). Yürütücü sink'i düşürür (`CopyFail`) ve `ROLLBACK` dener; bağlantı her durumda kapanır.
  - **Geri alma güvencesi:** `COMMIT` yalnız bayrak temiz ve `finish` başarılıyken gönderilir. Bağlantı koparsa sunucu açık transaction'ı geri alır.
  - İptal `COMMIT` gönderildikten sonra gelirse sonuç `success` olur ve not düşer ("İptal geç kaldı; veri kaydedildi").
  - `COMMIT` SQLSTATE'siz hatayla biterse `unknown` olur: "Sonuç bilinmiyor; tabloyu denetleyin."
- **Sonuç (`CsvSummary`):**
  - `outcome: success | failed | cancelled | unknown`, `records` (gönderilen), `rows` (eklenen; yalnız `success`), `bytes`, `elapsedMs`, `truncated: bool` (TRUNCATE uygulandı ve kalıcı).
  - `error: { sqlstate, message, detail, hint } | null`: PG iletisi olduğu gibi aktarılır, yalnız kullanıcıya gösterilir.
  - `failedRecord: { record, line, raw, column } | null` (§3.8).
  - `hint: string | null`, `notes: string[]`.
  - `failed`, `cancelled` ve `unknown` dışında hiçbir sonuçta yazma kalmaz; `cancelled` ve `failed`'da tablo önceki hâlindedir.
- **Pencere/kanal:** olay gönderimi başarısız olursa iptal edilir (yedekleme emsali).

### 3.8 Hata eşleme

- **Satır numarası:**
  - `DbError::where_()` satırlara bölünür. `COPY <relname>, ` önekiyle başlayan satır aranır; `relname` PG'nin yazdığı nitelenmemiş tablo adıdır ve istemci bunu bilir, bu yüzden adında virgül olan tablolar da doğru ayrılır. Önekten sonraki ilk ondalık sayı `N` olur. Dil bağımsızdır ("line"/"satır"/…).
  - Varsa `, column <ad>:` parçasından kolon adı alınır; ad önekle bilinen kolon listesinde aranır.
  - Bulunamazsa (ertelenmiş kısıt `COMMIT`'te, TRUNCATE hatası) `failedRecord = null` olur.
- **Kayıt eşlemesi:**
  - PG'nin `line N`'i başlıksız gönderilen akıştaki N'inci kayıttır. PG CSV kipinde kayıt başına bir satır sayar; tırnak içi satır sonları bu sayıyı artırmaz. Bu Docker'da çok satırlı alan fikstürüyle doğrulanır; tutmazsa plan notunda düzeltilir.
  - Dosya aynı bölücü ve aynı kurallarla (BOM, başlık, boş satır atlama) yeniden taranır ve N'inci gönderilen kayıt bulunur: kaynak kayıt no, başladığı fiziksel satır, ham metin (≤ 4 KiB, seçili kodlamayla çözülmüş, denetim ve bidi karakterleri görünür).
  - Tarama dosya sonuna kadar sürebilir. İlerleme olayı gönderilmez; tarama iptal edilebilir.
  - `failedRecord.record ≤ 50` ise ön yüz önizleme satırını vurgular.
- **İstemci hataları:** `csv_shape` (alan sayısı, kapanmamış tırnak) PG'ye gönderilmeden yakalanır. COPY o ana dek akmış olsa bile iptal edilir ve geri alınır. Aynı `failedRecord` biçimi kullanılır; `sqlstate` `null`, `error.message` istemci iletisidir.
- **SQLSTATE → ipucu** (`errors.rs`; kod her zaman hatadan okunur):

| SQLSTATE | Durum | İpucu |
|---|---|---|
| 22P02 | Geçersiz değer (tip girişi) | "Değer kolon tipine uymuyor. Kolon eşlemesini, ayırıcıyı ve NULL dizgesini denetleyin." |
| 22P04 | CSV biçimi (eksik/fazla alan, tırnak) | "Dosya biçimi seçilen ayarlarla uyuşmuyor: ayırıcı, tırnak ve kaçış karakterini denetleyin." |
| 22021, 22P05 | Geçersiz bayt / karşılığı olmayan karakter | "Kodlama yanlış seçilmiş olabilir; önizlemede Türkçe karakterleri denetleyin." |
| 22001 | Dizge çok uzun | "Değer kolonun uzunluk sınırını aşıyor." |
| 22003 | Sayı aralık dışı | "Sayı kolon tipinin aralığı dışında." |
| 22007, 22008 | Tarih/saat biçimi | "Tarih biçimi sunucunun DateStyle ayarıyla uyuşmuyor; ISO (YYYY-AA-GG) biçimi her zaman çalışır." |
| 23502 | NOT NULL ihlali | "NOT NULL kolon boş: kolon eşlenmemiş ya da değer NULL dizgesine eşit." |
| 23505 | Benzersizlik ihlali | "Tabloda aynı anahtarlı satır var; gerekirse \"Önce tabloyu boşalt\"ı seçin." |
| 23503 | Yabancı anahtar | "Başvurulan satır yok." |
| 23514 | CHECK | "Satır bir CHECK kısıtını ihlal ediyor." |
| 42501 | Yetki | "Tabloya INSERT (ya da TRUNCATE) yetkiniz yok." |
| 0A000 + RLS | RLS'li tabloya COPY | "Satır düzeyi güvenlik (RLS) etkin tabloya COPY ile yükleme yapılamaz." |
| 0A000 + TRUNCATE | FK ile başvurulan tablo | "Bu tabloya başka tablolardan yabancı anahtar var; TRUNCATE yapılamaz (CASCADE desteklenmez)." |
| 55P03 | Kilit zaman aşımı | "Tablo başka bir oturumca kilitli; daha sonra deneyin ya da kilit bekleme süresini artırın." |
| 57014 | İptal | (sonuç `cancelled`; ipucu yok) |
| 25006 | Salt okunur transaction | "Sunucu ya da veritabanı salt okunur." |

  - 0A000'in iki durumu ifade evresiyle ayrılır: `phase` `truncate` mı `copy` mu. İleti metni ayrıştırılmaz.
- **Dışa aktarma hataları:** 42501 → "Tabloyu okuma (SELECT) yetkiniz yok."; 22P05 → "Bir değer seçilen kodlamada temsil edilemiyor; UTF8 seçin."; dosya hataları `config` → "Dosya yazılamadı; başka bir uygulamada açık olabilir." (Query Tool `lockedTarget` ile aynı anlam).

### 3.9 Dışa aktarma yürütme (`export.rs`)

- **İstek:** `CsvExportRequest { path, object, fingerprint, columns: string[] | null (null = tümü, attnum sırası), format: CsvFormat, bom: bool }`.
  - `bom` yalnız `UTF8` ile geçerlidir; değilse `format.encoding` alan hatası: "BOM yalnız UTF8 ile yazılabilir."
- **Kapılar:** kayıtsız sunucu → doğrulama → `fingerprint` → `jobId`. Kilit kapısı yoktur (salt okunur oturum: `Transfer { read_only: true }`). Onay yoktur.
- **Akış:**
  1. `check_target(path)`.
  2. `.tmp` dosyası açılır (`tmp_path`); `bom` ise BOM yazılır.
  3. `copy_out(<COPY>)` akışının her parçası `BufWriter`'a yazılır. Kayıt sayısı bölücünün sayım kipiyle tutulur. İlerleme `{ bytes, records }` ile gönderilir.
  4. Akış bitince `flush` → `rename`.
  5. Hata ya da iptalde `.tmp` silinir; hedefe dokunulmaz.
- **İptal:** bayrak + `CancelHandle::cancel()`. Akış düşürülür ve bağlantı kapanır.
- **Sonuç:** `CsvSummary` (aynı tür; `rows` = yazılan kayıt, `failedRecord` yok, `outputPath` dolu).

### 3.10 Komutlar, türler, olaylar ve hata kodları

| Komut | Bağımsız değişkenler (camelCase) | Dönüş |
|---|---|---|
| `csv_inspect` | `path`, `format` | `CsvPreview` (sunucu gerekmez) |
| `csv_target` | `serverId`, `databaseOid`, `object: ObjectRef` | `CsvTarget` |
| `csv_import_plan` | `serverId`, `databaseOid`, `request: CsvImportRequest` | `CsvPlan { statements, risk, notes, errors: FieldError[] }` (komut hatası vermez; alan hataları `errors`'ta) |
| `csv_import_start` | `serverId`, `databaseOid`, `request`, `jobId`, `confirmed`, `confirmedProduction`, `onEvent: Channel<CsvEvent>` | `CsvSummary` |
| `csv_export_start` | `serverId`, `databaseOid`, `request: CsvExportRequest`, `jobId`, `onEvent` | `CsvSummary` |
| `csv_cancel` | `jobId` | `void` (bilinmeyen kimlik yok sayılır) |

- `CsvImportRequest { path, fileStamp, object, fingerprint, format, mapping, truncate, lockTimeoutMs }`. `lockTimeoutMs` varsayılanı 5000'dir; 0 sınırsızdır ve yalnız açık seçimle verilir.
- **Olaylar** (`event` etiketi): `started` → `phase { phase: "truncate" | "copy" | "commit" }` → `progress { bytes, totalBytes: number | null, records }`* → `finished` (`CsvSummary` ile aynı alanlar). `finished` her zaman son olaydır.
- **Hata kodları** (`ErrorPayload.code`; ileti adsız ve yolsuzdur): `not_connected`, `unknown_server`, `not_found`, `locked`, `invalid_request` (`detail` = alan yolu), `plan_changed`, `file_changed`, `confirmation_required`, `production_confirmation_required`, `invalid_source`, `invalid` (yinelenen `jobId`). PG hataları komut hatası olarak değil, `CsvSummary { outcome: failed, error }` olarak döner (yedekleme emsali).
- Tüm türler ts-rs ile `src/ipc/bindings/`'e çıkarılır. `Debug` elle yazılır: `CsvPreview`, `CsvSummary`, `failedRecord`, `CsvImportRequest.path` ve `mapping` yazdırılmaz (veri düzenleyici backlog dersi).

## 4. Ön yüz (Plan 33b)

### 4.1 Giriş, ana paket ve telafi

- **Menü** (`actions.ts`):
  - `ActionId`'ye `csvImport` ve `csvExport` eklenir. `actionsFor` içinde `node.kind === "table" && !node.flags.system` ise yedeklemenin ardına ikisi birden eklenir. Bölüm altında da gösterilir; COPY bölüme doğrudan yapılabilir.
  - `groupOf` → 3.
  - `disabledReason`: `csvImport` kilitte kapalıdır (`t.query.hint.locked`); `csvExport` açıktır.
  - `executeAction`'da iki eylem `backup`/`restore` dalına katılır: `deps.openBackup?.(id, action)`.
  - `ActionDeps.openBackup` kip türü `"backup" | "restore" | "csvImport" | "csvExport"` olur.
  - Etiketler `menu-labels.ts`'e eklenir (tembel parça).
- **App.tsx değişmez:** `openBackup` zaten `setBackupJob({ mode, nodeId })` yapar; yalnız tür genişler. `BackupDialogs`, `job.mode` `csv*` iken kendi içinde `lazy(() => import("../csv/CsvDialogs"))` çizer ve ortak bağımlılıkları (`ddlTargetOf`, `connect`, `notify`, `tree`, `servers`, `makePicker` çıktısı, `backup_reveal` sarmalayıcısı, `refreshInspector`) **props ile** verir.
  - **Rolldown kuralı (§16.1):** `CsvDialogs` parçası yalnız `BackupDialogs` parçasına özgü bir modülü (`backup/picker.ts`, `job-live.ts`, `backup-commands.ts` …) ya da yalnız QueryTab parçasına özgü bir modülü (`query/export.ts`) **içe aktarmaz**. İçe aktarırsa rolldown ortak parça açar ve ana paketin `__vite__mapDeps`'ine girdi ekler.
  - Varsayılan dosya adı yardımcısı bu yüzden `features/csv/csv-file-name.ts`'e **kopyalanır**. Kaynak: `export.ts` `defaultFileName`/`sanitizeFileBase`. Yorumla bağlanır ve iki yerde de test edilir. Birleştirme backlog'dadır.
  - `CsvDialogs` yalnız ana paketteki modülleri (`ui/*`, `ipc/errors`, `ipc/commands` türleri) ve kendi modüllerini içe aktarır.
- **Ana pakete giren kod:** iki eylem kimliği, `actionsFor`'da bir koşul, `groupOf`/`disabledReason` koşulları ve `executeAction` dal etiketleri. Tahmin +120…+180 B (sıkıştırılmamış, küçültülmüş). IPC sarmalayıcıları `features/csv/csv-commands.ts`'tedir (tembel; `commands.ts`'e eklenmez).
- **Telafi adayları** (kod incelemesiyle seçildi; ikisi de yalnız tembel arama parçasının kullandığı ana paket kodudur):
  - **Aday A: `ExplorerController.reveal` → `src/features/search/search-reveal.ts`.**
    - `reveal` (Plan 32, ana pakete ≈ +545 B getirdi) yalnız `App.revealHit` üzerinden `SearchDialog`'a hizmet eder.
    - Kullandığı yöntemlerin hepsi geneldir: `setFilter`, `expand`, `reload`, `select` ve durum okuması.
    - Serbest işlev `revealNode(ctl: Pick<ExplorerController, "setFilter" | "expand" | "reload" | "select">, state, serverId, path, id)` olarak arama parçasına taşınır. App `SearchDialog`'a `explorer.controller` ve `explorer.state`'i verir; `revealHit` yalnız başarıdaki odak geri çağrısına iner.
    - Testler `controller.test.ts`'ten `search-reveal.test.ts`'e taşınır.
    - Tahmin: −300…−450 B.
    - Kapanış grep'i: `search-reveal` yalnız `SearchDialog.tsx` ve testindedir.
  - **Aday B: `App.openSearch` hedef kurulumu → `SearchDialog`.**
    - App yalnız `setSearchTarget(nodeId)` yapar.
    - `qt_target_of` çağrısı (arama parçasında kendi küçük sarmalayıcısıyla), veritabanı ve sunucu etiketlerinin ağaçtan okunması ve hata bildirimi diyaloğa geçer.
    - Tahmin: −150…−250 B.
    - `commands.qtTargetOf` ana pakette kalır (sorgu denetleyicisi kullanır).
- **Ölçüm ve kural:**
  - Önce kanca eklenir ve ölçülür, sonra A uygulanır ve ölçülür, yetmezse B.
  - `npm run build` + `npm run bundle:check` ile ölçülür; tablo 33b uygulama notlarına girer.
  - Tavanlar ölçülen değere indirilir; pay 0 kalır.
  - A + B yetmezse durulur ve kullanıcıya sorulur; tavan yükseltilmez.
  - `__vite__mapDeps` girdi sayısı (44) değişmemelidir; açılış `modulepreload` yalnız `solid` + `web` kalır.

### 4.2 İçe aktarma diyaloğu (tembel, modal, 3 adım)

Başlık: "CSV'den içe aktar — `şema.tablo` (`sunucu`)". Açılışta `connect` (gerekirse parola), sonra `ddlTargetOf` → `csv_target` çağrılır. Hedef salt okunur ya da desteklenmezse gerekçe şeridi gösterilir ve "İçe aktar" kapalı olur.

1. **Dosya.**
   - "Dosya seç…" yerel açma diyaloğunu açar. Süzgeçler: CSV (`csv`, `txt`, `tsv`) ve Tüm dosyalar.
   - Yol salt okunur metin olarak ve boyutuyla gösterilir.
   - Seçimden sonra `csv_inspect` öneriyle çağrılır; kodlama ve ayırıcı önerileri forma bir kez uygulanır.
2. **Biçim ve önizleme.**
   - Ayırıcı: `,` `;` Sekme `|` Diğer (tek karakter).
   - Tırnak (`"` varsayılan), kaçış ("tırnakla aynı" varsayılan, ya da tek karakter), "İlk satır başlık", NULL dizgesi (boş = "tırnaksız boş alan"), kodlama (izin listesi).
   - Her değişiklikte 200 ms gecikmeli `csv_inspect` çalışır. Nesil sayacı eski yanıtı yok sayar.
   - Model istemci tarafında da aynı kuralla doğrular ve alan altında ileti gösterir; arka uç yine doğrular.
   - Izgara: ≤ 50 kayıt, sanal değil.
     - Kolon başlıkları başlık adlarıdır (yoksa "Kolon 1…").
     - Sol sütunda kaynak satır no gösterilir.
     - NULL soluk italik `[NULL]` (ızgara ile aynı); kısaltılmış hücre `…`.
     - Bidi ve denetim karakterleri görünür (`⟦U+202E⟧`, veri düzenleyici kuralı).
     - Alan sayısı uymayan kayıt hata renginde, ilk 5 tanesi listede.
   - Uyarı şeritleri: geçersiz bayt ("Kodlama yanlış olabilir"), BOM/kodlama çelişkisi, kesilmiş önizleme, atlanan boş satırlar.
3. **Eşleme, seçenekler ve çalıştırma.**
   - Aynı ızgara gösterilir; her CSV kolonunun başlığında bir seçim kutusu vardır: tablo kolonları (`ad · tip`, NOT NULL işareti) ve "— atla —". Üretilmiş ve yetkisiz kolonlar listelenmez.
   - Otomatik eşleme başlık varken açılışta uygulanır; "Ada göre yeniden eşle" ve "Sıraya göre eşle" düğmeleri vardır.
   - Aynı tablo kolonu iki kez seçilirse ikisi de hata rengi alır.
   - Altta "Eşlenmeyen tablo kolonları" listesi vardır (varsayılan değer / NOT NULL uyarısı).
   - **Seçenekler:** "Önce tabloyu boşalt (TRUNCATE)" ve kilit bekleme süresi (5 sn varsayılan; 0 = sınırsız, açık seçim).
   - **Plan:** `csv_import_plan` (150 ms gecikmeli) üretilen `TRUNCATE`/`COPY` ifadelerini, notları ve risk rozetini gösterir. Alan hataları ilgili denetimin yanında görünür.
   - **Onay:**
     - Her zaman bir onay kutusu: "`<dosya adı>` (N MB) içindeki kayıtlar `şema.tablo` tablosuna eklenecek."
     - TRUNCATE seçiliyse ikinci kutu: "Tablodaki mevcut tüm satırlar silinecek."
     - Üretim sunucusunda TRUNCATE için sunucu adını yazma alanı vardır.
     - Plan ya da seçenek değişince onaylar sıfırlanır.
   - **Çalıştırma:**
     - "İçe aktar" ile ilerleme görünümü açılır: aşama (Boşaltılıyor / Yükleniyor / Kaydediliyor), bayt çubuğu (`bytes/totalBytes`), kayıt sayısı, geçen süre, "İptal et".
     - Esc ya da × iş sürerken "İş sürüyor; iptal edilsin mi? (Değişiklikler geri alınır)" diye sorar.
   - **Sonuç:**
     - `success`: "N satır içe aktarıldı (s)". Notlar ve Inspector yenilenir. Diyalog "Kapat" ile kapanır.
     - `failed`: PG iletisi + ipucu + hatalı kayıt paneli ("Kayıt R, satır L, kolon K" + ham metin; önizlemedeyse ilgili satır vurgulanıp kaydırılır). "Ayarlara dön" ile 2. ya da 3. adıma dönülür; dosya ve ayarlar korunur.
     - `cancelled`: "İptal edildi; tablo değişmedi."
     - `unknown`: belirsizlik iletisi.
- **Hafıza:** biçim seçenekleri ve "atla" kararları modül düzeyinde tablo başına hatırlanır (uygulama oturumu boyunca). Yol, önizleme ve eşlemedeki veriler hatırlanmaz ve `localStorage`'a yazılmaz.
- **Dosya değişti / plan değişti:** `file_changed` ve `plan_changed` olunca "Dosya (ya da tablo) önizlemeden sonra değişti" gösterilir ve önizleme/hedef kendiliğinden yenilenir; onaylar sıfırlanır.

### 4.3 Dışa aktarma diyaloğu (tembel, modal, tek adım)

- Başlık: "CSV'ye aktar — `şema.tablo`".
- Seçenekler: içe aktarmayla aynı biçim denetimleri. Başlık yalnız dışa aktarmada `HEADER` olarak gider. Ayrıca BOM (yalnız UTF8'de etkin) ve kolon listesi (hepsi seçili onay kutuları; en az biri).
- "Dışa aktar":
  1. Kaydet diyaloğu açılır: `<tablo>-YYYYMMDD-HHmm.csv`, süzgeç CSV. Üzerine yazmayı Windows sorar (Query Tool ile aynı).
  2. `csv_export_start` çağrılır → ilerleme (bayt, kayıt, süre, "İptal et").
  3. Sonuç: "N satır, X kB yazıldı (s)" + "Klasörü göster" (`backup_reveal`).
- Satır sonu notu ipucu olarak gösterilir: "Satır sonları LF'dir."

### 4.4 Modeller (saf; vitest)

- `csv-format-model.ts`: varsayılanlar, öneri uygulama (yalnız ilk inspect), doğrulama (Rust kurallarının aynası), gecikme ve nesil sayacı.
- `csv-mapping-model.ts`: ada göre (birebir → kırpılmış → harf duyarsız, belirsizlik), sıraya göre, elle atama, yinelenen tespiti, eşlenmeyen kolonlar ve uyarılar, isteğe çevirme (`(string | null)[]`).
- `csv-gate-model.ts`: onay kutuları, TRUNCATE + üretim ad yazma, plan/seçenek değişince sıfırlama.
- `csv-import-controller.ts` / `csv-export-controller.ts`: adımlar, `connect`/`not_connected` bir kez yeniden deneme, olay işleme (aşama, ilerleme sınırlama), sonuç eşleme, hatalı kayıt → önizleme satırı.
- `csv-file-name.ts`: `export.ts` ile aynı test tablosu.

## 5. Risk özeti

| İşlem | Risk | Kilitli sunucu | Onay | Üretim sunucusu |
|---|---|---|---|---|
| Önizleme (`csv_inspect`) | yok (sunucu yok) | serbest | yok | — |
| Dışa aktarma | `safe` (salt okunur oturum) | serbest | yok (üzerine yazmayı kaydet diyaloğu sorar) | ek onay yok |
| İçe aktarma (ekleme) | `safe` | `locked` | **her zaman** onay kutusu (`confirmed`) | aynı onay |
| İçe aktarma + TRUNCATE | `destructive` | `locked` | onay + "tüm satırlar silinecek" kutusu | **sunucu adı yazılarak** (`confirmedProduction`) |

- Kilit bir güvenlik sınırı değil, korumadır (Query Tool ile aynı). Sunucu tarafı yetkiler (INSERT/TRUNCATE/SELECT, RLS) asıl sınırdır.

## 6. Güvenlik ve gizlilik

- **SQL üretimi:** istemci SQL yazmaz. Şema, tablo ve kolon adları `quote_ident` ile, seçenek sabitleri `quote_literal` ile yazılır. Seçenekler önce §3.4 izin kurallarından geçer: tek ASCII bayt, CR/LF/NUL yok, kodlama izin listesinden. Kolon adları istekte serbest metindir ama yalnız `load_source`'un döndürdüğü kolon adlarıyla birebir eşleşen adlar kabul edilir. COPY parametre almadığı için bu kapılar tek savunmadır; insta testleri düşmanca adlarla (`a"b`, `x'); DROP`, `İ`, boşluklu, ters bölü) üretilen ifadeleri sabitler.
- **Dosya yolu:** yalnız kullanıcının yerel diyalogla seçtiği yol kullanılır; ön yüzde elle yazılan yol yoktur. Arka uç mutlak yol ister ve klasörü reddeder. İçe aktarmada dosya salt okunur açılır. Dışa aktarmada hedef yalnız başarıda `rename` ile değişir. Üzerine yazmayı kaydet diyaloğu sorar (`FOS_OVERWRITEPROMPT`, Query Tool kararı).
- **Hassas veri:** önizleme hücreleri, başlık adları, hatalı kayıt metni ve PG `CONTEXT`/`DETAIL`'i (23505 `DETAIL`'i ve `CONTEXT … column x: "değer"` satır değeri içerir) **hassas** sayılır. Bunlar:
  - Yalnız diyalogda gösterilir.
  - `tracing`'e, `ErrorPayload`'a (kendi ürettiğimiz kodlar), geçmişe, taslaklara, `localStorage`'a ve panoya (kendiliğinden) yazılmaz.
  - Yapay zekâ asistanına gönderilmez.
  - Diyalog kapanınca bellekten bırakılır.
- **Günlük:** yalnız `kind=csv_import|csv_export|csv_inspect`, `outcome`, `sqlstate`, `bytes`, `records`, `elapsed_ms`. Yol, dosya adı, tablo/kolon adı ve PG iletisi yazılmaz. Docker testi günlük yakalayıcısıyla bunu doğrular (yedekleme emsali).
- **Koruma:** içe aktarma kilitli sunucuda bağlantı açmadan reddedilir. Onay her zaman istenir; TRUNCATE + üretimde ad yazdırılır. Onay bayrakları arka uçta yeniden denetlenir; ön yüz güvenilmez.
- **Yük:** COPY sunucu tarafında `pg_read_server_files` gerektirmez (STDIN/STDOUT). `COPY … PROGRAM` ya da sunucu dosyası **asla** üretilmez.
- **Kaynak tüketimi:** büyük içe aktarma tek transaction'dır. WAL büyür; TRUNCATE ile tablo yükleme boyunca `ACCESS EXCLUSIVE` kilitli kalır. Diyalog bunu not olarak söyler.

## 7. Performans hedefleri

- İçe aktarma: 1 GB / 10M kayıtlık yerel dosyada süre, aynı dosyanın `psql \copy` ile yüklenmesinin **+%15**'i içinde. Süreç belleği iş boyunca **< 20 MB** artar ve dosya boyutundan bağımsızdır.
- Dışa aktarma: 10M satır, bellek sabit; süre `psql \copy … TO`'nun +%15'i içinde.
- Önizleme: 1 MiB okuma + 50 kayıt < 50 ms (yerel disk).
- İptal düğmesi → iş bitti < 1 sn (LAN).
- Ölçüm `docs/performance.md`'ye yazılır (yalnız `tauri build` exe'si ile; geliştirme derlemesi ölçülmez).

## 8. Test stratejisi

- **Rust birim (saf):**
  - Bölücü:
    - RFC 4180 tabanı ve PG farkları: tırnak alan ortasında, `e ≠ q` kaçışı, `\\` ve `\x`, `""`.
    - CRLF/LF/CR ve karışık satır sonları, tırnak içi satır sonu, sonda satır sonu yok.
    - Boş satırlar (`K = 1` / `K > 1`), BOM, kapanmamış tırnak, alan sayısı uyuşmazlığı.
    - `\.` satırı, TAB ayırıcı, `'` ve `\` olarak seçilmiş tırnak/ayırıcı.
  - **Parça sınırı özellik testi:** her girdi her bayt konumundan bölünür; çıktı ve kayıt/satır sayıları aynı kalır.
  - İzdüşüm ham dilimi korur (girdi alanı = çıktı alanı, baytlar aynı).
  - Önizleme değer çözümü: NULL ile `""` ayrımı, NULL dizgesi.
  - Doğrulayıcı tablosu (§3.4 her satır).
  - Çözücü tabloları: LATIN5/WIN1254 Türkçe karakterleri; tanımsız bayt → `None`.
  - Kodlama ve ayırıcı önerisi.
  - Eşleme: birebir, kırpılmış, harf duyarsız, belirsiz, yinelenen; sıraya göre fazla/eksik; üretilmiş kolon atlama.
  - SQL üretici (insta; düşmanca adlar ve sabitler, `ONLY` kuralı, TAB).
  - CONTEXT ayrıştırıcı: İngilizce/Türkçe ileti, virgüllü tablo adı, kolon parçası, PL/pgSQL çok satırlı bağlam.
  - SQLSTATE ipucu seçimi (0A000 evreye göre).
  - `Debug` çıktısında veri yok.
- **Docker PG 10–18** (`scripts/test-matrix.ps1`, `PGT_TEST_URLS`):
  - **Gidiş-dönüş:** fikstür tablosu ve şu tipler: `int`, `bigint`, `numeric`, `float8` (uç değerler), `text` (virgül, tırnak, CR/LF, `\.`, Unicode, bidi), `''` ile NULL ayrımı, `bytea`, `jsonb`, dizi, `timestamptz`, `interval`, `bool`, `uuid`. Akış: dışa aktar → boş kopya tabloya içe aktar → iki yönlü `EXCEPT ALL` boş. Her ayırıcı, tırnak ve kaçış seçeneğiyle, başlıklı ve başlıksız denenir.
  - **Atlanan kolonlar ve varsayılanlar:** CSV'de fazla kolon (atla), eşlenmemiş `DEFAULT` / `serial` / `identity BY DEFAULT` kolonları dolar; `GENERATED ALWAYS` kimliğe değer yazılır; üretilmiş kolon (12+) plan hatası verir.
  - **Hata satırı:** 1234. kayıtta bozuk `int`; öncesinde çok satırlı tırnaklı alanlar, başlık ve atlanan boş satırlar var. `failedRecord.record`/`line`/`column` beklenen değerdir ve tablo boş kalır. 23505, 23502 ve 22P04 için ipuçları denetlenir.
  - **TRUNCATE:** başarıda yalnız yeni satırlar kalır. Yükleme sonda başarısız olursa eski satırlar aynen geri gelir. Kalıtımlı tabloda çocuk satırları kalır (`ONLY`); bölümlü tabloda bölümler boşalır; FK ile başvurulan tabloda 0A000 ipucu çıkar.
  - **İptal:** ~200 MB üretilmiş dosyada iş ortasında `csv_cancel` → `cancelled`, satır sayısı değişmemiş, sunucuda `pg-tools csv` oturumu kalmamış. TRUNCATE + iptal için de aynı.
  - **Kodlama:** LATIN1 ve WIN1254 dosyası (ğüşıöçİĞŞ) → UTF8 veritabanında doğru metin. Yanlış kodlama (WIN1254 dosyası UTF8 seçili) → 22021 ve kodlama ipucu. Çözücü tabloları için 0x80–0xFF her bayt `convert_from('\x..'::bytea, enc)` ile karşılaştırılır (hata ↔ `None`).
  - **`\.` satırı:** PG 10–17 ve 18'de tüm satırlar yüklenir.
  - **Kapılar:** kilitli → `locked` (bağlantı açılmadı); onaysız → `confirmation_required`; üretim + TRUNCATE + `confirmedProduction` yok → ilgili kod; `fingerprint`/`fileStamp` değişince → `plan_changed`/`file_changed`.
  - **Yetki ve RLS:** INSERT yetkisiz rol → 42501 ipucu. RLS etkin tablo (sahip olmayan rol) → 0A000 RLS ipucu. Başka oturum tabloyu kilitliyken TRUNCATE → 55P03 (`lockTimeoutMs` 500).
  - **Hedef türleri:** bölümlü tabloya yönlendirme, bölüme doğrudan yükleme, kalıtımlı üstten dışa aktarmada çocuk satırları yok (`ONLY`).
  - **Bellek sayacı:** 1 GB'lık akışta en büyük tampon 256 KiB'ı aşmaz (sayaç testi, Query Tool bellek sözleşmesi emsali).
  - **Günlük:** yakalanan `tracing` çıktısında yol, tablo adı ve değer yok.
- **Ön yüz (vitest):** §4.4 modelleri; eylem görünürlüğü (tablo, sistem dışı, bölüm altında da; kilitte içe aktarma kapalı, dışa aktarma açık; görünüm/MV'de yok); `BackupDialogs` kip yönlendirmesi; dosya adı yardımcısı.
- **Paket:** `npm run bundle:check` yeşil; `mapDeps` 44; kapanış grep'leri (§4.1 rolldown kuralı).
- **Elle (`docs/smoke-test.md` "CSV içe/dışa aktarma (Plan 33b)", `[—]`):**
  - [—] Tablo menüsünde "CSV'den içe aktar…" ve "CSV'ye aktar…" görünür; görünüm/MV/sistem tablosunda görünmez; kilitli sunucuda içe aktarma gerekçeyle kapalıdır.
  - [—] Query Tool'dan dışa aktarılmış (BOM'lu, `;` ayırıcılı) dosya: öneriler UTF8 ve `;`; başlık eşlemesi kendiliğinden yapılır; içe aktarma başarılıdır.
  - [—] Excel'den kaydedilmiş WIN1254 CSV: önizlemede Türkçe karakterler doğrudur; UTF8 seçilince bozulur ve uyarı çıkar.
  - [—] Bir kolon "atla", bir tablo kolonu eşlenmemiş: varsayılan değerler dolar.
  - [—] Bozuk satırlı dosya: hata paneli kayıt ve satır numarasını gösterir, önizleme satırı vurgulanır, tablo değişmez.
  - [—] TRUNCATE + üretim etiketli sunucu: sunucu adı yazılmadan düğme kapalıdır; yükleme başarısız olursa eski satırlar durur.
  - [—] Büyük dosyada iptal: "İptal edildi; tablo değişmedi."; Dashboard'da `pg-tools csv` oturumu kalmaz.
  - [—] İş sürerken Esc/× onay sorar.
  - [—] Dışa aktarma: var olan dosyada Windows üzerine yazmayı sorar; "Klasörü göster" çalışır; dosya Excel'de açılır (LF satır sonu).
  - [—] Telafi gerilemesi: Nesne ara → sonuca git (ağaç açılır, düğüm seçilir, odak ağaçta); bulunamayan sonuç bildirimi; yedekleme/geri yükleme diyalogları önceki gibi açılır.

## 9. Açık riskler

1. **PG satır sayımı:** `line N`'in CSV'de kayıt mı fiziksel satır mı saydığı kaynak okumasına dayanır (kayıt). Docker fikstürü doğrular; tutmazsa yeniden tarama fiziksel satıra göre yapılır (aynı kod, farklı sayaç).
2. **Bölücünün PG'ye sadakati:** istemci yapıyı PG'den farklı görürse önizleme yanıltır, izdüşüm yanlış alanı atlar. Karşılaştırmalı test: aynı dosya tüm kolonları `text` olan tabloya hem istemci izdüşümüyle hem doğrudan (`psql`'siz, `copy_in` ile ham) yüklenir; sonuçlar eşit olmalı.
3. **Tek baytlı kodlamada sessiz bozulma:** LATIN1'de her bayt geçerlidir; yanlış seçilen tek baytlı kodlama hata vermez, yanlış harf yazar. Tek savunma önizlemedir (kullanıcı görür). Not metni bunu söyler.
4. **Uzun kilit ve WAL:** TRUNCATE + büyük yükleme tabloyu dakikalarca kilitleyebilir. Not ve onay metni bunu söyler; parçalı commit kullanıcı kararıyla kapsam dışıdır.
5. **`COMMIT` sırasında kopma:** sonuç `unknown`; kullanıcı tabloyu denetler.
6. **Telafi yetmezliği:** A + B tahmini kancayı karşılamazsa iş durur ve kullanıcıya sorulur (§4.1).
7. **Windows dosya kilidi:** Excel'de açık dosya genelde okunabilir; okunamazsa `invalid_source` + ipucu.

## 10. Açık sorular

- **Kullanıcı onayı gerektiren bağımlılık yok.** `csv` ve `encoding_rs` gerekmez (§3.1). `futures-util` `sink` özelliği ve `tokio-postgres` COPY API'si zaten derlenen koddur.
- Bilgi için: kodlama listesi istemci-yalnız çok baytlı kodlamaları (SJIS, BIG5, GBK) kapsamalı olursa `encoding_rs` gerekir. Bu indirme ve onay ister; şimdilik backlog'dadır.

## 11. Kapsam dışı (backlog)

- Yeni tablo oluşturarak içe aktarma ve tip çıkarımı.
- RLS'li tabloya `INSERT` yedek yoluyla yükleme.
- Hatalı satırları atlama (`ON_ERROR ignore`, PG 17+) ve hata sınırı (`REJECT_LIMIT`, 18+). Kullanıcı kararı hep ya da hiçtir.
- `FORCE_NULL` / `FORCE_NOT_NULL` ("tırnaklı boşu NULL say"), `DEFAULT` seçeneği (16+), `DateStyle` seçimi.
- `TEXT` ve `BINARY` COPY biçimleri, Excel `.xlsx`, birden çok dosya, sürükle-bırak.
- İstemci-yalnız çok baytlı kodlamalar (`encoding_rs`), daha fazla tek baytlı tablo (`WIN1256`, `KOI8R`, …).
- Kimlik kolonuna yazıldıktan sonra `setval` önerisi.
- Görünüm/MV/sorgu dışa aktarması (tablo menüsü dışı), `ORDER BY` seçimi, `FORCE_QUOTE *`, CRLF satır sonu.
- `features/csv/csv-file-name.ts` ile `query/export.ts` yardımcılarının birleştirilmesi (rolldown parça düzeni izin verirse).
- Açık veri sekmesinin içe aktarma sonrası "yeniden yükle" bildirimi.
- Parçalı (her N satırda commit) yükleme.

## 12. Planlama notu

- **Plan 33a (arka uç, ~9 görev):**
  1. Crate iskeleti, `model.rs`, hata kodları, `SessionProfile::Transfer` (`pgt-core`), `pgt-query` `tmp_path`/`check_target` → `pub`.
  2. Bölücü (`split.rs`) + birim ve parça sınırı özellik testleri.
  3. Çözücüler ve öneriler (`decode.rs`) + `csv_inspect` mantığı.
  4. Doğrulayıcı (`validate.rs`) + eşleme (`mapping.rs`) + `csv_target`.
  5. SQL üretici (`sql.rs`, insta) + `csv_import_plan`.
  6. İçe aktarma yürütücü: transaction, TRUNCATE, `copy_in` akışı, ilerleme, iptal, CONTEXT eşleme, yeniden tarama, ipuçları.
  7. Dışa aktarma yürütücü: `copy_out`, BOM, atomik dosya, sayım.
  8. Tauri komutları (`src-tauri/src/csv.rs`), kayıt, `AppState.csv`, `cancel_all` kancaları, bindings.
  9. Docker PG 10–18 matrisi (§8), günlük denetimi, bellek sayacı, §13 sözleşme notları.
- **Plan 33b (ön yüz, ~7 görev):**
  1. Menü eylemleri + `BackupDialogs` kip yönlendirmesi + ölçüm; telafi A (gerekirse B); tavanların indirilmesi.
  2. `csv-commands.ts`, `strings-csv.ts`, format ve eşleme modelleri (vitest).
  3. İçe aktarma 1–2. adım: dosya, biçim, önizleme ızgarası.
  4. 3. adım: eşleme, seçenekler, plan önizlemesi, onay ve üretim kapısı.
  5. Çalıştırma, ilerleme, iptal, sonuç ve hatalı kayıt paneli.
  6. Dışa aktarma diyaloğu.
  7. Smoke listesi, spec §14 uygulama notları, bütünleşik doğrulama (`cargo test`, `npm test`, `bundle:check`, test matrisi).
- §13 (Plan 33a sözleşme notları) ve §14 (Plan 33b uygulama notları) planlar uygulandıkça eklenir; plan taslağından ayrılan yerde o bölümler geçerlidir.

## 13. Plan 33a sözleşme notları

Bu bölüm Plan 33a uygulandıkça doldurulur (tam yapı Task 10'dadır). Gönderilen davranıştır; taslaktan ayrıldığı yerde bu bölüm geçerlidir.

### 13.7 Gerçekleşen sapmalar

- **Task 6 — PG `line N` gönderilen kayıt değildir (§9.1 riski gerçekleşti).**
  - Docker (PG 10–18) gözlemi: PG'nin `CONTEXT: COPY t, line N` sayacı, gönderilen akışın **PG satır sayacıdır**. Her kayıt 1 sayılır; ek olarak tırnak içindeki satır sonu baytları sayılır. 1234. kayıttan önce 176 çok satırlı (iki satır sonlu) kayıt olan fikstürde PG `line 1586` der (1234 + 2 × 176).
  - Sayma kuralı (`CopyReadLineText`, CSV): satır sonu türü bilinmezken, yani ilk gönderilen kayıtta, tırnak içi `\r` sayılır, `\n` sayılmaz. Sonra tür `\n`'dir (istemci her kaydı `\n` ile bitirir): tırnak içi `\n` sayılır, tek başına `\r` sayılmaz. Yalnız gönderilen (eşlenen) alanlar sayılır; başlık, atlanan boş satırlar ve atlanan kolonlar gönderilmez. Kaynağa göre hata kaydın tamamı okunduktan sonra verilir; bu yüzden `N` kaydın **son** PG satırıdır. Eşleme `N` kaydın ilk satırını gösterse de aynı kaydı bulur.
  - Düzeltme (spec §9.1 "aynı kod, farklı sayaç"): yürütücü önce `pg_line_record` ile `N`'i gönderilen kayıt numarasına çevirir. Bu numara, birikimli PG satır sayısının ilk kez `N`'e ulaştığı kayıttır. Sonra `rescan_record` kaydı aynı kurallarla toplar. İki tarama da hedef kayıtta durur ve iptal edilebilir.
  - `failedRecord.record` yine gönderilen kaydın sırasıdır (Karar 6) ve önizleme numarasıyla aynıdır. `failedRecord.line` dosyadaki fiziksel başlangıç satırıdır.
  - Docker testleri (`tests/import.rs`) şunları sabitler: 1234. kayıt fikstürü; ilk kayıtta `\r` kuralı; seçilmeyen alanın satır sonları; çok satırlı hatalı kaydın bulunması.
  - **PG 10–11 sınırı (kaynak okuması; Docker'da yalnız tek satırlı alanlarla denendi):** çoklu ekleme tamponunda doğan hatalarda (ör. dizin üzerinden 23505) PG 10–11 `cur_lineno = firstBufferedLineNo + i` kullanır, yani kayıt başına bir satır varsayar. Aynı tamponda çok satırlı alan varsa bildirilen satır kayabilir; o zaman `failedRecord` yanlış kaydı gösterebilir ya da boş kalabilir. PG 12+ tampondaki her satırın numarasını saklar.
- **Task 6 — 22P04 Docker'da kurulamadı; istemci `csv_shape` yeterlidir.**
  - İstemci her kayıtta tam eşlenen alan sayısını gönderir. Satır sonlarını `\n`'e normalleştirir ve `\.` korumasını uygular.
  - PG'nin 22P04 durumları istemcide yakalanır: eksik ya da fazla alan, kapanmamış tırnak, tırnaksız CR ve bozuk `\.`. Bu yüzden bölücüden geçip PG'de 22P04 veren bir dosya yoktur.
  - Plandaki aday (e ≠ q kipinde `"a\"` sonrası satır sonu) istemcide "kapanmamış tırnak" `csv_shape`'i verdi; Docker testi bunu sabitler.
  - `HINT_22P04` eşlemesi yine durur. `csv_shape` sonuçlarında da `CsvSummary.hint` olarak verilir; spec ipucunu yalnız SQLSTATE'e bağlıyordu, `csv_shape` aynı durumun istemci tarafıdır.
- **Task 6 — yürütme notları (33b için).**
  - COPY sırasında PG'nin verdiği hata istemciye ancak `finish`'te ulaşır: tokio-postgres `CopyInSink` yanıtları akış bitene dek okumaz. Bu yüzden hatalı kayıttan sonraki baytlar da gönderilir (PG atar), sonuç dosya sonunda gelir. Hep ya da hiç kuralı etkilenmez.
  - COPY açılışta reddedilirse (ör. 55P03 kilit zaman aşımı) tokio-postgres bağlantıyı kapatır. Ardından gelen `ROLLBACK` `Closed` döner ve yok sayılır. Sonuç özgün SQLSTATE ve ipucunu taşır. `ROLLBACK` en çok `ROLLBACK_TIMEOUT` (2 s) bekler.
  - İlerleme: ilk okumada bir olay, sonra en çok 250 ms'de bir. Son ilerleme olayı yoktur; toplamlar `finished`'tadır.
  - `CsvSummary.notes` (yalnız `success`) sırası: önce `NOTE_ROWS_MISMATCH`, sonra `NOTE_LATE_CANCEL`. `unknown` sonucunda `error = { sqlstate: null, message: UNKNOWN_OUTCOME_MSG }` olur.
  - `CsvSummary.records`, izdüşümün yazdığı kayıt sayısıdır. Başarısızlıkta ve iptalde o ana dekki sayıdır. `bytes`, BOM dahil tüketilen girdidir.
- **Task 7 — dışa aktarma yürütücüsü (`export.rs`).**
  - **Kayıt sayımı `Counter` ile yapılır.** tokio-postgres 0.7 `CopyOutStream` `CommandComplete` satır sayısını açığa çıkarmaz. PG her `CopyData`'yı tek satır olarak gönderse de bu bir aktarım ayrıntısıdır. Bu yüzden çıktının kendisi, içe aktarmadaki bölücü ve `RecordRules` ile sayılır: `rows = Counter::sent()`, başlık sayılmaz, çok satırlı alanlar sayımı bozmaz. Tek kolonlu tabloda NULL satırı boş satırdır; `K = 1` olduğu için sayılır. `records = rows`'tur; başarısızlıkta ve iptalde o ana dek sayılandır.
  - **Kapı sırası:** kayıtsız sunucu → biçim (`validate_format`) → kaynak (`load_target`; `r`/`p` ve sistem şeması kuralı, B5) → istek doğrulaması (`validate_export`: BOM + kodlama, kolonlar, mutlak yol) → `fingerprint` (`plan_changed`) → `check_target` + `.tmp` (`create_new`) → `register(jobId)` → salt okunur özel bağlantı. Plan "doğrulama → kaynak" der; kolon doğrulaması kaynağa bağlı olduğu için doğrulama ikiye bölündü (içe aktarmadaki sırayla aynı). Yinelenen `jobId`'de oluşturulan `.tmp` hemen silinir.
  - `check_target` hatası ve `.tmp` oluşturma hatası komut hatasıdır: `config` + `EXPORT_TARGET_MSG`. Yol içeren ileti atılır (B3). Hedef klasörse de aynıdır.
  - **Atomik dosya:** `TmpFile { out, tmp, target }`. Akış sonunda `flush` → `sync_all` → tutamaç kapanır → `rename`. Windows'ta `rename` var olan hedefin üzerine yazar. `commit` edilmeden düşerse `.tmp` silinir ve hedef değişmez. Yazma ya da `rename` hatası `failed` döner: `error = { sqlstate: null, message: EXPORT_WRITE_MSG }`.
  - **İptal ve `rename` yarışı:** `rename`'den önce `Running → Committing` (`begin_commit`) geçişi yapılır. Geçiş başarısızsa sonuç `cancelled` olur ve `.tmp` silinir. `rename` sırasında gelen iptal yalnız `late_cancel` kurar; sonuç `success` olur ve `NOTE_LATE_CANCEL` notu düşer (dosya yazılmıştır).
  - **Olaylar:** `started` → `phase(copy)` → `progress { bytes, totalBytes: null, records }`* → `finished`. `progress` ilk parçada, sonra en çok 250 ms'de bir gelir. Son `progress` yoktur. `commit` evresi gönderilmez. Başlıksız 0 satırlı tabloda parça gelmez, bu yüzden `progress` de yoktur.
  - **Özet:** `bytes` yazılan bayttır (BOM dahil) ve başarıda dosya boyuna eşittir. `outputPath` yalnız `success`'te doludur. 42501 → `HINT_EXPORT_SELECT`; 22P05 → `HINT_EXPORT_ENCODING`. Bayraksız 57014 ipucusuz `failed` olur (B8).
  - **Docker (PG 10–18):** gidiş-dönüş fikstürü (12 tip, `float8` uç değerleri ve 15 haneyi aşan değerler, CR/LF/CRLF/`\.`/bidi/`'`/`''`, tümü NULL satır) ve 12 seçenek temsilcisi iki yönlü `EXCEPT ALL` ile eşittir. `float8` metin gösterimi de eşittir (`-0` dahil; PG 10–11'de `extra_float_digits = 3` sayesinde). WIN1254 baytları `F0 FC FE DD FD` olur. LATIN5'te `€` 22P05 verir; `.tmp` ve hedef kalmaz. Dosyada kayıt sonu `\n`'dir, `\r\n` yalnız tırnaklı veridedir, NULL boş ve tırnaksız, `''` → `""` olur. `ONLY` çocuk satırlarını dışlar; bölümlü tablo tüm bölümleri verir. Üretilmiş kolon (12+, 18'de `VIRTUAL` dahil) dışa aktarılır. 2 M satırda ilk `progress`'te iptal: `cancelled`, `.tmp` yok, var olan hedef aynı, oturum kalmaz. İş sırasında `pg_stat_activity`'de tek `pg-tools csv` oturumu görünür.
  - **Test yardımcıları:** `Fx`, `manager`, `RecSink` (+ `on_first_progress` kancası), oturum ve rol yardımcıları ile içe aktarma isteği yardımcıları `tests/common/mod.rs`'e taşındı. `tests/import.rs` ve `tests/export.rs` bunları paylaşır.
- **Task 9 — ek Docker matrisi (`tests/matrix_extra.rs`, `tests/logging.rs`; PG 10–18).**
  - **INSERT yetkisiz rol sunucuya gitmez (spec §8 sapması).**
    - `load_source` kolonları rolün `INSERT` yetkisine göre `insertable = false` yükler; doğrulayıcı eşlenen kolonda `MAPPING_NO_PRIVILEGE_MSG` verir.
    - Bu yüzden tablo yetkisi olmayan rolde `csv_import_start` bağlantı açmadan `invalid_request` (`detail = mapping[0]`) komut hatası döner; 42501 + `HINT_42501` gelmez. Bu daha erken bir kapıdır; kod değişmedi.
    - Sunucu 42501'i (Copy evresi, `HINT_42501`) Docker'da şöyle sabitlendi: eşlenmemiş `serial` kolonunun sequence'ında `USAGE` olmayan rol. COPY `nextval`'da reddedilir, hatalı kayıt bulunur, tablo boş kalır.
    - TRUNCATE yetkisiz (INSERT'li) rol: plan notu `NOTE_NO_TRUNCATE_PRIV`; Truncate evresinde 42501 + `HINT_42501`; tablo değişmez. Aynı rol TRUNCATE'siz yükleyebilir.
  - **RLS:** sahip olmayan rol, `USING (true) WITH CHECK (true)` politikası. Sonuç: `rlsActive`, plan notu `NOTE_RLS`, COPY açılışında 0A000 + `HINT_RLS`, tablo boş.
  - **Kilit:** yönetici `ACCESS SHARE` tutarken TRUNCATE'li iş (`lockTimeoutMs = 500`) Truncate evresinde 55P03 + `HINT_55P03` ile 5 s'den kısa sürede biter. Kilit bırakılınca aynı istek başarılıdır.
  - **Salt okunur veritabanı varsayılanı:**
    - `ALTER DATABASE … SET default_transaction_read_only = on` yalnız test veritabanına yazılır. Yeni oturumda INSERT'in 25006 verdiği doğrulanır.
    - `Transfer` oturumunun `-c default_transaction_read_only=off` başlangıç seçeneği bu varsayılanı ezer; içe aktarma başarılıdır. 25006 ipucu yalnız saf testtedir.
  - **Kodlama:**
    - LATIN1 `çöü` ve WIN1254 `ğüşıöçİĞŞ` doğru metne dönüşür.
    - WIN1254 dosyası + UTF8 → 22021 + `HINT_ENCODING`, tablo boş.
    - WIN1252'de tanımsız 0x81 (çözücü tablosunda `None`) → PG dönüşümü **22P05** + `HINT_ENCODING`, tablo boş (PG 10–18 aynı).
  - **`\.` satırları:** PG 10–18'in hepsinde 4 satır yüklenir; değerler `\.` dizgesidir. Denenen iki dosya:
    - K = 1: `a`, `\.`, `b`, son satırda satır sonsuz `\.`.
    - K = 2: tek seçili kolonda `\.`.
  - **Hedef türleri:** bölümlü tabloya yönlendirme doğru bölüme yazar. Bölüme doğrudan yüklemede aralık dışı satır **23514** (bölüm kısıtı) + `HINT_23514` verir; hatalı kayıt (`record 2`, `line 3`) bulunur; tablo boş kalır.
  - **Karşılaştırmalı bölücü (§9.2 riski kapandı):**
    - İki zor fikstür kullanıldı. Fikstür 1: `,` / `"` / `'` kaçış. Fikstür 2: `;` / `"` / `\` kaçış.
    - İkisinde de NULL `\N`, alan ortasında tırnak, e ≠ q iken `""`, tırnak içi LF, boş ve tırnaklı boş alan, tırnaklı `\N` vardır.
    - Her fikstür `import_start` ile ve ham baytların doğrudan `copy_in` (`COPY … FROM STDIN WITH (FORMAT csv, HEADER true, …)`) ile yüklendi.
    - Sonuç (PG 10–18): satır sayıları eşit, `EXCEPT ALL` iki yönde boş, NULL sayıları eşit.
  - **Yerelleştirilmiş CONTEXT denenemedi.**
    - `postgres:10`…`18` imajlarında PG'nin Türkçe `.mo` dosyaları vardır. Ama `locale -a` yalnız `C`, `C.UTF-8`, `en_US.utf8` ve `POSIX` verir; `lc_messages` İngilizce dışı bir yerele ayarlanamaz.
    - Test aday yerelleri (`tr_TR`, `de_DE`, `fr_FR`) dener. Bulamazsa `ALTER DATABASE … SET lc_messages = 'C'` ile koşar ve çok satırlı kayıttan sonraki hatalı kaydı (`record 3`, `line 5`, `column id`) bulur.
    - Türkçe `CONTEXT` metnini yalnız `parse_copy_context` birim testi (`satır`/`sütun`) kapsar. Ayrıştırıcı sözcükleri okumadığı için risk düşüktür.
  - **Günlük gizliliği (`tests/logging.rs`):**
    - Ayrı ikilidir ve tek test içerir; süreç çapında yakalayıcı kullanır.
    - Çalıştırılanlar: önizleme, hedef, plan, başarılı içe aktarma, 23505'li içe aktarma (DETAIL değeri içerir), `csv_shape`'li içe aktarma, komut hatası, iptal edilmiş içe aktarma ve dışa aktarma.
    - Yakalanan metinde tablo, kolon, yol ve değer işaretleri ile `COPY ` yoktur. `kind=csv_import`, `kind=csv_export`, `outcome=`, `sqlstate=23505`, `records=` ve `elapsed_ms=` vardır.
    - Aynı istek, hedef, plan, özet, olay ve hata nesnelerinin `Debug` çıktısında da işaret yoktur (`object` yalnız tür ve oid yazar).
  - **Test iletileri:**
    - `tests/common/mod.rs` `db_message` artık yalnız SQLSTATE yazar. PG sorgularında `unwrap()` yerine SQLSTATE yazan `PgOk::pg` kullanılır.
    - `tests/import.rs` doğrulama iletileri not dizisi, hata JSON'u ve fikstür adı yerine sayı ve tür yazar.
