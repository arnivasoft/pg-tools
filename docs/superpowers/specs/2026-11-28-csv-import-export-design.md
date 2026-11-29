# pg-tools — CSV İçe Aktarma ve Tablo Düzeyinde CSV Dışa Aktarma Tasarımı

- **Tarih:** 2026-11-28
- **Durum:** Plan 33a ve 33b uygulandı; elle kontrol `docs/smoke-test.md` Plan 33a/33b bölümlerinde bekliyor. Sözleşme notları §13'te (33a), uygulama notları §14'te (33b). Dallar: `feat/csv-import` (33a; `main` 2f3b5d5'ten), `feat/csv-ui` (33b).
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

| Plan | Dosya | İçerik | Yaklaşık görev |
|---|---|---|---|
| **Plan 33a** | `docs/superpowers/plans/2026-11-29-csv-p33a-arka-uc.md` (uygulandı) | `pgt-csv` crate'i, CSV bölücü, önizleme ve kodlama çözücüleri, seçenek doğrulayıcı, eşleme, COPY ifade üretici, içe/dışa aktarma yürütücüleri, Tauri komutları, Docker matrisi, sözleşme notları (§13) | 10 (B2: Docker ek matrisi belge görevinden ayrıldı) |
| **Plan 33b** | `docs/superpowers/plans/2026-11-29-csv-p33b-on-yuz.md` (uygulandı) | Menü eylemleri ve ana paket telafisi, `features/csv/*` modelleri, içe aktarma diyaloğu (3 adım), dışa aktarma diyaloğu, ilerleme/iptal/sonuç, smoke listesi, uygulama notları | 7 |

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
| Risk ve onay | Ekleme: risk `safe`, ama **her zaman onay ister** (`confirmed`; kullanıcı kararı). TRUNCATE ile: risk `destructive` + onay kutusu. **Üretim sunucusunda TRUNCATE**: ayrıca sunucu adı yazılarak onay (`confirmedProduction`; kullanıcı kararı — üretimde TRUNCATE: sunucu adı (2026-11-29)). Ad yazdırma emsal kuralla aynı bileşen davranışıdır (yedekleme/designer, sunucu adı). Kilitli sunucuda içe aktarma `locked` ile reddedilir. Dışa aktarma kilitte de serbesttir ve onay istemez. |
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

Bu bölüm Plan 33a'nın **gönderilen davranışıdır** ve Plan 33b'nin sözleşmesidir. Taslaktan (§2–§3) ayrıldığı yerde bu bölüm geçerlidir. Kaynaklar: `crates/pgt-csv/src/`, `src-tauri/src/csv.rs` ve `src/ipc/bindings/Csv*.ts` + `FileStamp.ts`. Adı verilen sabitler `pgt_csv`'den dışa açıktır (`HINT_*`, `NOTE_*`, `*_MSG`); metinleri aşağıda birebir yazılıdır.

### 13.1 Komutlar ve türler

| Komut | Bağımsız değişkenler (camelCase, gerçek imza) | Dönüş |
|---|---|---|
| `csv_inspect` | `path: string`, `format: CsvFormat` | `CsvPreview`. Sunucu açmaz, kilitten bağımsızdır. `previewRows` bağımsız değişkeni **yoktur**; sınırlar sabittir: 50 kayıt, 1 MiB. |
| `csv_target` | `serverId`, `databaseOid: number`, `object: ObjectRef` | `CsvTarget` |
| `csv_import_plan` | `serverId`, `databaseOid`, `request: CsvImportRequest` | `CsvPlan`. Alan hataları komut hatası değildir, `errors`'a girer. |
| `csv_import_start` | `serverId`, `databaseOid`, `request: CsvImportRequest`, `jobId`, `confirmed: boolean`, `confirmedProduction: boolean`, `onEvent: Channel<CsvEvent>` | `CsvSummary` |
| `csv_export_start` | `serverId`, `databaseOid`, `request: CsvExportRequest`, `jobId`, `onEvent: Channel<CsvEvent>` | `CsvSummary` |
| `csv_cancel` | `jobId` | `void`. Henüz kayıtlı olmayan kimlik **ön iptal** kaydı bırakır (§13.4, §13.5): o kimlikle başlayan iş dosya, bağlantı ve `.tmp` açmadan `cancelled` biter. Kayıtlar en çok 64'tür (en eski atılır) ve 60 s geçerlidir; sayfa yenileme/çıkış (`cancel_all`) hepsini siler. |

- `serverId` ve `jobId` UUID dizgesidir; `jobId`'yi ön yüz üretir (yedekleme emsali). **Her başlatma çağrısı yeni bir `jobId` kullanır:** biten ya da kapıda reddedilen işe gelen geç iptal 60 s'lik ön iptal kaydı bırakır; aynı kimlikle yeniden başlatma `cancelled` biter.
- **Türler (Karar 3, TS adları):** `CsvFormat`, `CsvEncoding`, `FileStamp`, `CsvSuggestion`, `CsvPreview`, `CsvPreviewRow`, `CsvPreviewCell`, `CsvShapeError`, `CsvTarget`, `CsvImportRequest`, `CsvExportRequest`, `CsvPlan`, `CsvPhase`, `CsvOutcome`, `CsvEvent`, `CsvSummary`, `CsvDbError`, `CsvFailedRecord`. Bunlar 18 dosyadır. Yeniden kullanılan türler: `DataSource`, `ObjectRef`, `FieldError`, `Risk`. `CsvOptions` ve `CsvDelimiter` Plan 33a'nın değildir; Query Tool'a (`pgt-query`) aittir ve önceden vardır.
- **`CsvFormat`:** `{ delimiter, quote, escape, header, nullString, encoding }`. Alanların hepsi zorunludur. Varsayılanlar `,` / `"` / `"` / `true` / `""` / `UTF8`'dir.
  - `escape` tek bir karakter olmalıdır. "Tırnakla aynı" seçimi ön yüzde **tırnağın değeri** gönderilerek yapılır. Boş `escape` `format.escape` alan hatası verir.
- **`CsvEncoding`:** `"UTF8" | "LATIN1" | "LATIN5" | "LATIN9" | "WIN1250" | "WIN1251" | "WIN1252" | "WIN1254"`. Bunlar PG `ENCODING` adlarıdır. Listede olmayan değer Tauri'nin bağımsız değişken seri çözümünde reddedilir; bu bir `ErrorPayload` değildir.
- **`CsvImportRequest`:** `{ path, fileStamp, object, fingerprint, format, mapping: (string | null)[], truncate, lockTimeoutMs?: number }`.
  - `lockTimeoutMs` isteğe bağlıdır (`#[ts(optional = nullable)]`) ve eksikse 5000'dir (`DEFAULT_LOCK_TIMEOUT_MS`). 0 sınırsızdır. 600000'den büyük değer alan hatasıdır.
- **`CsvExportRequest`:** `{ path, object, fingerprint, columns: string[] | null, format, bom }`. `columns = null` tüm kolonlardır, attnum sırasıyla ve üretilmiş kolonlar dahil. Dışa aktarmanın `lock_timeout`'u sabit 5000 ms'dir ve istekte alanı yoktur (B9).
- **`CsvEvent`** (gerçek ts-rs çıktısı):

  ```ts
  { "event": "started" } | { "event": "phase", phase: CsvPhase } | { "event": "progress", bytes: number, totalBytes: number | null, records: number } | { "event": "finished" } & CsvSummary
  ```

  - `finished` **düz alanlıdır** (`CsvSummary` alanları olayın kendisindedir). Karar 3'teki yedek biçime gerek kalmadı.
  - `CsvPhase = "truncate" | "copy" | "commit"`, `CsvOutcome = "success" | "failed" | "cancelled" | "unknown"`.
- **`CsvSummary`:** `{ outcome, records, rows: number | null, bytes, elapsedMs, truncated, error: CsvDbError | null, failedRecord: CsvFailedRecord | null, hint: string | null, notes: string[], outputPath: string | null }`.
- **`CsvDbError`:** `{ sqlstate: string | null, message, detail: string | null, hint: string | null }`. PG `CONTEXT`'i ve konum aktarılmaz.
- **`CsvFailedRecord`:** `{ record, line, raw, rawTruncated, column: string | null }`. `rawTruncated` spec'e eklenen alandır (B6): ham kayıt 4 KiB'ta kesildiyse `true` olur.
- **`CsvPreview`:** `{ fileSize, fileStamp, suggested: { encoding, delimiter }, bom, fieldCount, header: string[] | null, rows: { record, line, cells: { text, null, quoted, truncated }[] }[], shapeErrors: { record, line, expected, found }[], invalidBytes, truncated, emptyLinesSkipped }`.
  - `suggested` her çağrıda hesaplanır. Ön yüz onu yalnız ilk çağrıda uygular.
    - `encoding`: BOM ya da geçerli UTF-8 → `UTF8`, aksi `WIN1254`. 1 MiB okuma sınırında yarım kalan çok baytlı dizi geçerli sayılır; **dosya sonunda** yarım kalan dizi geçersizdir (`WIN1254`).
    - `delimiter` (`,` `;` `\t` `|`): ilk en çok 20 boş olmayan fiziksel kayıt örneklenir (tırnak içi atlanır). Her kayıtta aynı, sıfırdan büyük sayıda görülen (tutarlı) adaylardan en çok görüleni seçilir; tutarlı aday yoksa ilk kaydın en çok görülen adayı. Eşitlik ya da aday yoksa `,`. Satır sonsuz son kayıt yalnız tek kayıtsa sayılır.
  - `fieldCount` hiç kayıt yoksa 0'dır.
  - `header` yalnız `format.header` açıkken doludur. Çözülmüştür ve boşlukları **kırpılmamıştır** (ASCII kırpma eşlemenin 2. kademesidir, §13.3). Hücre başına en çok 4 KiB ham bayt tutulur, veri hücreleri gibi; kesilen yarım UTF-8 dizisi atılır.
  - Alan sayısı uymayan kayıtlar `rows`'a girmez. Yalnız `shapeErrors`'a (ilk 5) girerler, ama numaralanırlar. Bu yüzden `rows[].record` atlayabilir (ör. 1, 9).
  - Dosya sonunda kapanmamış tırnakla biten kayıt gösterilmez ve `truncated = true` olur.
  - `bom` dosyanın UTF-8 BOM ile başladığını söyler, seçili kodlama ne olursa olsun.
  - `fileStamp = { size, modifiedMs }`. `modifiedMs` UNIX ms'dir (okunamazsa 0).
- **`CsvTarget`:** `{ source: DataSource, production, rlsActive, canTruncate }`.
- **Kayıt numaralandırması (Karar 6):**
  - `record`, **gönderilen** veri kayıtlarının 1 tabanlı sırasıdır. Başlık ve atlanan boş satırlar sayılmaz; alan sayısı uymayan kayıt sayılır.
  - `line`, kaydın başladığı 1 tabanlı fiziksel satırdır.
  - Önizleme satırları (`rows[].record`), `shapeErrors[].record` ve `failedRecord.record` **aynı sayıyı** kullanır. `failedRecord.record ≤ 50` ise önizleme satırı `record` ile doğrudan bulunur.
  - PG'nin `line N`'i bu sayı değildir. Arka uç onu çevirir (§13.7, Task 6); ön yüz `N` görmez.
  - Başlık kaydının numarası 0'dır. Bu yalnız dosya önizlemeden sonra değiştiyse görülür; `fileStamp` kapısı bunu zaten yakalar.

### 13.2 Hata kodları ve iletiler

`ErrorPayload` (komut hatası) kodları ve sabit iletileri aşağıdadır. İletilerde yol, tablo/kolon adı ya da değer yoktur.

| `code` | İleti (sabit) | Ne zaman |
|---|---|---|
| `not_connected`, `unknown_server`, `not_found` | pgt-core'un mevcut iletileri | bağlantı yok / kayıtsız sunucu / nesne yok |
| `locked` | `LOCKED_MSG` "Sunucu salt okunur kilitli; CSV içe aktarılamaz." | yalnız içe aktarma |
| `invalid_request` | doğrulayıcının sabit metni; `detail` = alan yolu | aşağıdaki tablo |
| `plan_changed` | `PLAN_CHANGED_MSG` "Tablo önizlemeden sonra değişti; lütfen yeniden önizleyin." | `fingerprint` farkı (plan, içe ve dışa aktarma) |
| `file_changed` | `FILE_CHANGED_MSG` "Dosya önizlemeden sonra değişti; lütfen önizlemeyi yenileyin." | `fileStamp` farkı |
| `confirmation_required` | `CONFIRMATION_REQUIRED_MSG` "CSV içe aktarma onay gerektiriyor." | `confirmed = false` |
| `production_confirmation_required` | `PRODUCTION_CONFIRMATION_REQUIRED_MSG` "Üretim sunucusunda tabloyu boşaltmak için sunucu adını yazarak onaylayın." | TRUNCATE + üretim + `confirmedProduction = false` |
| `invalid_source` | `INVALID_SOURCE_MSG` "Dosya okunamadı." | dosya yok, klasör, erişim yok, kilitli |
| `invalid` | `DUPLICATE_JOB_MSG` "Bu iş kimliği zaten kullanılıyor." | yinelenen `jobId` |
| `config` | `EXPORT_TARGET_MSG` "Dosya yazılamadı; başka bir uygulamada açık olabilir." | yalnız dışa aktarma: `check_target` ya da `.tmp` oluşturma hatası |

- **`invalid_source` ipucu:** Windows paylaşım/kilit ihlalinde (`raw_os_error` 32 ya da 33) `ErrorPayload.hint = FILE_IN_USE_HINT` "Dosya başka bir uygulamada açık olabilir." olur. Diğer durumlarda (klasör dahil) ipucu yoktur. İleti ve yol aktarılmaz.
- **`invalid_request.detail` alan yolları (Karar 9–10):**

| `detail` | İleti(ler) | Kaynak |
|---|---|---|
| `format.delimiter` | "Ayırıcı tek bir ASCII karakter olmalı (satır sonu olamaz)." / `DELIMITER_END_MARKER_MSG` "Ayırıcı ters bölü (\) ya da nokta (.) olamaz." (istemci kuralı, §13.6 `\.` koruması) | tümü (önizleme, plan, içe ve dışa aktarma) |
| `format.quote` | "Tırnak tek bir yazdırılabilir ASCII karakter olmalı." / "Ayırıcı ile tırnak aynı olamaz." | tümü |
| `format.escape` | "Kaçış karakteri tek bir yazdırılabilir ASCII karakter olmalı." (boş kaçış dahil) | tümü |
| `format.nullString` | "NULL dizgesi en çok 64 yazdırılabilir ASCII karakter olabilir." / "NULL dizgesi ayırıcıyı ya da tırnak karakterini içeremez." / "NULL dizgesi \. olamaz." (iletide ters tırnak yoktur) | tümü |
| `format.encoding` | "BOM yalnız UTF8 ile yazılabilir." | yalnız dışa aktarma |
| `lockTimeoutMs` | "Kilit bekleme süresi en çok 600000 ms olabilir." | içe aktarma |
| `path` | "Dosya yolu mutlak olmalı." | önizleme, içe ve dışa aktarma |
| `mapping` | "Eşleme kolon sayısı dosyayla uyuşmuyor; önizlemeyi yenileyin." / "En az bir kolon eşlenmeli." | içe aktarma |
| `mapping[i]` | öncelik sırasıyla "Kolon bulunamadı." → "Üretilmiş kolona yazılamaz." → "Bu kolona yazma yetkiniz yok." → "Bu kolon başka bir CSV kolonuna da eşlendi." (yinelemede her konum işaretlenir) | içe aktarma |
| `columns` | "En az bir kolon seçilmeli." | dışa aktarma |
| `columns[i]` | "Kolon bulunamadı." / "Kolon yineleniyor." (ikinci ve sonraki konumda) | dışa aktarma |
| `object` | `CSV_ONLY_TABLE_MSG` "CSV yalnız tabloya içe aktarılabilir." / `SYSTEM_TABLE_MSG` "Sistem şemasındaki tablolar CSV ile aktarılamaz." | hedef, plan, içe ve dışa aktarma (B5). `Table` türüyle gönderilen ama relkind'i r/p/v/m/f olmayan oid (sequence, indeks, bileşik tip) da `CSV_ONLY_TABLE_MSG` alır (spec §3.5; önceden `invalid` + "Bu nesnenin verisi görüntülenemez." dönüyordu). |

  - `validate_format` alan başına en çok bir hata verir.
  - `csv_import_plan` bütün alan hatalarını `CsvPlan.errors`'ta döner. Başlatma komutları yalnız **ilk** hatayı `invalid_request` olarak döner.
  - Uzunluk `fieldCount`'tan farklıysa yalnız `mapping` hatası döner; konum hataları anlamsızdır.
- **INSERT yetkisiz rol (Task 9):** `load_source` kolonları `insertable = false` yükler. Bu yüzden `csv_import_start` bağlantı açmadan `invalid_request` döner: `detail = mapping[i]` (ilk eşlenen konum, ör. `mapping[0]`), ileti "Bu kolona yazma yetkiniz yok.". Plan aynı hatayı `errors`'ta verir. 33b bunu **eşleme alan hatası** olarak gösterir; 42501 ipucu beklenmez. Sunucu 42501'i (`HINT_42501`) yalnız istemcinin göremediği yetkilerde çıkar. Örnekler: eşlenmemiş `serial` kolonunun sequence'ında `USAGE` yok (COPY evresi) ya da TRUNCATE yetkisi yok (Truncate evresi).
- **Komut hatası ile `CsvSummary.failed` sınırı (B12): ilk olay (`started`).**
  - `started`'tan önceki her şey komut hatasıdır ve hiç olay gönderilmez. Bunlar: kapılar, alan sayısı yoklaması, iş kaydı, dosya açma (`invalid_source`) ve bağlantı (`not_connected`, …).
  - Dışa aktarmada hedef ve `.tmp` hatası `config` + `EXPORT_TARGET_MSG`'dir. `check_target`'ın yol içeren iletisi atılır (B3).
  - `started`'tan sonra sonuç her zaman `CsvSummary`'dir ve son olay `finished`'tır. PG hataları (`error.sqlstate` dolu) ve şu istemci hataları bu yoldan döner (`sqlstate: null`):
    - `csv_shape`: ileti "Kayıt R (satır L): K alan bekleniyordu, M bulundu." ya da "Kayıt R (satır L'de başlayan) kapanmamış tırnakla bitiyor."
    - akış ortasında okuma hatası: `READ_FAILED_MSG` "Dosya okunurken hata oluştu."
    - dışa aktarmada yazma ya da `rename` hatası: `EXPORT_WRITE_MSG` "Dosya yazılırken hata oluştu; hedef dosyaya dokunulmadı."
    - dışa aktarmada `rename` yeniden denemelerden sonra da Windows paylaşım/kilit ihlaliyle (`raw_os_error` 32 ya da 33) bitti: `EXPORT_TARGET_BUSY_MSG` "Hedef dosya başka bir uygulamada açık; kapatıp yeniden deneyin." (`EXPORT_WRITE_MSG` ile aynı yol: `failed`, `sqlstate: null`; iletide yol yoktur).
- **Dışa aktarma `rename` yeniden denemesi:** 32/33'te `rename` 5 kez, 100 ms arayla yeniden denenir (AV/dizinleyicinin `.tmp`'yi kısa tutması). Başka hata hemen `EXPORT_WRITE_MSG` verir.
  - **Excel'in açık tuttuğu hedef:** bu makinede (Windows 11) hedefi paylaşımsız açık tutan tutamaç `rename`'e **5** (erişim reddi) döndürdü, 32 değil. Kural yalnız 32/33'ü kapsadığı için bu durum bugün `EXPORT_WRITE_MSG` verir. 5'in de `EXPORT_TARGET_BUSY_MSG`'e eklenmesi açık bir takip kararıdır (5 ACL/salt okunur hedefte de gelir).

### 13.3 Eşleme sözleşmesi

- **Ortak vaka tablosu:** `crates/pgt-csv/tests/fixtures/mapping_cases.json`. Rust testi (`mapping.rs`, `include_str!`) bu dosyayı okur. 33b vitest'i (`csv-mapping-model.ts`) **aynı dosyayı** okur; dosya kopyalanmaz.
  - Biçim: vaka dizisi. Her vaka şu alanları taşır:
    - `name`
    - `header: string[] | null` (`null` = başlık yok, sıraya göre)
    - `k` (alan sayısı)
    - `columns: { name, insertable, generated }[]` (attnum sırası)
    - `expected: (string | null)[]` (`mapping`)
    - `ambiguous: number[]` (belirsiz CSV kolon konumları, artan sıra)
  - 13 vaka vardır.
- **Başvuru gerçeklemesi:** `auto_map_by_name` ve `map_by_order` komut değildir. Ön yüz modelinin aynası olarak dışa açıktır.
- **Hedef olabilecek kolonlar:** yalnız `insertable` kolonlar (INSERT yetkisi ∧ üretilmemiş), attnum sırasıyla. Üretilmiş ve yetkisiz kolonlar seçim listesine girmez.
- **Ada göre (başlık var):** her başlık için kademeler sırayla denenir; eşleşme bulunan ilk kademe kullanılır.
  1. Birebir ad.
  2. Baştaki ve sondaki **yalnız ASCII boşluk** kırpılmış birebir ad. ASCII boşluk şunlardır: boşluk, `\t`, `\n`, `\x0C`, `\r` (Rust `is_ascii_whitespace`). **JS `trim()` kullanılmaz:** o, U+00A0 ve U+FEFF dahil daha geniş bir küme kırpar. TS modeli aynı kuralı uygular, ör. `/^[ \t\n\f\r]+|[ \t\n\f\r]+$/g`. JSON'daki `"\tid"` vakası bunu sabitler (Task 4).
  3. Kırpılmış başlığın Unicode küçük harfi = kolon adının küçük harfi. Rust `to_lowercase` ile JS `toLowerCase()` aynıdır; `toLocaleLowerCase("tr")` kullanılmaz. `İ` için ek kural yoktur: `"İl"` → `"i̇l"`, bu `"il"`'e eşit değildir ve eşleşmez.
- **Belirsizlik:**
  - Aynı kolon birden çok başlığa düşerse, kademeleri ne olursa olsun hiçbiri eşlenmez ve hepsi `ambiguous`'a girer.
  - Tek başlık aynı kademede iki kolona düşerse (yalnız 3. kademede olur; `Ad` ve `ad` kolonları) o başlık da belirsizdir.
  - Eşleşmeyen başlık `null` (atla) olur.
- **Sıraya göre (başlık yok):** CSV kolonu `i`, `i`'nci hedef olabilecek kolona gider. Fazla CSV kolonları `null` olur. Eksikse kalan tablo kolonları eşlenmez ve varsayılan değerini alır.
- **Arka uç yalnız birebir ad kabul eder:** `validate_mapping` büyük/küçük harf dahil `load_source` adıyla karşılaştırır. Kırpma ve harf duyarsızlık yalnız ön yüzün otomatik eşlemesindedir; istek her zaman gerçek kolon adını taşır.

### 13.4 Kapılar

- **İçe aktarma (`csv_import_start`, Karar 14):**
  1. Kayıtsız sunucu.
  2. `locked`: dosya, katalog ve bağlantı açılmaz.
  3. `validate_format`: ilk hata.
  4. Kaynak (`object` türü ve sistem şeması kuralı, `not_found`) + alan sayısı yoklaması (`probe_field_count`, en çok 1 MiB, B13; yalnız mutlak yolda).
  5. `import_gate`: `invalid_request` (istek doğrulaması) → `plan_changed` → `file_changed` → `confirmation_required` → `production_confirmation_required`.
  6. İş kaydı (`invalid`). **Ön iptal** varsa (`csv_cancel` bu adımdan önce geldi) iş burada biter: dosya açılmaz, bağlantı kurulmaz, TRUNCATE ve COPY gönderilmez; olaylar `started` → `finished` (`cancelled`, sayılar 0).
  7. Dosya açma (`invalid_source`).
  8. Özel bağlantı (`Transfer { read_only: false }`).
  9. `started`.
  - Damga yalnız istek doğrulaması temizken okunur. Göreli yol bu yüzden `file_changed`'den önce `path` alan hatası verir.
  - Ön iptal komut hatası değildir: başlatma `CsvSummary` döner (§13.5). 33b iptal düğmesini `started`'ı beklemeden gösterebilir; erken tıklama kaybolmaz.
- **Onay her zaman istenir:** `confirmed` TRUNCATE'siz de zorunludur. `confirmedProduction` yalnız `truncate ∧ production` iken denetlenir, diğer durumlarda yok sayılır.
  - Sunucu adını yazdırma arka ucun değil, **ön yüz bileşeninin** davranışıdır (yedekleme/designer emsali). Arka uç yalnız bayrağı denetler.
  - Onaylar arka uçta yeniden denetlenir; ön yüze güvenilmez.
- **Plan (`csv_import_plan`):**
  1. Kayıtsız sunucu.
  2. `validate_format`: hata varsa yalnız `errors` döner ve `fingerprint` denetlenmez.
  3. Kaynak + `fingerprint`: fark `plan_changed` komut hatasıdır.
  4. Yoklama: yalnız mutlak yolda yapılır; okunamayan dosya `invalid_source` verir.
  5. `build_plan`.
  - Plan `locked`'ı reddetmez. İçe aktarma eylemi kilitte menüde zaten kapalıdır.
  - Alan hatası varsa `statements = []`, `notes = []` ve `risk = "safe"` olur (TRUNCATE istense de). Alan hatası yoksa ve TRUNCATE varsa `risk = "destructive"` olur.
  - İfadeler `quote_ident` ile yazılır. Düz küçük harfli adlar tırnaksız çıkar (`COPY public.t (k1, k3) FROM STDIN WITH (…)`; Task 5). İfadeler veri içermez.
- **Dışa aktarma (`csv_export_start`):**
  1. Kayıtsız sunucu.
  2. `validate_format`.
  3. Kaynak (B5).
  4. `validate_export`: BOM + kodlama, `columns`, `path`.
  5. `fingerprint`.
  6. İş kaydı (`invalid`). Ön iptalde iş burada `cancelled` biter: hedef ve `.tmp` oluşturulmaz, bağlantı açılmaz; olaylar `started` → `finished`.
  7. `check_target` + `.tmp` (`config`). İş kaydı bundan önce geldiği için yinelenen `jobId`'de `.tmp` hiç oluşturulmaz.
  8. Salt okunur bağlantı.
  - Kilit kapısı ve onay yoktur. Kilitli ve üretim etiketli sunucuda da çalışır.
- **`csv_target`:** kilit kapısı yoktur. Kilit `source.locked` alanında (registry'den) gelir. `production`, `rlsActive` ve `canTruncate` yalnız bilgi için döner; ön yüz şeritleri ve onay bileşenini bunlarla kurar.

### 13.5 Olaylar ve sonuç

- **Evre sırası:**
  - İçe aktarma: `started` → [`phase: truncate`] → `phase: copy` → `progress`* → [`phase: commit`] → `finished`.
    - `commit` evresi yalnız yükleme başarılıysa ve iptal bayrağı temizse gönderilir.
    - Hata ya da iptalde doğrudan `finished` gelir.
  - Dışa aktarma: `started` → `phase: copy` → `progress`* → `finished`.
    - `commit` evresi yoktur.
    - Başlıksız, 0 satırlı tabloda `progress` de gelmez.
  - `finished` her zaman son olaydır ve başlatma komutunun dönüş değeriyle aynıdır.
- **İlerleme sıklığı:** ilk okumada (dışa aktarmada ilk parçada) bir olay, sonra en çok 250 ms'de bir (`PROGRESS_EVERY`; ≤ 4/sn). Son bir `progress` gönderilmez; toplamlar `finished`'tadır.
- **İlerleme alanları:**
  - İçe aktarmada `bytes` tüketilen girdidir (BOM dahil). `totalBytes` `fileStamp.size`'tır.
  - Dışa aktarmada `bytes` yazılan bayttır (BOM dahil) ve `totalBytes` **`null`**'dır. `totalBytes` yalnız içe aktarmada doludur.
  - **`progress.records` işlenen kayıttır, gönderilen değil** (Task 6 incelemesi M3). İzdüşümün çıkış tamponundaki kayıtları da sayar. Bu yüzden gönderilenin en çok `FLUSH_AT` (128 KiB) tamponlu veri kadar önünde olabilir. Fark görseldir. `CsvSummary.records` aynı sayaçtır; başarıda hepsi gönderilmiştir.
  - Dışa aktarmada `records` yazılan kayıttır (`Counter`; başlık sayılmaz).
- **Pencere/kanal:** olay gönderimi başarısız olursa iş iptal edilir ve sonuç `cancelled` olur.
- **`outcome` anlamları:**
  - `success`: içe aktarmada `COMMIT` başarılıdır; dışa aktarmada `rename` başarılıdır.
    - `rows` yalnız burada doludur. İçe aktarmada PG'nin eklediği satırdır, dışa aktarmada yazılan kayıttır.
    - `truncated` yalnız `truncate ∧ success` iken `true` olur. `outputPath` yalnız dışa aktarma başarısında doludur.
  - `failed`: PG hatası, `csv_shape`, okuma ya da yazma hatası.
    - **Bayraksız 57014** (başka bir oturumun iptali) da `failed`'dır ve ipucusuzdur (B8).
    - SQLSTATE'li `COMMIT` hatası (ertelenmiş kısıt) `failed` olur; `Commit` evresi ipucunu alır ve `failedRecord` `null`'dır.
    - Tablo önceki hâlindedir. Dışa aktarmada `.tmp` silinir ve hedefe dokunulmaz.
  - `cancelled`: iptal bayrağı yükleme bitmeden kuruldu. Tablo değişmez (TRUNCATE de geri alınır) ve sunucuda `pg-tools csv` oturumu kalmaz. Dışa aktarmada `.tmp` silinir.
    - **Ön iptal** (`csv_cancel` iş kaydından önce geldi, §13.1/§13.4): olaylar yalnız `started` → `finished`; `records = 0`, `bytes = 0`, `elapsedMs = 0`, `error = null`. Dosya açılmaz, bağlantı kurulmaz, TRUNCATE/COPY gönderilmez; dışa aktarmada hedef ve `.tmp` oluşturulmaz. `csv_cancel`'ın dönüşü yine "çalışan iş bulundu mu"dur; ön iptalde `false`'tur (komut `void` döner).
  - `unknown`: `COMMIT` SQLSTATE'siz hatayla bitti (bağlantı koptu). `error = { sqlstate: null, message: UNKNOWN_OUTCOME_MSG }`, metin "Sonuç bilinmiyor; tabloyu denetleyin.".
  - `error` PG'nin `message`/`detail`/`hint`'ini olduğu gibi taşır; değer içerebilir ve yalnız gösterilir.
- **Yeniden tarama sırasında iptal (Task 6 incelemesi M1):** hata iptal bayrağından önce geldiği için sonuç `failed`'dır. Ancak taramada iptal edilen hatalı kayıt aranmaz:
  - PG hatasında `failedRecord = null` olur.
  - `csv_shape`'te `failedRecord = { record, line }` olur. Değerler bölücünün bildirdiği değerlerdir; `raw` boştur, `rawTruncated = false` ve `column = null`'dır.
  - Ön yüz bunu hata saymaz: "hatalı kayıt bulunamadı" durumu olarak gösterir.
- **Geç iptal:**
  - İçe aktarmada `COMMIT`'ten (`Committing` geçişi) sonra gelen iptal `success` verir ve `NOTE_LATE_CANCEL` notu düşer.
  - Dışa aktarmada `rename` sırasında gelen iptal (Task 7) de `success` verir ve **içe aktarmanın aynı metnini** taşır: "İptal geç kaldı; veri kaydedildi.". Dışa aktarmada bu "dosya yazıldı" anlamına gelir. 33b dışa aktarma için kendi metnini seçebilir (ör. `outcome` + not varlığından).
- **Plan notları (`CsvPlan.notes`, Karar 13; sıra sabittir):**
  1. `NOTE_NOT_NULL_UNMAPPED` "NOT NULL ve varsayılansız kolon eşlenmedi: {ad}". Kolon başına bir not, attnum sırasıyla. Yalnız kimliksiz ve üretilmemiş kolonlarda çıkar.
  2. `NOTE_IDENTITY_ALWAYS` "GENERATED ALWAYS kimlik kolonuna ({ad}) değer yazılıyor; sequence ilerlemez, sonraki INSERT'ler çakışabilir.". Eşlenen her kolon için bir not.
  3. `NOTE_TRIGGERS` "Tetikleyiciler çalışır, kurallar (RULE) çalışmaz.". Tetikleyici ya da kural varsa çıkar.
  4. `NOTE_RLS` "Tabloda satır düzeyi güvenlik (RLS) etkin; COPY ile yükleme sunucuca reddedilecek."
  5. `NOTE_NO_TRUNCATE_PRIV` "TRUNCATE yetkiniz yok; boşaltma başarısız olur."
  6. `NOTE_TRUNCATE_LOCK` "TRUNCATE tabloyu yükleme bitene dek ACCESS EXCLUSIVE kilitler; okuyucular da bekler."
  7. `NOTE_SINGLE_TX` "Yükleme tek transaction'dır; büyük dosyada WAL büyür.". Her zaman çıkar.
  - `{ad}` kolon adıyla doldurulmuş olarak gelir.
- **Özet notları (`CsvSummary.notes`, Karar 15; yalnız `success`):**
  1. `NOTE_ROWS_MISMATCH` "Gönderilen {N} kayıttan {M}'i eklendi; tetikleyiciler satır atlamış olabilir.". Sayılar doldurulmuş olarak gelir.
  2. `NOTE_LATE_CANCEL` "İptal geç kaldı; veri kaydedildi."
  - "N boş satır atlandı" notunu arka uç üretmez. Ön yüz bunu önizlemedeki `emptyLinesSkipped`'ten kurar.
- **İpucu tablosu (`CsvSummary.hint`):** ön yüz kod ayrıştırmaz. "Docker" sütunu kodun PG 10–18'de gözlendiği görevi gösterir.

| SQLSTATE | Evre | Sabit | Docker |
|---|---|---|---|
| 22P02 | copy | `HINT_22P02` | Task 6 |
| 22P04 | — | `HINT_22P04`; istemcide `csv_shape` (`sqlstate: null`) da bu ipucunu alır | PG'de kurulamadı (§13.7) |
| 22021, 22P05 | copy | `HINT_ENCODING` | Task 9: WIN1254 dosyası + UTF8 → 22021; WIN1252 tanımsız 0x81 → 22P05 |
| 22001 / 22003 / 22007, 22008 | copy | `HINT_22001` / `HINT_22003` / `HINT_DATETIME` | yalnız saf test |
| 23502 / 23505 | copy | `HINT_23502` / `HINT_23505` | Task 6 |
| 23503 | copy, commit | `HINT_23503` | yalnız saf test |
| 23514 | copy | `HINT_23514` | Task 9: bölüme doğrudan yüklemede aralık dışı satır (bölüm kısıtı) |
| 42501 | truncate, copy | `HINT_42501` "Yetkiniz yok: tabloya INSERT ya da TRUNCATE, ya da eşlenmeyen serial kolonun sequence'ına USAGE gerekir." | Task 9: TRUNCATE yetkisiz rol; sequence `USAGE`'sız rol |
| 0A000 | truncate | `HINT_TRUNCATE_FK` | Task 6 |
| 0A000 | copy | `HINT_RLS` | Task 9 |
| 0A000 | diğer | yok | — |
| 55P03 | truncate, copy açılışı | `HINT_55P03` | Task 6, Task 9 (`lockTimeoutMs = 500`, < 5 s) |
| 25006 | — | `HINT_25006` | yalnız saf test; `Transfer` oturumu veritabanı varsayılanını ezer (Task 9) |
| 57014 | — | yok (`cancelled`; bayraksızsa `failed`, B8) | Task 6, Task 7 |
| dışa aktarma 42501 / 22P05 | copy | `HINT_EXPORT_SELECT` / `HINT_EXPORT_ENCODING` | Task 7 (LATIN5'te `€` → 22P05) |
| dışa aktarma, diğer (55P03 dahil) | — | yok | — |

### 13.6 Davranış notları

- **Dışa aktarma satır sonu LF'dir.**
  - Her kayıt `\n` ile biter. `\r\n` yalnız tırnaklı verinin içinde olabilir.
  - Query Tool dışa aktarması `\r\n` yazar. Bu bilinçli bir farktır; CRLF seçeneği backlog'dadır.
  - NULL boş ve tırnaksız yazılır, `''` ise `""` olur.
- **`\.` koruması:** PG 10–17 CSV kipinde satır başındaki tek `\.`'yı veri sonu sayar ve kalan veriyi sessizce atar (COMMIT yine başarılı olurdu). İki savunma birlikte hiçbir gönderilen satırın tam `\.` olmamasını sağlar:
  - **Tek seçili alan (K' = 1):** gönderilecek kayıt tam olarak tırnaksız tek alan `\.` ise `q\.q` olarak gönderilir. Değer aynıdır. PG 10–18'in hepsinde tüm satırlar yüklenir (Task 9: K = 1 ve K = 2 dosyaları).
  - **İki ya da daha çok seçili alan:** her gönderilen satır en az bir ayırıcı baytı içerir. Bu yüzden ayırıcı `\` ya da `.` değilse satır `\.` olamaz. `\` ve `.` ayırıcı olarak **reddedilir** (`format.delimiter`, `DELIMITER_END_MARKER_MSG`; final inceleme I1). PG ikisini de CSV kipinde kabul eder; kural istemcinindir (`CLIENT_ONLY`, `PG_MIRRORED`'da değildir) ve içe/dışa aktarma ile önizlemede ortaktır. Reddedilmeseydi `""` + `\` + `.` (ayırıcı `\`) ya da `\` + `.` + `""` (ayırıcı `.`) kaydı tam `\.` satırı olurdu; PG yalnız tek kolonlu çıktıda `\.`'yı tırnakladığı için dışa → içe gidiş-dönüş de veri kaybederdi.
  - Birim testi (`split.rs` `two_fields_never_send_end_marker_line`) doğrulayıcının kabul ettiği her ayırıcıyla, `\`/`.`/boş alanlardan kurulan tüm iki alanlı kayıtlarda tam `\.` satırı çıkmadığını sabitler.
  - NULL dizgesi `\.` olamaz.
- **Boş satır kuralı:**
  - `K > 1` iken tırnak dışında 0 baytlık fiziksel satır atlanır ve sayılır. Sayı önizlemede `emptyLinesSkipped`'tedir; özet sayı taşımaz.
  - `K = 1` iken boş satır bir kayıttır (tırnaksız boş alan, yani NULL ya da NULL dizgesi).
- **Karışık satır sonu hoşgörüsü:** `\n`, `\r\n` ve tek `\r` aynı dosyada kabul edilir. Gönderilen her kayıt `\n` ile biter. PG kendisi karışık satır sonunu reddederdi; istemci bilerek daha hoşgörülüdür.
- **BOM:**
  - BOM yalnız `encoding = UTF8` iken atlanır (önizlemede ve akışta). Diğer kodlamalarda BOM baytları ilk alana girer; örneğin CP1254'te `ï»¿` olur.
  - `preview.bom` yine `true`'dur. Ön yüz `bom ∧ encoding ≠ UTF8` iken "Dosya UTF-8 BOM ile başlıyor; kodlama UTF8 olmalı" uyarısını gösterir.
- **Kodlama tabloları:**
  - Yedi tek baytlı tablo (`LATIN1`, `LATIN5`, `LATIN9`, `WIN1250`, `WIN1251`, `WIN1252`, `WIN1254`), PG `convert_from` ile 0x01–0xFF aralığında PG 10–18'de bayt bayt aynıdır (Task 3; fark 0).
  - Tanımsız baytlar (ör. WIN1252/WIN1254'te 0x81, 0x8D, 0x8F, 0x90, 0x9D) önizlemede U+FFFD olur ve `invalidBytes = true` verir. Yüklemede PG 22P05 döner (Task 9, WIN1252 0x81).
  - Yanlış seçilmiş tek baytlı kodlama hata vermez, yanlış harf yazar. Tek savunma önizlemedir (§9.3).
- **Görünür kılma ön yüzün işidir (B4):** önizleme hücreleri (`cells[].text`), `header` ve `failedRecord.raw`, seçili kodlamayla **çözülmüş ham metindir**. Denetim ve bidi karakterleri (`⟦U+202E⟧`) arka uçta görünür kılınmaz. Ön yüz üçüne de aynı işlevi uygular.
- **Önizleme hücresi:**
  - PG değer çözümü taklit edilir: tırnaklar kaldırılır ve kaçışlar çözülür.
  - `null = !quoted ∧ ham değer = nullString`. Ham değer kesilmişse `null = false` olur.
  - Hücre başına en çok 4 KiB ham bayt tutulur. Metin 200 karakterde kısaltılır ve `truncated = true` olur.
- **Hatalı kayıt metni:**
  - `failedRecord.raw` kaydın dosyadaki ham baytlarından en çok 4 KiB'ıdır (`RAW_MAX` 4096). Ayırıcıları, tırnakları ve eşlenmemiş alanları içerir; satır sonunu içermez.
  - Metin seçili kodlamayla çözülür. Kesildiyse `rawTruncated = true` olur ve yarım kalan UTF-8 dizisi atılır.
  - `column`, PG `CONTEXT`'indeki **tablo** kolon adıdır (CSV başlığı değil) ya da `null`'dır.
- **Uzunluk sınırı yoktur.** Alan ve kayıt istemcide sınırlanmaz; PG'nin sınırı geçerlidir (54000).
- **Hata geç görülür:** PG'nin COPY hatası istemciye ancak `finish`'te ulaşır (§13.7, Task 6). Büyük dosyada hatalı kayıttan sonraki baytlar da gönderilir; hep ya da hiç kuralı etkilenmez.

### 13.7 Gerçekleşen sapmalar

- **Task 6 — PG `line N` gönderilen kayıt değildir (§9.1 riski gerçekleşti).**
  - Docker (PG 10–18) gözlemi: PG'nin `CONTEXT: COPY t, line N` sayacı, gönderilen akışın **PG satır sayacıdır**. Her kayıt 1 sayılır; ek olarak tırnak içindeki satır sonu baytları sayılır. 1234. kayıttan önce 176 çok satırlı (iki satır sonlu) kayıt olan fikstürde PG `line 1586` der (1234 + 2 × 176).
  - Sayma kuralı (`CopyReadLineText`, CSV): satır sonu türü bilinmezken, yani ilk gönderilen kayıtta, tırnak içi `\r` sayılır, `\n` sayılmaz. Sonra tür `\n`'dir (istemci her kaydı `\n` ile bitirir): tırnak içi `\n` sayılır, tek başına `\r` sayılmaz. Yalnız gönderilen (eşlenen) alanlar sayılır; başlık, atlanan boş satırlar ve atlanan kolonlar gönderilmez. Kaynağa göre hata kaydın tamamı okunduktan sonra verilir; bu yüzden `N` kaydın **son** PG satırıdır. Eşleme `N` kaydın ilk satırını gösterse de aynı kaydı bulur.
  - Düzeltme (spec §9.1 "aynı kod, farklı sayaç"): yürütücü önce `pg_line_record` ile `N`'i gönderilen kayıt numarasına çevirir. Bu numara, birikimli PG satır sayısının ilk kez `N`'e ulaştığı kayıttır. Sonra `rescan_record` kaydı aynı kurallarla toplar. İki tarama da hedef kayıtta durur ve iptal edilebilir.
  - `failedRecord.record` yine gönderilen kaydın sırasıdır (Karar 6) ve önizleme numarasıyla aynıdır. `failedRecord.line` dosyadaki fiziksel başlangıç satırıdır.
  - Docker testleri (`tests/import.rs`) şunları sabitler: 1234. kayıt fikstürü; ilk kayıtta `\r` kuralı; seçilmeyen alanın satır sonları; çok satırlı hatalı kaydın bulunması.
  - **PG 10–11 sınırı (kaynak okuması; Docker'da yalnız tek satırlı alanlarla denendi):** çoklu ekleme tamponunda doğan hatalarda (ör. dizin üzerinden 23505) PG 10–11 `cur_lineno = firstBufferedLineNo + i` kullanır, yani kayıt başına bir satır varsayar. Aynı tamponda çok satırlı alan varsa bildirilen satır kayabilir; o zaman `failedRecord` yanlış kaydı gösterebilir ya da boş kalabilir. PG 12+ tampondaki her satırın numarasını saklar.
  - **PG 10–13 NUL baytı + `escape = quote` sınırı (kaynak okuması; Task 6 incelemesi M2):** PG 14'ten önce `CopyReadLineText` ham baytları doğrulamadan okur. `e = q` iken `escapec = '\0'` olur; bu yüzden tırnak içindeki bir NUL baytı `last_was_esc`'i çevirir ve hemen ardından gelen tırnak tırnağı kapatmaz. PG'nin satır sınırları istemcininkinden kayabilir. O zaman ortaya çıkan 22021'in `failedRecord`'u **daha sonraki** bir kaydı gösterebilir. PG 14+ ayrıştırmadan önce doğruladığı için etkilenmez. Hep ya da hiç kuralı etkilenmez; yalnız hatalı kayıt göstergesi kayar.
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
  - **Kayıt sayımı `Counter` ile yapılır.** tokio-postgres 0.7 `CopyOutStream` `CommandComplete` satır sayısını açığa çıkarmaz. PG her `CopyData`'yı tek satır olarak gönderse de bu bir aktarım ayrıntısıdır. Bu yüzden çıktının kendisi, içe aktarmadaki bölücü ve `RecordRules` ile sayılır: `rows = Counter::sent()`, başlık sayılmaz, çok satırlı alanlar sayımı bozmaz. Tek kolonlu tabloda NULL satırı boş satırdır; `K = 1` olduğu için sayılır. `records = rows`'tur; başarısızlıkta ve iptalde o ana dek sayılandır. Son tur: `Counter` K'yi seçilen kolon sayısıyla baştan kurar (`k_hint`); `counter.finish` sonucu artık yok sayılmaz (`debug_assert`: COPY çıktısı kapanmamış tırnakla bitemez).
  - **Kapı sırası:** kayıtsız sunucu → biçim (`validate_format`) → kaynak (`load_target`; `r`/`p` ve sistem şeması kuralı, B5) → istek doğrulaması (`validate_export`: BOM + kodlama, kolonlar, mutlak yol) → `fingerprint` (`plan_changed`) → `register(jobId)` (ön iptal → `cancelled`) → `check_target` + `.tmp` (`create_new`) → salt okunur özel bağlantı. Plan "doğrulama → kaynak" der; kolon doğrulaması kaynağa bağlı olduğu için doğrulama ikiye bölündü (içe aktarmadaki sırayla aynı). Son tur: `register` `.tmp`'den önceye alındı; yinelenen `jobId`'de ve ön iptalde `.tmp` hiç oluşturulmaz (önceden oluşturulup silinirdi).
  - `check_target` hatası ve `.tmp` oluşturma hatası komut hatasıdır: `config` + `EXPORT_TARGET_MSG`. Yol içeren ileti atılır (B3). Hedef klasörse de aynıdır.
  - **Atomik dosya:** `TmpFile { out, tmp, target }`. Akış sonunda `flush` → `sync_all` → tutamaç kapanır → `rename`. Son tur: bu üç adım `spawn_blocking`'te koşar (çalışma zamanı iş parçacığı `FlushFileBuffers` ya da yeniden deneme beklemesiyle tutulmaz; `BufWriter` anlamı aynı). Akış ortasındaki parça yazmaları tokio iş parçacığında kalır (taşınması 33b ölçümüne bağlı, kapsam dışı). Windows'ta `rename` var olan hedefin üzerine yazar; 32/33'te 5 × 100 ms yeniden denenir (§13.2). `commit` edilmeden düşerse tampon atılır (`BufWriter::into_parts`; silinecek `.tmp`'ye gereksiz `flush` yok), `.tmp` silinir ve hedef değişmez. Yazma ya da `rename` hatası `failed` döner: `error = { sqlstate: null, message: EXPORT_WRITE_MSG }`; 32/33 sürerse `EXPORT_TARGET_BUSY_MSG`. Birim testleri: başarısız `rename` (hedef yerinde dolu klasör) `.tmp`'yi siler ve hedefi değiştirmez; Windows'ta `.tmp`'yi silme paylaşımsız tutan tutamaç 32 verir, kısa tutulunca yeniden deneme başarılıdır, sürekli tutulunca `Busy` döner (tutan süreç `.tmp`'nin silinmesini de engeller; bırakılınca kalan `.tmp` bu durumda silinmez).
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
- **Task 3 — kodlama tabloları: düzeltme yok.** Elle yazılan yedi tablo ilk denemede PG `convert_from` ile bayt bayt aynı çıktı (PG 10–18, fark 0). Önizleme kararları:
  - Alan sayısı uymayan kayıtlar `rows`'a girmez.
  - Kapanmamış tırnakla biten son kayıt gösterilmez.
  - Başlık kırpılmaz (boşluklar korunur). Son tur: başlık hücresine de 4 KiB ham bayt sınırı uygulanır (bellek; ayrıntı §13.1).
  - BOM + tek baytlı kodlamada BOM baytları başlığa girer.
  - Ayrıntı §13.1 ve §13.6'dadır.
- **Task 4 — doğrulayıcı ile PG'nin SQLSTATE'leri (`tests/validate_pg.rs`).** Plan 22023 ya da 42601 bekliyordu. Gözlenen kodlar sürüm başına sabitlendi:
  - Çok karakterli ya da boş ayırıcı, tırnak ve kaçış her sürümde **0A000** verir.
  - NULL dizgesinin ayırıcıyı ya da tırnağı içermesi PG 10–16'da **0A000**, PG 17–18'de **22023** verir.
  - Ayırıcı = tırnak, CR/LF ayırıcı ve satır sonlu NULL her sürümde 22023 verir.
  - 42601 hiç görülmedi.
  - `PG_MIRRORED`'a "NULL satır sonu içerir" eklendi.
  - Kabul edilen 40 kombinasyonun hepsi PG'de açılır. Kapsam 8 kodlama, her ayırıcı, tırnak ve kaçış ile 64 baytlık NULL'dur. Son tur: `\` ayırıcısı artık reddedildiği için (§13.6) ayırıcı kümesinde yerini `:` aldı.
  - İstemcinin daha sıkı kuralları PG'de denenmez (B11).
  - `NULL_END_MARKER_MSG` iletisinde ters tırnak yoktur: "NULL dizgesi \. olamaz.".
- **Task 5 — ad tırnaklama.** Adlar mevcut `quote_ident`/`qualified` ile yazılır. Düz küçük harfli adlar tırnaksızdır (`COPY public.t (k1, k3) …`, `TRUNCATE TABLE ONLY public.t`). §3.6'daki `"şema"."tablo"` biçimi gösterim amaçlıdır; anlam aynıdır. Seçenek kısmı taslakla birebir aynıdır (TAB ham, `''''`, `E'\\'`).
- **Plan belirsizlik hükümleri (B1–B14; plan `2026-11-29-csv-p33a-arka-uc.md` "Öz inceleme").**
  - **B1.** Plan dosyası adı `2026-11-29-csv-p33a-arka-uc.md`'dir (§0 düzeltildi).
  - **B2.** Görev sayısı 9 değil 10'dur. Docker ek matrisi (Task 9) belge görevinden (Task 10) ayrıldı.
  - **B3.** `check_target` iletisi yol içerir; aktarılmaz, `EXPORT_TARGET_MSG`'e çevrilir.
  - **B4.** Denetim ve bidi karakterlerini görünür kılmak ön yüzün işidir (önizleme hücreleriyle aynı işlev).
  - **B5.** Sistem şeması ve `r`/`p` dışı tür reddi dışa aktarmaya da uygulanır.
  - **B6.** `CsvFailedRecord.rawTruncated` eklendi.
  - **B7.** Bellek sayacı 1 GB yerine 8/128 MiB'lık saf akışlarla yapılır. Aynı `max_out` dosya boyutundan bağımsızlığı kanıtlar.
  - **B8.** Bayraksız 57014 `cancelled` değil `failed` sayılır.
  - **B9.** Dışa aktarmanın `lock_timeout`'u sabit 5000 ms'dir; istekte alan yoktur.
  - **B10.** `Transfer { read_only: true }` dört dışa aktarma ayarını da taşır; ayrı bayrak yoktur.
  - **B11.** Doğrulayıcı–PG karşılaştırması yalnız `PG_MIRRORED` kurallarda red eşitliği arar.
  - **B12.** Komut hatası ile `CsvSummary.failed` arasındaki sınır ilk olaydır (`started`).
  - **B13.** Plan ve başlatma, alan sayısını en çok 1 MiB okuyarak bulur (`probe_field_count`). Bulunamazsa uzunluk denetimi akışa bırakılır; akış ilk kayıtta uyuşmazlık görürse `csv_shape` döner.
  - **B14.** Performans hedefleri (§7) 33a'da ölçülmez; exe ve GUI 33b'dedir.
- **Son tur (final inceleme + ertelenen Minor'lar).**
  - **`\` ve `.` ayırıcı reddi (I1).** §13.6 ve §13.2. İstemci kuralıdır; `PG_MIRRORED`'a eklenmedi, `tests/validate_pg.rs` ayırıcı kümesinde `\` yerine `:` denenir.
  - **Ön iptal (I2).** `JobTable` kayıtlı olmayan kimliğe gelen iptali en çok 64 kayıt / 60 s saklar (en eski atılır); `register` tüketir ve iş `Cancelled` başlar; `cancel_all` siler. Kayıt ve ön iptal tek kilit altındadır (iptal–kayıt yarışında iptal kaybolmaz). `cancel()` dönüşü yine "çalışan iş bulundu mu"dur. Docker: TRUNCATE'li içe aktarma ve dışa aktarma ön iptalde `cancelled`, olaylar `started` → `finished`, tablo/hedef/`.tmp` değişmez, oturum açılmaz.
  - **Yeniden tarama ve PG satır eşlemesi K'yi baştan kurar.** `rescan_record` (`k_hint` = eşleme uzunluğu) ve `pg_line_record` (seçim uzunluğu) izdüşümle aynı `RecordRules`'u kullanır: ilk kayıt boş satırken ya da başlık K'ye uymazken de numaralar aynıdır. `probe_field_count` K'yi bulamadıysa (B13) da eşleme uzunluğu esastır.
  - **Bölücü sayaçları doyar** (`saturating_add`): 4 G ayırıcılı tek kayıt taşma yerine alan sayısı hatası verir.
  - **`parse_copy_context`:** önek satır başında aranır ama satır sonlarını kapsayabilir; satır sonlu tablo ve kolon adı da bulunur. Dilimler yalnız `find` sonuçlarıyladır, girdi ne olursa olsun panik yoktur (birim testi).
  - **NOT NULL notunda `!generated`** (Karar 13 metninde yok, Task 5 incelemesi): doğrudur ve kalır. Üretilmiş kolon eşlenemez (`MAPPING_GENERATED_MSG`) ve değerini ifadesinden alır; NOT NULL üretilmiş kolon için "eşlenmedi" notu yanlış uyarı olurdu (§13.5 "üretilmemiş kolonlarda").
  - **`HINT_42501` metni** sequence `USAGE`'ını da anar. Yalnız `serial` (`nextval` varsayılanı) anılır: identity kolonu sequence'ı yetki denetimsiz kullanır (PG `NextValueExpr`), bu yüzden identity için 42501 çıkmaz.
  - **Anahtar sözcük adlı tanımlayıcılar** (`"order"."user"`, `"select"`) ayrı insta anlık görüntüsüyle sabitlendi (`keyword_identifiers_snapshot`).

### 13.8 Bütçe ve test

- **Ana paket değişmedi:**
  - `npm run bundle:check` (Task 10): ana paket **125,191 B**, başlangıç kümesi **152,864 B**, `__vite__mapDeps` **44**. Tavanlar ve bütçe yapılandırması değişmedi.
  - Ön yüz kaynağı değişmedi: `git diff main --stat -- src/ ':!src/ipc/bindings'` boştur. Yalnız yeni bindingler eklendi.
  - Plan 33a bindinglerini içe aktaran ön yüz dosyası yoktur. Tarama, önceden var olan Query Tool türleri `CsvOptions`/`CsvDelimiter`'ı dışlamalıdır. Bu yüzden desen yalnız Plan 33a adlarını arar:

    ```
    rg -l "bindings/(Csv(DbError|Encoding|Event|ExportRequest|FailedRecord|Format|ImportRequest|Outcome|Phase|Plan|Preview|PreviewCell|PreviewRow|ShapeError|Suggestion|Summary|Target)|FileStamp)\b" src --glob '!src/ipc/bindings/**'
    ```

    Sonuç boştur. 33b kapanış denetimi de aynı deseni kullanır.
  - 33b'nin menü/IPC kancası ana pakete kod ekler. Bu, adı konmuş bir telafiyle karşılanır (§4.1, aday A/B); tavan yükseltilmez.
- **Docker matrisi:** Task 9'un tam koşusu **744d988** commit'i üzerinde yapıldı. PG 10–18 (9 sürüm), `-SkipPerf -NoFailFast`; 79 test ikilisi, **2241 geçti, 0 başarısız, 2 yok sayıldı**.
  - pgt-csv dağılımı: lib 135, `decode_tables` 1, `export` 6, `import` 6, `logging` 1, `matrix_extra` 8, `validate_pg` 2.
  - Task 10 yalnız belge değiştirdi, kod değiştirmedi. Bu yüzden matris yeniden koşulmadı.
  - **Son tur (`a18f6b4`):** PG 10–18 (9 sürüm), `-SkipPerf -NoFailFast`; 80 test ikilisi, **2259 geçti, 0 başarısız, 2 yok sayıldı**. pgt-csv dağılımı: lib 153, `decode_tables` 1, `export` 6, `import` 6, `logging` 1, `matrix_extra` 8, `validate_pg` 2. Docker'sız `cargo test --workspace` 80 sonuç, 2260 geçti / 0 başarısız / 2 yok sayıldı; `clippy -D warnings` temiz; `npm run test` 2444 (121 dosya), `typecheck` ve `build` temiz; `bundle:check` ana paket 125,191 B, başlangıç 152,864 B, `__vite__mapDeps` 44 (değişmedi).
  - Ara koşular: Task 4 `fdef1a6` 2180/0, Task 6 `17b67e6` 2217/0, Task 7 `461ff38` 2230/0.
  - Matris bu makinede port tabanı 55600 olan bir betik kopyasıyla koşulur. Kopya depo dışındadır. `-PortBase` ayrı `fix/test-matrix-port-base` dalındadır (`docs/testing.md`).
- **Docker'sız doğrulama (Task 10):**
  - `cargo test --workspace`: 80 test sonucu (doc-test dahil), 2242 geçti, 0 başarısız, 2 yok sayıldı. Docker testleri `PGT_TEST_URLS` olmadan atlanır.
  - `cargo clippy --workspace --all-targets -- -D warnings` temizdir.
  - `npm run test` 121 dosya ve 2444 testle geçti; `npm run typecheck` ve `npm run build` temizdir.
- **Performans** (§7) 33a'da ölçülmedi (B14). Ölçüm 33b'de yalnız `tauri build` exe'siyle yapılır ve `docs/performance.md`'ye yazılır.
- Test ikililerinin kapsamı `docs/testing.md` "CSV içe/dışa aktarma testleri (Plan 33a)" bölümündedir. Arka uç sınırları `docs/smoke-test.md` "CSV içe/dışa aktarma arka ucu (Plan 33a)" bölümündedir.

## 14. Plan 33b uygulama notları

Bu bölüm Plan 33b'nin **gönderilen davranışıdır** (dal `feat/csv-ui`; Task 1 `6ef54ef`, Task 2 `f9ebea5`, Task 3 `59442d3`, Task 4 `62efc05`, Task 5 `534c9f2`, Task 6 `1a327b9`). Taslaktan (§4) ayrıldığı yerde bu bölüm geçerlidir. Elle kontrol listesi `docs/smoke-test.md` "CSV içe/dışa aktarma (Plan 33b)" bölümündedir; test kapsamı `docs/testing.md` "CSV içe/dışa aktarma ön yüz testleri (Plan 33b)" bölümündedir.

### 14.1 Telafi A kaydı ve ölçüm tablosu

Menü kancası (`actions.ts` eylem kimlikleri, `actionsFor` / `groupOf` / `disabledReason` / `executeAction` koşulları, `ToolDialogMode`, `BackupDialogs` yönlendirmesi için `App.tsx` tür değişikliği) ve telafi A (`ExplorerController.reveal` → `src/features/search/search-reveal.ts` `revealNode`) **aynı commit'te** (`6ef54ef`) uygulandı; kanca tek başına ayrı ölçülmedi (taslaktaki "önce kanca, sonra A" sırası yerine birlikte). Aday B (`App.openSearch` hedef kurulumu) **kullanılmadı**: A yetti.

| Ölçüm | Önce (`main` 0b16f5b / plan 88fc965) | Sonra (`6ef54ef`; Task 2–6 değişmedi) | Fark |
|---|---|---|---|
| Ana paket (`index-*.js`) | 125,191 B | **124,734 B** | −457 B |
| Açılış kümesi | 152,864 B | **152,407 B** | −457 B |
| `__vite__mapDeps` | 44 | 44 | 0 |
| Açılış `modulepreload` | `solid`, `web` | `solid`, `web` | 0 |
| Tavanlar (`scripts/bundle-budget.json`) | 125,191 / 152,864 | 124,734 / 152,407 | yalnız düştü; pay sıfır |

- Task 7'de yeniden ölçüldü (`npm run build` + `npm run bundle:check`): ana 124,734 B, açılış kümesi 152,407 B (3 parça), `__vite__mapDeps` 44, `modulepreload` `solid` + `web`; yasak paket yok. `dist/assets`'te `CsvDialogs-*.js` ayrıdır; `csv-*`, `strings-csv-*`, `search-reveal-*`, `job-route-*` adlı ayrı parça yoktur; `search-reveal` mantığı `SearchDialog-*.js`'e, `job-route` `BackupDialogs-*.js`'e gömülüdür.
- Telafi A arama davranışını değiştirmedi: `reveal` gövdesi birebir taşındı (`this.get()` → `state()`, `this.x()` → `ctl.x()`); taşınan 6 test aynı beklentilerle geçer. `tree-model` `ROOT` değer içe aktarımı ana pakete dışa aktarım ekleyeceğinden `search-reveal.ts` `""` sabitini taşır; eşitlik `search-reveal.test.ts`'te (`expect(ROOT).toBe("")`) sabitlenir. `SearchDialog` `onReveal` yerine `explorer: { controller, state }` ve `onRevealed` alır; App `revealHit`'i kaldırır, başarıda odağı ağaca verir.
- Test sayıları: vitest 135 dosya / 2702 test (Plan 40b sonunda 123 dosya / 2443; son inceleme düzeltme turu sonunda 135 dosya / 2721, paket ölçümleri değişmedi). Rust değişmedi: `cargo test --workspace` (Docker'sız) 80 sonuç, 2260 geçti / 0 başarısız / 2 yok sayıldı; `cargo clippy --workspace --all-targets -- -D warnings` temiz; `typecheck` ve `build` temiz.

### 14.2 Rolldown yerleşimi

- **Tek tembel parça:** `src/features/csv/CsvDialogs.tsx` (içe ve dışa aktarma diyalogları, denetleyiciler, modeller, `strings-csv`) tek `CsvDialogs-*.js` parçasıdır. Ana pakete yeni `lazy`, `Show`, sinyal ya da `prefetchIdle` girdisi eklenmedi; `CsvDialogs` yalnız `BackupDialogs.tsx`'te `lazy(() => import("../csv/CsvDialogs"))` ile erişilir (`csvEverOpened` sinyaliyle `Show` + `Suspense`). `BackupDialogs`'a yönlendirme saf `src/features/backup/job-route.ts` `routeJob` ile yapılır (tam olarak biri dolu: `backup` / `restore` / `csv` ya da hepsi `null`).
- **Props ile gelenler (`CsvDialogDeps`; `BackupDialogs` kurar):** `servers`, `connect`, `ddlTargetOf`, `dialog` (`plugin-dialog` `open` / `save`), `reveal` (`backupReveal`), `notify`, `refreshInspector`, `newId`, `now`, `setTimer`, `clearTimer`. `CsvDialogs` ve altındaki hiçbir modül `features/backup/*`, `@tauri-apps/plugin-dialog`, `ipc/ddl-commands`, `ipc/settings-commands`, `features/query/*`, `features/data/*`, `app/strings`, `features/explorer/*`, `tree-model` içe aktarmaz; yalnız `features/csv/*`, `app/strings-csv`, `ui/Dialog`, `ui/Button`, `ui/Field`, `ipc/commands`, `ipc/errors`, `solid-js` ve `ipc/bindings` türleri.
- **Kopyalanan iki yardımcı (birleştirme backlog'da; §11):** `csv-file-name.ts` (`query/export.ts` `sanitizeFileBase` / `defaultFileName`; `texp.defaultName` yerine `strings-csv` metni) ve `csv-visible.ts` (`data-apply-model.ts` `visibleControls` ve `isControl` / `escapeUnit` / `piece`). Eşlik testleri özgün modülleri **yalnız test dosyasında** içe aktarır: `csv-file-name.test.ts` ↔ `query/export` (10+ girdide çıktı eşitliği), `csv-visible.test.ts` ↔ `data-apply-model`. Özgün yardımcı değişirse kopya testi kırılır.
- **Kapanış grep'leri (Task 7; `rg` bu makinede yok, `grep -r` ile koşuldu):**
  - `console\.|localStorage|sessionStorage|indexedDB|innerHTML` `src/features/csv` ve `src/app/strings-csv.ts`'te yalnız **yorum satırlarında** geçer (`csv-memory.ts:1`, `CsvImportDialog.tsx:174`, `CsvPreviewGrid.tsx:2`, `csv-import-controller.ts:15`: "yok" diyen notlar); kod kullanımı yoktur.
  - Yasak içe aktarım yok: `src/features/csv`'de `features/backup`, `plugin-dialog`, `ddl-commands`, `settings-commands`, `features/query`, `features/data`, `app/strings"`, `features/explorer`, `tree-model` yalnız yorumlarda geçer; göreli içe aktarımlar yalnız `../../app/strings-csv`, `../../ipc/commands`, `../../ipc/errors`, `../../ui/{Button,Dialog,Field}` ve iki eşlik testindeki `../query/export`, `../data/data-apply-model`.
  - `strings-csv` `src/features/csv/*` dışında içe aktarılmaz; `search-reveal` yalnız `SearchDialog.tsx`, `search-reveal.ts` ve testlerinde (`controller.test.ts` yalnız test adında anar); `job-route` yalnız `BackupDialogs.tsx` ve testinde; `CsvDialogs` yalnız `BackupDialogs.tsx`'te (dinamik içe aktarım ve `import type { CsvDialogDeps }`).
  - §13.8 deseni (`bindings/Csv…|FileStamp`) `src/ipc/bindings/**` dışında yalnız `src/features/csv/*` dosyalarını döndürür. `CsvOptions|CsvDelimiter` `src/features/csv`'de yoktur.
  - `controller\.reveal\(|c\.reveal\(`: `ExplorerController`'da çağrı yok. Kalan üç eşleşme `csv-export-controller.test.ts`'te dışa aktarma denetleyicisinin kendi "Klasörü göster" `reveal()`'idir. Brief'teki `\.reveal(` deseni yedeklemenin `ctl.reveal()` çağrılarını da yakaladığından daraltıldı (ilgisiz).

### 14.3 Model kuralları

- **Biçim aynası (`csv-format-model.ts`, Rust `validate_format`):** ileti metinleri ve öncelik sırası `crates/pgt-csv/src/validate.rs` ile birebir; alan başına en çok bir hata. Ayırıcı TAB ya da 0x20–0x7E tek ASCII karakter; `\` ve `.` reddedilir (önizleme istenmez); tırnak ve kaçış 0x21–0x7E; NULL dizgesi ≤ 64 karakter ASCII. `validateExport` BOM'u yalnız UTF8'de kabul eder. Arka ucun `invalid_request` + `detail` hatası aynı alanın altında gösterilir; alana uymayan hatalar genel şeritte.
- **ASCII kırpma (`csv-mapping-model.ts`):** başlık kırpma yalnız `[ \t\n\f\r]` (`asciiTrim`; JS `trim()` değil); büyük/küçük harf kademesi `toLowerCase()` (`toLocaleLowerCase("tr")` değil). Ortak vaka dosyası `crates/pgt-csv/tests/fixtures/mapping_cases.json` kopyalanmadan okunur (`?raw`; vaka sayısı 13'ten azsa test düşer).
- **Onay sıfırlama anahtarı (`gateKey`):** biçim, eşleme, TRUNCATE, kilit süresi (ms), plan ifadeleri ve riski, dosya yolu ve **önizlemenin `FileStamp`'i**. Anahtar değişince onay kutuları ve yazılan ad `EMPTY_CHECKS`'e döner (plan notları ve hataları anahtarda yoktur). Damganın anahtarda olması, `file_changed` sonrası önizleme yenilenince eski onayın geçerli sayılmasını önler.
- **Kilit süresi:** istemcide saniye cinsinden **0–600 tamsayı** (0 = sınırsız); ms'e çevrilerek arka uç sınırıyla (600000 ms) aynıdır. Geçersiz girişte plan istenmez, kapı kapanır, uyarı "0 ile 600 arasında bir tam sayı girin." görünür. Ham giriş metni `RunStep`'in yerel sinyalinde tutulur (kısmi girdi kaybolmaz).
- **Kapı gerekçeleri (`gateReason`; `null` ⇔ `canStart`):** brief'teki yedi gerekçeye ek **üç gerekçe**: `options` "Ayarlarda hata var." (biçim ya da kilit süresi hatası), `noPlan` "Plan henüz hazır değil." (plan yok ve istenmiyor ya da hata verdi) ve `noInsert` "Bu tabloya INSERT yetkiniz yok; içe aktarma yapılamaz." (son inceleme I1; her gerekçeden önce gelir). "Sunucu salt okunur kilitli." en sonda kalır.
- **INSERT yetkisiz rol (son inceleme I1; yalnız ön yüz):** `insertBlocked(source)` = insertable kolon yok (üretilmiş kolonlar sayılmaz). Tablo düzeyi `canInsert` (`has_table_privilege`) **kullanılmaz**: kolon düzeyi yetkiyi (`GRANT INSERT (ad) ON t`) görmez, arka uç ise kolon başına denetler (yeniden inceleme N1). Doğruysa diyaloğun her adımında tehlike şeridi "Bu tabloya INSERT yetkiniz yok; içe aktarma yapılamaz." görünür, `GateInput.noInsert` kapıyı kapatır ve 3. adımda **plan istenmez** (arka uç bu durumda yalnız yanıltıcı `mapping` "En az bir kolon eşlenmeli." verirdi). Yalnız bazı kolonlar insertable değilse şerit yoktur; bu kolonlar eşleme seçicilerinde sunulmaz ve "Eşlenmeyen tablo kolonları" listesinde "yetki yok" etiketiyle görünür (`unmappedColumns` `warn: "noPrivilege"`; üretilmiş kolonlar listelenmez). Arka ucun bir `mapping[i]` plan hatası (ör. "Kolon bulunamadı.") yine o seçicinin altında gösterilir.
- **3. adım ek koşulu:** 2→3 geçişi `!previewBusy && !previewError` ister (eski önizlemeyle plan kurulmaz).

### 14.4 İş yaşam döngüsü

- **Her başlatma ve her yeniden deneme yeni `jobId`** (`deps.newId()`; §13.1): `start()` her çağrıda, `not_connected` sonrası yeniden deneme de. Dışa aktarmada `not_connected` yeniden denemesi kaydet diyaloğunu yeniden açmaz, yalnız yeni `jobId` alır.
- **Erken iptal:** `job` iş çağrısından önce eşzamanlı yazılır; iptal düğmesi `started` beklemeden görünür ve aynı `jobId`'yi iptal eder (§13.4 ön iptal; sonuç `cancelled`). `csvCancel` hatası yutulur. Sapma: iptal istendikten sonra `not_connected` alınırsa **yeniden denenmez** (yeni iş başlatmak iptali boşa çıkarırdı); `startError` gösterilir.
- **`finished` olayı yok sayılır:** yalnız `phase` ve `progress` okunur; `CsvSummary` komutun dönüş değerinden gelir (§13.5).
- **Yenileme kuralları:** `file_changed` → "Dosya önizlemeden sonra değişti; önizleme yenileniyor." bilgisi (sonuçtan bağımsız nötr metin; yeniden önizleme başarısız olursa `previewError` 3. adımda da gösterilir), önizleme hemen yenilenir, adım korunur, onaylar açıkça `EMPTY_CHECKS`; `plan_changed` → "table" bilgisi, hedef (`csvTarget`) yeniden okunur, eşleme yeniden kurulur, plan yeniden istenir. **Kullanıcı tetiklemesi başına tek otomatik yeniden yükleme:** art arda ikinci `plan_changed` `planError` olur (`autoReloaded` bayrağı; kullanıcı bir denetimi değiştirince sıfırlanır; `reloadTarget` nesil sayacını koruyarak eski yanıtı yok sayar).
- **Kapatma:** iş sürmüyorsa durum bırakılıp kapanır; sürüyorsa soru ("İş sürüyor; iptal edilsin mi? (Değişiklikler geri alınır)", dışa aktarmada "(Dosya yazılmaz)"). "Evet" `cancel()` + `closing`. **Son inceleme I2:** iş biterse diyalog yalnız sonuç `cancelled` ise kendiliğinden kapanır; `success` (geç iptal, `NOTE_LATE_CANCEL`; içe aktarmada tablo değişmiştir, dışa aktarmada dosya yazılmıştır), `failed` ve `unknown` sonucunda `closing` temizlenir ve diyalog sonucu gösterir, kullanıcı açıkça kapatır. Başlatma komut hatası (`started` öncesi; iş çalışmadı) `closing` iken yine kapatır. `dispose()` çalışan işi sessizce iptal eder. İptal sürerken durum bölgesi ve düğme "İptal ediliyor…" der (`liveTexts` `cancelRequested`).
- **Inspector yenilemesi:** içe aktarmada `success` ve `unknown` sonucunda `refreshInspector` çağrılır (`unknown`'da satırlar eklenmiş olabilir; son inceleme M6); hafıza yalnız `success`'te yazılır.
- **Dışa aktarma başlatma korumaları (son inceleme M1):** kaydet diyaloğu açıkken `picking` (ikinci "Dışa aktar" yok sayılır, düğme kapalı); `pickSave` hatası `startError` olarak (`toPayload(e).message`) gösterilir; `plan_changed` sonrası hedef okunurken `targetBusy` (düğme kapalı, gerekçe "Hazırlanıyor…"); okuma başarısızsa yalnız hata gösterilir (bildirim silinir).
- **Onay denetimleri (son inceleme M3):** içe aktarmada onay kutuları ve sunucu adı girişi `planBusy || plan === null` iken kapalıdır (plan gelince `gateKey` değişip onaylar zaten sıfırlanır; arada yapılan işaret sessizce kaybolmasın).
- **"Ayarlara dön" (son inceleme M2):** içe aktarmada yalnız `failed`, `cancelled` ve `unknown` sonucunda sunulur; başarıdan sonra yoktur (aynı dosyanın yeniden yüklenmesi satırları çoğaltırdı). Dışa aktarmada her sonuçta vardır.
- **Geçen süre:** `deps.setTimer` ile 1 sn'lik kendini yeniden kuran tik; iş bitince, kapanınca ve `dispose`'da temizlenir.

### 14.5 Sonuç metinleri

- **Sayı biçimi (son inceleme M5):** içe aktarma başlığı "N satır içe aktarıldı (s)"da `N` dışa aktarmadaki gibi `toLocaleString("tr-TR")` ile biçimlenir ("1.234.567 satır").
- **Boş satır notu ön yüzdedir:** `emptyLinesSkipped > 0` ise sonuçta "N boş satır atlandı." önizlemeden eklenir (arka uç üretmez; §13.5).
- **Dışa aktarma geç iptal:** `notes` `NOTE_LATE_CANCEL` ("İptal geç kaldı; veri kaydedildi.") içeriyorsa dışa aktarmada bu not yerinde "İptal geç kaldı; dosya yazıldı." ile değiştirilir (`tc.export.lateCancelNote`, kaynak yorumu `import.rs`); diğer notlar aynen kalır. İçe aktarma notu arka uç metniyle gösterilir.
- **Hatalı kayıt metni yok durumu:** `failedRecord.raw === ""` ise "Hatalı kaydın metni alınamadı." (§13.5 yeniden tarama iptali); `failedRecord === null` ve PG hatası ise panel yoktur; `rawTruncated` ise "(4 KiB'ta kesildi)". Ham metin `visibleControls`'tan geçer (`font-mono`, `whitespace-pre-wrap`, ≈12 satır kaydırılabilir). Başlık PG `message`'ıdır (değiştirilmeden); `detail`, `hint` ve `summary.hint` ayrı satırlarda, boşlar atlanıp yinelenenler bir kez.
- **Dışa aktarma sonucu:** `success` "N satır, X yazıldı (s)" (`rows` `tr-TR` biçimli, `formatBytes`), "Klasörü göster" (hata `notify` ile sabit ileti), `failed`/`unknown` hata tonu, `cancelled` "İptal edildi; dosya yazılmadı.". `EXPORT_WRITE_MSG` / `EXPORT_TARGET_BUSY_MSG` olduğu gibi gösterilir; Excel'in açık tuttuğu hedef için ayrı metin yoktur (§13.2 takip kararı; smoke'ta gözlenir).
- **Ek:** `formatElapsed` ≥ 10 sn için `Math.round` kullanır (9960 ms → "10 sn").

### 14.6 Hafıza

Oturum içi (`csv-memory.ts`, modül düzeyi `Map`; `localStorage` yok), anahtar `${serverId}/${databaseOid}/${oid}`, tablo başına: içe aktarmada `{ form, skipped }` (eşlemede `null` olan **başlık adları**), dışa aktarmada `{ form, bom }`. Yalnız `success` sonrası yazılır; hafızaya kopya yazılır ve kopya okunur. Dışa aktarmada `bom` kullanıcının ham seçimidir (UTF8 dışında istek `false` gider ve kutu kapalı/işaretsiz görünür, ama hafıza ham değeri korur). Açılışta hatırlanan biçim `DEFAULT_FORM` yerine kullanılır; yeni dosyanın önerisi yine uygulanır. Yol, önizleme, eşleme ve özet hatırlanmaz; uygulama yeniden açılınca hepsi silinir. Diyalog kapanınca denetleyici durumu bırakılır (yol, hücre, hatalı kayıt metni bellekte kalmaz).

### 14.7 Planın gerçekleşen sapmaları

- **Task 1:** kanca ve telafi A aynı commit'te; kanca ayrı ölçülmedi (14.1). Brief'teki `\.reveal(` grep'i `backupReveal` çağrılarını da yakaladığından daraltıldı.
- **Task 2:** testler uygulamadan sonra yazıldı (RED, dosyalar kenara alınarak gösterildi); ortak vaka JSON'u `@types/node` olmadığından `?raw` ile okunur. **`onlyTable` metni (inceleme M1, bilinçli sapma):** `tc.errors.onlyTable` ham `CSV_ONLY_TABLE_MSG` ile aynı anlamı taşır ama metin birebir kopya değildir; kullanıcıya görünen davranış aynıdır.
- **Task 3:** yeni anahtarlar ve `format.*` etiket değerleri brief'ten değişti (`escapeSame` "Tırnakla aynı", `header` "İlk satır başlık"); `CsvPreviewGrid` isteğe bağlı `headerSlot`, `dim`, `busy`, `highlight`, `encoding` props'ları. **Vurgu rengi:** `styles.css`'te hata zemini tokenı olmadığından `bg-danger/10` + `outline outline-1 -outline-offset-1 outline-danger` (`--color-danger`; yeni CSS değişkeni eklenmedi). Öneri yalnız `pickFile`'ın ilk yanıtında uygulanır; geçersiz biçim doğurursa ilk önizleme kabul edilir. `open` iş sürerken yok sayılır.
- **Task 4:** iki ek kapı gerekçesi (14.3); belirsizlik simgesi lucide yerine metin "⚠" (parça / `mapDeps` riskini almamak için); `<select>` seçimi `option selected` ile bağlanır (select `value` atamasının seçeneklerden önce çalışması sorununa karşı; GUI'de elle doğrulanacak); `remapByName` hatırlanan "atla" kararlarını uygulamaz (açık kullanıcı eylemi), `plan_changed` sonrası yeniden kurulum uygular.
- **Task 5:** `liveTexts` girdisine isteğe bağlı `mode` ve `cancelRequested`; iptal istendiyse `not_connected` yeniden denenmez (14.4); `CsvProgress` rol taşımaz, duyuruyu diyaloğun kalıcı `sr-only` `role="status"` / `role="alert"` bölgeleri yapar; `gateKey` 7. parametre `FileStamp`; `start()` bekleyen önizleme ve plan zamanlayıcılarını durdurur.
- **Task 6:** `CsvFormatFields` `headerLabel` yerine `mode` alır; dışa aktarmada `plan_changed` için ayrı metin `tc.export.tableChanged` ("Tablo yapısı değişti; kolon listesi yenilendi."), otomatik yeniden başlatma yok, seçimler adla korunur; dışa aktarmaya "Ayarlara dön" eklendi (biçim, BOM ve kolonlar korunur); `pickSave` hatası sessizce iptal sayılır ve kaydet diyaloğu açıkken diyalog kapatılırsa başlatma yapılmaz; `lucide-solid` ikonu eklenmedi ("Klasörü göster" metin düğmesi).
- **§13.2 "INSERT yetkisiz rol" yolu UI'dan erişilemez (son inceleme I1):** §13.2'deki "33b bunu eşleme alan hatası olarak gösterir" cümlesi gerçekleşen davranışı anlatmaz. Insertable olmayan kolonlar seçicide sunulmadığından istemci hiçbir zaman yetkisiz kolon adı göndermez; `mapping[0]` "Bu kolona yazma yetkiniz yok." yanıtı yalnız UI dışından (doğrudan IPC) üretilebilir. Ön yüz bunun yerine 14.3'teki şeridi ve kapı gerekçesini gösterir; Rust değişmedi.
- **Son inceleme düzeltmeleri:** dışa aktarma kolon onay kutuları `<For>` yerine `<Index>` ile çizilir (I3: `toggleColumn` kolon nesnesini yenilediğinden `For` öğeyi yeniden kurup klavye odağını düşürüyordu; DOM testi yok, smoke klavye maddesinde); kullanılmayan `tc.importTitle` ve `tc.exportTitle` silindi; `file_changed` bilgisi nötr metne çevrildi ve `RunStep` `previewError`'ı gösterir (M4). Task 6'daki "`pickSave` hatası sessizce iptal sayılır" sapması geri alındı (14.4).
- **Metin yeri:** tüm arayüz metni yalnız `strings-csv.ts`'tedir; ana pakette CSV metni yoktur (`index-*.js`'te "Önce tabloyu boşalt", "Eşlenmeyen tablo kolonları", "Hatalı kaydın metni alınamadı." vb. 0 eşleşme; Task 3–6 ölçümleri).

### 14.8 Backlog (Karar 19)

§11 backlog'u aynen geçerlidir; ek olarak 33b'de bilinçli bırakılanlar: önizlemede sanal kaydırma; kolon genişliği ayarı; ızgarada hücre görüntüleyici; açık veri sekmesine içe aktarma sonrası "yeniden yükle" bildirimi; Excel os error 5 için ayrı metin (arka uç kararı; smoke'ta gözlenir); performans ölçümünün otomasyonu (§7 ölçümleri yalnız `tauri build` exe'siyle elle yapılır ve `docs/performance.md`'ye yazılır). Son inceleme turuna park edilen Minor'lar (dışa aktarmada `plan_changed` okuması sürerken açık düğme, başarısız okumada "yenilendi" bildirimi, çift tıkta iki kaydet diyaloğu, `pickSave` hatasının yutulması, kullanılmayan `tc.importTitle` / `tc.exportTitle`) son düzeltme turunda giderildi (14.4, 14.7). Kabul edilerek bırakılanlar: iptal sonrası `not_connected` iletisi ve diyalog atıldıktan sonra geç başarıda Inspector'ın yenilenmemesi (kabul edilebilir); `routeJob`'un `BackupDialogs`'ta iki kez çağrılması, `SearchDialog` props sırası ve iskelet `onOpenChange` (Task 1). Yeniden inceleme sonrası bırakılanlar (kozmetik): tamamen INSERT yetkisiz tabloda şerit ve alt çubuk aynı cümleyi gösterir ve her kolon "yetki yok" listelenir (N3); dosya değişti bildirimi yenileme bittikten sonra da "önizleme yenileniyor" der (N4).
