# pg-tools — Duman Testi (Plan 1–9)

Her sürümden önce elle uygulanır. Ortam: Windows 10/11 veya Server 2019/2022, PostgreSQL 10–18 sunucusu.

## Sunucu yönetimi
- [ ] "Sunucu ekle" → zorunlu alanlar boşken Kaydet hata gösterir, doğru sekmeyi açar
- [ ] "Bağlantıyı test et" doğru parolada sürümü, yanlış parolada Türkçe kimlik doğrulama hatasını gösterir
- [ ] "Parolayı kaydet" ile kaydedilen sunucu bir sonraki açılışta parola sormadan bağlanır
- [ ] Parolası kaydedilmemiş sunucu bağlanırken parola ister; yanlış parola istemi yeniden açar
- [ ] Grup adı verilen sunucular grup altında, diğerleri kökte alfabetik listelenir
- [ ] Bağlı sunucuyu düzenleyip kaydetmek bağlantıyı keser ve alt ağacı kapatır

## Gezinme
- [ ] Server → Databases → Database → Schemas → Schema → Tables → Table → Columns açılır
- [ ] Koleksiyon etiketleri sayı gösterir: "Tables (1.243)"
- [ ] Partition'lar "Tables" listesinde görünmez; partitioned tablo farklı ikonla görünür
- [ ] `datallowconn = false` veritabanı genişletilemez
- [ ] Klavye: ↑ ↓ ← → Enter Home End F5 çalışır
- [ ] 1.000+ tablolu şemada kaydırma akıcıdır

## Inspector
- [ ] Properties: Database, Schema, Table, Column için bölümler doluyor
- [ ] DDL: Database, Schema, Table, Column; tırnaklı adlar (`"Order Items"`) doğru
- [ ] DDL "Kopyala" panoya yazar
- [ ] Sunucu/koleksiyon seçiliyken "DDL yok" mesajı

## Dayanıklılık
- [ ] PostgreSQL servisini yeniden başlat → sonraki işlem hatasız sonuç verir (sessiz yeniden bağlanma)
- [ ] Sunucu tamamen kapalıyken işlem → sunucu düğümünde hata rozeti, uygulamanın geri kalanı çalışır
- [ ] `%APPDATA%\pg-tools\servers.json` bozulduğunda uygulama açılır, durum çubuğunda yedek uyarısı görünür
- [ ] `pg_stat_activity`'de `application_name = pg-tools` ve oturum salt okunur
- [ ] `%LOCALAPPDATA%\pg-tools\logs` altında log var; içinde parola yok

## Görünüm
- [ ] Tema düğmesi sistem/açık/koyu arasında döner; tercih kalıcı
- [ ] Sol panel genişliği sürüklenebilir ve kalıcı

## Plan 3 — Kullanım (elle kontrol listesi)

Her satırda beklenen sonuç `→` ile verilir. Yayın exe'sinin otomatik açılış denetimi
(`scripts/smoke-release.ps1`) için `docs/testing.md`'ye, ölçümler için `docs/performance.md`'ye bakın.

### pgAdmin içe aktarma
- [ ] Araç çubuğu "İçe aktar" → pgAdmin `servers.json` seçilir → önizlemede "N kayıt · N aktarılabilir · N zaten var · N hatalı" özeti ve tablo (Ad, Grup, Host:Port, Kullanıcı, Durum) görünür
- [ ] Aynı dosyayı ikinci kez içe aktar → kayıtlı sunucularla eşleşenler (host + port + kullanıcı + ad) "zaten var" olarak işaretli ve varsayılan olarak seçili değil; aktarımda kopya oluşmaz
- [ ] Host'u ya da kullanıcı adı olmayan / geçersiz portlu kayıt → satır "hatalı" olarak nedeniyle görünür ve seçilemez; diğer kayıtlar aktarılabilir
- [ ] `UseSSHTunnel: 1` olan kayıt → "⚠" uyarı rozeti, uyarılarda "SSH tüneli ayarları yok sayıldı."; kayıt tünelsiz aktarılır
- [ ] "İçe aktar (N)" → "N sunucu içe aktarıldı. Parolalar ilk bağlantıda sorulacak." bildirimi; sunucular gruplarıyla ağaçta görünür, ilk bağlantıda parola istenir
- [ ] İçe aktarma sürerken diyalog Esc / dış tıklama ile kapanmaz

### Filtre (Ctrl+F)
- [ ] Ctrl+F → filtre kutusu odaklanır; metin yalnızca **yüklenmiş** düğümlerde aranır, eşleşmeler ataları ile birlikte görünür
- [ ] Eşleşme yoksa → "Eşleşme yok. Filtre yalnızca yüklenmiş düğümlerde arar."
- [ ] Filtre kutusunda ↓ → odak ağaca geçer; Esc / "Filtreyi temizle" → filtre boşalır, tam ağaç geri gelir
- [ ] 1.000+ tablolu açık şemada filtre yazarken gecikme hissedilmez

### Sağ tık menüsü
- [ ] Sunucu (bağlı değil) → Bağlan, Sunucuyu düzenle…, Sunucuyu sil…, Adı kopyala
- [ ] Sunucu (bağlı) → Yenile, Bağlantıyı kes, Sunucuyu düzenle…, Sunucuyu sil…, Adı kopyala; "Bağlantıyı kes" → alt ağaç kapanır, "Bağlantı kesildi." bildirimi
- [ ] Tablo → Yenile, Adı kopyala, Nitelikli adı kopyala (`şema.tablo`, gerekirse tırnaklı: `app."Order Items"`), DDL'i kopyala (panoda `CREATE TABLE ...`)
- [ ] Kolon → Adı kopyala, Nitelikli adı kopyala (`şema.tablo.kolon`), DDL'i kopyala
- [ ] Fonksiyon → Nitelikli ad imzayla kopyalanır (`şema.ad(argüman tipleri)`); DDL'i kopyala `CREATE OR REPLACE FUNCTION ...` verir
- [ ] Koleksiyon düğümü (ör. "Tables") → yalnızca Yenile ve Adı kopyala
- [ ] Shift+F10 / Menü tuşu → seçili düğümün menüsü açılır; Esc ile kapanır

### Sunucu silme
- [ ] **Bağlıyken** "Sunucuyu sil…" → "Sunucu silinsin mi?" onayı; "Sil" → bağlantı kapanır, düğüm ve kayıtlı parolası silinir, "‘ad’ silindi." bildirimi; PostgreSQL sunucusunda hiçbir şey değişmez
- [ ] Onayda "Vazgeç" → hiçbir şey değişmez, sunucu bağlı kalır

### Hata rozeti, Tekrar dene, NotFound
- [ ] Sunucu kapalıyken genişlet → düğümde hata rozeti; rozetin **üzerine gelince** hata kartı (Türkçe ileti, ayrıntı, "Tekrar dene"); rozete **tıklama** doğrudan yeniden dener ve odak ağaca döner (ok tuşları hemen çalışır)
- [ ] Sunucu yeniden açıldıktan sonra "Tekrar dene" → düğüm yüklenir, rozet kaybolur
- [ ] Başka bir oturumda tabloyu `DROP` et → bu tabloyu yenile/DDL'ini kopyala → "Nesne artık mevcut değil: …" bildirimi görünür, satır hatalı işaretlenir; rozet kartında "Nesne artık mevcut değil." ve "Üst düğümü yenile"; üst düğüm yenilenince tablo listeden çıkar. ("Bu öğe artık yok." yalnızca menü açıkken düğüm ağaçtan kalktıysa görünür.)
- [ ] Rozet düğmesi odaklıyken ok tuşları/Enter ağaç gezintisini tetiklemez

### Sistem nesneleri anahtarı
- [ ] Varsayılan kapalı → `pg_catalog`, `information_schema`, `pg_toast*` / `pg_temp_*` şemaları ve `pg_*` roller görünmez
- [ ] Araç çubuğundan açılır → bağlı sunucuların ağacı yenilenir ve sistem nesneleri görünür; tercih yeniden açılışta korunur

### Durum çubuğu
- [ ] Hiçbir şey seçili değilken → "Hazır"
- [ ] Bağlı sunucunun altındaki bir düğüm seçiliyken → "sunucu · PostgreSQL <sürüm> · <veritabanı> · bağlı" (veritabanı yalnızca veritabanı düğümü ve altında)
- [ ] Bağlı olmayan sunucu seçiliyken → "sunucu · bağlı değil"

## Query Tool (Plan 6)

Ön koşul: atılabilir bir PostgreSQL (ör. `docker run … postgres:18`; kapsayıcıyı işiniz bitince `docker rm -f -v` ile silin) ve
bir test sunucusu. Gerçek sunucu kaydınıza dokunmamak için `%APPDATA%`/`%LOCALAPPDATA%` dizinlerini geçici bir yere
yönlendirerek başlatın (`scripts/measure.ps1` aynı yöntemi kullanır). Her maddenin sonundaki not, o maddenin hangi
çalıştırmada doğrulandığını gösterir: **[T8]** = Task 8 elle duman testi (`tauri dev`, WebView2 uzak hata ayıklama/CDP ile
betikle sürüldü, yerel Windows diyalogları UIAutomation + SendKeys ile), **[T9]** = Task 9 yayın exe'si CDP çalıştırması,
**[—]** = henüz elle çalıştırılmadı (birim/DB testleriyle kapsanır; sürüm öncesi işaretlenmeli).

### Açılış ve bağlam
- [ ] Ağaçta sunucu/veritabanı/şema/tablo sağ tık → "Query Tool'da aç" (ya da ağaçta Ctrl+Alt+Q) → o veritabanına bağlı yeni sekme açılır; tabloda başlangıç metni `SELECT * FROM şema.tablo LIMIT 100;`; sekme başlığı `<sunucu>/<db> #n`. **[T8]**
- [ ] Araç çubuğunda "Yeni sorgu" → seçili düğümün veritabanında (yoksa sunucuda) boş sekme; ilk açılış (CodeMirror dahil) < 500 ms. **[T9]** (38–47 ms, bkz. `docs/performance.md`)
- [ ] Etiketsiz sunucuda ilk açılışta ortam istemi (Üretim / Test / Geliştirme + Atla): "Üretim" kilit kutusunu işaretli getirir; "Atla" seçimi hatırlanır; X ile kapatma sekmeyi açmaz. **[T8]** (Üretim/Test; "Atla" ve hatırlanması **[—]**)
- [ ] Parolası kaydedilmemiş sunucuda ilk çalıştırma parola ister, sonra çalışır; tabloyu içeren ağaç etiket kaydından sonra daralmaz. **[T8]**
- [ ] Sunucu düzenle → parolayı yeniden yaz → kaydet: o sunucuda açık transaction'lı sekme varsa toplu diyalog (Tümünü kaydet / Tümünü at / Vazgeç) çıkar; kayıttan sonra sekmeler "Oturum kapandı" + "Yeniden bağlan" gösterir. **[—]** (birim testli: `saveClosesSessions(prev, next, typed)`)

### Renkli üretim etiketi ve kilit
- [ ] "Üretim"/"prod" etiketli sunucunun sekmesinde sunucu rengi (renk yoksa kırmızı) 3 px üst çizgi + etiket rozeti + kilit simgesi; varsayılan mod Manuel. **[T8]** (çizgi/rozet/Manuel görüldü)
- [ ] Kilitli sunucuda `INSERT/UPDATE/DDL` → çalışmaz, Mesajlar'da ifade başına neden; `set_config(` ve `U&"…"` de reddedilir; kilit ve etiket değişimi açık transaction'ı olan sekmeler için uyarı verir, sonra sekme "Oturum kapandı" + "Yeniden bağlan" olur. **[T8]** (etiket/kilit değişimi + yeniden bağlanma; `locked` notları **[—]**)
- [ ] Üretim sunucusunda yazan ifade onay diyaloğu "Üretim sunucusu — …" bandı gösterir; `DO`/`CALL` de onay ister. **[T8]** (yazma onayı; `DO`/`CALL` **[—]**)

### Tehlikeli ifade onayı
- [ ] `UPDATE t SET v=1` (WHERE'siz) / `DELETE FROM t` / `DROP` / `TRUNCATE` → onay diyaloğu, odak "Vazgeç"te; Vazgeç hiçbir şey çalıştırmaz, onay sonrası çalışır. **[T8]**

### Transaction
- [ ] Manuel moda geç → `INSERT` sonrası "açık transaction" rozeti + süre sayacı; Commit → satır kalıcı, Rollback → satır yok. **[T8]**
- [ ] Hatalı ifade sonrası "Transaction hatalı — yalnızca Rollback" rozeti; Commit etkin değil. **[T8]**
- [ ] Manuel modda `VACUUM` → hata 25001 + "autocommit moduna geçin" ipucu (Mesajlar). **[T8]**
- [ ] Açık transaction'lı sekmeyi kapat → Kaydet / At / Vazgeç; Vazgeç sekmeyi korur. **[T8]**
- [ ] Açık transaction varken pencereyi kapat → tek diyalog (Tümünü kaydet / Tümünü at / Vazgeç); Vazgeç uygulamayı açık bırakır; "Tümünü at" kapatır ve yeniden açılışta değişiklik geri alınmıştır; hatalı sekmeler için "Tümünü kaydet" yoktur. **[T8]**
- [ ] Sunucu sil / bağlantıyı kes menüsünde açık transaction varsa aynı toplu diyalog. **[T8]** (silme; bağlantıyı kes menüsü **[—]**, birim testli)

### İptal
- [ ] `select pg_sleep(30)` → İptal → ~100 ms içinde "İptal edildi"; PostgreSQL'de aktif sorgu kalmaz. **[T8]**
- [ ] İptal ilk basışta etkisiz kalırsa (ifade ortası, çok kısa pencere) **tekrar basılabilir**; düğme çalışırken etkin kalır. **[—]** (iptal her basışta yeniden gönderilir — arka uç testli)
- [ ] Meşgul sekmeyi kapatma (sorgu sürerken) → bilgi bildirimi, sekme birkaç yüz ms içinde kapanır, PostgreSQL'de yetim sorgu yok. **[T8]**

### CSV dışa aktarma
- [ ] Tek bir SELECT sonucu → "CSV'ye aktar" → Windows kaydet diyaloğu; dosya BOM + başlık + satırlar. **[T8]**
- [ ] Aynı dosya adına ikinci dışa aktarma → Windows "Farklı Kaydetmeyi Onayla — … zaten var" istemi; Evet dosyayı yeniden yazar. **[T8]**
- [ ] Kaydet diyaloğunu iptal et → dışa aktarma başlamaz, hata bildirimi yok. **[—]**
- [ ] Dışa aktarma sürerken Çalıştır/F5 tetikleyicileri devre dışı. **[T8]**
- [ ] Hedef Excel'de açıkken yazma → hata tüm dışa aktarma bittikten sonra görünür (bilinen sınır). **[—]**

### Emoji içeren betikte seçim çalıştırma ve hata işareti
- [ ] `select '😀' as e; select nope_kolon;` betiğinde ikinci ifadeyi seçip Ctrl+Enter → yalnızca seçim çalışır (emojiden sonra kayma yok); hata işareti `nope_kolon` üstünde (dalgalı alt çizgi). **[—]** (UTF-16 ↔ Unicode scalar dönüşümü `offsets.test.ts`/`history-model.test.ts` ile; hata işareti emojisiz betikle **[T8]**)
- [ ] Ctrl+Enter imleçteki ifadeyi, F5 / "Tümünü çalıştır" tüm betiği çalıştırır; sayfa yenilenmez (Ctrl+R / Ctrl+Shift+R da engellenir). **[T8]** (F5/Ctrl+Enter; Ctrl+R **[—]**)

### İlk satır gecikmesi
- [ ] Basit sorguda (LAN, < 1.000 satır, oturum açık) Ctrl+Enter'den ilk satırın görünmesine kadar < 150 ms (spec §1.3). **[—]** (Plan 6 ölçümü 10.000 satır + `qt_open` dahil, ±100 ms çözünürlük: hedefi doğrulamaz; bkz. `docs/performance.md`)

### Büyük sonuç ve kaydırma
- [ ] `generate_series(1,100000)` — ilk 10.000 satır gelir; "Daha fazla yükle (1.000)" ile 50.000 satıra kadar yüklenir; kaydırma akıcı, DOM'daki `gridcell` sayısı < 2.000 (ölçülen 69–99, toplam DOM düğümü 323). **[T8]** (10.000 satır **[T9]**: 92–96 hücre)
- [ ] Izgarada Ctrl+C başka yerde eski DOM seçimi varken hücre değerini kopyalar. **[T8]**

### Taslaklar
- [ ] Sekmelerde metin yazıp (5 sn bekleyerek ya da hemen uygulamayı kapatarak) çık → yeniden açılışta sekmeler metin, mod ve zaman aşımıyla gelir ("Bağlı değil — ilk çalıştırmada bağlanır"); CodeMirror sekme seçilene kadar yüklenmez. **[T8]**
- [ ] Sunucusu silinmiş sekme salt okunur "Sunucu kaydı yok" taslağıdır; kapatınca silinir. **[T8]**

### Geçmiş
- [ ] Geçmiş bölmesi son çalıştırmaları (başarısızlar işaretli) gösterir; girdiye tıklamak metni imlece ekler. **[T8]**
- [ ] Geçmişte arama kutusu girdileri süzer; Geçmiş ayarlarında kaydı kapatma/temizleme çalışır; hassas ifadeler (parola içerenler) kaydedilmez. **[—]**

### session_reset
- [ ] Manuel moda geç, `set search_path = pg_catalog;` çalıştır; sunucuyu yeniden başlat (`docker restart`) → sonraki çalıştırma "oturum sıfırlandı" ipucu verir ve ifade çalışmaz; yeniden çalıştırınca yeni bağlantıda çalışır; açık transaction kaybolduysa ayrı "bağlantı koptu; geri alındı" hatası. **[—]** (PG yeniden başlatma gerektirir; arka uç `session.rs` testli)

## Editör zekâsı (Plan 7)

Ön koşul: Query Tool bölümündeki gibi atılabilir bir PostgreSQL ve yalıtılmış `%APPDATA%`/`%LOCALAPPDATA%`. Sınama
şeması: `create schema app; create table app.orders(id int primary key, customer text, total numeric); create table
app.customers(id int primary key, name text, email text);`. Doğrulama notları: **[T5]** = Task 5 (`tauri dev` +
WebView2 CDP, PG 18.6), **[T7]** = Task 6 / Plan 7 sonu doğrulaması ve son düzeltme dalgası (yayın exe'si `bun run tauri build --no-bundle`, CDP; sayılar
`docs/performance.md`), **[—]** = elle çalıştırılmadı (birim/DB testleriyle kapsanır; sürüm öncesi işaretlenmeli).

### Alias çözümlemeli tamamlama
- [ ] `select o. from app.orders o` ile imleç `o.`'dan sonra → `id`, `customer`, `total` (tür bilgisiyle). **[T5] [T7]**
- [ ] `with x as (select id, total+1 as tt from app.orders) select x. from x` → `id`, `tt` (CTE gövdesi sunucuda Parse edilir). **[T7]**
- [ ] `select s. from (select id, customer || 'a' as cc from app.orders) s` → `id`, `cc` (alt sorgu). **[T7]**
- [ ] CTE'de açık kolon listesi (`with x(a,b) as (…)`), `join` ile birden çok alias, `update t a … from`, `insert … returning`
  ve `from generate_series(1,3) g` alias'ı. **[—]** (birim testli: `scope.rs`, `tests/complete.rs`)
- [ ] `FROM`'dan önce yazılan `select ` sonrası kapsamdaki ilişkilerin kolonları `alias.kolon` önerilir (en çok 500). **[—]**
- [ ] Alias tamamlaması oturum meşgulken (sorgu sürerken) hiçbir şey göstermez, hata vermez. **[—]**
- [ ] Gecikme (`.` tuşundan öneri listesine): sıcak 54–69 ms, soğuk 56–70 ms (`.` sonrası debounce yok, CodeMirror 50 ms);
  kısmi adda (`o.c`) ~210 ms (150 ms debounce korunur); arka uç yanıtı 1–4 ms. **[T7]** (bkz. performans notu)

### Hata ve bilgi işaretleri (yazarken denetim)
- [ ] `select * from no_such_table;` yazıp ~0,6 sn bekleyince `no_such_table` altı dalgalı kırmızı, gutter'da kırmızı nokta,
  üzerine gelince "Hata: … (42P01)" ipucu; ifade çalışmaz (hiçbir şey çalıştırılmaz, yalnızca Parse). **[T5] [T7]**
  (denetim gecikmesi 613–628 ms)
- [ ] Betikte önceki bir `create table t_new …;` varken `select a from t_new;` → `t_new` **gri noktalı** (bilgi), kırmızı değil;
  tablo oluşmaz. **[T5]**
- [ ] Metni düzenleyince ilgili işaretler hemen kalkar, durup bekleyince yeniden gelir; hızlı yazarken eski sonuç uygulanmaz. **[T5]**
- [ ] Emojili betikte (`select '😀'; select nope_kolon;`) işaret `nope_kolon` üstünde. **[—]** (UTF-16 eşleme `check-model.test.ts`'te)
- [ ] Salt okunur kilitli / üretim etiketli sunucuda da çalışır (yalnızca Parse). **[—]**
- [ ] Bağlı olmayan ya da uyuyan oturumda işaret yok, hata yok. **[—]**

### Açık transaction güvenliği
- [ ] Manuel modda `insert …` ile transaction aç; denetim sürerken: transaction `idle in transaction` kalır, `orders` üzerinde
  yalnız `RowExclusiveLock` (Parse'ın kilitleri bırakılmış), aynı transaction'da `count(*)` satırı görür, Rollback sonrası satır yok. **[T5]**
- [ ] `select 1/0` ile transaction `Failed` olunca denetim istek atmaz, işaret yok; Rollback sonrası yeniden denetler. **[T5]**
- [ ] Başka oturum tabloyu ACCESS EXCLUSIVE kilitliyken denetim ~200 ms'de (lock_timeout) sessizce vazgeçer, sunucuda yetim bekleme yok. **[T5]**

### Çalıştırma denetimden önce gelir (BUSY değil)
- [ ] Denetim uçuştayken Ctrl+Enter: denetim kesilir (46 ms), çalıştırma `busy` toast'u vermeden başlar ve biter; denetim sonucu uygulanmaz. **[T5]**
- [ ] Aynı şeyi `more`/Commit/Rollback/seçenek değişikliği/CSV için dene (kullanıcı işlemleri en çok 3 sn bekler). **[—]** (arka uç testli)

### Biçimlendirme (Ctrl+Shift+F)
- [ ] Seçim yokken tüm metin biçimlenir (BÜYÜK anahtar kelime, ana yan tümceler yeni satırda); imleç en yakın belirtecin önünde kalır; **tek Ctrl+Z** özgün metne döner. **[T5] [T7]**
- [ ] Seçim varken yalnızca seçim biçimlenir, seçimin baş/son boşlukları korunur. **[T5]** (boşluk korunması `format-edit.test.ts`)
- [ ] Seçim bir dize/yorum/dolar gövdesi/tırnaklı ad içinde ya da belirteç ortasında başlıyor/bitiyorsa çevreleyen ifadeye
  genişletilir; dize içeriği değişmez (`insert … values ('select  a  from b')` içindeki metni seçip Ctrl+Shift+F). **[T7]**
  (`format-edit.test.ts` `safeFormatSelection`)
- [ ] 10.000 satırlık betikte tuştan belgenin değişmesine ~170 ms; arayüz donmaz (en uzun kare 38 ms). **[T7]**
- [ ] Dize, dolar tırnaklı gövde, yorum, çift tırnaklı ad ve operatörler değişmez. **[—]** (`tests/format.rs`, fuzz)
- [ ] Biçimlendirme başarısız olursa (belirteç eşitliği/eşkuvvetlilik bozulur, 5 MB üstü) "biçimlendirilemedi" toast'u çıkar ve metin değişmez. **[—]** (kod yolu basit; biçimlendiriciyi bozacak girdi bulunamadı)

### Ayarlar ve sekme düğmesi
- [ ] Ayarlar → Editör: "Yazarken hata denetimi" kapatınca işaretler kalkar, istek gitmez; kalıcıdır (`settings.json` `checkEnabled`). **[T5]**
- [ ] Biçim seçenekleri (harf büyüklüğü / girinti 2–4 / virgül konumu / satır uzunluğu) hemen uygulanır ve `settings.json`'a yazılır; geçersiz
  değerli `format` yüklemede yalnızca biçim varsayılanına döner. **[T5]** (kalıcılık); geçersiz dosya yüklemesi **[—]** (birim testli)
- [ ] Sekme bağlam şeridindeki geçici düğme yalnız o sekmeyi kapatır/açar; kapatınca işaretler kalkar, düzenlemede istek gitmez; açınca bir istek gider. **[T5]**
- [ ] Plan 6 dönemi `settings.json` (`{"historyEnabled":false}`) yeni sürümde açılır, varsayılanlar gelir. **[—]** (birim testli)

### Kapanan iş
- [x] Tamamlama gecikmesi (Plan 7 son düzeltme dalgası): `.` sonrası debounce kaldırıldı, CodeMirror `activateOnTypingDelay` 50 ms;
  tuştan öneriye ~270 ms → 54–70 ms (sıcak/soğuk); spec §1.2 sıcak hedefi (< 150 ms) karşılanır (`docs/performance.md`).

## Dashboard (Plan 8–9)

Ön koşul: Query Tool bölümündeki gibi atılabilir bir PostgreSQL ve geçici `%APPDATA%`/`%LOCALAPPDATA%`. Aşağıdaki maddelerin
hepsi **[—]** = elle çalıştırılmadı (ajanlar GUI'yi denemez; birim testleri yalnızca modelleri/denetleyiciyi kapsar). Sürüm öncesi
kullanıcı işaretlemeli. Dashboard bağlantıları sunucuda `application_name = 'pg-tools dash'` ile görünür; doğrulamalarda şu sorgu kullanılır:
`select pid, state, query_start, state_change from pg_stat_activity where application_name = 'pg-tools dash';`

### Açılış, sekme ve görünüm
- [ ] Ağaçta sunucu düğümü sağ tık → "Dashboard'u aç": yeni sekme `Dashboard · <sunucu>` açılır; veritabanı düğümünden açılınca `Dashboard · <sunucu>/<db>`. Aynı sunucu/veritabanı için ikinci kez açmak mevcut sekmeye geçer (çoğaltmaz). **[—]**
- [ ] Sekme rengi sunucu rengini, etiketi (Üretim/Test/Geliştirme) ve kilit simgesini sorgu sekmeleriyle aynı biçimde gösterir; sunucu rengi/etiketi bağlam şeridinde okunur. **[—]**
- [ ] İlk açılışta (tembel parça yüklenirken) sekme gövdesi "Yükleniyor…" gösterir; titreme/boş kare, yerleşim sıçraması yok; ikinci açılışta anında açılır. **[—]**
- [ ] Bölüm sekmeleri (Genel / Oturumlar / Kilitler / Yapılandırma / Sorgu istatistikleri): ok tuşlarıyla gezilir; seçili bölüm vurgulu. `pg_stat_statements` yokken "Sorgu istatistikleri" sekmesi soluk (muted) görünür ama hem açık hem koyu temada okunur (kontrast yeterli) ve tıklanabilir. **[—]**
- [ ] Açık ve koyu temada tüm bölümler okunur; kalın yan çizgi vurgusu yok, rozetler kullanılır. **[—]**
- [ ] Dashboard açıkken temayı değiştir (araç çubuğundaki Tema düğmesi): grafik renkleri (seri çizgileri, ızgara, eksen yazıları) bir sonraki çizimde yeni temaya göre okunur; sayfa yenilemeye gerek kalmaz, yeni renkler eski temanın izini taşımaz. **[—]**

### Genel (grafikler)
- [ ] 5 grafik (Oturumlar, İşlem/sn, Satır girişi/sn, Satır çıkışı/sn, Blok G/Ç/sn) 2 sn'de bir sağa doğru akar; ilk örnek yalnızca taban çizgisidir (oranlı grafiklerde ilk birkaç saniye "Veri bekleniyor"). **[—]**
- [ ] Duraklat → grafikler ve sayılar durur, durum "Duraklatıldı"; sunucuda dashboard bağlantısının `query_start` değeri ilerlemez. Sürdür → hemen bir yenileme, durum "Canlı". **[—]**
- [ ] Aralık seçici 1/2/5/10/30 sn: değişince tek zamanlayıcı kalır (`query_start` farkları yeni aralığa yakın; çift sıklık yok). **[—]**
- [ ] Grafik üzerinde fare: ipucu (tooltip) imleçle birlikte gezer, grafiğin sağ/alt kenarında taşmaz (kenara yaslanıp içeride kalır), serilerin değerleri ve zaman doğru; fare çıkınca kaybolur. **[—]**
- [ ] `pg_stat_reset()` (veya sunucu yeniden bağlanması) sonrası oran grafiklerinde negatif değer çıkmaz; çizgide boşluk olur. Bilgisayarı uyutup uyandırınca (aralığın 5 katından uzun ara) çizgide boşluk olur. **[—]** (mantık `chart-model.test.ts`)
- [ ] Özet kartları: sürüm, çalışma süresi, bağlantı sayısı `n / max_connections`, yüksek kullanımda "Yüksek kullanım" rozeti, en eski açık transaction yaşı ("Yok" yoksa); oturum dağılımı (Etkin / Boşta / Boşta (tx) / Diğer). **[—]**
- [ ] 300 örnekten fazlası belleği büyütmez (uzun süre açık bırakınca sekme belleği sabit kalır). **[—]**

### Arka plan ve istek durdurma
- [ ] Dashboard sekmesi arka plandayken (başka sekme/Query Tool seçili) sunucuda dashboard bağlantısının `query_start` değeri ilerlemez, `state` değişmez; sekmeye dönünce hemen bir yenileme olur ve akış sürer. **[—]**
- [ ] Pencere simge durumuna küçültülünce ya da gizlenince (`document.visibilityState = hidden`) aynı şekilde sıfır istek; geri getirince hemen bir yenileme. **[—]**
- [ ] Dashboard sekmesini kapatınca `application_name = 'pg-tools dash'` bağlantısı kısa sürede sunucudan düşer (satır sayısı 0). **[—]**
- [ ] F5 (ve araç çubuğundaki "Yenile (F5)") dashboard açıkken yalnızca verileri yeniler, sayfayı yeniden yüklemez (sekmeler, seçim, süzgeçler yerinde kalır). **[—]**

### Oturumlar
- [ ] Yerleşim: tablo gövdesi kalan yüksekliği doldurur (`h-full`), sayfa kaydırma çubuğu çıkmaz; tablo kendi içinde kaydırılır; üstteki süzgeç satırı sabit kalır. Ayrıntı paneli (Sorgu) açılınca tablo en çok kendi yüzde sınırına (`max-h`) kadar küçülür, panel taşmaz, ikisi de okunur; pencereyi küçültünce/büyütünce bozulmaz. **[—]**
- [ ] Süzgeçler: arama kutusu (pid, sorgu, kullanıcı, uygulama), "Yalnızca etkin", durum seçimi, "Boşta-tx ≥" eşiği, veritabanı seçici birleşik çalışır; sayaç "x / y oturum"; hiçbiri uymazsa "Süzgece uyan oturum yok." **[—]**
- [ ] Yukarı/Aşağı satır seçer, Enter ayrıntıyı açar; satır seçili kalır ve 5 sn'lik yenilemede seçim kaybolmaz; "Kopyala" sorgu metnini panoya alır ("Sorgu panoya kopyalandı."). **[—]**
- [ ] Başka bir uygulama (ör. `psql`) kendi sorgusunu uzun süre çalıştırırken (`select pg_sleep(60)`) satır görünür, "Sorgu süresi" ilerler; bitince durum değişir. **[—]**
- [ ] Yetkisiz rol (`pg_read_all_stats` üyesi olmayan, süper kullanıcı olmayan) ile bağlanınca başkalarının satırlarında sorgu sütunu soluk italik "yetki yok" gösterir; ayrıntıda "Yetki yok: başka bir rolün sorgusu görüntülenemez"; Genel'de "Bazı oturumlar görünmüyor (yetki)." notu çıkar. **[—]**
- [ ] 5000'den fazla oturumda "İlk 5000 oturum gösteriliyor; liste kesildi." **[—]** (büyük kurulum gerektirir)

### İptal ve sonlandırma
- [ ] Kendi dashboard bağlantısının satırında (`isSelf`) İptal/Sonlandır düğmeleri kapalıdır; ipucu "Bu dashboard'un kendi bağlantısı; durdurulamaz." **[—]**
- [ ] Çalışan başka oturumda `select pg_sleep(300)` iken "İptal" → diyalog o anki canlı satırı gösterir (pid, kullanıcı, uygulama, durum, sorgu), odak **Vazgeç**'te başlar; Enter yıkıcı eylemi onaylamaz; Delete tuşu satırda iptal isteği diyaloğunu açar. Onaylayınca "İptal isteği gönderildi." ve diğer oturum `canceling statement` hatası alır; oturum bağlı kalır. **[—]**
- [ ] "Sonlandır" → "Oturum kapanır; bağlı istemci hata alır." uyarısı; onaylayınca oturum `pg_stat_activity`'den kaybolur, istemci bağlantı hatası alır. **[—]**
- [ ] Açık transaction'lı (`idle in transaction`) oturum için ek uyarı "Açık transaction geri alınacak." **[—]**
- [ ] pg-tools'un kendi sorgu sekmesi (`application = pg-tools query`) satırı için "Bu, pg-tools'un kendi sorgu sekmesi." uyarısı; sonlandırınca o sorgu sekmesi "Oturum kapandı" gösterir. **[—]**
- [ ] Diyalog açıkken hedef oturum kapanırsa onayda "Oturum artık yok." çıkar ve işlem yapılmaz; pid başka kullanıcı/uygulamaya geçtiyse "Bu pid artık başka bir oturuma ait; işlem yapılmadı." **[—]** (zor tetiklenir; `signal-model.test.ts`)
- [ ] Çift tıklama çift sinyal göndermez (onay düğmesi tıklamadan sonra kapanır/kilitlenir; sunucu günlüğünde tek sinyal). **[—]**
- [ ] Yetkisiz rolle başka bir rolün oturumunu iptal etmeyi dene: hata iletisi PostgreSQL'in kendi ayrıntısını (yetki hatası, kod `42501`) gösteren Türkçe "Bu oturumu durdurma yetkiniz yok…" metnidir; ham İngilizce hata değil, ama sunucu ayrıntısı metnin yanında okunur. **[—]**
- [ ] Diyalog kapanınca (Vazgeç / Esc / onay) odak diyaloğu açan satıra/düğmeye döner; klavyeyle gezme kesintisiz sürer. **[—]**

### Kilitler
- [ ] Yerleşim: Engelleme ağacı üstte, Kilitler tablosu altta; ikisi de kendi yüksekliğini yüzde sınırlarıyla paylaşır (biri diğerini dışarı itmez), uzun listede her biri kendi içinde kaydırılır. **[—]**
- [ ] İki oturumla zincir: oturum A `begin; lock table t;` açık bırakır, B `select * from t;` (bekler), C de aynısını. Ağaçta kök "Engelleyen" = A, altında B ve C ("2 bekleyen" gibi), bekleme süreleri ("… bekliyor") ilerler; A `commit` edince ağaç "Engellenen oturum yok" olur. **[—]**
- [ ] Zincir A → B → C (B de bir şeyi tutup C'yi bloke eder) iç içe doğru gösterilir; döngü varsa "döngü" rozeti çıkar ve arayüz donmaz. **[—]** (`lock-tree.test.ts`; gerçek döngü deadlock detector'ı yüzünden zor)
- [ ] Hazır transaction ile engelleme (`max_prepared_transactions > 0` ve yeniden başlatma gerekir): `begin; lock table t; prepare transaction 'x';` sonra başka oturum `select * from t;`. Ağaçta engelleyen "Hazır transaction" (eylemsiz; "Hazırlanmış (prepared) transaction kilit tutuyor; buradan durdurulamaz.") görünür; `rollback prepared 'x'` ile temizlenir. **[—]**
- [ ] Kilit tablosunda bekleyen satırlarda "Verildi: Hayır" ve "Kilit bekleniyor" ipucu; tablo klavyeyle gezilir. **[—]**
- [ ] Ağaç ve tablo satırlarında bekleyen/engelleyen oturum listede yoksa "Oturum listede yok" yazar. **[—]**

### Yapılandırma ve hazır transaction'lar
- [ ] Yapılandırma: arama (ad, kategori, açıklama) çalışır; "Yalnızca değiştirilmiş" varsayılan dışı ayarları (kaynak ≠ default) gösterir; "Yeniden başlatma bekliyor" yalnızca `pending_restart` ayarlarını gösterir (ör. `max_connections`'ı `ALTER SYSTEM` + `pg_reload_conf()` ile değiştirip sonra süzgeci aç; satırda "yeniden başlatma bekliyor" rozeti). **[—]**
- [ ] Ayarlar otomatik yenilenmez; "Yenile" düğmesi yeniden yükler. **[—]**
- [ ] Uzun değerler (`search_path`, `shared_preload_libraries`, uzun dizinler) hücrede kesilir (üç nokta), satır yüksekliği büyümez, tam değer ipucu/ayrıntıda okunur; sütun taşması yatay kaydırma çubuğu yaratmaz. **[—]**
- [ ] Hazır transaction'lar tablosu (Yapılandırma altında): `max_prepared_transactions` 0 ise "Hazır transaction yok"; bir tane `prepare transaction` ile oluşturulunca gid, transaction, sahip, veritabanı, yaş görünür; 1 saatten eskiyse "uzun süredir açık" rozeti; "yalnızca bilgi" notu, sonlandırma düğmesi yok. **[—]**

### Sorgu istatistikleri (`pg_stat_statements`)
- [ ] `shared_preload_libraries = 'pg_stat_statements'` + `create extension pg_stat_statements` yapılmış veritabanında liste gelir: sıralama (Toplam süre / Ortalama / Çağrı) değişince sıra değişir; ayrıntıda tam sorgu, "Kopyala" çalışır; isabet oranı (Hit/Read) mantıklı. **[—]**
- [ ] Eklenti yokken (ya da yalnızca yüklenmemişken): bölümde "pg_stat_statements kullanılamıyor" durumu, hata iletisi/çökme yok; diğer bölümler çalışmaya devam eder; `pg_stat_statements_reset()` sonrası "Henüz kayıtlı sorgu istatistiği yok." **[—]**
- [ ] `shared_preload_libraries`'de olup `create extension` yapılmamış durumda da aynı "kullanılamıyor" durumu (eklenti yok ile ayırt edilmeyebilir, kabul). **[—]**

### Bağlantı yaşam döngüsü
- [ ] Dashboard açıkken ağaçta sunucuyu "Bağlantıyı kes": dashboard "Bağlantı kesildi" durumuna geçer ("Dashboard oturumu kapandı; yenileme durdu."), istekler durur (sunucuda `pg-tools dash` bağlantısı yok), **Yeniden aç** yeniden bağlanır ve "Canlı" olur; grafik geçmişi temizlenmiş başlar. **[—]**
- [ ] Sunucu tarafında bağlantıyı düşür (`select pg_terminate_backend(pid)` ile `pg-tools dash` bağlantısını): "Bağlantı kesildi" + **Yeniden aç** çıkar, ham `not_found` hatası görünmez. **[—]**
- [ ] Dashboard açıkken sunucuyu sil: "Sunucu silindi" ("Bu sunucunun kaydı silindi; dashboard yeniden açılamaz."), **Yeniden aç** yok/etkisiz, sekme kapatılabilir; sunucuda dashboard bağlantısı kalmaz. **[—]**
- [ ] Dashboard açıkken sunucuyu düzenleyip salt okunur kilidini ya da üretim etiketini değiştir (kaydet): dashboard "Bağlantı kesildi" durumuna geçer, **Yeniden aç** çalışır; her yeniden açmadan sonra `select count(*) from pg_stat_activity where application_name = 'pg-tools dash'` dashboard sekmesi sayısı kadar (sekme başına 1) kalır; fazladan/yetim bağlantı birikmez. **[—]**
- [ ] Aynı sunucuda iki dashboard sekmesi (sunucu + veritabanı) açıkken biri kapanınca diğeri etkilenmez. **[—]**
- [ ] İki dashboard sekmesini art arda aç (ör. iki farklı sunucu ya da sunucu + veritabanı) → ikinci sekme de yüklenir ve "Canlı" olur ("Yükleniyor…"da kalmaz). **[—]**
- [ ] Uygulama açıkken F5/Ctrl+R sayfayı yeniden yüklemez (Plan 6 ile aynı davranış); kapatma penceresi dashboard bağlantılarını temizler (uygulamayı kapattıktan sonra sunucuda `pg-tools dash` bağlantısı kalmaz). **[—]**

## Nesne diyalogları (Plan 11)

Ön koşul: bağlı bir sunucu ve veritabanı; designer sekmesi Explorer menüsünden açılır (Task 4). Aşağıdaki kutucuklar GUI üzerinden elle uygulanmadı; sürüm öncesi işaretlenmelidir.

### Sekme kabuğu
- [ ] Designer sekmesi sorgu ve dashboard sekmelerinden sonra çizilir (kalem-cetvel simgesi); sunucu renk çizgisi, üretim rozeti ve kilit simgesi sorgu sekmesindekiyle aynıdır. **[—]**
- [ ] Formda değişiklik yapılınca sekmede nokta görünür (ekran okuyucu "kaydedilmemiş değişiklikler" okur); bağlantı kesilince/sunucu silinince başlık soluklaşır ("gone"da üstü çizili). **[—]**
- [ ] Kirli designer sekmesini kapat (×, orta tık, Delete): "Kaydedilmemiş değişiklikler atılsın mı?" diyaloğu, odak **Vazgeç**'te, Enter sekmeyi kapatmaz; "Değişiklikleri at ve kapat" kapatır. Temiz sekme onaysız kapanır. **[—]**
- [ ] Designer etkinken F5 sayfayı yeniden yüklemez, sorgu çalıştırmaz, önizlemeyi hemen yeniler; Ctrl+R/Ctrl+Shift+R sayfayı yeniden yüklemez. Ctrl+F davranışı değişmez. **[—]**
- [ ] Designer etkinken sorgu paneli ve "Nesne" paneli görünmez/tıklanamaz; designer'dan sorgu sekmesine geçince editör/ızgara kaydırma konumu korunur, designer'a dönünce form ve önizleme olduğu gibi durur. **[—]**
- [ ] **Bilinçli karar:** pencere kapatılırken kirli designer sekmeleri için uyarı **gösterilmez** (açık transaction toplu onayına eklenmez); kaydedilmemiş taslaklar kaybolur, uçuştaki uygulama arka uçta iptal edilir. Kapatma sonrası sunucuda `pg-tools` DDL oturumu kalmadığını doğrula. **[—]**

### Önizleme ve uygulama çubuğu
- [ ] Önizleme salt okunur; metin yalnızca arka ucun ifadeleri (`;` ile, aralarında boş satır). İfade listesinde sıra, risk rozeti (Güvenli / Yıkıcı / Veri kaybı olabilir), "transaction dışı" rozeti ve not görünür; uyarılar şeridi okunur. **[—]**
- [ ] Boş durumlar: hatalı form → "Formu tamamlayın"; değişiklik yok → "Değişiklik yok"; ilk önizleme beklerken → "Önizleme hazırlanıyor…"; yazarken eski önizleme soluk kalır ("Yenileniyor…"), titreme yok. **[—]**
- [ ] **Kopyala** betiği panoya koyar ("SQL panoya kopyalandı."); pano hatasında hata bildirimi. **[—]**
- [ ] Yıkıcı planda "Etkisini anladım" işaretlenmeden **Uygula** kapalı; Uygula kırmızıdır. Üretim etiketli sunucuda veri kaybı planında ayrıca "Onaylamak için sunucu adını yazın: <ad>" alanı (büyük/küçük harf duyarlı); ad alanında Enter gönderim yapmaz. **[—]**
- [ ] Uygulama sürerken Uygula "Uygulanıyor…" ve kapalı, **İptal** görünür ve uçuştaki uygulamayı iptal eder; çift tık ikinci istek üretmez. **[—]**
- [ ] Kilitli sunucuda Uygula ve lock_timeout kapalı (`title`: "Sunucu salt okunur kilitli"), önizleme ve Kopyala serbest. **[—]**
- [ ] Başarısız uygulamada ilgili ifade satırları önizlemede kırmızı zeminle vurgulanır, listede "başarısız" rozeti; `committed > 0` ise "N ifade kalıcı oldu" uyarısı ve "Yeniden yükle" şeridi; `55P03` → "Kilit beklerken zaman aşımı". **[—]**
- [ ] lock_timeout seçici (1 sn / 5 sn / 30 sn / sınırsız) uygulamada kullanılır (başka oturumda `lock table … in access exclusive mode` tutarken 1 sn ile zaman aşımı). **[—]**
- [ ] **Yeniden yükle**: kirli formda "Kaydedilmemiş değişiklikler atılsın mı?" onayı (odak Vazgeç); temizken doğrudan yükler. İlk yükleme hatasında "Yeniden dene". **[—]**

### Gezgin menüsü ve açma (Task 4)
- [ ] Schemas / Sequences / Extensions / Indexes koleksiyonunda sağ tık → **Oluştur…**; schema / sequence / extension / index düğümünde **Düzenle…**, **Yeniden adlandır…**, **Sil…** (Query Tool eyleminden sonra, ayırıcıyla ayrı grup). Tablo, kolon, görünüm, fonksiyon, rol, veritabanı, sunucu düğümlerinde bu eylemler yok. **[—]**
- [ ] Salt okunur kilitli sunucuda bu dört eylem görünür ama soluk ve seçilemez; üzerine gelince `title` "Bu sunucu salt okunur kilitli."; kilit kaldırılıp ağaç yenilenince etkinleşir. **[—]**
- [ ] İlk "Oluştur/Düzenle" designer parçasını yükler (ağ sekmesinde `designer-open-*.js`); iki hızlı tıklama tek sekme / tek kurulum üretir. Bağlı olmayan sunucuda önce parola istenir; iptalde sekme açılmaz. **[—]**
- [ ] İki farklı nesnenin **Düzenle…** sekmelerini art arda aç → ikinci sekme de yüklenir ("Yükleniyor…"da kalmaz); formda değişiklik yapınca başlığında kirli noktası görünür, silinince/bağlantı kesilince başlık stili güncellenir. **[—]**
- [ ] Aynı nesnede ikinci **Düzenle…** mevcut sekmeyi etkinleştirir; **Yeniden adlandır…** (yeni ya da mevcut sekmede) ad alanına odaklanır. Sekme üst çubuğunda "<sunucu>/<veritabanı>". **[—]**
- [ ] **Sil…** sekme açmaz; silme diyaloğunu açar (bkz. "Silme diyaloğu"). Hiç designer sekmesi açık değilken de diyalog görünür (ilk kullanımda `DropDialog-*.js` iner). **[—]**
- [ ] Uygulama sonrası Explorer'da doğru koleksiyon yenilenir (yeni sequence görünür). Designer'dan "Query Tool'da aç" betiği yeni sorgu sekmesine **çalıştırmadan** koyar (başlık "<sunucu>/<veritabanı> #n"; etiketsiz sunucuda ortam sorusu; kilitli sunucuda da açılır, çalıştırma kilit kapısına takılır). **[—]**
- [ ] Sunucu bağlantısı kesilince/silinince açık designer sekmeleri "Bağlantı kesildi"/"Sunucu kaydı silindi" olur; sunucu adı/etiketi/kilidi düzenlenince açık designer sekmesi yeni adı/kilidi gösterir. **[—]**

### Formlar: Schema
- [ ] Schemas → **Oluştur…**: ad, sahip (OWNER; boş → bağlanan rol), yorum → önizleme `CREATE SCHEMA …` (+ `COMMENT ON SCHEMA`) → Uygula → Schemas yenilenir, sekme yeni şemanın Düzenle sekmesine dönüşür. **[—]**
- [ ] Var olan şemada yeniden adlandır / yorum değiştir / sahip değiştir → her biri ayrı `ALTER SCHEMA …`/`COMMENT ON` ifadesi; yorumu boşaltmak → `COMMENT … IS NULL`. **[—]**

### Formlar: Sequence
- [ ] Oluştur: veri türü, INCREMENT, MINVALUE/MAXVALUE (boş = varsayılan), START, CACHE, CYCLE → önizleme doğru; büyük sayılar (`9223372036854775807`) bozulmadan gider; harf/boşluk girilince "sayıları düzeltin" yerel engeli → istek gitmez. **[—]**
- [ ] Yön değişimi (INCREMENT pozitiften negatife) → START/MIN/MAX birlikte güncellenir, `start` hatası çıkmaz; uyarı şeridi okunur. **[—]**
- [ ] OWNED BY: tablo → kolon seçimi (tablo dizinin şemasında olmalı; dizinin şeması değişince OWNED BY şeması da izler); kaldırma → `OWNED BY NONE`. Tür değişimi (`bigint` → `integer`) sınır dışı değerde arka uç hatası alanın yanında görünür. **[—]**

### Formlar: Extension
- [ ] Oluştur: kullanılabilir eklenti listesi, sürüm (boş = varsayılan), şema → `CREATE EXTENSION …`; sürüm listesi yüklenirken "yükleniyor" gösterir, kurulamayan adda arka uç hatası alanın yanında. **[—]**
- [ ] Düzenle: sürüm güncelle (`ALTER EXTENSION … UPDATE TO`), şemayı taşı (`SET SCHEMA`); taşınamayan eklentide arka uç hatası okunur. Sil → silme diyaloğu. **[—]**

### Formlar: Index
- [ ] Oluştur: yöntem btree / hash / gin (yöntem değişince tanım korunur), kolon ve ifade anahtarları ("ifade SQL olarak çalıştırılır" notu), INCLUDE (desteklenmeyen sürümde öğretici hata), WHERE (kısmi indeks), UNIQUE, fillfactor, tablespace (`pg_default` seçilir; temizlenemez), CONCURRENTLY → önizlemede "transaction dışı" rozeti. **[—]**
- [ ] Kolon satırı klavyeyle taşınır (yukarı/aşağı düğmeleri Tab ile erişilir; odak taşınan satırda kalır); satır silme/ekleme sonrası `columns[i].key` hataları doğru satırda görünür. **[—]**
- [ ] Düzenle: yeniden adlandır, fillfactor, tablespace → `ALTER INDEX`; yapısal değişiklik (kolon/yöntem/WHERE) → "drop + create" uyarısı ve tablo kilidi notu, risk ≥ Yıkıcı. **[—]**
- [ ] Yapısal değişiklik uygulandıktan sonra (DROP+CREATE → yeni oid) sekme yeni indeks üzerinde `ready` kalır ("Nesne yok" olmaz); form yeni tanımı gösterir. **[—]**
- [ ] Kısıt-bağlı indeks (PRIMARY KEY/UNIQUE kısıtı) → banner + form salt okunur; geçersiz (`indisvalid = false`) indeks → banner. **[—]**
- [ ] Uzun CREATE INDEX (büyük tablo, `statement_timeout` olmadan) sırasında **İptal** → uygulama iptal edilir, sekme kullanılabilir kalır; CONCURRENTLY yarım kalırsa geçersiz indeks banner'ı. **[—]**

### Canlı önizleme ve yaşam döngüsü
- [ ] Yazarken önizleme ~150 ms gecikmeyle yenilenir (her tuşta istek yağmuru yok); eksik formda "Formu tamamlayın", değişmemiş formda "Değişiklik yok", yüklenirken "Yükleniyor". **[—]**
- [ ] `plan_changed`: sekme açıkken nesneyi başka oturumda değiştir (`ALTER SCHEMA … RENAME`), sonra Uygula → "Nesne değişti; yeniden yükleyin." şeridi + Yeniden yükle; kirli taslakta yeniden yükleme önce onay ister. **[—]**
- [ ] Hata ortası kısmi uygulama (çok ifadeli planda ikinci ifade başarısız) → "N ifade kalıcı oldu" uyarısı, yeniden yükleme şeridi; aynı plan yeniden gönderilmez. **[—]**
- [ ] Sunucu bağlantısını kes → açık designer sekmeleri "Bağlantı kesildi" salt okunur, istek gitmez; sunucuyu bağlayıp Yeniden yükle → sekme yeniden hazır. **[—]**
- [ ] Açık ve koyu temada formlar, rozetler, hata şeritleri, silme diyaloğu okunur (renkler yalnızca tema değişkenlerinden; kalın yan vurgu kenarlığı yok). **[—]**
- [ ] Klavye ile tam kullanım: Tab sırası form → önizleme → uygulama çubuğu; tüm denetimler odaklanabilir, odak halkası görünür. **[—]**
- [ ] Ekran okuyucu: her alan etiketli; alan hataları `aria-describedby` ile okunur; uygulama hatası `role="alert"` ile duyurulur; durum rozeti okunur. **[—]**
- [ ] Uzun ifade/yorum alanları (birkaç yüz karakterlik WHERE, çok satırlı yorum) yerleşimi bozmaz; önizleme satırları kaydırılır, yatay sayfa kaydırması yok. **[—]**

### Silme diyaloğu
- [ ] Nesne düğümünde **Sil…** → diyalog "Sil: <tür> <ad>": önce "Tanım yükleniyor…", sonra çalıştırılacak `DROP …` ifadesi risk rozetiyle (`<pre>`, salt okunur), varsa uyarılar. Sekme açılmaz. **[—]**
- [ ] Odak **Vazgeç**'te başlar; Enter diyaloğu kapatır, silmez. **Sil** kırmızıdır (`--danger-fg` metin) ve "Etkisini anladım" işaretlenmeden kapalıdır (`title` gerekçeyi söyler). **[—]**
- [ ] "Bağımlı nesnelerle birlikte sil (CASCADE)" işaretlenince önizleme hemen yenilenir (`… CASCADE`, risk "Veri kaybı olabilir"), onay kutusu sıfırlanır; hızlı aç/kapa son seçime göre önizleme gösterir. **[—]**
- [ ] Üretim etiketli sunucuda CASCADE işaretliyken kutuya ek olarak sunucu adının tam yazılması gerekir (büyük/küçük harf duyarlı); ad alanında Enter silmez. **[—]**
- [ ] Bağımlı nesnesi olan şemayı (içinde tablo) CASCADE olmadan sil → diyalog açık kalır, şerit "Bağımlı nesneler var; CASCADE ile silin ya da bağımlıları kaldırın." ve altında PG'nin bağımlı nesne listesi (`detail`); CASCADE işaretleyip onaylayınca silinir. **[—]**
- [ ] Bağımlısı olmayan nesneyi sil → "<ad> silindi." bildirimi, diyalog kapanır, Gezgin'de üst koleksiyon yenilenir ve düğüm kaybolur; aynı nesnenin açık Düzenle sekmesi "Nesne silindi" (gone) olur. **[—]**
- [ ] Diyalog açıkken nesneyi başka oturumda sil/değiştir, sonra Sil → "Nesne değişti ya da artık yok; Gezgini yenileyin."; Sil kapalı kalır, yalnızca Kapat. **[—]**
- [ ] Silme sürerken (başka oturum tabloyu kilitliyken) Sil "Siliniyor…" ve kapalı, Vazgeç yerine **İptal**; Esc diyaloğu kapatmaz; lock_timeout (5 sn) dolunca "Kilit beklerken zaman aşımı" şeridi. **[—]**
- [ ] Kilitli sunucuda Sil… menüde soluk; (kilit diyalog açıkken konursa) Sil kapalı ve "Sunucu salt okunur kilitli." notu. Diyalog açıkken sunucu bağlantısı kesilirse diyalog kapanır. **[—]**

## Ölçümler

| Tarih | Makine | Paket (MB) | Açılış (ms) | Toplam özel WS (MB) | Rust özel WS (MB) |
|---|---|---|---|---|---|
| 2026-10-05 | AMD Ryzen 9 5950X (16 çekirdek), 32 GB RAM, Windows 11 | 3,2 (NSIS kurulum paketi) | 131 / 63 / 31 (3 çalıştırma) | ≈191 (Plan 1 "özel bellek"; çalışma kümesi 390 / 377 / 376) | 40 / 30 / 30 (çalışma kümesi) |
| 2026-10-05 (Plan 2) | aynı makine | — (paket üretilmedi; exe 12,4) | 40 (5 çalıştırma medyanı) | 76,1 (toplam WS 356,9) | 7,5 |
| 2026-10-06 (Plan 6) | aynı makine | 3,56 (NSIS; ana parça `index` 228 kB, Query Tool tembel) | 45 (5 çalıştırma medyanı; Query Tool sekmesi ilk açılış 38–47 ms) | 76,1 boşta; 10.000 satırlı sorgu sekmesiyle en çok 109,1 | 7,4 |
| 2026-10-06 (Plan 7) | aynı makine | — (`--no-bundle`; exe 14,19) | 43 (5 çalıştırma medyanı) | 77,5 boşta; sorgu sekmesi + 10.000 satırlı betik + denetim 113,2 | 7,4 |

Plan 13 Task 1: index-*.js = 233088 B (taban 233733 B; tavan 233088 B)

Plan 13 sonu: index-*.js = 233088 B; TableForm-*.js = 81467 B (index.html yalnızca solid/web/Icon parçalarını önyükler; Table metinleri ana pakette yok).

Plan 15 Task 1: index-*.js = 232805 B (taban 233088 B; tavan 233088 B; `t.query.editorSettings` bloğu tembel `strings-editor.ts`'e taşındı, "Satır uzunluğu" artık yalnızca QueryTab-*.js'te).

Plan 16 sonu: index-*.js = 232805 B (değişmedi; yeni TS yalnızca bindingler).

Plan 15 sonu: index-*.js = 232805 B; ViewForm-*.js = 12996 B; DatabaseForm-*.js = 14925 B; RoleForm-*.js = 23369 B; SettingsEditor-*.js = 8457 B (index.html yalnızca solid/web/Icon parçalarını önyükler; View/Database/Role/Settings metinleri ana pakette yok).

Plan 17 sonu: index-*.js = 232343 B (Task 1 tavanı; mapDeps = 21 girdi; index.html yalnızca solid/web/Icon önyükler); DataTabs-*.js = 68672 B (denetleyici + açıcı + ızgara + panel + araç çubuğu + `strings-data`); data-open-*.js = 1281 B (bağımlılıksız cephe); DataGrid ayrı parça değildir, DataTabs parçasındadır. Telafi: `t.query.history/messages/check/format/confirm` → `strings-history.ts` (`thist`) / `strings-querytab.ts` (`tqt`).

Plan 17 Task 1: index-*.js = 232343 B, mapDeps = 21 girdi (taban 232805 B / 20 girdi; tek yeni girdi `DataTabs-*.js`, `data-open-*.js` bağımlılıksız `[]` ile yüklenir; index.html yalnızca solid/web/Icon önyükler). Telafi: `t.query.history` → tembel `src/features/query/strings-history.ts` (`thist`); yetmediği için `t.query.messages`, `t.query.check`, `t.query.format`, `t.query.confirm` → tembel `src/features/query/strings-querytab.ts` (`tqt`; yalnızca QueryTab parçası: QueryTab, MessagesView, ContextBar, editor.ts, ConfirmRunDialog). Ana pakette yok: "Sorgu geçmişi", "Geçmişi temizle", "Mesaj yok.", "Yazarken hata denetimi", "Biçimlendirilemedi", "Çalıştırmayı onayla", "WHERE olmayan UPDATE"; ana pakette yalnızca menü metni "Verileri Görüntüle/Düzenle". DataTabs-*.js = 816 B, data-open-*.js = 503 B (taslaklar).

Plan 17 Task 6: index-*.js = 232343 B (tavan, değişmedi), mapDeps = 21 girdi. Denetleyici + açıcı `DataTabs-*.js` parçasında (23147 B); `data-open-*.js` (1217 B) bilerek bağımlılıksız (`[]`): Solid içe aktarsaydı +52 B / 22 girdi. `data-commands.ts` yerel `call` (`invoke` zaten dışa aktarılır; `IpcError` içe aktarımı +1 B aşım verdiği için hata `Error` + yük alanları); `commands.ts` `call` dışa aktarımı geri alındı. `query` `lazyDeps`e taşındı (designer çağrısından çıkarıldı; net 0 B).

Plan 19 Task 1: index-*.js = 231724 B, mapDeps = 21 girdi (taban 232343 B / 21 girdi; index.html yalnızca solid/web/Icon önyükler). Eklenen: `ddl-kinds.ts`'e `function`, `procedure`, `triggerFunction`, `type`, `domain`, `trigger`; `commands.ts` `ddlDefaults`'a `preset` (varsayılan `null`). Telafi: yalnızca adı konmuş ilk aday — `t.query.grid` + `t.query.cell` → tembel `src/features/query/strings-grid.ts` (`tgrid`; yalnızca QueryTab parçası: ResultGrid, CellPanel); sıradaki adaylara gerek kalmadı. Ana pakette yok: "Sorgu sonucu", "Hücre değeri", "Bir hücre seçin.", "Satır sınırına ulaşıldı" (QueryTab-*.js'te).

Plan 19 sonu: index-*.js = 231724 B (Task 1 tavanı; mapDeps = 21 girdi; index.html yalnızca solid/web/Icon önyükler); RoutineForm-*.js = 25882 B; TriggerForm-*.js = 23749 B; TypeForm-*.js = 19346 B; DomainForm-*.js = 15094 B (son düzeltme dalgası sonrası); TypeInput-*.js = 19621 B (TableForm/RoutineForm/TypeForm/DomainForm ortak tembel parçası). Gövde düzenleyicisi `textarea`dır: CodeMirror koşulu sağlanmadı (`@codemirror/commands` QueryTab'ın ortak parçasını böler: ana +29 B, mapDeps 22). Ana pakette yok: "Yeniden oluştur (DROP + CREATE)", "Enum değerleri", "Domain kısıtları", "Geçiş tabloları", "Yalnız replika", "Tab girinti ekler", "Sorgu sonucu".

Notlar: Birimler — Plan 2, Plan 6 ve Plan 7 satırlarının bellek ve exe/paket değerleri `measure.ps1`/bayt sayısından geldiği için başlıktaki "MB" orada MiB'dir (Plan 6: 3,56 / 76,1 / 109,1 / 7,4 MiB; Plan 7: exe 14,19 / 77,5 / 113,2 / 7,4 MiB) (1 MiB = 1.048.576 bayt); Plan 1 satırının birimi belirsiz kaynaktandır (bkz. `docs/performance.md` "Birimler"). Plan 2 satırı `scripts/measure.ps1 -Runs 5` ile ölçüldü (8 sn boşta, sunucu yok, seçilen WebView2/tokio ayarlarıyla); yöntem ve denenen ayarlar `docs/performance.md`'de. Plan 1 satırı: ölçüm `target/release/pg-tools.exe` doğrudan çalıştırılarak yapıldı (kurulum yapılmadı); boşta 5 sn, sunucu bağlı değil. Toplam bellek, WebView2 alt süreçleri dahil 7 sürecin çalışma kümesi toplamıdır (paylaşılan sayfalar tekrar sayıldığından özel bellek ≈191 MB). Açılış süresi `MainWindowHandle` oluşana kadar geçen süredir; içerik çizimi dahil olmayabilir. Yukarıdaki kutucuklar GUI üzerinden elle uygulanmadı; sürüm öncesi işaretlenmelidir.

## Nesne diyalogları: Table arka ucu (Plan 12)

Plan 12 yalnızca arka uçtur; GUI maddeleri aşağıdaki Plan 13 bölümündedir. Docker doğrulaması: `scripts/test-matrix.ps1 -SkipPerf` (varsayılan: PG 10–18 tümü; Table gidiş-dönüş + yönetici testleri dahil).

Not: serbest SQL alanlarında (CHECK, DEFAULT, indeks koşulu vb.) sıradan `'…'` dizesi içinde `\` reddedilir; kaçış gerekiyorsa `E'…'` yazın (regex CHECK'leri ve indeks koşullarını etkiler).

## Nesne diyalogları: Table arayüzü (Plan 13)

Ön koşul: Plan 11 smoke ortamı (Docker PG, birkaç tablo; biri bölümlenmiş + bölüm, biri INHERITS çocuğu, biri kendine-başvuran FK'li; PG 18'de ayrıca EXCLUDE kısıtlı tablo). Table arayüzü tembel parçadadır; ilk açılışta kısa yükleme normaldir.

### Menü ve açma
- [ ] Tables koleksiyonunda **Oluştur…**; tablo ve bölüm düğümünde **Düzenle… / Yeniden adlandır… / Sil…**; tablo kolonu ve kısıtı düğümünde **yalnızca Düzenle…**; görünüm/MV kolonunda ve Columns/Constraints/Partitions koleksiyonlarında designer eylemi yok; kilitli sunucuda eylemler soluk + gerekçe. **[—]**
- [ ] Kolon düğümünden Düzenle → tablo sekmesi **Kolonlar** bölümünde, satır "seçili" rozetli, görünür ve ad alanı odaklı; kısıt düğümünden → **Kısıtlar** bölümünde ilgili kart aynı biçimde. Aynı tablo zaten açıksa yeni sekme açılmaz, satıra geçer. **[—]**
- [ ] EXCLUDE kısıt düğümünden (veya silinmiş kısıttan) Düzenle → Kısıtlar sekmesi + "bulunamadı / düzenlenebilir kısıtlar arasında yok" şeridi + Düzenlenmeyenler listesi (ekran okuyucu listeyi `aria-describedby` ile okur). **[—]**
- [ ] Bölüm/INHERITS tablosunda kolon veya kısıt düğümünden Düzenle → her denetim kapalı, kilit notu görünür, satırın kendisi odak alır. **[—]**
- [ ] Kolon/kısıt düğümünde Yeniden adlandır/Sil menüde yok; (eski menü durumunda) "Kolon ve kısıtlar tablo diyaloğunun içinden…" bildirimi. **[—]**
- [ ] Table formunda önizleme paneli diğer türlerden dar (%38); Genel/Kolonlar/Kısıtlar/(create'te) Bölümleme sekmeleri; Tab ile sekme listesine girip ←/→/Home/End gezinti; hatalı bölümde kırmızı nokta + ekran okuyucuda "(hata var)". **[—]**

### Oluştur
- [ ] Kolon yokken "en az bir kolon" notu + Kolon ekle; yeni kolon eklenince odak yeni ad alanına gider. **[—]**
- [ ] Tip seçici: yazınca (~200 ms) öneriler ve ayrıntı etiketi (`int` → integer/int4…), `numeric(10,2)` serbest yazım; öneri araması hata verse de serbest yazılır; `serial` yazınca uyarı + "integer + IDENTITY kullan" düğmesi (tıklayınca integer + BY DEFAULT, NOT NULL işaretli ve kilitli). **[—]**
- [ ] Değer kaynakları: DEFAULT `now()`, IDENTITY ALWAYS/BY DEFAULT (NOT NULL kilitli), GENERATED STORED; VIRTUAL PG 18 öncesi sunucuda öğretici arka uç hatası; DEFAULT ↔ GENERATED arasında geçince ifade metni korunur. **[—]**
- [ ] Collation listesi ilk odakta yüklenir; yorum eklenince önizlemede `CREATE TABLE …` + `COMMENT ON …`. **[—]**
- [ ] Kısıtlar: PK / UNIQUE (+INCLUDE, NULLS NOT DISTINCT) / CHECK (NO INHERIT) / FK (başka tabloya ve kendine), DEFERRABLE / INITIALLY DEFERRED (DEFERRABLE kapalıyken INITIALLY DEFERRED kapalı ve işareti kalkar); NOT VALID create'te sunulmaz; bölümlenmiş create'te CHECK NO INHERIT kapalı + ipucu. **[—]**
- [ ] Kısıt ekleme çubuğu: PK varken PRIMARY KEY seçeneği tooltip'li kapalı, PK silinince yine seçilebilir; yeni kartın tür seçimi değişebilir; ekleme sonrası yeni kartın adı odaklanır; PK varken çubukta UNIQUE görünür ve PK silinince de UNIQUE kalır. **[—]**
- [ ] PK/UNIQUE kolon çipleri ekle/çıkar önizlemeyi günceller (çıkar düğmeleri etiketli); INCLUDE ile anahtar kolonlar birbirini dışlar; PK üyesi kolon Kolonlar'da NOT NULL işaretli + kilitli + ipucu. **[—]**
- [ ] FK hedefi: şema listesi odakta yüklenir, tablo listesi ~200 ms sonra o şemanın tablolarını önerir; hedef değişince hedef kolonlar temizlenir, hedef kolon önerileri hedef tablodan gelir; kendine işaret edince taslağın (kaydedilmemiş dahil) kolonları + "kendine başvuruyor" ipucu; sonradan tablo yeniden adlandırılınca yalnızca o FK'nin hedefi taşınır; çift ekle/çıkar, yerel kolon seçimi; MATCH / ON UPDATE / ON DELETE önizlemede. **[—]**
- [ ] Create'te FK hedefi `emp` yazıp ardından tabloya `emp` adı verilince hedef-kolon alanı "kaydedilmedi … yeniden yazın" ipucu ve sunucu önerileri gösterir; hedefi yeniden yazınca "kendine başvuruyor" olur. **[—]**
- [ ] UNLOGGED; fillfactor; tablespace; Bölümleme: RANGE/LIST/HASH, anahtar ekle/çıkar (odak taşınır), kolon seçimi taslak kolon adlarını listeler, ifade anahtarında serbest SQL + `E'…'` ipucu → önizleme `PARTITION BY …`. **[—]**
- [ ] Uygula → Tables yenilenir, sekme "Düzenle: <ad>" başlığına geçer; aynı tablo için Gezgin'den Düzenle ikinci sekme açmaz. **[—]**

### Düzenle: kolonlar
- [ ] Kolon ekle: nullable → Güvenli; NOT NULL varsayılansız → Yıkıcı notu; boş durum metni görünür. **[—]**
- [ ] Kolon yeniden adlandır → PK/UNIQUE/FK/bölüm anahtarı kolon listeleri birlikte güncellenir; önizlemede `RENAME COLUMN`, kısıt DROP+ADD yok; yazarken başka kolonun adına geçici denk gelmek (ve Tab ile çıkıp dönüp yazmaya devam etmek) o kolonun kısıt başvurularını taşımaz. **[—]**
- [ ] Tip değişimi → Ayrıntılar açılır, USING alanı + "tablo yeniden yazılır" notu, risk "Veri kaybı olabilir"; tip geri alınınca USING gizlenir ve temizlenir. Dokunulmamış yüklü egzotik tip (`geometry(Point,4326)`, tırnaklı tip) uyarı vermez; düzenlenince dilbilgisi uyarısı çıkar. **[—]**
- [ ] Kolon sil → "Silinecek kolonlar" + Geri al (özgün konumuna döner, önizleme "Değişiklik yok"; yeniden adlandırılıp silinip geri alınan kolonda da); üretimde ad yazma onayı. Silinen kolona başvuran kısıtta uyarı rengiyle sarkan başvuru metni (kolon geri gelince kalkar) + önizleme uyarısı. **[—]**
- [ ] Değer kaynağı `<select>` satır kayması: üretilmiş kolonu ve ardındaki sıradan kolonu olan tabloda üretilmiş kolonu sil → alttaki kolon yalnızca yok/default/identity seçeneklerini listeler ve doğru değeri gösterir; tersi (üstteki sıradan kolonu silmek) de. **[—]**
- [ ] Yüklü kolonda GENERATED seçeneği sunulmaz (ipucu); yüklü üretilmiş kolonda yalnızca "Yok" (DROP EXPRESSION notu); NOT NULL aç/kapa; DEFAULT/IDENTITY değişimleri. **[—]**
- [ ] Ayrıntılarda collation/yorum/USING hatası sunucudan gelince o satırın ayrıntıları kendiliğinden açılır. **[—]**

### Düzenle: kısıtlar
- [ ] Yüklü kartta tür sabit + ipucu. Kısıt ekle (Yıkıcı değil, "tabloyu tarar" notu); yeni FK/CHECK için NOT VALID + ipucu (işaretlenince tarama notu gizlenir). **[—]**
- [ ] Doğrulanmamış yüklü FK/CHECK: "doğrulanmamış" rozeti; Doğrula işaretlenince önizleme `VALIDATE CONSTRAINT`; yapısı da değiştiyse ipucu "yeniden eklenecek (işaretliyse doğrulanmış)". **[—]**
- [ ] Kısıt yeniden adlandır → `RENAME CONSTRAINT`; yapısal değişiklik → DROP+ADD. **[—]**
- [ ] Yüklü kısıt sil → "Silinecek kısıtlar", Geri al → önizleme "Değişiklik yok"; yeni PK varken yüklü PK'nin Geri al düğmesi tooltip'li kapalı; yüklü PK kolonu yeniden adlandırılıp PK silinip geri alınınca "Değişiklik yok" ve sarkan uyarı yok. **[—]**
- [ ] PK'dan çıkan kolonun NOT NULL'ı geri döner: yüklü PK'ya nullable `code` kolonunu çip olarak ekle (Kolonlar'da NOT NULL işaretli + kilitli) → çipi çıkar → önizleme "Değişiklik yok" (`SET NOT NULL` yok). Ayrıca: PK'yı sil, yeni PK(code) ekle, çipi çıkar, yeni PK'yı sil, yüklü PK'yı Geri al → "Değişiklik yok". Kullanıcının kendi işaretlediği NOT NULL PK'dan çıkınca korunur. **[—]**
- [ ] Sunucu hatası `constraints[i].columns[j]` ilgili çip/çiftin altında; satır silinince eski hatalar liste düzeyinde görünür. **[—]**
- [ ] PG 18'de özel NOT NULL kısıtı ve EXCLUDE "Düzenlenmeyen kısıt ve özellikler" listesinde açıklamalarıyla; başka değişiklik uygulanınca korunur. **[—]**

### Düzenle: genel
- [ ] Yeniden adlandır (başlık güncellenir, Tables yenilenir); kendine-başvuran FK'li tabloda yeniden adlandırma/şema taşıma FK hedefini önizlemede günceller (aradaki yazım adımları başka FK'nin hedefini değiştirmez). **[—]**
- [ ] Şema taşı: eski ve — yüklüyse — yeni şemanın Tables koleksiyonu yenilenir; sahip; UNLOGGED ↔ LOGGED (yeniden yazma uyarısı); fillfactor set/boş; yorum; alter'da PARTITION BY salt okunur metin. **[—]**
- [ ] Tablespace: yüklü değer yokken boş seçenek var, varken yok; `pg_default` seçilebilir; temizlenemez. **[—]**
- [ ] Bölümlenmiş üst tablo (alter): kalıcılık ve fillfactor kapalı + ipucu ("kendi depolaması yoktur"); tablespace değişimi yalnızca yeni bölümlerin varsayılanı ipucuyla serbest. **[—]**
- [ ] Bölümlenmiş create (Bölümleme yöntemi seçili): fillfactor boşken kapalı + ipucu (doluysa temizlenebilsin diye açık); tablespace listesinde `pg_default` kapalı + ipucu; UNLOGGED seçilebilir ama "PG 18+ hata" ipucu görünür. **[—]**
- [ ] Uygulama sonrası tablonun açık Columns/Constraints/Indexes koleksiyonları yenilenir (yeni kolon Gezgin'de görünür). **[—]**

### Bölüm tablosu ve INHERITS
- [ ] Bölüm tablosu ve INHERITS çocuğu: rozet + "kolon ve kısıtlar üst tablodan yönetilir" şeridi; Kolonlar/Kısıtlar salt okunur (yalnızca kolon yorumları düzenlenebilir); ad/şema/sahip/kalıcılık/fillfactor/tablespace/yorum uygulanır; Sil… bölüm tablosunu siler (DROP TABLE, Veri kaybı onayı). **[—]**

### Hata ve kilit durumları
- [ ] `plan_changed`: sekme açıkken başka oturumda kolon ekle → Uygula → "Nesne değişti; yeniden yükleyin."; `lock table … access exclusive` + 1 sn lock_timeout → "Kilit beklerken zaman aşımı". **[—]**
- [ ] Kilitli sunucu: form ve Uygula kapalı, önizleme serbest; kısıtlarda ekle/sil/Geri al gizli, Düzenlenmeyenler listesi görünür; bağlantı kesilince salt okunur. **[—]**

### Erişilebilirlik ve yerleşim
- [ ] Kolonlar ızgarasında Tab sırası (ad → tip → NOT NULL → kaynak → ifade → Ayrıntılar → Sil); Ayrıntılar `aria-expanded`; çip çıkar düğmeleri etiketli; ekran okuyucu satır/kart adlarını okur. **[—]**
- [ ] Açık/koyu tema okunur; uzun tip/ifade metinleri yatay sayfa kaydırması yaratmaz; dar pencerede (≈1100 px) kolon satırı sarılır, taşmaz. **[—]**

## Nesne diyalogları: View/MatView/Database/Role arka ucu (Plan 14)

Plan 14 yalnızca arka uçtur; GUI maddeleri Plan 15 bölümündedir (menüde bu türler henüz yok). Docker doğrulaması: `scripts/test-matrix.ps1 -SkipPerf` (varsayılan: PG 10–18 tümü; view/MV ve küme gidiş-dönüşleri, yönetici kapıları, parola gizlilik testi dahil; kapsayıcılar `max_connections=300` ile başlar ve sonda silinir).

Bilinen sınırlar:
- Görünüm sorgusunda `\` içeren sıradan `'…'` dize: `pg_get_viewdef` bunu `E` öneki olmadan yazar; böyle bir görünümün **sorgusu** düzenlenmek istenirse kapı reddeder (ad/sahip/yorum düzenlemeleri serbest; kaçış için `E'…'`).
- MatView tanım değişikliği yeniden kurmadır (DataLoss): MV indeksleri, yetkiler ve modellenmeyen ekler kaybolur (uyarıda listelenir; indeksler otomatik yeniden oluşturulmaz).
- PG 16+'da süper kullanıcı olmayan bağlantıyla sahipliği INHERIT'siz role devretme sırası (OWNER TO en sonda) Docker'da yalnızca süper kullanıcıyla sınandı.
- Parola istemcide SCRAM-SHA-256 ile özetlenir: sunucu günlüğüne (`log_statement`, `pg_stat_statements`) düz metin **düşmez**, yalnızca doğrulayıcı düşebilir; tur sayısı 4096 sabit (PG 16+ `scram_iterations` dikkate alınmaz).
- Bakım veritabanı yeniden adlandırılamaz/taşınamaz/silinemez, bağlantıya kapatılamaz (ALLOW_CONNECTIONS false, CONNECTION LIMIT 0) ve şablon olarak kopyalanamaz.
- Veritabanı yeniden adlandırma/silmede uygulamanın kendi Gezgin bağlantısı arada yeniden bağlanırsa 55006 alınabilir; birkaç saniye sonra yeniden denemek yeterlidir.

## Nesne diyalogları: View/MatView/Database/Role arayüzü (Plan 15)

Ön koşul: Docker PG 13+, 15+ ve 17+ için birer sunucu (sürüme bağlı maddeler için); bir şema, birbirine bağımlı iki görünüm, indeksli bir materialized view, bir test veritabanı ve CREATEROLE'lü, süper kullanıcı olmayan bir rol. Tüm maddeler elle uygulanır.

- [ ] Menü: Views / Materialized Views / Databases / Login-Group Roles koleksiyonlarında **Oluştur…**; görünüm, MV, veritabanı ve kullanıcı rolü düğümünde **Düzenle… / Yeniden adlandır… / Sil…**; `pg_*` sistem rollerinde ve görünüm/MV kolonlarında designer eylemi yok; kilitli sunucuda eylemler soluk + gerekçe. **[—]**
- [ ] View oluştur: sorgu alanı (çok satırlı, yatay kaydırma, imla denetimi yok); `;` ile biten sorgu → alan hatası; `'a\b'` → `E'…'` ipucu; check_option / security_barrier / security_invoker (PG 15 öncesinde öğretici hata) → önizleme `CREATE VIEW … WITH (…) AS (…)`; Uygula → Views yenilenir, sekme "Düzenle: …" başlığına geçer. **[—]**
- [ ] View düzenle: sona kolon ekleyen sorgu → `CREATE OR REPLACE` + not, Güvenli, GRANT'lar korunur; kolon silen sorgu → uygulama hatası + "Yeniden oluştur" ipucu; kutuyu işaretle → kaybolacaklar listesi + Veri kaybı onayı (üretimde ad yazma) → uygulanır; bağımlı görünüm varken yeniden oluştur → bağımlılar listelenen hata, hiçbir şey değişmez; yeniden adlandır + şema taşı + sahip + yorum birlikte; sorguyu özgüne döndürünce kutu kaybolur. **[—]**
- [ ] MV: WITH DATA / WITH NO DATA oluşturma; "Veriyle doldur" aç/kapa ve yenileme seçenekleri (CONCURRENTLY yalnız dolu MV'de; benzersiz indeks yoksa öğretici hata); REFRESH Yıkıcı onayı; sorgu değişimi → "yeniden kurulur; indeksler kaybolur" uyarısı + indeks adları + Veri kaybı onayı; tablespace (`pg_default`; temizlenemez), fillfactor. **[—]**
- [ ] Database oluştur: şablon listesi, kodlama listesi, sağlayıcı (ICU PG 15+, builtin PG 17+; eski sunucuda öğretici hata), LC_COLLATE/LC_CTYPE önerileri, template0 ipucu, bağlantı sınırı/Sınırsız, bayraklar, ayarlar (`search_path` ipucu, `work_mem`), yorum → önizlemede her ifade "transaction dışı" işaretli; Uygula → Databases yenilenir. **[—]**
- [ ] Database düzenle: oluşturma seçenekleri salt okunur; yeniden adlandır (Gezgin'de o veritabanı açıkken bile başarılı; açık bir Query Tool sekmesi varken öğretici "bağlı oturumlar" hatası + Dashboard ipucu); sahip; tablespace taşıma notu; "Bağlantılara izin ver" kapatma uyarısı; ayar ekle/değiştir/kaldır/geri al; bakım veritabanında yeniden adlandır/sil → açık ret iletisi; kısmi uygulama (ör. yeniden adlandırma + var olmayan sahip) → "N ifade kalıcı" bildirimi. **[—]**
- [ ] Database sil: CASCADE kutusu yok, FORCE kutusu (PG 13+) + ipucu; Veri kaybı onayı + üretimde ad yazma; bağlı oturum varken FORCE'suz → öğretici hata; FORCE ile → silinir. **[—]**
- [ ] Database FORCE ile silinince: o veritabanındaki **diğer açık designer sekmeleri** (Table/View/…) "Nesne artık yok." durumuna geçer; sunucu kapsamlı Role ve Database sekmeleri (`databaseOid: null`) etkilenmez. **[—]**
- [ ] Role oluştur: öznitelikler + açıklamalar, SUPERUSER/REPLICATION/BYPASSRLS/CREATEROLE uyarısı, bağlantı sınırı, VALID UNTIL (Süresiz/tarih/saat, UTC notu), parola (iki alan; eşleşmezse Uygula kapalı + gerekçe, önizleme sürer; önizlemede `PASSWORD ********`; gizlilik notu), üyelik ekle (önceden tanımlı roller listede), ADMIN OPTION, ayarlar, yorum → Uygula → Roles yenilenir; yeni parolayla giriş çalışır (psql ya da yeni sunucu kaydı). **[—]**
- [ ] Role düzenle: parola "Değiştirme" varsayılan; "Parolayı kaldır" → `PASSWORD NULL`; ad değişimi + MD5 uyarısı; üyelik çıkar → Yıkıcı onayı; ADMIN kaldır; PG 16'da INHERIT/SET rozetleri salt okunur ve değişmeden kalır; VALID UNTIL yüklüyken "Süresiz" → `infinity`; süper kullanıcı olmayan bağlantıyla SUPERUSER verme → yetki hatası + ipucu. **[—]**
- [ ] Bilinen arayüz pürüzü: VALID UNTIL yüklüyken "Süresiz" işaretlenip sonra kutu kaldırılırsa alanlar eski tarih/saati gösterir, ancak taslak `infinity` olarak kalır (temizlenemez kuralı; önizleme doğrudur). Davranışın bu olduğunu doğrulayın; hata sayılmaz. **[—]**
- [ ] Role sil: CASCADE/FORCE yok; nesne sahibi rolde öğretici hata (REASSIGN/DROP OWNED); Yıkıcı onayı. **[—]**
- [ ] Uygulama sonrası uyarılar: PG 16'da CREATEROLE'lü süper kullanıcı olmayan rolle, süper kullanıcının verdiği üyeliği çıkar → "Uygulandı" + üyelik farkı uyarısı şeritte (`role="status"`) görünür; ekran okuyucu şeridi okur. **[—]**
- [ ] Kısmi uygulama (Database): oluştururken var olmayan ayar adı (`pgt_no_such_param`) → veritabanı oluşur, hata + kısmi şeridi ("Nesne oluşturuldu ancak sonraki ifadeler uygulanamadı; düzenleme olarak açın."); aynı create yeniden gönderilemez. **[—]**
- [ ] Kısmi uygulama (Role create): ilk ifade geçip sonraki başarısız olursa (ör. var olmayan üye rolü) sekme kısmi şeridini gösterir; **Düzenle olarak aç** kaydedilmemiş taslağı **atar** ve sunucudaki durumu gösterir (taslak değişiklikleri kaybolur; bu bilinçlidir). **[—]**
- [ ] Kendini kilitleme: bağlı kullanıcının rolünde LOGIN kapat / sınır 0 / geçmiş VALID UNTIL / kendi parolası → uyarı şeridi (Uygula açık). **[—]**
- [ ] Ayarlar: `search_path` = `"$user", MySchema` → büyük harf ön uyarısı; `App.Mode` özel ayarı yazımıyla kalır. **[—]**
- [ ] Parola gizliliği: önizleme/kopya/Query Tool'da aç (ikisi de kapalı + gerekçe) parolayı hiçbir yerde göstermez; uygulama sonrası, yeniden yüklemede ve sekme kapanınca alanlar boş; geliştirici konsolunda/uygulama günlüğünde parola yok. **[—]**
- [ ] Okuma imleci kilidi: açık veri sekmesinin imleci salt okunur bir transaction tutar (AccessShareLock + anlık görüntü; 5 dk boşta kalınca kapanır) — bu sürede kullanıcının kendi `ALTER TABLE`'ı bekler (Sorgu Aracı ile aynı, bilinen davranış); sekmeyi kapatmak kilidi bırakır. **[—]**
- [ ] Klavye/erişilebilirlik/tema: tüm alanlar etiketli; radio/onay kutuları klavyeyle; hatalar ekran okuyucuda okunur; açık/koyu tema; uzun sorgu metni yatay sayfa kaydırması yaratmaz; dar pencerede (≈1100 px) form taşmaz. **[—]**

## Veri düzenleyici arka ucu (Plan 16)

Plan 16 yalnızca arka uçtur; **GUI maddeleri Plan 17 bölümündedir** (Explorer'da "Verileri Görüntüle/Düzenle" henüz yok). Arka uç Query Tool'dan elle sınanmaz; Docker testleriyle (`scripts/test-matrix.ps1 -Versions 10..18 -SkipPerf`; kapsayıcılar sonda silinir) kapsanan maddelerin özeti:

- Kaynak yükleme: PK / benzersiz indeks / anahtarsız / bölümlü (PG 11+ PK) / üretilmiş (PG 12+) / kimlik / yetkisiz rol; salt okunurluk gerekçeleri.
- Gidiş-dönüş: insert -> `returned` == okunan; `float`/`timestamptz`/`bytea`/`json`/dizi/`NULL` ile `''` ayrımı; düşmanca değerler (`'`, `\`, `--`, `;`, Unicode).
- Bayat `xmin` -> `row_conflict` ve hiçbir şey yazılmaz; silinmiş satır; kısıt ihlali -> tam geri alma; tetikleyici `RETURN NULL` -> conflict; kilit zaman aşımı (55P03); iptal; üretim/kilit kapıları; hücre değerlerinin günlüğe düşmediği (yakalama testi).
- Bölümlü ana tabloya INSERT: PG 12–18'de `RETURNING xmin` 0A000 verir; sürüm bu durumda `txid_current()` tabanlıdır (alt transaction'da yazan tetikleyiciyle de sınandı).
- Kalıtım: sıradan tablo `ONLY` ile okunur/yazılır (üst tablo çocuk satırlarını göstermez, onlara yazamaz; çocuk kendi kaynağıyla düzenlenir); bölümlü tablo bölüm satırlarını içerir.
- İptal bayrağı son ifadeden sonra, `COMMIT`'ten önce de denetlenir (geri alınır).

Bilinen sınırlar:
- Bayat veri denetimi kapalı başarısız olur; istisna: kayıplı metin gidiş-dönüşlü anahtar (float anahtar + `extra_float_digits < 1`, ISO olmayan `DateStyle`/`IntervalStyle` ile tarih/aralık anahtarı; okuma filtresindeki `set_config` dahil) aynı `xmin`'e sahip başka bir satıra çözümlenirse yazma o satıra gidebilir.
- Float anahtar + PG 10–11'de `extra_float_digits` nedeniyle anahtar metni yuvarlanabilir.
- Aynı değere eşzamanlı yazma da çakışma sayılır (`xmin` değişir).
- Filtrede `\` içeren dize için `E'…'` gerekir.
- Yalnız kolon düzeyi UPDATE yetkisi `NoPrivilege` sayılır (tablo düzeyi `has_table_privilege`).
- PG 18 `NOT NULL NOT VALID` kısıtı Docker'da sınanmadı; `outcomeUnknown = true` (SQLSTATE'siz COMMIT hatası; birim testiyle eşlemesi sınandı) yolu Docker'da sınanmadı.
- `src-tauri` testkit `fixture()` yalnızca ilk `PGT_TEST_URLS` adresini kullanır.

## Veri düzenleyici arayüzü (Plan 17)

Ön koşul: Docker PG 13+ ve 17+; PK'lı tablo, PK'sız tablo, birleşik anahtarlı tablo, bölümlü tablo + bölümler, kalıtım üst/alt tablo, view, MV, üretilmiş + kimlik kolonlu tablo, tetikleyicili tablo, 100k satırlı tablo; "üretim" etiketli sunucu; kilitli sunucu; yetkisiz rol. Ana pakette yalnızca menü metni vardır; veri sekmesi tembel `DataTabs-*.js` parçasındadır.

- [ ] Menü: table/view/MV düğümünde **Verileri Görüntüle/Düzenle** (üstte, Sorgu Aracı yanında); bölüm düğümünde de; kolon/kısıt/veritabanı/şema düğümünde yok; kilitli sunucuda etkin (salt okunur açılır); aynı nesne ikinci kez açılınca yeni sekme değil mevcut sekme öne gelir. **[—]**
- [ ] Okuma: ilk 1000 satır hızlı gelir; "Daha fazla" ile sayfalama; 50 000 satır sınırı notu (INSERT'lerle satır sayısı 50 000'i aşabilir: sınır yalnızca yüklemeyi durdurur); sıralama (başlık tıklaması, Shift ile çoklu; klavyeyle `Alt+S` / `Alt+Shift+S` — başlıklar odaklanamaz), filtre (`status = 'a'`; hata: `;`, `\` → E'…' ipucu); salt okunur şerit nedenleri (anahtar yok, view, MV, sistem tablosu, yetkisiz rol, kilitli); kalıtım üst tablosunda çocuk satırları görünmez; bölümlü tabloda bölüm satırları görünür; imleç 5 dk sonra "Daha fazla" hatası → yeniden yükle; salt okunur oturum: kilitli olmayan sunucuda `default_transaction_read_only` yalnızca oturum varsayılanıdır (filtrede `set_config` bunu çevirebilir; kullanıcının kendi gücü, bilinen davranış). **[—]**
- [ ] Düzenleme: çift tık/F2/Enter ile düzenle, Enter/Tab/Esc (çok satırlı editörde Ctrl+Enter onaylar; IME birleştirmesi sürerken Enter/Esc etkisiz); NULL (`Alt+N`) ve DEFAULT (`Alt+D`) — `''` ile ayrımı önizlemede (NULL/DEFAULT hücreye sonradan `''` yazılabilir); `Ctrl+Z` hücre geri alma; üretilmiş/ALWAYS kimlik hücreleri kilitli, BY DEFAULT kimlik düzenlenir; anahtar kolonunu değiştirme (uyarı + uygulama sonrası yeni anahtarla tekrar düzenleme); `Insert` yeni satır (yalnız dokunulan kolonlar önizlemede), yeni satır silme; `Delete` işaretle/geri al; çok satırlı/uzun değer `<textarea>`; Ctrl+C hücre kopyalama; pencere odağı kaybedilince (blur) açık editör onaylanır; 1 MiB'tan büyük hücre salt okunur gösterimi uygulanmaz (bilinen, backlog). **[—]**
- [ ] Önizleme/kaydet: "Değişiklik paneli" ifadeleri anlık (150 ms), uzun değer kısaltması (4000 karakter) + "Kopyala", bidi karakter içeren değer `⟦U+202E⟧` görünür; Safe plan (dev), Destructive (DELETE) onay kutusu, **üretim sunucusunda** Safe plan bile onay; Kaydet → satırlar yerinde tazelenir (varsayılan/serial/tetikleyici sonucu görünür), durum satırı okunur (`aria-live`); kaydetme hataları (yanlış tipte değer 22P02 kaydetme anında gelir — önizleme tür denetimi yapmaz; UNIQUE ihlali; iptal) → PG iletisi ve değişiklik numarası (N. değişiklik başarısız: …), ilgili satır numarası hata renginde. **[—]**
- [ ] Çakışma: ikinci istemcide (psql) aynı satırı güncelle → Kaydet → "satır değişmiş" şeridi + satır vurgusu, **hiçbir değişiklik yazılmaz**, düzenlemeler korunur (çakışma otomatik yeniden yükleme istemez); "Yeniden yükle (düzenlemeler atılır)" onayı; silinmiş satır; `BEFORE` tetikleyicisi `RETURN NULL` → INSERT çakışma metni ("tetikleyici/kural/RLS düşürdü"); ortada kısıt ihlali (UNIQUE) → tüm değişiklikler geri alınır, PG iletisi gösterilir; satır kilidi (psql `SELECT … FOR UPDATE`) → 55P03 ipucu ve **İptal** düğmesi çalışır. **[—]**
- [ ] `outcomeUnknown` (zor tetiklenir; birim testle kapsanır; uygulama sürerken bağlantı kaybı da bu duruma düşer) metni ve yalnız yeniden yükleme. **[—]**
- [ ] Yaşam döngüsü: kirli sekme kapatma / F5 / sıralama değişimi / filtre uygulama onayı (onay penceresi açıkken F5 yeniden yüklemez); yükleme sürerken sıralama/filtre/yeniden yükleme yok sayılır (onay da sorulmaz); uygulama sürerken "Daha fazla" ve Kaydet karşılıklı dışlanır; sunucuda sekme kapanınca `idle in transaction` kalmaz (`pg_stat_activity`); sunucu bağlantısı kesilince "bağlantı kesildi" (satırlar ve düzenlemeler korunur) ve yeniden bağlanınca düzenlemeler korunur; başarısız sıralama/filtre yüklemesi satırları ve düzenlemeleri temizler (bağlantı kaybında satırlar kalır, seçim geri yüklenir); sunucu kilidi açılıp kapanınca (sunucu düzenleme) kilit şeridi güncellenir; nesne `ALTER TABLE ADD COLUMN` ile değişince `plan_changed` → "yeniden yükleyin". **[—]**
- [ ] Okuma imleci kilidi: açık veri sekmesinin imleci salt okunur bir transaction tutar (AccessShareLock + anlık görüntü; 5 dk boşta kalınca kapanır) — bu sürede kullanıcının kendi `ALTER TABLE`'ı bekler (Sorgu Aracı ile aynı, bilinen davranış); sekmeyi kapatmak kilidi bırakır. **[—]**
- [ ] Klavye/erişilebilirlik/tema: ızgara oklar/Home/End/PageUp/PageDown; tüm düzenleme komutları klavyeyle; ekran okuyucuda hücre durumu (değişti/silinecek/yeni/hata); açık/koyu tema; dar pencerede (≈1100 px) araç çubuğu taşmaz; 100k satırda kaydırma akıcı (DOM'da ~100 hücre). **[—]**
- [ ] Gizlilik: geliştirici konsolunda ve günlükte hücre değeri/SQL yok; `localStorage`'da veri yok. **[—]**

## Nesne diyalogları: Function/Procedure/Trigger/Type/Domain arka ucu (Plan 18)

Plan 18 yalnızca arka uçtur; **GUI maddeleri Plan 19 bölümündedir** (menüde bu türler henüz yok). Arka uç elle sınanmaz; Docker testleriyle (`scripts/test-matrix.ps1 -Versions 10..18 -SkipPerf`; kapsayıcılar sonda silinir) kapsanan maddelerin özeti:

- Beş tür için create / alter / drop / load gidiş-dönüşü PG 10–18'de (`routine_roundtrip`, `type_roundtrip`, `manager`): `create → load → eşit`, `alter(loaded, loaded)` boş plan (sabit nokta), `alter(old, new) → load → new`.
- Sürüm kapıları: Procedure PG 11+, `CREATE OR REPLACE TRIGGER` PG 14+ (altında DROP + CREATE), enum `ADD VALUE` transaction davranışı (PG < 12 transaction dışı), multirange PG 14+, `prosqlbody` (`BEGIN ATOMIC`) PG 14+ salt okunur.
- Gövde tek ifade ve baytı baytına (üretilmiş dolar etiketi, gövdede `$pgt$` geçse de); düşmanca ad/değerler; `;`/`--`/`\` içeren gövde.
- Salt okunur nesneler (C/internal dil, aggregate/pencere, eklentiye ait, sistem şeması, iç/klonlanmış trigger, base/array/pseudo/shell/multirange tip): `unsupported` + `editable = false`; alter/drop kodsuz `invalid`; sahte `editable` → `plan_changed`/`invalid_def`.
- Bağımlı nesne hataları (2BP01), OR REPLACE sınırı (42P13), 42809, typed-table, `LEAKPROOF` 42501 ipuçları; günlükte gövde/ad/değer yok (yakalama testi).
- Davranışlar: `OR REPLACE TRIGGER` etkinliği ORIGIN'e sıfırlar (yorum ve oid korunur); PG < 14 yeniden kurmada etkinlik + yorum yeniden yazılır; enum `ADD VALUE` zinciri PG 12–18; PG < 12 kısmi uygulama (committed raporlanır); `WHEN` `pg_get_triggerdef`'ten; `COST`/`ROWS` float4 yuvarlaması.

Bilinen sınırlar:
- `CREATE OR REPLACE` sınırları: imza (giriş argüman tipleri), dönüş tipi, giriş argüman adı, varsayılan kaldırma, OUT argüman değişimi ve Function ↔ Procedure yalnızca açık **yeniden oluştur** (DROP + CREATE, DataLoss: GRANT'lar ve bağımlılar kaybolur) ile; seçilmezse alan hatası.
- `BEGIN ATOMIC` (PG 14+) gövdeli fonksiyonlar salt okunurdur.
- Yüklenen düz `\` içeren argüman varsayılanı / `WHEN` / domain `DEFAULT`-`CHECK` ifadesi o ifadenin düzenlenmesini kapıda reddeder (kaçış için `E'…'`).
- PG < 14 (ve constraint trigger) değişikliği DROP + CREATE ile yeniden kurar (Destructive).
- PG < 12 enum `ADD VALUE` transaction dışıdır (kısmi uygulama olabilir). Enum değerleri silinemez/yeniden sıralanamaz.
- Typed table kullanan composite'te öznitelik değişimi (CASCADE) desteklenmez; tablo kolonunda kullanılan composite'in öznitelik tipi değiştirilemez (PG 0A000).
- Range'in multirange şeması modellenmez; PG 17+ adlı domain `NOT NULL` adı korunmaz; view / `INSTEAD OF` trigger'lar backlog.
- `LEAKPROOF` yalnızca süper kullanıcı verebilir (42501).

## Nesne diyalogları: Function/Procedure/Trigger/Type/Domain arayüzü (Plan 19)

Ön koşul: Docker PG 11, 13, 14+ ve 17+ için birer sunucu (sürüme bağlı maddeler için; PG 10 yalnızca Procedure hata maddesi için); bir şema, birkaç kolonlu bir tablo, dönüşü `trigger` olan bir fonksiyon, bir enum ve bir composite tip, bir domain; üretim etiketli bir sunucu kaydı (ad yazma onayı için). Tüm maddeler elle uygulanır. Gövde düzenleyicisi Plan 19'da bir `textarea` idi; Plan 23'ten beri CodeMirror'dır — gövde maddeleri için "Fonksiyon gövdesi düzenleyicisi (Plan 23)" bölümüne de bakın.

- [ ] Menü: Functions / Procedures / Trigger Functions / Types / Domains koleksiyonlarında ve tablonun Triggers koleksiyonunda **Oluştur…**; ilgili düğümlerde **Düzenle… / Yeniden adlandır… / Sil…**; Trigger Functions'tan Oluştur… Function formunu açar. Eklentiye ait ve sistem şemasındaki nesneler **salt okunur açılır** (üstte "Bu nesne buradan düzenlenemez" gerekçe şeridi, tüm denetimler kapalı); kilitli sunucuda eylemler soluk + gerekçe. **[—]**
- [ ] Function oluştur: şema, ad, dil listesi (`değer (ayrıntı)`; güvenilmez dilde uyarı), argüman satırları (Mod IN/OUT/INOUT/VARIADIC, ad, tip — tip önerileri, DEFAULT), dönüş türü (Tip / SETOF tip / TABLE (kolonlar) / trigger / void; TABLE ↔ tip geçişinde önceki giriş geri gelir; TABLE + OUT/INOUT uyarısı; ROWS yalnız set döndürürken), Volatility / STRICT / PARALLEL / COST, SET listesi → önizleme `CREATE FUNCTION`; Uygula → Functions yenilenir, sekme "Düzenle: …" başlığına geçer. **[—]**
- [ ] Gövde düzenleyicisi (**Plan 23 ile değişti:** Tab/Shift+Tab, Esc→Tab, geri al ve IME davranışı için "Fonksiyon gövdesi düzenleyicisi (Plan 23)" bölümü geçerlidir; bu maddeden yalnız dolar etiketi ve özel karakter kontrolleri uygulanır): `Tab` iki boşluk girinti ekler (seçim varsa dokunulan her satırı girintiler), `Shift+Tab` en çok iki boşluğu (ya da bir sekmeyi) geri alır; `Esc` sonra `Tab` düzenleyiciden çıkar (klavye tuzağı yok; alanın altındaki ipucu "Tab girinti ekler; düzenleyiciden çıkmak için önce Esc, ardından Tab'a basın." der); Ctrl/Alt+Tab ve IME bileşimi etkilenmez; Ctrl+Z girinti dahil geri alır; satır sonları (CRLF/LF) olduğu gibi korunur; büyük gövde (≈100 KB) akıcı ve yatay kaydırılır; gövdede `$$` ve `$pgt$` geçince önizleme geçerli dolar etiketi üretir ("Dolar tırnaklaması otomatik" notu); `;`/`--`/`\` içeren gövde olduğu gibi kalır. **[—]**
- [ ] SECURITY DEFINER işaretlenince `search_path` uyarısı görünür (yalnız kapalı→açık geçişte); LEAKPROOF'u süper kullanıcı olmayan rolle uygula → yetki hatası + "Yalnızca süper kullanıcı LEAKPROOF verebilir." ipucu. **[—]**
- [ ] Function düzenle (güvenli yol): yalnız gövde/volatility/yorum/sahip/SET değişimi → `CREATE OR REPLACE` / ALTER, "Yeniden oluşturma" bölümü görünmez; gövdesi `BEGIN ATOMIC` (PG 14+) olan fonksiyon salt okunur açılır. **[—]**
- [ ] Function yeniden oluştur: argüman tipi / adı / DEFAULT'u kaldırma / giriş sayısı ya da OUT-INOUT değişimi / dönüş tipi değişimi → "Yeniden oluşturma" bölümü ve **Yeniden oluştur (DROP + CREATE)** kutusu çıkar (yalnız bu durumda; gerekmeyince bölüm kaybolur ve işaret temizlenir), gerektiren değişikliklerin listesi + "Yeniden oluşturmada kaybolacaklar" listesi (GRANT yetkileri; bağımlı trigger/view'lar); kutu işaretsizken uygulama "yeniden oluşturmayı gerektirir" hatası verir ve **odak kutuya gider** (yalnız bir metin alanında yazmıyorsanız); işaretle → Veri kaybı onayı, üretimde ad yazma → uygulanır. **[—]**
- [ ] Bağımlı trigger varken (fonksiyonu kullanan trigger) yeniden oluştur → uygulama reddedilir, hata bağımlıları listeler ve ipucu gösterir; hiçbir şey değişmez. **[—]**
- [ ] Aşırı yüklenmiş iki fonksiyon (aynı ad, farklı argümanlar): Gezgin'den doğru olanı Düzenle… ile aç; argümanlar doğru fonksiyonun; öbürü etkilenmez. **[—]**
- [ ] Procedure (PG 11+): oluştur/düzenle; Dönüş bölümü yok, seçeneklerde yalnız SECURITY DEFINER; OUT argümanı seçilince "PG 14+" ipucu (PG 11–13'te uygulama öğretici hata verir); PG 10'da Procedure oluşturma öğretici hata verir. **[—]**
- [ ] Trigger Functions koleksiyonundan Oluştur…: dönüş türü `trigger` önceden seçili ve şablon gövde dolu; argüman listesi kapalı ("Trigger fonksiyonu argüman almaz…" notu, Ekle yok, mevcut satırlar yine de silinebilir). **[—]**
- [ ] Trigger oluştur: tablo salt okunur (`şema.tablo`), ad, BEFORE/AFTER (INSTEAD OF yok), olaylar INSERT/UPDATE/DELETE/TRUNCATE, **UPDATE OF kolonları** (yalnız UPDATE seçiliyken; kolon çipleri klavyeyle Boşluk ile seçilir), düzey FOR EACH ROW/STATEMENT, WHEN (STATEMENT'ta NEW/OLD ipucu; `\` → E'…' ipucu), fonksiyon: listeden seçim şemayı ve adı birlikte yazar, listede olmayan çift "(listede yok — elle yazıldı)" gösterir, fonksiyon adı boşken "Seçin…" görünür, şema/ad elle de yazılabilir; argüman satırları (TG_ARGV) → önizleme `CREATE TRIGGER`. **[—]**
- [ ] Trigger kapalı seçenekler (devre dışı + `title` gerekçesi + seçeneğin altında görünür gerekçe metni, ekran okuyucuda seçeneğe bağlı): TRUNCATE seçilince FOR EACH ROW kapanır; constraint trigger işaretlenince BEFORE ("Constraint trigger yalnızca AFTER olabilir."), FOR EACH STATEMENT ve TRUNCATE ("Constraint trigger TRUNCATE olayını kullanamaz.") kapanır, zamanlama AFTER + ROW'a döner; geçiş tabloları (OLD/NEW TABLE) yalnız AFTER + constraint değil + tek DML olayı + UPDATE OF yok iken açık (OLD TABLE: UPDATE/DELETE, NEW TABLE: INSERT/UPDATE); DEFERRABLE yalnız constraint trigger'da, INITIALLY DEFERRED yalnız DEFERRABLE ile. **[—]**
- [ ] Trigger düzenle: etkinlik durumu (Etkin / Yalnız replika / Her zaman / Devre dışı) değişimi; ad değişimi; yapı değişimi (olay/zamanlama/WHEN/fonksiyon/argüman) → "Trigger yeniden kurulur" notu: PG 14+ `CREATE OR REPLACE TRIGGER` (Güvenli; etkinlik ORIGIN'e döner, gerekirse yeniden yazılır), **PG 13'te DROP + CREATE → Yıkıcı onayı**, constraint trigger her sürümde DROP + CREATE (Yıkıcı); iç/klonlanmış (FK, bölüm) trigger salt okunur açılır. **[—]**
- [ ] Type — enum: oluşturma; düzenlemede değer ekleme (yeni satır **imlecin bulunduğu satırın altına**, satır odakta değilse sona; "yeni" rozeti), yüklü değeri yeniden adlandırma ("Yüklü etiket: … (RENAME VALUE)"), yüklü değerlerde **Sil ve Taşı kapalı**; yeni değer yüklü değerlerin arasına taşınabilir, yüklü ikilide Taşı kapalı; PG < 12'de yeni değer varken "ADD VALUE transaction dışında çalışır" notu; tür değiştirilemez rozeti. **[—]**
- [ ] Type — composite: öznitelik ekle (yalnız sona; yeni öznitelik yüklü olanın önüne taşınamaz, yüklüler yeniden sıralanamaz); yüklü öznitelik sil → "Veri kaybı (DataLoss)" kutusu + **Geri al**; tip/collation değiştir → satırda DataLoss uyarısı + Veri kaybı onayı (yeniden adlandırma sayılmaz); tablo kolonunda kullanılan composite'te tip değişimi → uygulama reddi + "tablo kolonunda kullanılıyor" ipucu (PG 0A000). Bilinen: tip metni karşılaştırması `int` ↔ `int4` için de DataLoss uyarısı gösterebilir (arka uç üretmez; zararsız). **[—]**
- [ ] Type — range: oluştur (SUBTYPE, opclass, collation, CANONICAL, SUBTYPE_DIFF, multirange adı; multirange PG 14+); düzenlemede tüm range alanları kapalı + "oluşturulduktan sonra değiştirilemez" ipucu; ad/şema/sahip/yorum yine değişir. Oluşturmada tür değiştirilince diğer türün alanları saklanır ve geri dönünce gelir. **[—]**
- [ ] Salt okunur tipler: base (eklentiden, ör. `citext`), array, pseudo, shell ve multirange tipi açılınca gerekçe şeridi + "Düzenlenemeyen tip" rozeti ve "Bu tip bu diyalogda düzenlenemez (ör. base, array, pseudo, shell, multirange); gerekçeler yukarıda." notu görünür; boş enum/composite editörü **görünmez**; yalnız genel bilgiler (kapalı) gösterilir. **[—]**
- [ ] Domain: oluştur (temel tip, collation, DEFAULT, NOT NULL, CHECK satırları; oluşturmada kısıt adı isteğe bağlıdır — sunucu verir); düzenlemede **temel tip ve collation kilitli** ("oluşturulduktan sonra değiştirilemez"); DEFAULT ekle/kaldır; NOT NULL açma → mevcut NULL'lu veride uygulama hatası (Yıkıcı notu), veriyi düzeltince başarılı. **[—]**
- [ ] Domain kısıtları (düzenleme): yeni kısıt ekle → ad zorunlu (adsız bırakılırsa "Düzenlemede yeni kısıtın adı zorunludur…" ön uyarısı); **NOT VALID** yalnız yeni ya da ifadesi değişmiş kısıtta görünür; ifade değişince "kaldırılıp yeniden eklenir" uyarısı; NOT VALID eklenen kısıt yeniden yüklemede "doğrulanmamış" rozetiyle görünür (ekran okuyucuda açıklamalı); **Doğrula (VALIDATE CONSTRAINT)** yalnız yüklü + doğrulanmamış + ifadesi değişmemiş kısıtta; ihlal eden veri varken hata, temizleyince başarı; kısıt adı değişimi ("Yüklü ad: … (RENAME CONSTRAINT)"); yüklü kısıt silme → DROP CONSTRAINT (Yıkıcı) + listenin altında "Kaldırılacak kısıtlar" notu ve **Geri al** (kısıt yüklü hâliyle sona döner; salt okunurda düğme yok); yeni kısıtın "yeni" rozeti ekran okuyucuda ad alanına bağlı "yeni, henüz uygulanmadı" okunur. Satır sırası değiştirilemez. **[—]**
- [ ] Domain adı/şema/sahip/yorum değişimi birlikte uygulanır; ad değişince Gezgin'deki Domains yenilenir, sekme başlığı güncellenir. **[—]**
- [ ] Salt okunur nesnede **Yeniden adlandır… / Sil…** (eklentiye ait fonksiyon, sistem şeması nesnesi, `BEGIN ATOMIC` gövdeli fonksiyon, iç trigger, base/array tipi) → açık ret iletisi (neden belirtilir), SQL çalışmaz. **[—]**
- [ ] Klavye/erişilebilirlik/tema: satır düzenleyicilerinde (argüman, TABLE kolonu, enum, composite, domain kısıtı, trigger argümanı) Ekle / Sil / taşı klavyeyle; UPDATE OF çipleri klavyeyle; gövde düzenleyicisinde klavye tuzağı yok (Esc → Tab); tüm alanlar etiketli; hatalar ekran okuyucuda okunur; açık/koyu tema; dar pencerede (≈1100 px) form taşmaz, uzun gövde yatay sayfa kaydırması yaratmaz. **[—]**
- [ ] Bilinen arayüz pürüzü (hata sayılmaz): bir satırı silince/taşıyınca o satırın eski alan hataları, bir sonraki önizleme gelene kadar eski sıra numarasında görünebilir. **[—]**
- [ ] Bilinen arayüz pürüzü: Function/Procedure "SET" listesindeki ayar düzenleyicisinin metinleri Database/Role ağırlıklıdır ("yeni oturumlarda etkili", "RESET ile sıfırlanır"); davranış doğrudur, yalnız ifade genel. **[—]**
- [ ] Trigger'da geçiş tablosu / UPDATE OF değerleri, ilgili seçenek kapanınca temizlenir ve seçenek yeniden açılınca **geri gelir** (UPDATE kapat/aç; ikinci olay aç/kapa; constraint aç/kapa). UPDATE OF çip hataları kolon adıyla gösterilir; kilitliyken çiplerde el imleci yok. **[—]**
- [ ] Gizlilik: geliştirici konsolunda ve günlükte gövde / ad / değer yok; `localStorage`/`sessionStorage`'da form verisi yok. **[—]**

## Fonksiyon gövdesi düzenleyicisi (Plan 23)

Ön koşul: Plan 19 smoke ortamı; `plpgsql`, `sql` ve (varsa) `plpython3u` dilinde birer fonksiyon; eklentiye ait bir fonksiyon (ör. `pg_trgm`) ve bir C fonksiyonu (salt okunur açılış için); satır sonları CRLF olan bir gövde (ör. psql'e Windows'ta CRLF'li dosyadan `\i` ile yüklenmiş). Gövde düzenleyicisi artık CodeMirror'dır (Plan 19 bölümündeki "textarea" ifadesi yerine bu bölüm geçerlidir); Plan 19 gövde maddeleri bu bölümle birlikte uygulanır.

- [ ] Renklendirme: `plpgsql` ve `sql` gövdede anahtar sözcük/dize/sayı/yorum renkleri Sorgu Aracı ile aynı; `plpython3u` (ve diğer diller) vurgusuz düz metin, aynı yazı tipi ve tema. Genel bölümde dili `plpgsql` → `plpython3u` → `sql` değiştirince vurgu anında değişir; imleç, seçim ve geri alma geçmişi korunur (editör yeniden kurulmaz). Satır numaraları görünür. **[—]**
- [ ] Tab / Shift+Tab: seçimsiz Tab iki boşluk girintiler (imlecin satırı), çok satırlı seçimde her satır girintilenir; Shift+Tab en çok bir girinti birimi kaldırır; Enter bulunduğu satırın kendi girintisini sürdürür (imlecin önünde/arkasında boşluk olsa da var olan metnin girintisi değişmez; satır tamamen boşsa üstteki en yakın dolu satırınki); PL/pgSQL blokları modellenmez — `BEGIN`'den sonra girinti otomatik **artmaz**, `END` yazınca otomatik **azalmaz**); parantez eşleme vurgusu; `(` yazınca kapatıcı **eklenmez**. **[—]**
- [ ] Esc → Tab çıkış: düzenleyicide Esc ardından (2 sn içinde) Tab odağı sonraki denetime taşır, Shift+Tab öncekine; Esc'ten sonra başka bir tuş basılırsa Tab yine girintiler; seçim varken Esc seçimi daraltır **ve** ardından gelen Tab yine odaktan çıkar. Altındaki ipucu "Tab girinti ekler; düzenleyiciden çıkmak için önce Esc, ardından Tab'a basın." der. Ctrl+M tab-odak kipini kalıcı açıp kapatır (CodeMirror yerleşik). **[—]**
- [ ] Salt okunur (eklentiye ait fonksiyon, C fonksiyonu, `BEGIN ATOMIC` gövde): metin seçilebilir ve Ctrl+C ile kopyalanabilir, yazma/yapıştırma/Tab girinti etkisiz; Tab **doğrudan** odaktan çıkar (Esc gerekmez); ekran okuyucu "salt okunur" okur; çerçeve soluk. **[—]**
- [ ] CRLF gövde sabit noktası: CRLF gövdeli fonksiyonu Düzenle… ile aç → hiç dokunmadan sekme kirli değildir, önizleme boş plan. Bir satır ekle → önizlemede yalnız o değişiklik; diğer satır sonları CRLF kalır (uygula → psql'de `md5(prosrc)` beklenenle aynı, ya da `\x` ile satır sonlarını kontrol). Değişikliği geri al (Ctrl+Z) → sekme yeniden temizdir. **[—]**
- [ ] Geri al / yinele: Ctrl+Z / Ctrl+Y yazma, girinti ve yapıştırmayı adım adım geri alır/yineler. **Yeniden yüklemeden sonra geri al:** gövdeyi düzenle, sonra tanımı yeniden yükle (kirli taslak onayında değişiklikleri at) → gövde sunucudaki metne döner, sekme temiz; ardından Ctrl+Z **hiçbir şey yapmaz** (eski düzenlemeler yeni metne uygulanmaz). Geçmiş **yalnız yeniden yüklenen gövde metni editördekinden farklıysa** sıfırlanır: düzenlemeden (ya da düzenlemeyi geri aldıktan sonra) yeniden yüklemede metin aynıdır, geçmiş korunur ve Ctrl+Z eski adımları geri alabilir (beklenen). Uygula sonrası yeniden yükleme: sunucudaki metin uygulanan metinle aynıysa geçmiş korunur. Yeniden yükleme kaydırma konumunu ve imleci (eşlenmiş) korur. **[—]**
- [ ] IME (Türkçe/Japonca giriş yöntemi): bileşim sırasında Tab/Esc/Enter bileşime aittir, girinti/odak değişmez. IME ile bir sözcük yaz → sözcük editörde **ve** önizlemede görünür (taslağa yazılır, sekme kirli); Ctrl+Z sözcüğü geri alır. Bileşim sürerken tanım yeniden yüklenirse: dış değişiklik geldikten **sonra** hiçbir şey bileşilmediyse (yazılmadıysa) bileşim bitince sunucudaki metin uygulanır; dış değişiklikten sonra bileşim metni girildiyse kullanıcının metni kalır (taslağa yazılır, kaybolmaz) ve sunucudaki metin uygulanmaz. **[—]**
- [ ] Etiket ve hata odaklama: "Gövde" etiketine tıklamak düzenleyiciye odaklanır; gövdeye ait alan hatası (ör. boş gövdede arka uç hatası) çerçeveyi kırmızı yapar ve ekran okuyucu hatayı, `FreeSqlNote`'u, dolar notunu ve klavye ipucunu açıklama olarak okur (`aria-describedby`); düzenleyici odaktayken çerçeve vurgu rengini alır. **[—]**
- [ ] Yeniden boyutlandırma: çerçevenin sağ-alt köşesindeki tutamaçla yükseklik büyütülüp küçültülebilir (varsayılan ≈16 rem); içerik ve satır numaraları yeni yüksekliğe uyar. **[—]**
- [ ] Tema: açık/koyu tema geçişinde arka plan, metin, satır numarası oluğu, seçim ve vurgu renkleri temaya uyar (Sorgu Aracı ile aynı tokenlar). **[—]**
- [ ] Uzun satır: satır kaydırması yok; uzun satır düzenleyici içinde yatay kaydırılır, sayfa yatay kaymaz; ≈100 KB gövdede yazma akıcı. **[—]**
- [ ] Sekme geçişi: gövdesi düzenlenmiş Function sekmesinden başka sekmeye geçip dönünce metin, imleç ve geri alma geçmişi yerinde (gizli sekme bağlı kalır); sekme kapatılınca düzenleyici temizlenir (bellek sızıntısı yok — isteğe bağlı: dev araçları bellek anlık görüntüsünde `EditorView` sayısı). **[—]**
- [ ] Paket: Function formu ilk açılışta yalnız designer ve paylaşılan CodeMirror parçası (`codemirror-setup-*.js`) iner; uygulama açılışında inmez; Sorgu Aracı ilk açılışı eskisi kadar hızlı. **[—]**
- [ ] Bilinen sınır (hata sayılmaz): tek başına `\r` satır sonuyla biten gövdede o satırın sonuna Enter, `\r` ile birleşip CRLF olur ve eklenen boş satır görünmez (Plan 19'dan beri; spec §4 Plan 23 notları). **[—]**
- [ ] Gizlilik: geliştirici konsolunda ve günlükte gövde metni yok. **[—]**

## Ana paket bölme (Plan 21)

- [ ] Inspector sekmeleri (Özellikler / DDL): fareyle geçiş; odak sekmedeyken ←/→ sekmeyi değiştirir ve odağı taşır, uçlarda sarar, Home/End çalışır; seçili olmayan sekmeye Tab ile girilmez (tabindex -1); ekran okuyucu "sekme, seçili" ve panel adını okur; görünüm (alt çizgi, renkler) eskisiyle aynı. DDL sekmesinden çıkıp dönünce DdlView yeniden kurulur (Kobalte ile aynı). **[—]**
- [ ] Tembel diyaloglar: silme onayı (ağaçtan Sil) ilk açılışta hemen görünür; odak "Vazgeç"te, Enter onaylamaz, Esc/dış tık iptal eder; peş peşe iki silme isteği sırayla çalışır. Parola istemi (parolası kayıtlı olmayan sunucuya bağlan): odak parola alanında, Enter gönderir, Esc iptal; hatalı parola sonrası yeniden istem; "parolayı kaydet" çalışır. Sorgu sekmesi kapatma (açık işlem), toplu kapatma ve ortam (dev/prod) diyalogları ilk kez açılırken görünür; Esc/Vazgeç iptal sonucu verir. Parça yüklenemezse (ağ/dosya yok simülasyonu) "Pencere yüklenemedi." bildirimi çıkar ve istek iptal olur. **[—]**
- [ ] Hata rozeti (tembel kart): hatalı bir düğümde (ör. erişilemeyen şema) kırmızı rozet hemen görünür; fareyle üzerine gelince (≈150 ms) ve klavyeyle odaklanınca hata kartı (başlık, ayrıntı, ipucu, **Tekrar dene** / nesne silinmişse **Üst düğümü yenile**) açılır; kart üzerine fare taşınınca kapanmaz, dışarı çıkınca kapanır; rozete tıklama düğümü seçip yeniden dener ve odak ağaca döner; kartın düğmesi de aynısını yapar. **[—]**
- [ ] Hata rozeti, parça yüklenemezse (ağ/dosya yok simülasyonu): rozet çalışmaya devam eder (tıklama yeniden dener, kart açılmaz), "Pencere yüklenemedi." bildirimi ret başına yalnız bir kez çıkar (çok rozet olsa da); sonraki hatalı düğümde parça yeniden denenir. Normal akışta kart parçası ilk hatalı rozet oluşunca iner; o an rozet bir kez kartlı tetikleyiciyle yer değiştirir (odak rozetteyse korunur mu kontrol edin). **[—]**
- [ ] Sağ tık menüsü (tembel, sanal çapa) — fare: bir satıra sağ tık satırı seçer ve menü işaretçinin hemen sağ-altında açılır; öğeler, gruplar, ayırıcılar, devre dışı öğeler (kilitli sunucuda nesne eylemleri soluk, üzerine gelince gerekçe) ve Query Tool satırındaki kısayol metni eskisiyle aynı. **[—]**
- [ ] Sağ tık menüsü — boş alan: seçili düğüm yokken ağacın boş alanına sağ tık menü açmaz ve tarayıcı menüsü de çıkmaz; seçili düğüm varken boş alana sağ tık (eskisi gibi) seçili düğümün menüsünü işaretçide açar. Menünün kendi üstüne sağ tık tarayıcı menüsü açmaz. **[—]**
- [ ] Sağ tık menüsü — klavye: ağaçta odak varken ContextMenu tuşu ve Shift+F10 menüyü seçili satırın sol-alt köşesinde açar (yalın F10 ve Ctrl/Alt+Shift+F10 açmaz; IME bileşimi sırasında açmaz); tuş bir kez basılınca menü bir kez açılır (titreme/yeniden konumlanma yok). Seçili satır kaydırılıp görünüm dışındaysa menü ağacın sol üstünde açılır. **[—]**
- [ ] Sağ tık menüsü — gezinme ve odak: açılınca odak menüde; ↑/↓ öğeler arasında gezer (uçlarda sarar), Enter seçer, Esc kapatır; kapanınca (Esc, dışarı tık, öğe seçimi) odak ağaca döner ve klavyeyle gezinme seçili satırdan sürer; ağacın kaydırma konumu değişmez (ağaç yeniden kurulmaz). **[—]**
- [ ] Sağ tık menüsü — ikinci sağ tık: menü açıkken başka bir satıra sağ tık menüyü kapatır ve yeni satırda, yeni işaretçi konumunda yeniden açar (tarayıcı menüsü çıkmaz); odak yeni menüde kalır. **[—]**
- [ ] Sağ tık menüsü — ilk etkileşim yarışı: uygulama açılır açılmaz ilk sağ tık menüyü (parça indikten sonra) açar, olay kaybolmaz; parça yüklenemezse (ağ/dosya yok simülasyonu) menü açılmaz, "Pencere yüklenemedi." bildirimi bir kez çıkar, sonraki sağ tık parçayı yeniden dener. **[—]**
- [ ] Sağ tık menüsü — hedef düğüm kalkınca: menü açıkken menünün düğümü ağaçtan kalkarsa (ör. silme/yenileme/sunucu kesilmesi) menü kapanır ve odak ağaca döner (boşa düşmez). **[—]**
- [ ] Boşta ısıtma: uygulama açıldıktan ≈1,5 sn sonra (ya da tarayıcı boştayken) ilk sağ tık, ilk silme onayı, ilk parola istemi ve ilk işlem diyaloğu **gecikmesiz** açılır; ağ sekmesinde (dev araçları) menü/diyalog/kart parçaları kullanıcı etkileşiminden önce iner; ısıtma hatası (parça yok simülasyonu) hiçbir bildirim göstermez. **[—]**

## Yetkiler arka ucu (Plan 20)

Plan 20 yalnızca arka uçtur; GUI maddeleri aşağıdaki "Yetkiler arayüzü (Plan 22)" bölümündedir. Arka uç elle sınanmaz; Docker testleriyle (`acl_roundtrip`, `manager`, `logging`) PG 10–18'de doğrulanır.

- Nesne yetkileri (Table/View/MV, Sequence, Function, Procedure, Schema, Database, Type, Domain) için `load → alter → apply → load` gidiş-dönüşü ve sabit nokta (`alter(loaded, loaded)` boş plan) PG 10–18'de yeşil; NULL ACL etkin gösterilir (`PUBLIC EXECUTE`, `PUBLIC CONNECT, TEMPORARY`, `PUBLIC USAGE`), ilk değişiklik ACL'yi açık yapar.
- Varsayılan yetkiler (genel ve şema kapsamı; Tables/Sequences/Functions/Types/Schemas) için yükleme/üretim/uygulama yeşil; yeni oluşturulan nesneye varsayılan yetki uygulanır; şema kapsamında `baseline` salt okunur.
- Veren ayrımı (`WITH GRANT OPTION` alan rolün verdiği yetki `foreign`'da, değişmez), `RESTRICT` (2BP01 + ipucu) / `CASCADE` (DataLoss), düşmanca ad ve imzalar, aşırı yüklenmiş fonksiyonlar, kendini kilitleme uyarıları, uygulama sonrası `ACL_WARNING`.
- Kapılar: kilitli sunucu, salt okunur nesne (`editable = false`), bayat tanım (`PLAN_CHANGED`), üretimde ad yazma onayı; günlükte rol adı/yetki/SQL yok (yakalama testi).
- Sürüm kapılı atlamalar: `MAINTAIN` yetkisi PG 17+ (PG < 17'de alan hatası), Procedure PG 11+ (PG 10'da atlanır); Procedure imza metni PG 11–13 ile 14+ arasında farklıdır (`IN a integer`).

Bilinen sınırlar:
- Kolon yetkileri **salt okunur** listelenir; başka verenlerin (grantor ≠ sahip) yetkileri **salt okunur** listelenir (veren adıyla); `GRANTED BY` yok.
- Tablespace, dil, FDW/sunucu, large object ve parametre (PG 15+ `GRANT SET`) yetkileri yok; yabancı tablo backlog.
- Tüm aggregate'ler yetki düzenlemede salt okunurdur (window fonksiyonları düzenlenebilir); sistem şeması nesneleri, dizi/multirange tipleri ve tablo satır tipleri salt okunurdur.
- PG 18 LARGE OBJECTS varsayılan yetkileri modellenmez (`unsupported` notu; tanım düzenlenebilir kalır, bu girdilere dokunulmaz).

## Yetkiler arayüzü (Plan 22)

Ön koşul: Plan 20 smoke ortamı (Docker PG; birkaç rol, tablo, görünüm, fonksiyon, aggregate; bir rolün `WITH GRANT OPTION` ile başkasına verdiği yetki; kolon yetkisi). Yetki formu tembel parçadadır (`PrivilegesForm-*.js`); ilk açılışta kısa yükleme normaldir. "Varsayılan yetkiler…" formu ayrı tembel parçadadır (`DefaultPrivilegesForm-*.js`).

- [ ] Menü görünürlüğü: "Yetkiler…" tablo, bölüm, görünüm, MV, dizi, fonksiyon, procedure, trigger fonksiyonu, şema, veritabanı, tip ve domain düğümlerinde "Yeniden adlandır…" ile "Sil…" arasında; "Varsayılan yetkiler…" yalnız veritabanı ve şemada ondan hemen sonra. İndeks, trigger, eklenti, rol, kolon/kısıt satırları, politika, tablespace ve koleksiyonlarda yok. **[—]**
- [ ] Kilit: salt okunur kilitli sunucuda iki öğe görünür ama devre dışıdır ve gerekçe ("Bu sunucu salt okunur kilitli.") gösterilir; açık sekmede kilit açılırsa sekme salt okunur olur. **[—]**
- [ ] Izgara — fare: hücre tıklaması yok → var → devredilebilir → yok döngüsü; önizleme GRANT / REVOKE / `WITH GRANT OPTION` ifadelerini gösterir; hücreyi eski hâline döndürmek kirli durumu temizler ve plan boşalır. **[—]**
- [ ] Izgara — klavye: ızgaraya Tab ile tek durak; ok tuşları, Home/End hücreler arasında gezer (kenarda sarmaz); Space/Enter durumu değiştirir; ekran okuyucu "<alıcı> — <yetki>: yok/var/devredilebilir" okur; IME bileşimi sırasında tuşlar etkisiz. **[—]**
- [ ] PUBLIC ve sahip satırında GRANT OPTION adımı yoktur (var → yok); sahip satırında "sahip" rozeti. PUBLIC satırı ızgarada ve salt okunur listelerde "PUBLIC (herkes)" olarak görünür/okunur; "PUBLIC" adlı gerçek rol "PUBLIC" olarak (ikisi aynı ızgarada ayırt edilir). **[—]**
- [ ] Alıcı ekle: datalist'te listede olmayan roller ve (PUBLIC satırı yoksa) "PUBLIC (herkes)"; Enter ya da "Ekle" satırı sona ekler, alan temizlenir; boş girişte "Alıcı adı girin.", yinelenen alıcıda "Bu alıcı zaten listede." satır içi iletisi (alan `aria-invalid`). Var olmayan rol adı yazılırsa önizleme/uygulama arka uç hatasını gösterir. **[—]**
- [ ] Alıcı kaldır: çöp kutusu satırı (tüm yetkileriyle) kaldırır ve önizlemede REVOKE çıkar; odak aynı sıradaki (yoksa önceki) satırın ilk hücresine, son satır kaldırılınca "Alıcı ekle" alanına gider. **[—]**
- [ ] CASCADE: planda REVOKE yokken onay kutusu devre dışı ("Yalnız planda REVOKE varken etkilidir."); REVOKE varken işaretlenince önizleme `CASCADE` ile yenilenir, risk veri kaybına çıkar, onay kutusu istenir; üretim etiketli sunucuda ayrıca sunucu adı yazılması istenir. Uygulama/yeniden yükleme sonrası kutu temizlenir. **[—]**
- [ ] `explicit` notu: ACL'si NULL olan nesnede (yeni fonksiyon/şema) "Varsayılan (açık ACL yok) yetkiler gösteriliyor; ilk değişiklik ACL'yi açık hâle getirir." notu ve etkin değer (ör. `PUBLIC EXECUTE`); düzenlemeden önce sekme kirli değildir. **[—]**
- [ ] Salt okunur listeler: başka verenlerin yetkileri (veren, alıcı, yetki, devredilebilir) ve kolon yetkileri (kolon, veren, alıcı, yetki) yalnız doluysa görünür; düzenlenemez. **[—]**
- [ ] Hata şeridi: hücre/satır hataları (ör. MAINTAIN PG < 17, PUBLIC'e GRANT OPTION zorlanırsa) ilgili satırın altında; diğer yollar (`object`, `foreign`, `columns`, `old.*`, bilinmeyen yetki) SQL önizlemesinin üstündeki genel şeritte. **[—]**
- [ ] `ACL_WARNING`: uygulama sonrası istenen ile gerçek ACL farklıysa (ör. başka verenin yetkisi kalıyor) "uygulama sonrası uyarılar" şeridinde görünür; tanım yeniden yüklenir. **[—]**
- [ ] Bayat tanım: sekme açıkken nesnenin yetkisi başka yerden (psql) değiştirilirse uygulama "plan değişti" ile reddedilir ve yeniden yükleme ipucu çıkar; yeniden yükleme kirli taslakta onay ister. **[—]**
- [ ] Salt okunur nesne: aggregate ve sistem şeması nesnesinde (`pg_catalog`) "Bu nesne buradan düzenlenemez" gerekçe şeridi; ızgara hücreleri, "Alıcı ekle", kaldırma ve CASCADE devre dışı. Salt okunur ızgaraya yine Tab ile girilir, ok tuşları gezer ve ekran okuyucu hücreyi "devre dışı/kullanılamaz" okur; Space/Enter durumu değiştirmez. **[—]**
- [ ] Paket: "Yetkiler…" ilk kez açıldığında ağ sekmesinde yalnız designer parçaları (`PrivilegesForm-*.js` dahil) iner; açılışta inmez. Inspector DDL sekmesi uygulama sonrası kendiliğinden yenilenmez (bilinen; düğümü yeniden seçin). **[—]**
- [ ] PUBLIC adlı gerçek rol: `CREATE ROLE "PUBLIC"` ve `CREATE ROLE "Public"` sonrası datalist'te "PUBLIC (herkes)" (sözde) ile "PUBLIC" / "Public" (gerçek roller) ayrı görünür; "PUBLIC" yazıp eklemek gerçek rolü ekler (önizlemede `TO "PUBLIC"`), "public" ya da "PUBLIC (herkes)" PUBLIC satırını ekler (`TO PUBLIC`); PUBLIC satırı varken gerçek "PUBLIC" rolü yine eklenebilir. **[—]**
- [ ] Yinelenen yetki hatası (arka uçtan `grants[i].privileges[j]` "Bu yetki bu alıcı için zaten listede.") ızgaradaki hücreye değil genel şeride düşer. **[—]**
- [ ] Varsayılan yetkiler — açma: veritabanı düğümünden "Varsayılan yetkiler…" kapsam satırında "Veritabanı geneli" ve beş bölüm (Tablolar, Diziler, Fonksiyonlar, Tipler, Şemalar); şema düğümünden "Şema: <ad>" ve dört bölüm (Şemalar yok). Rol seçici bağlı rolle açılır; kalıcı "Yalnızca bundan sonra oluşturulan nesneleri etkiler…" notu görünür. **[—]**
- [ ] Varsayılan yetkiler — rol değişimi: temiz taslakta rol seçimi tanımı hemen yeniden yükler (yükleme sırasında seçici devre dışı görünür ama odağı korur — ok tuşuyla seçim sırasında odak seçiciden düşmez, değişim yok sayılır; "Yükleniyor…"); kirli taslakta "Kaydedilmemiş değişiklikler" onayı açılır (odak Vazgeç'te); Vazgeç seçiciyi eski role döndürür ve taslak korunur, "Değişiklikleri at ve rolü değiştir" yeni rolü yükler. Art arda hızlı seçimler yarışa yol açmaz. **[—]**
- [ ] Varsayılan yetkiler — rol hatası: form açıldıktan sonra psql'de `DROP ROLE` ile silinen rol seçilirse seçicinin altında "<rol>: Seçilen rolün varsayılan yetkileri yüklenemedi; önceki rol gösteriliyor." satır içi iletisi ve üst şeritte ayrıntı; sekme kapanmaz, önceki rolün tanımı düzenlenebilir kalır. **[—]**
- [ ] Varsayılan yetkiler — kaybolan rol: başka bir role geçip psql'de o rolü `DROP ROLE` ile sil, sonra yeniden yükle → sekme kapanmaz; kapsam bağlı role düşer ve '"<rol>" rolü artık yok; bağlı rolün varsayılan yetkileri gösteriliyor.' bilgi notu görünür (sonraki rol değişiminde kaybolur). **[—]**
- [ ] Varsayılan yetkiler — kaybolan şema: şema kapsamlı sekme açıkken psql'de şemayı sil, sonra rol değiştir → sekme "nesne artık yok" (gone) olur; rol hatası satırı çıkmaz. **[—]**
- [ ] Varsayılan yetkiler — baseline: şema kapsamında her bölümün altında "Genel varsayılan (salt okunur)" ızgarası genel kapsamın değerini gösterir (ör. Fonksiyonlar'da `PUBLIC EXECUTE`); hücreleri devre dışıdır (odaklanabilir, değiştirilemez); genel kapsamda bu ızgara yoktur. Bölüm ızgarasında sahip = seçili rol (GRANT OPTION adımı yok). **[—]**
- [ ] Varsayılan yetkiler — etki: Tablolar bölümünde bir role SELECT verip uygula; aynı rol olarak (genel kapsam) ya da o şemada (şema kapsamı) yeni tablo oluştur → yeni tablonun "Yetkiler…" sekmesinde yetki görünür; mevcut tablolar değişmez. **[—]**
- [ ] Varsayılan yetkiler — `FOR ROLE` yetkisizlik: üyesi olmadığın bir rol seçip değişiklik uygula → 42501 ve varsayılan yetki ipucu (`DEFAULT_ACL_PRIVILEGE_HINT`) gösterilir. **[—]**
- [ ] Varsayılan yetkiler — PG 18: LARGE OBJECTS varsayılan girdisi olan rolde bilgi satırında "LARGE OBJECTS varsayılan yetkileri" notu (form düzenlenebilir kalır); veren rolden farklı girdi tanımı salt okunur yapar (gerekçe şeridi, tüm denetimler devre dışı). **[—]**
- [ ] Varsayılan yetkiler — klavye: bir bölüm ızgarasında (ör. Tablolar) Tab ile hücreye gir, ok tuşlarıyla bir hücreye git ve Space'e art arda bas → her basışta durum değişir, odak ve etkin hücre aynı hücrede kalır (bölüm yeniden çizilip odak kaybolmaz); başka bölümün etkin hücresi de korunur. bir bölümün "Alıcı ekle" alanına yazıp başka bölümde bir hücreyi değiştirince yazılan metin kaybolmaz; bir satır kaldırılınca odak komşu satırın ilk hücresine gider. **[—]**
- [ ] Varsayılan yetkiler — hata yolları: bölüm hücre/satır hataları ilgili bölümün ızgarasında; `sections`, `sections[i].baseline`, `old.*` genel şeritte. **[—]**
- [ ] Bilinen sınır — Inspector DDL: bir yetki uygulandıktan sonra Inspector DDL sekmesi kendiliğinden yenilenmez (eski ACL satırları görünür); düğümü yeniden seçince güncel DDL gelir. Hata değildir, takip işidir (spec §8.1). **[—]**

## Bakım işlemleri arka ucu (Plan 24)

Plan 24 yalnızca arka uçtur; GUI maddeleri "Bakım işlemleri arayüzü (Plan 25)" bölümündedir. Arka uç elle sınanmaz; Docker testleriyle (`maintenance_roundtrip`, `manager`, `logging`) PG 10–18'de doğrulanır. Sözleşme: `docs/superpowers/specs/2026-10-18-maintenance-design.md` §6.

- VACUUM (FULL'suz/FULL, FREEZE, ANALYZE, VERBOSE, SKIP_LOCKED, INDEX_CLEANUP, PARALLEL), ANALYZE, REINDEX (INDEX/TABLE/SCHEMA/DATABASE, CONCURRENTLY PG 12+) ve CLUSTER (USING) gerçekten çalışır ve etkisi doğrulanır (`last_vacuum`/`last_analyze`, relfilenode, `indisclustered`).
- `VERBOSE` çıktısı `ApplyOutcome.messages`'a düşer; tüm DDL uygulamaları (ör. `DROP … CASCADE` NOTICE'ları) ileti döndürür. Üst sınır 500 ileti, alan başına 4 KiB.
- Kilit zaman aşımı (55P03 + ipucu), iptal (57014; ileti ve pid yuvası temizliği) ve ilerleme sorgusu (`maintenance_progress`; zamanlamaya bağlı, `null` kabul) sınanır.
- Kapılar: kilitli sunucu, bayat hedef (`PLAN_CHANGED`), Destructive onayı, sistem şemasında CLUSTER/CONCURRENTLY reddi, günlükte SQL/ad/ileti metni yok.
- Sürüm kapılı atlamalar: SKIP_LOCKED/INDEX_CLEANUP/CONCURRENTLY/cluster ve create_index ilerlemesi PG 12+; PARALLEL ve analyze ilerlemesi PG 13+; INDEX_CLEANUP AUTO PG 14+; bölümlenmiş REINDEX PG 14+, bölümlenmiş CLUSTER PG 15+; ANALYZE PG 10'da parantezsiz.
- Bilinen sınırlar: bölümlenmiş indeks ve geçici şema hedefleri salt okunur; çoklu tablo/kolon listesi, `REINDEX SYSTEM`, `TABLESPACE` kapsam dışı.

## Bakım işlemleri arayüzü (Plan 25)

Ön koşul: Docker PG 10 ve PG 17 sunucuları; bir şemada büyükçe bir tablo (ör. 5 milyon satır), indeksli tablo, maddeleştirilmiş görünüm, bölümlenmiş tablo; başka bir rolün sahibi olduğu bir tablo. Diyalog tembel parçadadır (`MaintenanceDialog-*.js`); ilk açılışta kısa yükleme normaldir. Sürüm kaynağı: sunucu düğümünün sürüm metni (`ServerInfo.version`); bağlı değilse kapılar gösterilmez ve hatalar sunucudan seçenek altına gelir.

- [ ] Hedef türleri ve işlemler: tablo (VACUUM/ANALYZE/REINDEX/CLUSTER), MV (VACUUM/ANALYZE/REINDEX), indeks ve şema (REINDEX), veritabanı (VACUUM/ANALYZE/REINDEX) düğümlerinde "Bakım…" açılır; her işlem önizlenip uygulanır ve "Tamamlandı (mm:ss)" görünür. Koleksiyon, kolon ve kısıt satırlarında menü görünmez. **[—]**
- [ ] Sürüm kapıları: PG 10 sunucusunda SKIP_LOCKED, INDEX_CLEANUP, PARALLEL, CONCURRENTLY devre dışı ve "PostgreSQL N ve üzerini gerektirir" gerekçeli (gizlenmez); INDEX_CLEANUP AUTO yalnız PG 14+; PG 17'de hepsi etkin; bölümlenmiş tabloda CLUSTER PG 15+ sunulur. **[—]**
- [ ] Karşılıklı dışlama: FULL işaretlenince PARALLEL ve DISABLE_PAGE_SKIPPING devre dışı ("FULL ile birlikte kullanılamaz"); sistem nesnesinde CONCURRENTLY ve CLUSTER devre dışı. **[—]**
- [ ] VACUUM FULL onayı: risk "Yıkıcı", kilit ve disk notu görünür; "Etkisini anladım" işaretlenmeden Uygula kapalı (başlık gerekçeyi söyler); seçenek değişince onay sıfırlanır. **[—]**
- [ ] CLUSTER `USING`: varsayılan kümeleme indeksi (yoksa ilk indeks) seçili; indeksi olmayan tabloda CLUSTER devre dışı ve gerekçeli. Bir indeksle uygula, ardından aynı diyalogda "Yeniden çalıştır" → `plan_changed` vermez (hedef yeniden yüklendi). **[—]**
- [ ] REINDEX CONCURRENTLY (PG 12+): önizlemede `*_ccnew` notu; uzun bir REINDEX CONCURRENTLY sırasında İptal → "İptal edildi" ve `*_ccnew` temizleme uyarısı (DROP INDEX CONCURRENTLY önerisi). **[—]**
- [ ] VERBOSE iletileri: VACUUM VERBOSE sonrası "Sunucu iletileri (N)" listesi; veritabanı genelinde VACUUM'da sahibi olunmayan tablo WARNING'i belirgin (⚠, renkli) ve özette "N uyarı"; 500 iletiyi aşan çıktıda son satır "… ileti daha gösterilmedi". **[—]**
- [ ] Lock timeout: başka oturumda `BEGIN; LOCK TABLE t;` tutulurken VACUUM FULL (lock_timeout 1 sn) → başarısız, PG iletisi + "İpucu: Nesne başka bir oturumca kilitli…". Hedef yeniden yüklenmez; seçenekler korunur. **[—]**
- [ ] İlerleme: büyük tabloda VACUUM sırasında ilerleme çubuğu yüzde ve aşama adı (Türkçe; bilinmeyen İngilizce) gösterir; CLUSTER `writing new heap` aşamasında belirsiz çubuk + satır sayısı; geçen süre her saniye artar; Uygula ve seçenekler kilitli. **[—]**
- [ ] Yeniden yükleme yarışı: "Tamamlandı" görünür görünmez bir seçeneği değiştirip hemen Uygula'ya bas → hedef yeniden yüklenene dek seçenekler ve Uygula kapalı ("Hedef yükleniyor"); ardından yeni önizleme gelir; tek uygulama çalışır, İptal ve ilerleme paneli kaybolmaz. **[—]**
- [ ] Çalışırken kapatma: Esc ya da × → "İşlem sürüyor; iptal edilsin mi?"; Hayır → açık kalır, işlem sürer; Evet → iptal istenir, işlem bitince diyalog kapanır. Boştayken Esc hemen kapatır. **[—]**
- [ ] Hatalar: hedef yüklenemezse (ör. nesne silindi) ileti ve "Yeniden dene"; başka oturumda nesneyi değiştirip uygula → `plan_changed` bilgisi ve hedef yeniden yüklenir. **[—]**
- [ ] Klavye ve ekran okuyucu: odak diyalogda kalır; seçenekler etiketli, devre dışı gerekçesi okunur (`aria-describedby`); Enter (onay tamamsa) uygular, IME bileşiminde uygulamaz; ilerleme `progressbar` olarak okunur (yüzde ya da aşama metni); sonuç `status`, hata `alert` olarak duyurulur. **[—]**
- [ ] Kilitli sunucu: menü devre dışı ve gerekçeli; diyalog açıkken sunucu kilitlenirse Uygula kapalı ve "salt okunur kilitli" şeridi. **[—]**
- [ ] Query Tool iletileri: `SET lc_messages = 'tr_TR…'` olan bir oturumda `DO $$ BEGIN RAISE WARNING 'x'; RAISE NOTICE 'y'; END $$` → ileti önemi İngilizce (WARNING/NOTICE) görünür (Plan 25 `pgt-core` değişikliği). **[—]**

## Inspector yenileme (uygulama sonrası)

- [ ] Tabloyu seçip Inspector'da **DDL** sekmesini açın; aynı tabloda "Yetkiler…" ile bir GRANT uygulayın → DDL sekmesi düğüm yeniden seçilmeden yeni `GRANT` satırını gösterir; **Özellikler** sekmesi de yenilenir. **[—]**
- [ ] Aynı tabloda "Bakım…" ile `CLUSTER … USING <indeks>` uygulayın (diyalog açıkken ya da çalışırken kapatıp) → DDL'deki `CLUSTER ON` bilgisi güncellenir. **[—]**
- [ ] Bir nesne formunda (ör. tablo yorumu) değişiklik uygulayın → seçili düğümün DDL/özellikleri yenilenir; başarısız ya da iptal edilen uygulamada Inspector yeniden istek atmaz. **[—]**
- [ ] Metin taşıma (yalnız tembel diyaloglarda kullanılan "Vazgeç", parola istemi, editör erişilebilir adları): parola istemi, sunucu diyaloğu, onay diyalogları ve Query Tool editör/yeniden boyutlandırma etiketleri eskisi gibi görünür/okunur. **[—]**

## Yedekleme arka ucu (Plan 26)

Plan 26 yalnızca arka uçtur; GUI maddeleri Plan 27'de eklenecektir. Arka uç elle sınanmaz; birim testleri, sahte araç ikilisi ve Docker testleriyle (`crates/pgt-backup/tests/*`, `PGT_TEST_PGBIN` ile gerçek araçlar, PG 10–18) doğrulanır. Sözleşme: `docs/superpowers/specs/2026-10-18-backup-restore-design.md` §5.

- Araç bulma: `pgBinDir` ayarı, `PATH`, `Program Files\PostgreSQL\*\bin` ve pgAdmin `runtime` sırasıyla taranır; `pg_dump` sunucu sürümüne eşit ya da büyük seçilir. Geçersiz bin klasörü `settings_set_pg_bin_dir` ile reddedilir.
- Yedekleme: her format (custom/plain/directory/tar) ve kapsam (veritabanı/şema/tablo) yeni bir veritabanına geri yüklenir; tablo ve satır sayıları eşittir. Çıktı `.pgt-partial` olarak yazılır, başarıda taşınır; hata ve iptalde silinir.
- İptal: büyük tabloda iptal sonrası süreç sonlanır ve geçici dosya kalmaz; `--clean` geri yükleme, düz SQL + `psql -1` hatada geri alma, yanlış parola ipucu doğrulanır.
- Kapılar: kilitli sunucu, onay (`confirmation_required`), üretimde ek onay, `password_required`, `not_connected`, plan alan hataları (`invalid_request` + alan yolu), aynı hedefe ikinci yedek (`busy`).
- Günlükte parola, yol ve nesne adı yoktur.
- Bilinen sınırlar (Plan 27 arayüzü bunları göstermeli):
  - PG 17'den eski sunucuda 17+ araçlarla geri yükleme: `pg_restore` (hatada dur kapalı) `SET transaction_timeout` satırını atlar, veriyi yükler ve `completed_with_errors` döner ("tamamlandı, N hata"); sunucuyla aynı ana sürümden `pg_restore` kuruluysa o seçilir. 17+ `pg_dump` ile alınmış düz SQL yedek 17'den eski sunucuda `psql` ile ilk satırda durur (plan notu ve psql'e özgü ipucu: aynı ana sürüm pg_dump ya da custom format).
  - Windows ANSI kod sayfası: ASCII dışı şema/tablo adı `?` joker desenle aktarılır (belirsizse ya da denetim sorgusu hata verirse plan hatası); ASCII dışı veritabanı ya da kullanıcı adı plan hatasıdır.
  - Windows best-fit: tam genişlikte tırnak/tire (`＂`, `－`) ya da kod sayfasında olmayan karakter içeren yedek/kaynak yolu, bin klasörü ya da sertifika yolu plan hatasıdır ("Bu yol Windows kod sayfasında güvenle temsil edilemiyor; …"); `restore_inspect` bu yolda `pg_restore` çalıştırmaz. Veritabanı/kullanıcı adı ve parola da denetlenir; yürütücü başlatmadan önce aynı denetimi yineler. Türkçe karakterli yol (1254) çalışır. Elle: `C:\Temp\a＂ -h x ＂.dump` hedefiyle yedek planı hata vermeli.
  - Düz SQL geri yükleme planı psql meta komutları uyarısını gösterir.
  - `password_required` yalnız oturum parolayla açıldıysa döner.
  - İlerleme toplamı yalnız `relkind = 'r'` tabloları sayar (bölümlenmiş üst tablo, MV ve yapılandırma tablosu olmayan uzantı üyeleri hariç); yalnız şema yedeğinde toplam yoktur. Geri yüklemede yalnız şema/veri ya da oluştur seçiliyse toplam yoktur.
  - Kilit beklerken iptal edilen `pg_dump` sunucu oturumu kilit bırakılana dek kalır (takip: `pg_cancel_backend`).
  - Geri yüklemeler birbirini engellemez; yalnız aynı hedef yola yazan yedeklemeler engellenir.
  - Son taşıma başarısızsa çıktı `.pgt-partial` olarak korunur ve iletide yeri yazar.

## Yedekleme arayüzü (Plan 27)

Önkoşul: Docker'da PG 10, 16 ve 17/18 sunucuları; kurulu PostgreSQL 18 istemci araçları (mümkünse 16 da); büyükçe bir tablo (ör. 5 milyon satır), Türkçe adlı şema/tablo ve bölümlenmiş tablo; "Üretim" etiketli ve bir de kilitli sunucu kaydı. Diyaloglar tembel parçadadır (`BackupDialogs-*.js`, ilk açılışta yüklenir). GUI ajanlarca sınanamaz; aşağıdakiler elle işaretlenir.

- [ ] Menü görünürlüğü: "Yedekle…" veritabanı, şema, tablo, materialized view ve sequence düğümünde; "Geri yükle…" veritabanı ve bağlı sunucu düğümünde. Bölüm (partition) düğümünde, sistem şemalarında/nesnelerinde ve bağlı olmayan sunucuda görünmez. **[—]**
- [ ] Kilitli sunucuda "Geri yükle…" gerekçeyle ("Bu sunucu salt okunur kilitli.") devre dışı, "Yedekle…" açık. **[—]**
- [ ] Dört formatta (custom/plain/directory/tar) yedek alın: "Hedef seç…" Windows kayıt diyaloğu önerilen adla açılır (`<db>_<YYYYMMDD>_<HHmm>` + `.backup`/`.sql`/`.tar`; directory'de uzantı yok); dosya/klasör oluşur. **[—]**
- [ ] Yol seçildikten sonra format değiştirin: önerilen uzantı yeni formata döner (directory'ye geçişte atılır), kendi yazdığınız uzantı korunur; uyumsuz hedef (dosya ↔ klasör) yol alanı altında hata verir. **[—]**
- [ ] Mevcut bir dosyayı hedef seçince Windows "üzerine yazılsın mı?" sorusu çıkar; Hayır → yol seçilmez. **[—]**
- [ ] Directory formatında dolu (boş olmayan) klasör seçilince hata yol alanının altında görünür. **[—]**
- [ ] Plain seçenekleri: `--clean`/`--if-exists`/`--inserts` dışlamaları (birlikte seçilemeyenler devre dışı ve gerekçeli); sıkıştırma > 0 iken öneri `.sql.gz` olur ve not görünür. **[—]**
- [ ] Kodlama listesi açılır ve seçim komut önizlemesine yansır. **[—]**
- [ ] Büyük tabloda (≈5 milyon satır) ilerleme çubuğu, bayt ve geçen süre ilerler; yüzde 100'ü aşmaz. **[—]**
- [ ] Yalnız şema yedeğinde ilerleme çubuğu belirsizdir (`aria-valuetext`). **[—]**
- [ ] İptal: çalışan yedek "İptal ediliyor…" ile durur; hedefte geçici (`.pgt-partial`) dosya kalmaz. **[—]**
- [ ] Çalışırken Esc ya da × → "İş sürüyor; iptal edilsin mi?" onayı; "Devam et" kapatmaz, "İptal et ve kapat" sonucu bekleyip kapatır. **[—]**
- [ ] Başarıdan sonra "Klasörü göster" Gezgin'de dosyayı seçili açar; yol temizlenir ve plan yenilenir. **[—]**
- [ ] "Klasörü göster" boşluk, Türkçe karakter ve virgül içeren yolda (ör. `C:\Yedek, Şubat\ş ı.backup`) doğru dosyayı seçer. **[—]**
- [ ] Directory formatında Kaydet diyaloğu ile klasör adı seçimi: yeni (var olmayan) klasör adı yazılıp kabul edilir; "Klasörü göster" klasörü gösterir. **[—]**
- [ ] Araç ayarları bölümü: bin klasörü seç/temizle/yeniden tara; bulunan kümeler tablosunda sürüm ve pg_dump/pg_restore/psql varlığı ve seçili işareti görünür; seçim değişince plan yenilenir. **[—]**
- [ ] Geçersiz bin klasörü iletisi görünür; araç yokken `problem` metni gösterilir ve bölüm açık başlar (araç varken kapalı, özet satırında seçili araç ve sürüm). **[—]**
- [ ] PG 16 sunucu + 18 araçla yedek: sürüm bilgi/uyarı satırları ("Sunucuyla aynı ana sürümden … araç önerilir") görünür. **[—]**
- [ ] Geri yükleme kaynakları custom/directory/tar/plain: "Dosya seç…"/"Klasör seç…" sonrası inceleme göstergesi ve kaynak özeti (ilk 6 tür + "…"). **[—]**
- [ ] `.sql.gz` kaynak seçilince açıklayıcı ileti görünür (desteklenmez; gzip açılıp seçilmeli). **[—]**
- [ ] Geri yükleme hedefi: mevcut veritabanına ve "arşivdeki adla oluştur" (sunucu düğümünden açılınca veritabanı seçicisi dahil); düz SQL'de "arşivdeki adla oluştur" gerekçeyle devre dışı. **[—]**
- [ ] `--clean` açılınca veri kaybı rozeti ve onay kutusu belirir; üretim etiketli sunucuda ek olarak sunucu adı yazılmadan başlatılamaz; onay kutusu işaretliyken `clean` açılırsa onay ve yazılan ad sıfırlanır. **[—]**
- [ ] `-j` ve `-1` birbirini dışlar; tar formatında `-j` devre dışıdır. **[—]**
- [ ] PG 16 sunucuya 18 `pg_restore` ile geri yükleme "Tamamlandı, N hata" (`completed_with_errors`) gösterir ve veri yüklenmiştir. **[—]**
- [ ] İptal edilen geri yüklemede "yarım kalmış olabilir" uyarısı görünür. **[—]**
- [ ] Mevcut hedefe başarılı geri yüklemeden sonra Explorer'da açık şema/tablo listeleri güncellenir (veritabanı altındaki yüklü listeler yenilenir). **[—]**
- [ ] "Arşivdeki adla oluştur" ile başarılı geri yüklemeden sonra "Databases" altında yeni veritabanı görünür. **[—]**
- [ ] Düz SQL geri yüklemede psql meta komutları notu görünür. **[—]**
- [ ] ANSI dışı yol (`C:\Temp\a＂ -h x ＂.dump`) hedef/kaynak olarak seçilince hata yol alanının altında görünür (genel "başarısız" değil). **[—]**
- [ ] Türkçe karakterli yol (kod sayfası 1254; ör. `C:\Yedek\ş ı.backup`) ile yedek ve geri yükleme çalışır. **[—]**
- [ ] Parola ve bağlantı URL'si hiçbir yerde (önizleme, günlük, sonuç, bildirim) görünmez; önizlemede `PGPASSWORD=***`. **[—]**
- [ ] Klavye: Enter başlatır (kapı açıkken; select odaktayken ve IME bileşimi sırasında değil), Esc kapatır (çalışırken onay sorar). **[—]**
- [ ] Ekran okuyucu: ilerleme çubuğu değerleri okunur, sonuç `status` ve hata `alert` olarak duyurulur, günlük (2000 satıra dek) duyurulmaz. **[—]**
- [ ] Uzun yedekte modal kilit: iş sürerken arka plandaki Explorer/sekmeler diyalog dışında tıklanamaz; diyalog açıkken ikinci bir yedek/geri yükleme başlatılamaz (tek iş). **[—]**
- [ ] Ağ paylaşımındaki (UNC) yolda yedek sonrası "Klasörü göster": Gezgin dosyayı seçer; erişilemiyorsa hata iletisi görünür, uygulama bozulmaz. **[—]**
- [ ] Koyu/açık temada uyarı (amber) ve hata (kırmızı) kontrastı; 640 px genişlikte yatay taşma yok; uzun günlük satırı kaydırılır. **[—]**
- [ ] Gizlilik: günlük/önizleme/yol/ad `console` ve `localStorage`'a yazılmaz (geliştirici araçlarında kontrol). **[—]**

## Görsel EXPLAIN arayüzü (Plan 28)

Sözleşme: `docs/superpowers/specs/2026-10-18-visual-explain-design.md` §1. Plan sekmesi ve menü tembel QueryTab parçasındadır.

- [ ] F7 / Shift+F7: editörde imleç bir `SELECT` üzerindeyken F7 → "Plan" sekmesi açılır, ağaçta maliyetler var, gerçek süre yok (çubuklar özel maliyete göre). Shift+F7 → ANALYZE planı: özel süre çubukları, tahmin → gerçek satır, döngü; üstte Planlama/Çalışma süreleri. F7 tarayıcının "imleçle gezinme" istemini açmaz; F5 ve Ctrl+Enter eskisi gibi. Birden çok ifade seçiliyken F7 → Mesajlar'da "Plan alınamadı: Plan için tek bir ifade seçin." ve önceki plan Plan sekmesinde kalır. **[—]**
- [ ] Seçenek menüsü: "Planı göster" yanındaki ok menüyü açar; ANALYZE kapalıyken TIMING, WAL ve "Yazan ifadede geri al" devre dışı ve altında "ANALYZE ile kullanılır" yazar. PG 11 sunucusunda SETTINGS ("PostgreSQL 12 ve üstü gerekir"), WAL ("PostgreSQL 13 ve üstü gerekir") ve ANALYZE'sız BUFFERS devre dışı ve gerekçeli. Seçimler sekmeye özgüdür (başka sekmede varsayılanlar), sekme değiştirip dönünce korunur, uygulama yeniden açılınca varsayılana döner. Düğme ANALYZE seçiliyken "· ANALYZE" gösterir. **[—]**
- [ ] ANALYZE DELETE geri alındı notu: autocommit modda `DELETE FROM t WHERE id < 10` üzerinde Shift+F7 → plan gelir, Mesajlar'da geri alma notu, Plan özetinde "Geri alındı" rozeti; tabloda satırlar silinmemiştir. WHERE'siz `DELETE FROM t` ile Shift+F7 → onay diyaloğu (tehlike rozeti); Vazgeç → istek yok, plan değişmez; Çalıştır → plan gelir, satırlar yine silinmez. Üretim etiketli sunucuda yazan ifadede ANALYZE → kırmızı şeritli onay. **[—]**
- [ ] Manuel modda açık transaction notu: sekmeyi Manuel kipe alın ve bir `UPDATE … WHERE …` çalıştırın (transaction açılır); aynı tabloda Shift+F7 ile `DELETE … WHERE …` → Mesajlar'da "Etkiler açık transaction'ınızda kalır" uyarısı, ContextBar'da açık transaction sayacı sürer; Rollback ile geri alınabilir. Manuel kipte transaction yokken ANALYZE ile yazan ifade (geri alma kapalı) → transaction açık kalır ve ContextBar bunu gösterir. **[—]**
- [ ] Kilitli sunucu: salt okunur kilitli sunucuda `UPDATE …` üzerinde Shift+F7 → Mesajlar'da kilit hatası ve ipucu, onay sorulmaz; F7 (ANALYZE'sız) aynı ifadenin planını getirir. **[—]**
- [ ] İptal ve meşgul: uzun süren bir ifadede (`SELECT pg_sleep(10)`) Shift+F7 → ContextBar "Plan alınıyor…", Çalıştır/Planı göster kapalı, İptal etkin; İptal (ya da Ctrl+.) → Mesajlar'da iptal iletisi, önceki plan korunur. **[—]**
- [ ] Büyük plan: 200+ düğümlü bir plan (ör. çok bölümlü tablo üzerinde `SELECT`) → yalnız ilk 3 düzey açık başlar; en pahalı 5 düğümden derindeki birine tıklayınca yolu açılır, düğüm seçilir ve görünür kaydırılır. Arayüz donmaz. **[—]**
- [ ] F7 editör dışında: odak plan ağacında, ızgarada ya da ContextBar'dayken F7 → hiçbir şey olmaz ya da WebView2 "imleçle gezinme" istemi açılır mı? (Bilinen sınır: F7 yalnız editör odaktayken çalışır; istem açılıyorsa kaydedin.) **[—]**
- [ ] EXPLAIN sürerken sekme kapatma: `DELETE … WHERE …` üzerinde Shift+F7 ile uzun süren bir plan alınırken (ör. `pg_sleep` içeren alt sorgu) sekmeyi kapatın → istek iptal edilir, sunucuda açık transaction kalmaz (pg_stat_activity `idle`); gereksiz "açık transaction" diyaloğu görünmez. **[—]**
- [ ] EXPLAIN sürerken sekme kapatma (salt plan): `SELECT pg_sleep(10)` üzerinde Shift+F7 ile plan alınırken sekmeyi kapatın → "kapatılamadı" bildirimi çıkmaz, istek iptal edilir ve sekme kapanır. Aynısını uzun bir CSV dışa aktarımı sürerken deneyin. **[—]**
- [ ] EXPLAIN sonrası "Daha fazla": satır sınırından fazla satır döndüren bir `SELECT` çalıştırın ("Daha fazla" etkin), ardından F7 ile plan alıp Sonuçlar'a dönün → "Daha fazla" devre dışıdır; tıklanabilir olsaydı "açık imleç yok" hatası verirdi (görülmez). **[—]**
- [ ] Izgaradaki kendi EXPLAIN'iniz: `EXPLAIN (FORMAT JSON, ANALYZE) SELECT …` çalıştırın → sonuç araç çubuğunda "Planı göster" görünür; tıklayınca Plan sekmesinde açılır ("Izgaradaki EXPLAIN çıktısından açıldı"). `EXPLAIN SELECT …` (TEXT) ve diğer tek hücreli JSON sonuçlarda düğme görünmez. Editörde `EXPLAIN SELECT 1` üzerinde F7 → "İfade zaten EXPLAIN…" iletisi. **[—]**
- [ ] Ayrıntı ve ham JSON: bir düğüm seçilince ayrıntı panelinde Filter/Index Cond/Hash Cond/Output/Sort Key/Rows Removed by Filter gibi tüm anahtarlar görünür; `COSTS OFF` planında maliyet "—" (0 değil); TIMING kapalı ANALYZE'da süreler "—". CTE içeren ANALYZE planında özet ve CTE Scan ayrıntısında CTE notu; paralel planda (Gather) Gather altındaki düğümde paralel notu. "Ham JSON" sekmesi salt okunur metni gösterir, "Kopyala" panoya alır ("Kopyalandı"). Geçmiş'te EXPLAIN metni görünür (geçmiş kapalıysa yazılmaz). **[—]**
- [ ] Klavye ağacı ve ekran okuyucu: ağaca Tab ile girilir (tek sekme durağı); ↑/↓ satır, → aç / ilk çocuk, ← kapat / üst düğüm, Home/End ilk/son; Enter ayrıntı panelini açar ve odağı oraya taşır, Esc ağaca döndürür. Ekran okuyucu düğümü "ağaç öğesi, düzey N, açık/kapalı" olarak okur; sapma rozeti metin olarak ("12× az tahmin") ve süre/maliyet/satır değerleri etiketleriyle okunur, çubuklar okunmaz. IME bileşimi sırasında tuşlar ağacı gezdirmez. **[—]**
- [ ] Tema: açık ve koyu temada çubuklar, seçili satır, uyarı (sarı çerçeve) ve kritik (kırmızı) sapma rozetleri, menü ve ham JSON okunaklı; seçili satır vurgusu odak halkasından ayırt edilir. **[—]**

## Hücre görüntüleyici (Plan 31)

Sözleşme: `docs/superpowers/specs/2026-11-05-cell-viewer-design.md`. Biçim sekmeleri ve görünümler tembel parçalardadır (QueryTab, `CellViewers`, dil parçaları).

Ön koşul: yayın exe (`tauri build`); Docker PG 10 ve 18. Örnek tablo: `bytea` sütununda PNG, JPEG, GIF (animasyonlu), WebP, BMP, ICO, SVG (içinde `<script>` olan), PDF, imzasız rastgele bayt, 25 MB PNG, 70 MB bayt; `jsonb` (iç içe, büyük tamsayılı `12345678901234567890`); `text` sütununda JSON, HTML e-posta gövdesi (uzak `<img>` izleme pikseli), `<script>` içeren HTML, XML, 3 MB HTML; `xml` sütunu (belge: `<?xml …?>` + DOCTYPE; içerik parçası; `xml:space="preserve"`; CDATA; 5 MB XML); Türkçe adlı sütun. Örnek SQL: küçük dosyalar `decode('<base64>', 'base64')` ile, büyükler (25 MB PNG, 70 MB bayt, PDF) `pg_read_binary_file` yerine istemciden yüklenmiş veriyle (ör. `psql` `\lo_import` ya da parametreli INSERT) eklenir; 70 MB için `decode(repeat('AAAA', 24466602), 'base64')`, 5 MB XML için `repeat('<a>x</a>', 700000)` kullanılabilir.

- [ ] Kendiliğinden seçim: `jsonb` -> JSON, `xml` -> XML, PNG -> Görsel, PDF -> PDF, imzasız -> Metin; devre dışı sekmelerde ipucu gerekçesi görünür. **[—]**
- [ ] Sütun başına hatırlama: Onaltılık seçip satır değiştirme; başka sütun etkilenmez; yeni sorgu sekmesinde de geçerli (oturum boyu); uygulama yeniden açılınca sıfırlanır. **[—]**
- [ ] Metin sekmesi bugünkü gibi (1 MB kırpma uyarısı dahil) ve hiçbir yeni parça yüklemez (DevTools Network). **[—]**
- [ ] Onaltılık: ofset/16 bayt/ASCII hizası; 70 MB değerde ilk 16 MB notu ve akıcı kaydırma; `text` sütununda `ş` -> `C5 9F`. **[—]**
- [ ] Görsel: yedi biçim çizilir; animasyonlu GIF oynar; SVG içindeki `<script>` çalışmaz (alert/IPC yok); sığdır/gerçek boyut; boyut bilgisi; 25 MB PNG'de sınır iletisi; bozuk PNG'de "çözülemedi"; "Kaydet…" dosyası özgünle aynı (`certutil -hashfile … SHA256` karşılaştırması). **[—]**
- [ ] JSON: renklendirme açık ve koyu temada okunur; katlama; büyük tamsayı kaybolmaz; 5 MB JSON'da sınır iletisi. **[—]**
- [ ] XML: `xml` sütununda biçimlendirme ve renklendirme (açık/koyu tema), katlama; "Biçimlendir" kapalıyken özgün metin; `xml:space="preserve"` ve CDATA içeriği değişmez; `<ad>Ayşe</ad>` tek satırda; `text` sütunundaki XML'de XML ve HTML sekmeleri etkin ama Metin seçili; `text` sütununda `42` için XML gerekçeyle devre dışı; 5 MB XML'de sınır iletisi; DTD/dış varlık içeren değerde ağ isteği yok (Network). **[—]**
- [ ] HTML kaynak: biçimlendirme ve "Biçimlendir" kapalıyken özgün metin; `<script>`/`<style>` içerikleri renklenir. **[—]**
- [ ] HTML önizleme güvenliği, betikler: `<script>alert(1)</script>`, `<img src=x onerror="alert(1)">`, `<script>window.__TAURI_INTERNALS__.invoke('list_servers')</script>` ve `<script>parent.postMessage('x','*')</script>` içeren değerde hiçbir uyarı çıkmaz; DevTools Console'da yalnız sandbox engel iletileri görünür; Tauri IPC'ye **erişilemez** (uygulama günlüğünde ve Network'te `ipc.localhost` isteği yok). **[—]**
- [ ] HTML önizleme güvenliği, ağ: uzak `<img src="https://…">`, `<link rel=stylesheet href="https://…">` ve `@import` için Network'te **hiç istek yok**. **[—]**
- [ ] HTML önizleme güvenliği, gezinme: `<a href="https://example.com">` ve `<a target="_top">` tıklaması uygulamayı ya da iframe'i uzak sayfaya götürmez; `<meta http-equiv="refresh" content="0;url=https://example.com">` yönlendirmez; `<form action=…>` gönderilmez. **[—]**
- [ ] HTML önizleme güvenliği, WebView2: önizleme CSP ihlali olmadan çizilir (çizmezse durulur, sorulur). **[—]**
- [ ] HTML önizleme güvenliği, ön bağlantı ipuçları: önizlemede `<link rel="preconnect" href="https://example.com">` ve `<link rel="dns-prefetch" href="//example.com">` varken Kaynak İzleyicisi / `netstat -n` (ya da DNS istemci günlüğü) bu ana makineye bağlantı ya da DNS sorgusu göstermez; gösterirse bilinen sınır olarak kaydedilir (spec §5). **[—]**
- [ ] HTML önizleme güvenliği, boyut: 3 MB HTML'de önizleme anahtarı gerekçeyle devre dışı. **[—]**
- [ ] PDF: "Varsayılan uygulamada aç" sistemin PDF uygulamasını açar; dosya `%LOCALAPPDATA%\com.pgtools.desktop\cell-view\cell-<uuid>.pdf` altındadır; uygulama kapatılınca dosya silinir (okuyucu kapalıyken); okuyucu açıkken kapatılırsa dosya kalır ve 24 saatten eski olunca sonraki açılışta silinir; "Kaydet…" ve iptal; 65 MB PDF'de düğmeler gerekçeyle devre dışı. **[—]**
- [ ] Boş `''::xml` hücresi Metin sekmesinde "(boş dize)" notunu gösterir (bu sütun için daha önce XML elle seçilmemişse XML sekmesine geçmez; elle seçim oturum boyunca hatırlandığı için o durumda boş XML görünümü açılır). **[—]**
- [ ] 64 MB'ı aşan `bytea` PDF'i: PDF sekmesi bilgi satırı, devre dışı "Varsayılan uygulamada aç" ve "Kaydet…" düğmeleri (ipucu + görünür gerekçe) ve uyarı satırını gösterir; "Kaydet…" önerilmez. **[—]**
- [ ] Panel genişlet/daralt; dar panelde görünümler taşmaz. **[—]**
- [ ] Klavye: sekme çubuğunda Sol/Sağ/Home/End, Enter/Space seçimi, devre dışı sekme seçilmez; ekran okuyucu sekme adını ve gerekçeyi okur. **[—]**
- [ ] Gizlilik: değer, yol ya da dosya adı uygulama günlüğünde (`%LOCALAPPDATA%\com.pgtools.desktop\logs`) ve bildirimlerde görünmez. **[—]**
- [ ] Açılış süresi ve bellek Plan 21 ölçümüyle aynı aralıkta (ana paket değişmedi). **[—]**

## Şema karşılaştırma arka ucu (Plan 29)

Sözleşme: `docs/superpowers/specs/2026-10-31-schema-diff-design.md` §2 ve §6. Arayüz Plan 30'dadır; bu bölümde GUI maddesi yoktur.

- [ ] Performans hedefi (spec §4): gerçek (ağ üzerinden) bir sunucuda, taraf başına ~500 tablo / ~2.000 nesnelik iki şemayı karşılaştırın (`cargo test -p pgt-diff --test diff_roundtrip -- --ignored --nocapture` yerel ölçüm verir; ağlı sunucuda aynı fikstürü elle kurun) ve yükleme + karşılaştırmanın 10 saniyenin altında bittiğini kaydedin. Aşılırsa liste sorgularının toplu yüklemeye çevrilmesi sonraki iştir. **[—]**
- [ ] Explorer akıcılığı: büyük bir karşılaştırma sürerken Explorer ağacını açıp kapatın, sağ tık menüsü açın ve Query Tool'da sorgu çalıştırın; arayüz takılmamalı, havuz sorguları gecikmemeli (karşılaştırma ayrılmış bağlantıda koşar). **[—]**

## Şema karşılaştırma (Plan 30)

Sözleşme: `docs/superpowers/specs/2026-10-31-schema-diff-design.md` §2.8, §6 ve §7. Sekme tembel parçadadır (`DiffTabs-*.js`, `SchemaDiffView-*.js`, `ScriptDialog-*.js`); ilk açılışta iner.

Ön koşul: yayın exe (`tauri build`); Docker PG 13, 16 ve 18 sunucuları; zengin iki şema (Plan 29 `diff_roundtrip` fikstürü elle kurulabilir), Türkçe adlı şema/tablo (`Şube`, `İLÇE`), bölümlü tablo ve 2.000 nesneli büyük bir şema; "Üretim" etiketli ve salt okunur kilitli bir hedef sunucu kaydı.

- [ ] Menü görünürlüğü: "Şema karşılaştır…" şema ve veritabanı düğümünde var; sistem şemasında, tabloda ve sunucuda yok; kilitli sunucuda açık (devre dışı değil). **[—]**
- [ ] Şema düğümünden açılışta kaynak (sunucu, veritabanı, şema) dolu, hedef aynı sunucu ve veritabanında şeması boş; veritabanı düğümünden açılışta kaynak şeması boş. **[—]**
- [ ] Veritabanı düğümünden açınca ve hedefte veritabanı seçince şema seçicisi "Seçin…" gösterir (listedeki ilk şema kendiliğinden seçili görünmez); iki tarafta şema seçilince "Karşılaştır" etkinleşir. **[—]**
- [ ] Bağlı olmayan sunucu seçilince parola istemi çıkar; vazgeçilince seçici hata/gerekçe gösterir, sekme açık kalır. **[—]**
- [ ] Sunucu değişince veritabanı ve şema seçicileri, veritabanı değişince şema seçicisi sıfırlanır. **[—]**
- [ ] "↔" kaynak ile hedefi yer değiştirir. **[—]**
- [ ] Kaynak ve hedef aynı şemayken "Karşılaştır" kapalıdır ve gerekçe görünür. **[—]**
- [ ] Seçimden sonra Explorer'da sunucu bağlantısı kesilince "Karşılaştır" yeniden bağlanır (gerekirse parola istenir); parola isteminden vazgeçilince "Sunucuya bağlanılamadı." şeridi görünür, karşılaştırma başlamaz. **[—]**
- [ ] Seçili sunucu kaydı silinince "Karşılaştır" kapanır ve "Kaynak ve hedefte sunucu, veritabanı ve şema seçin." gerekçesi görünür. **[—]**
- [ ] Klavyeyle "Karşılaştır" (Enter) → düğme "İptal" olur ve odak düğmede kalır; "İptal" → "İptal ediliyor…", odak yine düğmede; iş bitince "Karşılaştır" odakta. "Karşılaştır"a çift tıklama işi iptal etmez. **[—]**
- [ ] Büyük şemada taraf başına ilerleme çubukları ilerler; "İptal" → "İptal edildi.", kısmi sonuç yok; karşılaştırma sürerken Explorer akıcı. **[—]**
- [ ] Sonuç sayıları (toplamı öğe sayısı) ve kategori filtreleri; "Aynı" varsayılan olarak gizli. **[—]**
- [ ] Arama: `ilçe` yazınca `İLÇE` bulunur. **[—]**
- [ ] Seçim: varsayılan kural (yalnız hedefte olanlar seçili değil); "Tümü" ve "Görünenler" üç durumlu kutuları; seçilemeyen öğede kutu devre dışı ve gerekçe; özet "N seçili (M görünmüyor)"; gizlenen seçili öğeler betiğe girer. **[—]**
- [ ] Sonuç varken seçici ya da seçenek değişince "Seçimler değişti; yeniden karşılaştırın." şeridi görünür ve "Betik oluştur" kapanır; liste görünür kalır. **[—]**
- [ ] Ayrıntı: renkli satır farkı ve `+`/`−` işaret sütunu; hızlı ↑/↓ sonrası doğru öğenin farkı görünür; notlar ("kolon sırası farklı", "yeniden kurulacak", "gövdede kaynak şema adı"); hata iletileri (çapraz sürüm 16 → 13 "üretilemedi"); 20.000 satır üstü farkta yan yana düz görünüm ve bilgi satırı. **[—]**
- [ ] Betik önizleme: risk rozeti, ifade sayısı, transaction metni, uyarılar; CodeMirror'da kaydırma. **[—]**
- [ ] Üretim etiketli hedefte "Hedef üretim sunucusu: ‹ad›" bandı, kilitli hedefte kilit bandı (ikisi birden olabilir); kaynak üretimken bant yok. **[—]**
- [ ] "Query Tool'da aç": hedef sunucu/veritabanında yeni sekme açılır, metin çalıştırılmamıştır; çalıştırınca mevcut risk/kilit kapıları devreye girer. **[—]**
- [ ] Etiketsiz hedef sunucuda "Query Tool'da aç": ortam istemi betik diyaloğunun üstünde açılır ve odak alır; istemden vazgeçilince sekme açılmaz, betik diyaloğu da kapanır (bilinen sınır: `openScript` başarıyı bildirmez; betik yeniden oluşturulur). **[—]**
- [ ] "Kopyala": pano betik metnini içerir, bildirim "Kopyalandı.". **[—]**
- [ ] "Kaydet…": önerilen ad; Türkçe ve ASCII dışı karakterli yol; vazgeçme (kayıt yok); var olan dosyanın üzerine yazma sorusu (Windows); bildirim "Betik kaydedildi." (yol yazılmaz). **[—]**
- [ ] Betik Query Tool'da çalıştırılıp yeniden karşılaştırılınca yalnız "Aynı" (ve seçilmeyen/elle yapılacak öğeler) kalır. **[—]**
- [ ] Karşılaştırma sürerken sekmeyi kapatma: hata ya da bildirim yok, arka uç işi iptal edilir. **[—]**
- [ ] Sekizden fazla karşılaştırma tamamlandıktan sonra (en fazla 8 sonuç tutulur; 9. karşılaştırma tamamlanınca en eskisi düşer) en eski sekmede ayrıntı/betik istenince "Sonuç artık yok …" şeridi görünür. **[—]**
- [ ] Sayfa yenileme sonrası durum: fark sekmeleri geri gelmez (kalıcı değildir). **[—]**
- [ ] Klavye (↑/↓, Boşluk, Home/End, Esc) ve ekran okuyucu (ilerleme, şeritler, satır etiketleri). **[—]**
- [ ] Parola, adres ve betik metni hiçbir bildirimde ya da konsolda (DevTools ve uygulama günlüğü) görünmez. **[—]**

## Yapay zekâ asistanı (ilk dilim)

Sözleşme: `docs/superpowers/specs/2026-11-05-ai-assistant-design.md`. Panel tembel parçadadır (`AiPane-*.js`); "Asistan" sekmesi ilk açılışta iner.

Ön koşul: yayın exe (`tauri build`); geçerli bir Anthropic API anahtarı; zengin bir şema (Türkçe adlı tablo dahil).

- [ ] Anahtar yokken "Asistan" sekmesi anahtar formunu gösterir; kaydedince form kaybolur; Windows Kimlik Bilgisi Yöneticisi'nde `pg-tools` / `ai:anthropic` kaydı oluşur; "Anahtarı sil" kaydı siler ve formu geri getirir. **[—]**
- [ ] Geçersiz anahtarla istek "API anahtarı geçersiz…" iletisini ve API'nin ayrıntısını gösterir. **[—]**
- [ ] "SQL yaz" (Ctrl+Enter): yanıt akışla gelir; istemde adı geçen tablonun kolonları doğru kullanılır; "Editöre ekle" SQL'i imleç konumuna ekler ve **çalıştırmaz**. **[—]**
- [ ] "Seçimi açıkla": seçim yoksa imleçteki ifade açıklanır. **[—]**
- [ ] Hatalı sorgu çalıştırıldıktan sonra "Hatayı düzelt": hata veren ifade ve hata metni gönderilir; hata yokken "düzeltilecek bir hata yok" iletisi çıkar. **[—]**
- [ ] "Durdur" akışı keser; sekme kapatılınca ya da sayfa yenilenince uçuştaki istek iptal olur (uygulama günlüğünde istem/yanıt metni ve anahtar görünmez, yalnız durum kodu ve belirteç sayıları). **[—]**
- [ ] Kurumsal vekil sunucu ve kurumsal kök sertifika arkasında istek çalışır (sistem vekili + işletim sistemi sertifika deposu). **[—]**
- [ ] Salt okunur sekmede "Editöre ekle" kapalıdır; "Kopyala" çalışır. **[—]**
- [ ] Çok turlu sohbet: "son 10 sipariş" → "bunu müşteri adına göre grupla" devam sorusu önceki SQL'i bilerek yanıtlanır; ikinci turun belirteç satırında girdi belirteçleri önbellekten okunur (API konsolunda `cache_read_input_tokens` > 0). **[—]**
- [ ] Sohbet sekme başınadır: iki sorgu sekmesinde ayrı sohbetler; sekme ya da panel (Sonuç ↔ Asistan) değişince geçmiş ve süren yanıt korunur. **[—]**
- [ ] "Durdur" ile kesilen tur "Bu yanıt sohbet geçmişine eklenmedi." notunu gösterir ve hemen ardından yeni soru sorulabilir (meşgul hatası yok). **[—]**
- [ ] "Yeni sohbet" geçmişi temizler; sonraki soru önceki turları bilmez. **[—]**
- [ ] 40 tur sınırında "Sohbet çok uzadı; yeni sohbet başlatın." iletisi çıkar. **[—]**
- [ ] Katalog araçları: istemde geçmeyen bir tabloyla ilgili soru ("müşterilerin e-postası nerede?") → yanıtın üstünde "Kolon arandı: email" / "Tablo incelendi: …" satırları görünür ve SQL gerçek kolon adlarını kullanır. **[—]**
- [ ] Araçlar kullanıcının açık transaction'ını etkilemez: `BEGIN; UPDATE …` çalıştırıp (commit etmeden) asistana tablo sorun; transaction durumu değişmez, sonra ROLLBACK edilebilir. **[—]**
- [ ] Bağlantısı kopmuş sunucuda araç hatası modele iletilir; asistan araçsız yanıt verir (uygulama çökmez). **[—]**
- [ ] Uygulama günlüğünde yalnız araç adı ve süre görünür; tablo adları ve araç sonuçları yazılmaz. **[—]**
- [ ] Hatalı sorgu → İletiler panelinde "Asistanla düzelt" görünür; tıklanınca Asistan paneli açılır ve "Hatayı düzelt" turu kendiliğinden gönderilir. Hata yokken düğme görünmez. **[—]**
- [ ] EXPLAIN (F7) → Plan panelinde "Planı açıkla": asistan darboğazı ve tahmin hatalarını anlatır, indeks önerisinden önce mevcut indekslere bakar. **[—]**
- [ ] Şema karşılaştırma → Betik oluştur → "Riskleri açıkla": betik hedefte yeni sekmede açılır (çalıştırılmaz), diyalog kapanır, asistan kilit/yeniden yazım/veri kaybı risklerini sıralar. Etiketsiz sunucuda ortam isteminden vazgeçilince sekme ve istek oluşmaz. **[—]**
- [ ] Veritabanı panosu → Sorgu istatistikleri → bir sorgu seç → "Asistanla iyileştir": sorgu yeni sekmede açılır, asistan istatistiklerle iyileştirme önerir. Sunucu panosunda düğme kapalıdır ve gerekçe ipucunda yazar. **[—]**
- [ ] API anahtarı yokken bir girişe tıklanınca anahtar formu çıkar; anahtar kaydedilince bekleyen istek kendiliğinden gönderilir. **[—]**
- [ ] Plan aracı: sekmede bir sorgu çalıştırdıktan sonra "bu sorgu c kolonundaki indeksi kullanır mı?" → yanıtın üstünde "Plan alındı: …" görünür ve yanıt gerçek plana dayanır. **[—]**
- [ ] Plan aracı, sekmede hiç sorgu çalıştırılmamışken ya da `BEGIN` ile açık transaction varken çalışmaz; asistan planı denetleyemediğini söyler, kullanıcının transaction'ı bozulmaz. **[—]**
- [ ] Asistan bir DELETE/UPDATE için plan aldığında satırlar değişmez (yalnız planlanır). **[—]**
- [ ] Ayarlar: Claude ve OpenRouter anahtarları ayrı ayrı kaydedilir/silinir (Kimlik Bilgisi Yöneticisi'nde `ai:anthropic`, `ai:openrouter`); özet satırı sağlayıcı · model · effort'u gösterir; ayarlar uygulama yeniden açılınca korunur (`ai.json`). **[—]**
- [ ] OpenRouter + `anthropic/claude-opus-5.5`: sohbet, katalog araçları ve plan aracı çalışır; belirteç satırı görünür. **[—]**
- [ ] OpenRouter + Claude dışı bir model (ör. bir `openai/…` modeli): yanıt gelir; araç ya da effort desteklenmezse hata ayrıntısı görünür, effort "Varsayılan" ile yeniden denenebilir. **[—]**
- [ ] Effort "En yüksek" ve "Varsayılan" arasında geçiş sohbeti bozmaz; sağlayıcı ya da model değişince sürmekte olan sohbet "yeni sohbet başlatın" der, "Yeni sohbet" sonrası çalışır. **[—]**
- [ ] Geçersiz model adı (ör. `claude-yok`) → "Model bulunamadı…" ya da sağlayıcının hata ayrıntısı; boşluklu model adı kaydedilmez. **[—]**

## Kod editörü seçim renkleri

- [ ] Koyu ve açık temada Sorgu Aracı editöründe metin seçilince seçili metin okunur; odak editörden çıkınca seçim daha soluk (gri) tonda kalır. Aynısı Inspector DDL görünümü ve fonksiyon gövdesi editöründe de geçerli. **[—]**
- [ ] İmleç bir parantezin yanındayken eşleşen parantez seçimden ayrı bir tonda ve çerçeveli görünür; eşleşmeyen parantez kırmızımsı tondadır; seçimin içindeyken de ayırt edilir. **[—]**

## Özel başlık çubuğu (pencere çerçevesi)

- [ ] Uygulama Windows çerçevesi olmadan açılır; üst çubuk (araç çubuğu) temanın rengindedir, açılışta beyaz kare ya da sonradan beliren düğme görünmez. Tema değiştirilince (sistem/açık/koyu) üst çubuk da değişir. **[—]**
- [ ] Sağ üstte küçült / ekranı kapla / kapat düğmeleri vardır; simgeler Windows simgeleridir (kutu ya da boş kare değil). Kapat üzerine gelince kırmızı olur. **[—]**
- [ ] Araç çubuğunun boş alanından sürüklenince pencere taşınır; Aero Snap (kenara/köşeye sürükleme, üst kenara sürükleyince ekranı kaplama) çalışır. Düğmeler ve filtre kutusu sürüklemeyi başlatmaz. **[—]**
- [ ] Boş alana çift tıklama ekranı kaplar / önceki boyuta getirir; ekranı kaplayınca orta düğmenin simgesi ve ipucu "Önceki boyuta getir" olur, ekranı kaplamış pencere görev çubuğunun altına taşmaz. Win+↑/↓ ve sürükleyerek geri almada simge doğru kalır. **[—]**
- [ ] Pencere kenar ve köşelerinden yeniden boyutlandırılabilir; Windows 11'de köşeler yuvarlak ve gölgelidir. **[—]**
- [ ] Kapat düğmesi açık transaction varken sistem kapat düğmesindeki gibi onay diyaloğunu gösterir; vazgeçilince pencere açık kalır. Taslaklar kaydedilir. Alt+F4 de aynı davranır. **[—]**
- [ ] Yedekleme ve geri yükleme diyalogları (komutları tembel parçaya taşındı) önceki gibi çalışır: araç algılama, plan önizlemesi, başlatma, iptal, "Gezgin'de göster", pg bin klasörü seçimi. **[—]**
- [ ] Durum çubuğunun sağ ucunda uygulama sürümü (ör. `v0.1.0`, `tauri.conf.json` ile aynı) görünür; dar pencerede soldaki durum metni kısalır, sürüm kesilmez. **[—]**
- [ ] Dashboard (komutları tembel parçaya taşındı) önceki gibi çalışır: açılış, grafikler, oturumlar, kilitler, ayarlar, hazırlanmış transaction'lar, sorgu istatistikleri, oturum iptal/sonlandırma. **[—]**

## Dağıtım: WebView2 çevrimdışı kurulum ve çerçeve koruması

- [ ] `bun run tauri build` kurulum paketini üretir (ilk derlemede Microsoft'tan WebView2 çevrimdışı kurulum dosyası indirilir); kurulum dosyası önceki sürümden yaklaşık 130 MB büyüktür. **[—]**
- [ ] WebView2 yüklü olmayan, internetsiz bir Windows Server 2019/2022'de (ya da WebView2'si kaldırılmış bir sanal makinede) kurulum WebView2'yi sessizce kurar ve uygulama açılır. **[—]**
- [ ] WebView2 zaten yüklü bir makinede kurulum ek bir şey kurmadan biter. **[—]**
- [ ] Ön yüz yüklenemezse (ör. düz `cargo build --release` exe'si, geliştirme sunucusu kapalı) pencere 3 sn sonra **Windows çerçevesiyle** görünür: taşınabilir, küçültülebilir, kapat düğmesiyle kapanır. **[—]**
- [ ] Normal açılışta (`tauri build` exe'si) çerçeve görünmez; yalnız özel başlık çubuğu vardır. **[—]**

## Nesne arama (Plan 32)

- [ ] Bağlam menüsü: "Nesne ara…" veritabanı düğümünde ve altındaki her düğümde (şema, koleksiyonlar, tablo, kolon, indeks, fonksiyon) görünür; sunucu, sunucu grubu, Roller ve Tablespace'ler (ve altları) üzerinde görünmez. Düzenleme eylemleriyle aynı grupta, Query Tool eylemlerinden sonradır. Kilitli (salt okunur) sunucuda da açıktır. **[—]**
- [ ] Diyalog başlığı "Nesne ara — `<veritabanı>` (`<sunucu>`)"; açılınca odak arama kutusundadır. Boş kutuda "En az bir karakter yazın." görünür. **[—]**
- [ ] Yazınca yaklaşık 250 ms sonra arar ("Aranıyor…" → "N sonuç"); hızlı yazımda yalnız son metnin sonuçları görünür. Enter, gecikmeyi beklemeden arar (yazım sürerken Enter eski sonuca gitmez). **[—]**
- [ ] Tür süzgeci: "Tümü" + 17 tür onay kutusu sarılan satırdadır; bir tür seçilince "Tümü" kalkar ve yalnız o tür aranır; "Tümü" yeniden seçilince süzgeç sıfırlanır; "Tümü" işaretliyken tıklamak onu kaldırmaz. Tab ve Boşluk ile kutular kullanılabilir. **[—]**
- [ ] `%` ve `_` içeren arama (ör. `a_b`, `50%`) joker sayılmaz: yalnız bu karakterleri içeren adlar döner. Büyük/küçük harf duyarsızdır. 200 karakterden uzun metin "Arama en fazla 200 karakter olabilir." der. **[—]**
- [ ] 500'den çok sonuç veren aramada (ör. tek harf, çok kolonlu veritabanı) "500 sonuç İlk 500 sonuç gösteriliyor; aramayı daraltın." görünür; liste kaydırılabilir. **[—]**
- [ ] Satırda tür adı, nesne adı ve sağda `şema.sahip` bağlamı (kolon/indeks/trigger için `şema.tablo`) vardır; sistem nesneleri soluk görünür. **[—]**
- [ ] Klavye: ↓/↑ etkin satırı değiştirir ve liste etkin satırı görünür tutar; Enter etkin sonuca gider; Esc diyaloğu kapatır ve odak önceki öğeye döner. Tek tık satırı etkinleştirir, çift tık gider. **[—]**
- [ ] Sonuca gitme: kapalı bir sunucu grubundaki, bağlı olmayan sunucunun veritabanında (önce ağaçta bağlanıp diyaloğu açın, sonra bağlantıyı kesin) arama parola sorar ya da bağlanır; sonuca gidilince diyalog kapanır, grup/sunucu/veritabanı/şema/koleksiyonlar sırayla açılır, düğüm seçili ve görünür olur, odak ağaçtadır, Inspector düğümü gösterir. Ağaç süzgeci doluysa temizlenir. **[—]**
- [ ] Kolon, indeks, kısıt, trigger ve (iç içe, başka şemadaki) bölüm sonucuna gitme doğru düğümü seçer; bölüm zinciri kök tablonun şemasından geçer. **[—]**
- [ ] Ağaç önceden yüklüyken (Tables listesi açık) Query Tool'da yeni tablo oluşturun, aramada bulun ve gidin: liste bir kez yenilenir ve yeni tablo seçilir. **[—]**
- [ ] Aramadan sonra Query Tool'da silinen nesneye gitmek "Nesne ağaçta bulunamadı; listeyi yenileyin." bildirimini gösterir (bildirimde nesne adı yok). **[—]**
- [ ] "Sistem nesnelerini göster" kapalıyken `pg_catalog`/`information_schema` nesneleri sonuçta yoktur; açıkken vardır ve gidilebilir. **[—]**
- [ ] Hafıza: diyalog kapatılıp aynı veritabanında yeniden açılınca son arama metni ve süzgeç geri gelir ve arama yinelenir; başka veritabanında boş başlar. Uygulama yeniden açılınca hatırlanmaz. **[—]**
- [ ] Ekran okuyucu (NVDA/Narrator): arama kutusu "combobox" olarak, etkin sonuç ↓/↑ ile seslendirilir; "Aranıyor…", "N sonuç", "Sonuç yok." ve hata metinleri canlı bölgeden duyurulur; tür kutuları "Türler" grubunda okunur. **[—]**
- [ ] Açık ve koyu temada diyalog, etkin satır vurgusu, soluk sistem satırları ve uyarı metni okunur. **[—]**
- [ ] Telafi (komutlar tembel parçalara taşındı) sonrası önceki gibi çalışır: Query Tool'da biçimlendirme, sözdizimi denetimi, tamamlama, EXPLAIN / görsel plan, transaction düğmeleri, CSV dışa aktarma, geçmiş listesi ve temizleme, editör/geçmiş ayarları; nesne diyaloğunda oluşturma/düzenleme/yetkiler/varsayılan yetkiler/silme; bakım; yedekleme/geri yükleme hedef seçimi; şema karşılaştırma seçicileri; sunucu diyaloğunda "Bağlantıyı sına"; pgAdmin içe aktarma. **[—]**

## Nesne diyalogları: Policy / Tablespace arka ucu (Plan 34)

Plan 34 yalnızca arka uçtur; **GUI maddeleri Plan 35 bölümündedir** (menü kancası Plan 35'te eklendi). Arka uç elle sınanmaz; Docker testleriyle (`scripts/test-matrix.ps1 -Versions 10..18 -SkipPerf`; kapsayıcılar sonda silinir, tablespace dizinleri `PGT_TEST_TS_ROOT` ile betikçe hazırlanır, atlanan test yok) kapsanan maddelerin özeti:

- Policy ve tablespace için create / alter / drop / load gidiş-dönüşü PG 10–18'de (`policy_roundtrip`, `manager`, `logging`): `create → load → eşit`, `alter(loaded, loaded)` boş plan (sabit nokta), `alter(old, new) → load → new`. Tablo `rowSecurity` bayrakları create/alter/yükleme (`table_roundtrip`; bölüm tablosu ve INHERITS çocuğu dahil) ve tablespace yetkileri (`GRANT CREATE ON TABLESPACE`, `acl_roundtrip`).
- Politika: RESTRICTIVE, PUBLIC / iki rol (sıra farkı boş plan), beş komut, ifadesiz politika uyarısı, karmaşık `USING`/`WITH CHECK` yeniden yüklemede sabit; RLS etkisi gerçek rolle (`SET ROLE`) satır sayısıyla doğrulandı (ENABLE Destructive, DISABLE Safe + uyarı).
- Yeniden kurma: komut/permissive değişimi ya da ifade kaldırma `DROP POLICY` + `CREATE POLICY` (aynı transaction, Destructive, yorum korunur); `created` yeni oid ile döner; yeniden adlandırma da `created` döner.
- Tablespace: create + comment transaction dışı; boş olmayan `DROP TABLESPACE` 55000 + ipucu, hiçbir şey değişmez; `pg_default`/`pg_global` alter/drop reddi; konum hatası (58P01) ipucu; maintenance_io_concurrency PG < 13 sürüm kapısı.
- Onay kapısı: Destructive planlar (policy drop/yeniden kurma, RLS ENABLE/FORCE, tablespace drop) yalnız `confirmation_required` ister; üretimde ek ad onayı yoktur (yalnız DataLoss ister).
- Günlükte ifade, ad ve tablespace konumu yok (yakalama testi).

Bilinen sınırlar:
- Politika `command`/`permissive` değişimi ve ifade kaldırma `ALTER POLICY` ile yapılamaz: aynı transaction'da DROP + CREATE ile yeniden kurulur (Destructive; oid değişir).
- Tablespace ifadeleri transaction dışıdır: create + comment arasında kısmi uygulama olabilir (`failed.created` dolu); geri alma yoktur.
- Yerinde tablespace (`allow_in_place_tablespaces`, boş `location`) desteklenmez; tablespace'teki nesneleri toplu taşıma yoktur.
- Tablespace `location` create-only; değiştirmek alan hatasıdır. `pg_default`/`pg_global` DDL için salt okunurdur (ACL'de yalnız `pg_global`).
- Şema karşılaştırması tablo RLS bayraklarını karşılaştırır ama **politikaları karşılaştırmaz** (backlog).
- Varsayılan yetkiler (`ALTER DEFAULT PRIVILEGES`) tablespace'i hedefleyemez (PG desteklemez).
- Politika yüklenen ifadesi düz `\` içeriyorsa yalnız o ifadenin düzenlenmesi reddedilir (kaçış için `E'…'`).

## Nesne diyalogları: Policy / Tablespace arayüzü (Plan 35)

Ön koşul: Docker PG 10, 13 ve 15+; süper kullanıcı ve süper kullanıcı olmayan iki bağlantı; konteynerde `postgres`'e ait boş bir dizin (`docker exec … mkdir -p … && chown postgres …`); politikası olan ve olmayan tablolar; üretim etiketli bir sunucu.

- [ ] Menü: Policies koleksiyonunda "Oluştur", politika düğümünde Düzenle / Yeniden adlandır / Sil görünür, Yetkiler yoktur; Tablespaces koleksiyonunda "Oluştur", tablespace düğümünde Düzenle / Yeniden adlandır / Yetkiler / Sil görünür, Varsayılan yetkiler yoktur; kilitli sunucuda eylemler kapalıdır. **[—]**
- [ ] Politika oluştur: komut değişince yasak hâle gelen USING / WITH CHECK alanı kapanır ve içeriği temizlenir (`insert` → USING, `select`/`delete` → WITH CHECK); RESTRICTIVE seçilebilir; roller eklenir/kaldırılır, boş liste "PUBLIC (herkes)" demektir; ifadesiz politikada önizleme uyarısı çıkar; RLS kapalı tabloda uyarı çıkar. **[—]**
- [ ] Politika düzenle: yalnız ifade/rol değişimi → Güvenli tek `ALTER POLICY`; komut/tür değişimi ya da ifade kaldırma → "yeniden kurulur" notu + Yıkıcı onay; üretim etiketli sunucuda ad yazma **istenmez**; yeniden adlandırma sonrası sekme başlığı ve ağaç güncellenir. **[—]**
- [ ] Politika sil: Yıkıcı onay istenir, CASCADE kutusu yoktur. **[—]**
- [ ] Hatalı ifade (ör. `USING (`): alan hatası `USING` alanının altında görünür. **[—]**
- [ ] Tablo diyaloğunda RLS: "Satır güvenliği (RLS)" bölümünde aç/zorla işaretlenince Yıkıcı notu, kapatılınca "politikaları devre dışı kalır" uyarısı görünür; RLS kapalıyken yalnız FORCE işaretlenirse Yıkıcı notu yerine bilgi notu "FORCE yalnız satır güvenliği açıkken etkilidir." çıkar; create'te not yoktur. **[—]**
- [ ] Açık politika sekmesi, tablonun RLS/ad/şema değişiminden sonra yenilenir; sekme kirliyse taslak ezilmez ve "yeniden yükle" ipucu görünür; başka tablonun politika sekmesi etkilenmez. **[—]**
- [ ] Tablespace oluştur: süper kullanıcıyla başarılı + yorum yazılır; süper kullanıcı olmayanla 42501 ipucu; olmayan dizin → konum ipucu; kullanılan dizin → 55006 ipucu; `pg_` önekli ad alan hatası; göreli yol alan hatası. **[—]**
- [ ] Tablespace düzenle: ad, sahip, seçenek SET/RESET ve yorum değişir; konum salt okunurdur; PG 10–12'de `maintenance_io_concurrency` alan hatası verir; biçim uyarıları (sayı değil, tamsayı değil, negatif, 0–1000 dışı) gönderimi engellemez. **[—]**
- [ ] `pg_default` / `pg_global`: form salt okunur ve gerekçeler listelenir; Yeniden adlandır ve Sil açık ret iletisi verir. **[—]**
- [ ] Boş olmayan tablespace silme → 55000 ipucu, hiçbir şey değişmez. **[—]**
- [ ] Tablespace yetkileri: CREATE ver / geri al; `pg_global` salt okunurdur. **[—]**
- [ ] Tablespace hata toast'unda konum görünmez; PG iletisi yalnız sekmedeki hata alanında görünür. **[—]**
- [ ] Klavye/erişilebilirlik/tema: çip kaldırma klavyeyle yapılır, radio grupları klavyeyle gezilir, açık ve koyu temada okunur, dar pencerede (≈1100 px) taşma yoktur. **[—]**
- [ ] Uzantıya ait tablonun (ya da sistem şemasındaki tablonun) politikası salt okunur açılır ve gerekçeler listelenir; yeniden adlandırma ve silme açık iletiyle reddedilir. **[—]**
- [ ] Telafi (`qtMore` ve `qtCancel` tembel modüle taşındı) sonrası önceki gibi çalışır: Query Tool "daha fazla satır" ve iptal, CSV dışa aktarma iptali (ExportUi `qtCancel` kullanır), veri düzenleyicisi sayfalaması. **[—]**

Ölçümler (Plan 35 sonu): index-*.js = 126553 B (taban 126582 B; tavan 126553 B), başlangıç kümesi 154226 B (taban 154255 B; tavan 154226 B; yalnız düşürüldü), mapDeps = 43 girdi; index.html yalnızca solid/web önyükler. Telafi: `qtMore` + `qtCancel` → tembel `src/ipc/qt-more-commands.ts` (yalnız `qtMore` 10 B yetmedi). PolicyForm-*.js = 12514 B; TablespaceForm-*.js = 6147 B; TableForm-*.js = 65483 B; TypeInput-*.js = 20275 B (tablo RLS metinleri bu ortak tembel parçada). Ana pakette yok: "Politika aynı transaction içinde yeniden kurulur" (PolicyForm-*.js'te).

## Nesne diyalogları: Bölüm arka ucu (Plan 36)

Plan 36 yalnızca arka uçtur; **GUI maddeleri "Nesne diyalogları: Bölüm arayüzü (Plan 37)" bölümündedir**. Arka uç elle sınanmaz; Docker testleriyle (`scripts/test-matrix.ps1 -Versions 10..18 -SkipPerf`; kapsayıcılar sonda silinir) kapsanan maddelerin özeti:

- Bölüm create / attach / sınır değiştirme / ayırma (normal, `CONCURRENTLY`, `FINALIZE`) ve yükleme PG 10–18'de (`partition_roundtrip`, `manager`, `logging`): range, list, hash ve default sınırları, `MINVALUE`/`MAXVALUE`, çok anahtarlı range; `create → load → eşit`, `alter(loaded, loaded)` boş plan (sabit nokta), `alter(old, new) → load → new`.
- Sınır ayrıştırma sabit noktası her stratejide; PG 10–11'de sınır değerleri ham yazılır (üst düzey virgül içeren değer `bound.*[i]` alan hatası), PG 12+'da `wrap`'lı.
- Sınır değiştirme atomik: aynı transaction'da `DETACH` + `ATTACH` (Destructive + not); sınır dışı satır varsa 23514 + ipucu.
- Ayırma tabloyu ve satırları korur; `CONCURRENTLY`/`FINALIZE` transaction dışıdır (PG 14+); DEFAULT bölüm varken `CONCURRENTLY` 55000 + ipucu ve hiçbir şey değişmez; yarım kalmış ayırma (`detachPending`) yalnız `FINALIZE`.
- Onay kapısı: tüm planlar en çok Destructive; yalnız `confirmation_required`, üretimde ek ad onayı yoktur.
- `ddl_defaults` (Partition: tüm stratejiler; bölümsüz tablo `invalid`; olmayan tablo `not_found`), `created` (create/attach dolu; alter/drop boş), `attachable_tables` lookup'ı (en çok 5000, dışlamalar), hedef alanları `partition` ve `tablesRefreshNodeId`.
- Günlükte sınır değeri, tablo adı, yorum ve SQL yok (yakalama testi).

Bilinen sınırlar:
- Farklı şemaya bağlanan/ayrılan tablonun **şema `tables` koleksiyonu yenilenmez** (hedef yalnız üst tablonun şemasını bilir; kimlik ayrıştırma yasaktır).
- Yarım kalmış ayırma (`detachPending`) yalnız `FINALIZE` ile tamamlanır; o durumda ayırma isteği `FINALIZE`'a dönüşür, sınır değiştirme reddedilir.
- Bölüm tablosunun sahip / yorum / tablespace / alt bölümleme özellikleri **Tablo diyaloğundadır**; Partition alter'ı bunları yazmaz (alan hatası). Ad ve şema da Tablo diyaloğunda değişir.
- PG < 12'de bölüm sınırı değeri tek bir sabit olmalıdır (üst düzey virgül ve parantezli ifade yok).
- `CONCURRENTLY` ve `FINALIZE` PG 14+; `default` bölüm ve HASH PG 11+.
- Eklentiye ait bölüm tablosu ve ayrıştırılamayan sınır salt okunur açılır (eklentiye ait yol yalnız SQL'de, Docker testi yok).
- Şema karşılaştırması bölüm sınırlarını ayrıca karşılaştırmaz.

Elle kontrol (arayüz Plan 37 bölümünde):
- [ ] Bölüm oluştur / bağla / sınır değiştir / ayır diyalogları, menü kancası ve `partitions` koleksiyonu yenilemesi (üst tablo + şema `tables`). **[—]**
- [ ] Bölüm bağla açılır listesi (`attachable_tables`) ve `CONCURRENTLY` / `FINALIZE` seçenekleri ile 23514 / 42P17 / 55000 ipuçlarının arayüzde görünmesi. **[—]**
- [ ] Ölçüm: ana paket 126,553 B, başlangıç 154,226 B (Plan 36'da değişmedi; Plan 37 telafi ister). **[—]**

## Nesne diyalogları: Bölüm arayüzü (Plan 37)

Ön koşul: Docker PG 10, 11, 13 ve 14+; RANGE (iki anahtarlı), LIST ve HASH bölümlü tablolar; bağlanabilir sıradan bir tablo; üretim etiketli bir sunucu.

- [ ] Menü: Partitions koleksiyonunda "Oluştur…"; bölüm düğümünde Düzenle / Yeniden adlandır / Yetkiler / Bölüm sınırı… / Bölümü ayır… / Sil görünür; şema altındaki (bölüm olmayan) tabloda Bölüm sınırı ve Bölümü ayır yoktur; kilitli sunucuda eylemler kapalıdır. **[—]**
- [ ] Bölüm oluştur: RANGE iki anahtarda MINVALUE/MAXVALUE seçilir; LIST'te NULL dahil değerler girilir; HASH (PG 11+) modulus/remainder; DEFAULT bölüm (PG 11+); alt bölümleme (strateji + anahtarlar); tablespace, sahip ve yorum yazılır; uygulama sonrası hem Partitions hem şemanın Tables koleksiyonu yenilenir ve sekme alter kipine döner. **[—]**
- [ ] Var olan tabloyu bağla ("Oluştur…" içindeki kip radio grubu): liste yalnız uygun tabloları gösterir; Yıkıcı onay istenir, üretimde ad yazma istenmez; sınır dışı satır varsa 23514 ipucu, çakışan sınırda 42P17 ipucu görünür. **[—]**
- [ ] Bölüm sınırı…: sınır değişince "ayrılıp yeniden bağlanır" notu + Yıkıcı onay; yeni sınır çakışırsa bölüm eski sınırıyla kalır (aynı transaction); değişiklik yoksa plan boştur. **[—]**
- [ ] PG 10–11'de ifade ya da yorumlu (üst düzey virgüllü) sınır değeri ilgili alanda hata verir. **[—]**
- [ ] Bölümü ayır…: normal ayırma; CONCURRENTLY (PG 14+); DEFAULT bölüm varken CONCURRENTLY → 55000 ipucu ve hiçbir şey değişmez; PG 13'te CONCURRENTLY alan hatası; ayrılan tablo şemanın Tables listesinde görünür (aynı şema). **[—]**
- [ ] Yarım kalmış ayırma (`detachPending`): ayırma diyaloğunda yalnız FINALIZE notu görünür, Bölüm sınırı formu kapalıdır. **[—]**
- [ ] Salt okunur bölüm (ayrıştırılamayan sınır ya da eklentiye ait): form gerekçeli salt okunur açılır, ayırma kapalıdır. **[—]**
- [ ] Bilinen sınır: farklı şemaya bağlanan/ayrılan tablonun şema listesi elle yenilenir (hedef yalnız üst tablonun şemasını bilir). **[—]**
- [ ] Klavye/erişilebilirlik/tema: RANGE satır etiketleri okunur, LIST satırı klavyeyle silinir, kip radio grubu klavyeyle gezilir, açık ve koyu temada okunur, dar pencerede (≈1100 px) taşma yoktur. **[—]**
- [ ] Telafi (`qtRun`, `ddlTargetOf`, `settingsGet` tembel modüllere taşındı) sonrası önceki gibi çalışır: Query Tool çalıştırma, Tablo/Veri/Bakım/Yedek/Şema karşılaştırma açılışları, Yedekleme ayarları; hata kartında "Tekrar dene" / "Üst düğümü yenile" metinleri. **[—]**

Ölçümler (Plan 37 sonu): index-*.js = 126415 B (taban 126553 B; tavan 126415 B), başlangıç kümesi 154088 B (taban 154226 B; tavan 154088 B; yalnız düşürüldü). Telafi: `qtRun` → `src/ipc/qt-more-commands.ts`, `ddlTargetOf` → `src/ipc/ddl-commands.ts`, `settingsGet` → yeni `src/ipc/settings-commands.ts`, hata kartı metinleri (`gone`/`retry`/`refreshParent`) → `src/features/explorer/error-badge-card-text.ts`. PartitionForm-*.js = 22712 B; DropDialog-*.js = 7827 B; DesignerView-*.js = 28599 B; TableForm-*.js = 65483 B. Ana pakette yok: `ddl_target_of`, `settings_get`, `qt_run`, "Tekrar dene", bölüm ayırma metinleri.


## Explorer: FDW / Publication / Subscription düğümleri (Plan 38)

Ön koşul: Docker PG (tercihen 10, 13 ve 16+); `postgres_fdw` ile bir FDW/server/user mapping/foreign table (sunucu seçeneklerinde ve mapping'de `password` olsun); birkaç publication; ikinci veritabanına `connect = false` ile bir subscription (bağlantı dizgesinde parola); `SUPERUSER` olmayan bir rol.

- [ ] Ağaç yerleşimi ve sırası: veritabanı altında Schemas, Extensions, Foreign Data Wrappers, Publications, Subscriptions; FDW → Foreign Servers → User Mappings; şema altında Materialized Views'ten sonra Foreign Tables. Tables listesinde foreign table yoktur. **[—]**
- [ ] İkonlar: FDW, server, user mapping, foreign table, publication, subscription ayrı simgeler; koleksiyonlar soluk klasör; var olan simgeler (bölümlü tablo, PK kolon, group rol) değişmemiş. **[—]**
- [ ] Özellikler ve DDL'de parola maskesi: server/user mapping/FDW seçeneklerinde `password` ve subscription bağlantısında parola `********`; ham değer hiçbir yerde (Özellikler, Inspector DDL, DDL kopyası, arama) görünmez. **[—]**
- [ ] Yetkisiz (süper kullanıcı olmayan) kullanıcıyla subscription: hata toast'u yok; bağlantı satırında "görüntülemek için yetki gerekir" notu, DDL'de `CONNECTION '********'`; user mapping seçeneklerinde aynı not. PG 10–13'te başka veritabanında aynı adlı abonelik varsa o abonelik listelenmez (öbürleri görünür). **[—]**
- [ ] Foreign table kolonları: düğüm altında kolon listesi açılır; kolon Özellikler ve DDL (`ALTER FOREIGN TABLE … ADD COLUMN`) çalışır. **[—]**
- [ ] Arama sonuçlarından düğüme gitme: foreign table, foreign server, publication ve subscription türleri süzgeçte etiketleriyle görünür; sonuca çift tık ağaçta ilgili düğümü açar (foreign server FDW altında). Foreign table kolonları aranmaz. **[—]**
- [ ] Eklentiye ait FDW (ör. `postgres_fdw`) işaretlidir ve salt okunur davranır. **[—]**
- [ ] "Nitelikli adı kopyala": foreign table için `şema.ad`; FDW, server, publication, subscription için yalnız ad; user mapping'de öğe yok. Inspector başlığında tür etiketleri (özellikle Indexes, RLS Policies, Partitions, Login/Group Roles) önceki gibi. **[—]**
- [ ] Koyu ve açık temada simgeler/notlar okunur; dar pencerede (≈1100 px) taşma yoktur. **[—]**

Ölçümler (Plan 38 sonu): index-*.js = 126132 B (önceki 126415 B), başlangıç kümesi 153805 B (önceki 154088 B; tavanlar yalnız düşürüldü). Telafi: ikon `switch` → `node-icon.ts` tablosu; `labels.ts` koleksiyon etiketleri tekilden `+ "s"` türetimi (düzensizler `PLURAL`). Ana pakette yok: "Foreign server" arama etiketi (yalnız tembel `SearchDialog` parçasında). Tam matris (PG 10–18) bu bütünleşik adımda yeniden koşulmadı: Görev 4 yalnız ön yüzdür ve Docker davranışını etkilemez; matris son olarak 5ff9bf5'te yeşildi (1930 geçti / 0 başarısız; port tabanı 55600 kopyasıyla, bkz. spec §13).

## Nesne diyalogları: FDW / Server / User Mapping / Foreign Table arka ucu (Plan 39a)

Bu planda yalnız arka uç vardır; diyalog ve menü Plan 40a bölümündedir. GUI maddeleri bu yüzden `[—]` işaretlidir. Arka uç davranışı Docker matrisiyle (PG 10–18) doğrulanır (`crates/pgt-ddl/tests/fdw_roundtrip.rs`); ayrıntı `docs/testing.md` ve spec §14.

Ön koşul (Plan 40 sonrası): Docker PG (tercihen 10, 13 ve 16+); `postgres_fdw` eklentisi; kendi FDW'niz (`NO HANDLER`) ve loopback bir server; USAGE yetkisi olmayan süper kullanıcı dışı bir rol.

- [ ] FDW: oluştur / seçenek ekle-değiştir-sil / HANDLER ve VALIDATOR değiştir (Destructive onayı ve notları) / yeniden adlandır / sil. Eklentiye ait `postgres_fdw` salt okunurdur (alter ve drop reddedilir, gerekçe ad içermez). **[—]**
- [ ] Server: FDW altında oluştur, `password` alanıyla parola ver; önizlemede parola ifadesi `********` ve uyarı "Değer sunucuya düz metin olarak gider…"; uygula → parola istenir, boş bırakılırsa "gizli değer girilmedi" hatası. "Query Tool'da aç" parola ifadesi olan planda kapalıdır. **[—]**
- [ ] Server: parolayı değiştir (`SET`), kaldır (`clear`), yeniden adlandır + parola aynı planda; `sslpassword` gibi `*password` anahtarı olan server salt okunur görünür. **[—]**
- [ ] User Mapping: `PUBLIC` ve adlı rol için oluştur (parola ile), seçenek düzenle, sil; CASCADE seçeneği yoktur. USAGE'sız rolle açılan, seçenekleri okunamayan mapping salt okunur olur ve silinemez. **[—]**
- [ ] Foreign Table: kolon (tip, NOT NULL, varsayılan, collation, kolon seçenekleri) ve tablo seçenekleriyle oluştur; kolon yeniden adlandır, tip değiştir (varsayılanlı kolonda da çalışır), kolon ekle/sil; kolon sırası değiştirilemez; a↔b ad takası alan hatasıdır. **[—]**
- [ ] Foreign Table salt okunurları: INHERITS (alt ve üst), PARTITION OF, üretilmiş kolon, CHECK kısıtı olan foreign table'lar düzenlenemez. **[—]**
- [ ] DROP: CASCADE'siz Destructive onayı; FDW/Server/Foreign Table CASCADE'te DataLoss (üretim bağlantısında ek onay). **[—]**
- [ ] Hata ipuçları: bağlı server varken FDW silme (2BP01; PG'nin kendi ipucu), süper kullanıcı olmadan FDW oluşturma (42501), geçersiz seçenek adı (HV00D). **[—]**
- [ ] Açılır listeler: FDW handler/validator (yerleşik `postgresql_fdw_validator` dahil) ve foreign table için server listesi dolar. **[—]**

**Bilinen sınırlar:**

- Yalnız `password` anahtarı gizli olarak düzenlenir; `sslpassword` vb. `*password` anahtarları nesneyi salt okunur yapar.
- Parola sunucuya düz metin gider; sunucu günlüğüne (`log_statement`) ve `pg_stat_statements`'a düşebilir (önizlemede uyarı gösterilir).
- **Parola içeren planlarda sunucu NOTICE/WARNING metinleri kaybolur:** yalnız severity ve SQLSTATE görünür, metin sabittir ("Gizli değer içeren planda sunucu iletisi gizlendi."). Bilinçli güvenlik ödünleşimidir: bir event trigger parolayı NOTICE ile yankılayabilir. Parola ifadesi başarısız olursa hata iletisi de sabittir (SQLSTATE korunur).
- Foreign table kolon yorumları modellenmez (alter dokunmaz, korunur); kolon sırası değiştirilemez.
- Server'ın FDW'si, server türü, mapping'in rolü ve foreign table'ın server'ı değiştirilemez (yeniden oluşturma gerekir).
- FDW/server/foreign table yetkileri (`GRANT USAGE …`) Plan 20 matrisinde yoktur; `IMPORT FOREIGN SCHEMA` backlog'dadır.

Ölçümler (Plan 39a sonu): index-*.js = 126132 B, başlangıç kümesi 153805 B (değişmedi; ön yüz dosyası değişmedi). Tam matris (PG 10–18, `-SkipPerf`, port tabanı 55600 kopyasıyla) Görev 7'de `2d88849` üzerinde 2007 geçti / 0 başarısız; Görev 8 yalnız belge içerdiğinden yeniden koşulmadı.

## Nesne diyalogları: Publication / Subscription arka ucu (Plan 39b)

Bu planda yalnız arka uç vardır; diyalog ve menü Plan 40b bölümündedir. GUI maddeleri bu yüzden `[—]` işaretlidir. Arka uç davranışı Docker matrisiyle (PG 10–18) doğrulanır (`crates/pgt-ddl/tests/pub_sub_roundtrip.rs`); ayrıntı `docs/testing.md` ve spec §15.

Ön koşul (Plan 40b sonrası): `wal_level = logical` olan iki Docker PG (yayıncı ve abone; tercihen 10, 13, 16 ve 17+); yayıncıda tablo ve yayın; süper kullanıcı olmayan bir rol.

- [ ] Publication: tablo (kolon listesi ve satır süzgeci `WHERE`, PG 15+), şema (`TABLES IN SCHEMA`), `publish` işlemleri, via root ve `publish_generated_columns` (PG 18) ile oluştur; tablo ekle/çıkar, yeniden adlandır, sil. Tablolar her zaman `ONLY` ile yazılır. **[—]**
- [ ] Publication riskleri: tablo ya da şema çıkarma, bir `publish` işlemini kapatma ve DROP Destructive onayı ister; işlem açma Safe'tir. Kolon listesi + `TABLES IN SCHEMA` birlikte ve eski sürümde (PG < 15) kolon/WHERE alan hatasıdır. **[—]**
- [ ] Subscription: bağlantı dizgesi alanı (parola türünde, tek satır) ile oluştur; önizlemede `CONNECTION '********'` ve düz metin uyarısı; değer girilmezse "bağlantı dizgesi girilmedi" hatası. "Query Tool'da aç" kapalıdır. **[—]**
- [ ] Subscription düzenleme: bağlantı dizgesini yeniden gir (`CONNECTION`, tam dizge), yayın listesini değiştir (uyarı: yeni tablolar REFRESH ile eşitlenir), `DISABLE`/`ENABLE`, `synchronous_commit` vb. `SET`; REFRESH PUBLICATION eylemi (Destructive; devre dışı abonelikte seçilemez). **[—]**
- [ ] Slot: slotlu abonelikte slot değişimi önce aboneliği devre dışı bırakmayı ister; mevcut slottan ayrılmak Destructive, slotsuz abonelikte slot atamak Safe. PG 17+ failover devre dışı abonelik ve slot ister. **[—]**
- [ ] Subscription silme: "Slotu bırakarak sil" kutusu; yayıncıya bağlanılamıyorsa normal silme başarısız olur ve ipucu bu kutuyu önerir. Publication/Subscription silmede CASCADE seçeneği yoktur. **[—]**
- [ ] PG 10–13 kısıtlı rol: Inspector görünür, diyalog satır içi yetki hatası. PG 14+ kısıtlı rolde abonelik düzenlenebilir ve bağlantı maskesi boş görünür. **[—]**
- [ ] Hata ipuçları: süper kullanıcı olmadan abonelik oluşturma ve `FOR ALL TABLES` yayını (42501), PG 10–12'de bölümlenmiş tabloyu yayına ekleme (0A000), devre dışı abonelikte REFRESH. **[—]**

**Bilinen sınırlar:**

- Aynı PostgreSQL kümesindeki yayıncıya `create_slot = true` ile oluşturma askıda kalır (planda uyarı gösterilir); slotu yayıncıda önceden oluşturup "Slot oluştur"u kapatın.
- Bağlantı dizgesi kısmi düzenlenemez (tam dizge yeniden girilir); `two_phase` yalnız oluşturmada ayarlanır; `ALTER SUBSCRIPTION … SKIP`, `ADD/DROP PUBLICATION` yoktur; `SET PUBLICATION` her sürümde `WITH (refresh = false)` ile yazılır (PG 10 `SKIP REFRESH` kaldırıldı).
- Yayın tabloları her zaman `ONLY` ile yazılır.
- Bağlantı dizgesi sunucuya düz metin gider; sunucu günlüğüne (`log_statement`) ve `pg_stat_statements`'a düşebilir. Bağlantı dizgesi içeren planlarda sunucu NOTICE/WARNING metinleri sabit metinle değiştirilir; gizli olmayan planlarda (slotlu DROP, REFRESH) PG iletisi adres içerebilir.
- Publication/Subscription yetkileri (`GRANT`) Plan 20 matrisinde yoktur.
- Tablo eşitleme (tablesync) slotları yayıncıda kalabilir; `keepSlot` ile silmede uzak slot elle silinmelidir.

Ölçümler (Plan 39b sonu): index-*.js = 126132 B, başlangıç kümesi 153805 B (değişmedi). Tam matris (PG 10–18, `-SkipPerf`, port tabanı 55600 kopyasıyla) Görev 7'de `a335f7d` üzerinde 2075 geçti / 0 başarısız; Görev 8 yalnız belge içerdiğinden yeniden koşulmadı.


## Nesne diyalogları: FDW / Server / User Mapping / Foreign Table arayüzü (Plan 40a)

Ön koşul: Docker PG 10, 13 ve 16+; `CREATE EXTENSION postgres_fdw`; kendi FDW'niz (`CREATE FOREIGN DATA WRAPPER my_fdw`, NO HANDLER); loopback server (`host 127.0.0.1`, aynı konteyner); bir süper kullanıcı ve USAGE yetkisi olmayan süper kullanıcı dışı bir rol; üretim etiketli bir sunucu bağlantısı; INHERITS'li ve CHECK'li bir foreign table. Publications/Subscriptions'da henüz designer eylemi yok (Plan 40b'de geldi). Bileşen DOM testi altyapısı yoktur (jsdom/happy-dom yok): odak, vurgu ve geri al davranışları yalnız elle doğrulanır.

**Menü ve silme onayı:**

- [ ] Menü: FDWs / Foreign Servers / User Mappings / Foreign Tables koleksiyonlarında "Oluştur…"; FDW, server ve foreign table düğümünde Düzenle / Yeniden adlandır / Sil; Yetkiler, Bakım ve Yedekle yok. User mapping'de Yeniden adlandır **yok**. Foreign table kolonunda yalnız Düzenle. Publications / Subscriptions'ta henüz designer eylemi yok. Kilitli sunucuda eylemler gerekçeli kapalı. **[—]**
- [ ] Sunucu silme onayı (telafi A ile taşınan metinler): başlık "Sunucu silinsin mi?", ileti sunucu adını içerir, "Sil" kırmızı, odak "Vazgeç"te; Vazgeç/Esc silmez, Sil siler. **[—]**

**FDW:**

- [ ] Oluştur: NO HANDLER, `pg_catalog.postgresql_fdw_validator` seçilebilir, seçenek ekle; süper kullanıcı olmayan rolle 42501 ipucu. Lookup hatasında yalnız "(yok)" ve mevcut değer görünür. **[—]**
- [ ] Düzenle: handler/validator değişince iki Yıkıcı not ve onay; seçenek SET/ADD/DROP tek ifade olarak planda; yeniden adlandırma sonrası sekme başlığı ve ağaç güncellenir; Explorer'dan "Yeniden adlandır" ile açılışta ad alanı odaklanır. **[—]**
- [ ] `postgres_fdw` (eklentiye ait): gerekçe şeridi, tüm denetimler kapalı; altındaki server düzenlenebilir. **[—]**
- [ ] Sil: CASCADE kutusu; işaretlenince önizleme yenilenir, onay sıfırlanır, DataLoss olur ve üretim sunucusunda ad yazma kapısı çıkar; bağlı server varken CASCADE'siz silme → 2BP01 Türkçe ipucu. **[—]**

**Foreign Server:**

- [ ] FDW altında oluştur: FDW salt okunur (`parentOid` bağlamı), tür düzenlenebilir; alter'da tür salt okunur + ipucu; sürüm boşaltma → `VERSION NULL`. **[—]**
- [ ] Seçenekler: `password` yazınca "Parola için parola alanını kullanın." uyarısı (engellemez) ve arka uç alan hatası; `sslpassword`'lü server salt okunur gerekçeli. **[—]**
- [ ] postgres_fdw server'ında parola: HV00D ipucu ve sabit gizli hata iletisi. Sil: CASCADE kutusu. **[—]**

**User Mapping:**

- [ ] PUBLIC ve rol için oluştur: rol listesinde ilk "PUBLIC (tüm roller)"; PUBLIC seçiliyken önizleme `FOR PUBLIC`, rol seçilince `FOR "rol"`; server alanı salt okunur. `user` seçeneği + parola. **[—]**
- [ ] Alter'da rol salt okunur + ipucu; parola tanımlıyken "Parolayı kaldır" sunulur, değilken sunulmaz. **[—]**
- [ ] Seçenekleri okunamayan eşleme (başka rolün eşlemesi, server sahibi olmayan bağlantı): salt okunur notlu, tüm denetimler kapalı; silme reddi diyalog şeridinde. **[—]**
- [ ] Sil: CASCADE kutusu **yok**; diyalogdaki ad düğüm etiketi (`PUBLIC`/rol). **[—]**
- [ ] Loopback eşleme ile foreign table'dan `SELECT` çalışır (parola doğru gitti). **[—]**

**Gizli değer (server ve user mapping parolası):**

- [ ] Parola alanı noktalıdır (`type=password`, `autocomplete=new-password`); tek alan (rol düzenleyicisindeki iki alan değişmedi, kapı "Parolayı iki alana aynı girin."). **[—]**
- [ ] Önizlemede `********`; Kopyala ve "Query Tool'da aç" kapalı; düz metin uyarısı (`log_statement`) planda görünür. **[—]**
- [ ] Değer girilmeden Uygula kapalı, gerekçe "Parolayı girin."; boşa silince "Değer boş olamaz."; 8192 bayt üstü "Değer çok uzun."; alan açılışta ileti göstermez. **[—]**
- [ ] Niyet "Değiştirme"ye dönünce alan boşalır ve Uygula yeniden kapanır; yeniden "Parola ayarla" seçince alan boş gelir. **[—]**
- [ ] Başarılı uygulama, Yeniden yükle, sekme kapatma ve sunucu bağlantısı kesilmesi sonrası alan boş; **başarısız** uygulamada değer yeniden deneme için korunur. **[—]**
- [ ] DevTools (geliştirici yapısı) Application sekmesinde `localStorage`/`sessionStorage`'da değer yok; konsolda ve hata toast'unda/sekme hata alanında değer yok (sabit ileti). **[—]**
- [ ] Alter'da durum satırı ("Parola tanımlı" / "Parola tanımlı değil"); "Parolayı kaldır" yalnız parola tanımlıyken ve seçilince "Kaydedilen parola sunucudan kaldırılır." notu. **[—]**
- [ ] Ekran okuyucu: fieldset legend, radio grubu ("Parola yok/ayarla/kaldır"), alanın `aria-describedby` gizlilik notu. **[—]**

**Seçenek düzenleyicisi (OptionsEditor):**

- [ ] Seçenek ekle: yeni satır sona eklenir, ad alanı odaklanır. Yüklü satırın adı değişince "Ad değişince seçenek kaldırılıp yeniden eklenir." notu görünür ve Kaldırılacaklar'a düşmez. Yüklü satırı sil → Kaldırılacaklar'da görünür, Geri al özgün ad/değerle sona döner. **[—]**
- [ ] Uyarılar Uygula'yı **engellemez**: boş ad, `a=b`, yinelenen ad (yalnız ikinci satırda; `A`/`a` uyarısız), gizli anahtar (`password`, `sslpassword`: Server/User Mapping'de "Parola için parola alanını kullanın.", diğerlerinde "Gizli seçenekler buradan düzenlenemez."), NUL, 8192 bayt. **[—]**
- [ ] Gizli anahtarlı satırın değer alanı `type=password` ile maskelidir (ekranda düz görünmez). **[—]**
- [ ] Arka uç `options[i].name` hatası doğru satırda; ekle/sil sonrası kayma yok; liste düzeyi `options` hatası listenin altında. Salt okunur formda tüm denetimler kapalı. **[—]**

**Foreign Table:**

- [ ] Oluştur: şema varsayılanı bağlamdan; server listesi `ad (fdw)` biçiminde; server seçilmezse arka uç alan hatası; kolon ekle/tip/NOT NULL/DEFAULT/COLLATE; kolon seçeneği `column_name`, tablo seçeneği `table_name`; kolonsuz foreign table oluşturulabilir. **[—]**
- [ ] Kolon ekle yalnız sona ekler; yukarı/aşağı düğmesi yoktur, ipucu görünür. **[—]**
- [ ] Yüklü kolonu sil → "Kaldırılacak kolonlar"da not; Geri al kolonu **özgün konuma** (yeni kolonlardan önce) ve özgün değerleriyle döndürür; ad alanı odaklanır. **[—]**
- [ ] Tip ya da collation değişince "Uzak veri dönüştürülmez…" notu; yalnız ad değişiminde not yok. a↔b ad takası alan hatası verir; kolon sırası hatası genel şeritte görünür. **[—]**
- [ ] Kolon seçenekleri: ekle/sil/geri al; `columns[i].options[j]` hataları doğru satırda. **[—]**
- [ ] Kolon düğümünden Düzenle: sekme başlığı foreign table adı; doğru satır (`attnum`) kaydırılır, odaklanır ve vurgulanır; düzenleme yapınca vurgu kalkar; aynı tablonun açık sekmesi varsa etkinleşir ve odak taşınır. Taslakta olmayan kolonda "Bu kolon tanımda bulunamadı (yeniden yükleyin)." **[—]**
- [ ] Alter: server alanı salt okunur + ipucu; `SET SCHEMA` sonrası yeni şemanın (yüklüyse) Foreign Tables koleksiyonu yenilenir; uygulamadan sonra Columns koleksiyonu ve üst koleksiyon yenilenir; yeniden adlandırmada sekme başlığı güncellenir. **[—]**
- [ ] INHERITS / PARTITION OF / üretilmiş kolon / CHECK'li foreign table: gerekçeler listelenir, tüm denetimler (kolon seçenekleri dahil) kapalı; kolon odağı yine satırı vurgular. **[—]**
- [ ] Sil: CASCADE kutusu (yerel veri yok notu). **[—]**

**Klavye, erişilebilirlik ve tema:**

- [ ] Seçenek ve kolon satırlarında Sil/Geri al klavyeyle erişilir ve anlamlı `aria-label` taşır; parola radio grubu klavyeyle çalışır. **[—]**
- [ ] Açık ve koyu temada vurgu halkası, notlar, uyarı ve salt okunur şeritler doğru görünür; dar pencere (≈1100 px) bozulmaz. **[—]**

**Bilinen sınırlar:**

- Yalnız `password` anahtarı gizli düzenlenir; diğer `*password` anahtarlı nesneler salt okunurdur. Seçenek düzenleyicisinin gizli anahtar kuralı arka uçtakinden biraz geniştir (güvenli yönde).
- Foreign table kolonları yeniden sıralanamaz; yeni kolonlar sona eklenir, silinen kolon geri alınca özgün konumuna döner.
- Bileşen DOM testi yoktur; `SecretField` yaşam döngüsü DOM'suz `secret-input.ts` ile test edildi.
- Son düzeltme turunda ele alınacak: user mapping rol listesi yalnız tam `public`/`none`'ı elemeli (büyük harfli `"PUBLIC"` rolü şimdilik gizli); `strings-designer.ts` içindeki eski `formMissing` yorumu.

Ölçümler (Plan 40a sonu): index-*.js = 126006 B (önceki 126132 B), başlangıç kümesi 153679 B (önceki 153805 B); pay sıfır (tavanlar 126,006 / 153,679); `__vite__mapDeps` 44 girdi, açılış `modulepreload` yalnız `solid` + `web`. Telafi A: sunucu silme onayı metinleri `ServerDeleteConfirmView` / `server-delete-text.ts`'e taşındı (net −126 B). Telafi B (menü etiketleri → `menu-labels.ts`, ≈ −800 B) Plan 40b'ye kaldı. Testler: `npm run test` 2334 geçti (2203'ten Plan 40a boyunca); `cargo test --workspace` (Docker'sız) 2078 geçti / 0 başarısız / 2 yok sayıldı; `typecheck`, `build`, `bundle:check`, `clippy -D warnings` temiz. Rust kodu değişmedi.


## Nesne diyalogları: Publication / Subscription arayüzü (Plan 40b)

Ön koşul: `wal_level = logical` ve `max_replication_slots` / `max_wal_senders` ≥ 10 olan **iki** Docker PG (yayıncı ve abone; tercihen 16+ ve 17+; sürüm kapıları için ayrıca PG 10, 13 ve 14); yayıncıda kolonlu tablo, bölümlü tablo, iki şema ve iki yayın; süper kullanıcı olmayan bir rol; üretim etiketli bir sunucu bağlantısı; varsa eklentiye ait bir yayın (salt okunur denemesi). Bileşen DOM testi altyapısı yoktur (jsdom/happy-dom yok): odak, geri al ve gizli alan davranışları yalnız elle doğrulanır.

- [ ] Menü: Publications/Subscriptions koleksiyonlarında Oluştur; düğümlerde Düzenle / Yeniden adlandır / Sil; Yetkiler, Bakım, Yedekle ve REFRESH menü öğesi yok; kilitli sunucuda kapalı; diğer menü etiketleri ve `Ctrl+Alt+Q` kısayolu önceki gibi (telafi B gerilemesi; ilk sağ tıkta etiketler gecikmesiz ve tam görünür). **[—]**
- [ ] Publication oluştur: FOR ALL TABLES (süper kullanıcı notu; süper kullanıcı olmayanla 42501 ipucu; işaretleyince tablo ve şema listeleri boşalır, bölümler gizlenir). **[—]**
- [ ] Publication oluştur: seçili tablolar (seçicide ekli tablo kapalı), kolon listesi, WHERE süzgeci (serbest SQL notu), TABLES IN SCHEMA; kolon listesi + şema uyarısı ve arka uç alan hatası; `publish` kutuları; via root; `publish_generated_columns` (PG 18). **[—]**
- [ ] Sürüm kapıları: PG 10'da TRUNCATE, PG 12'de via root, PG 14'te kolon listesi / WHERE / şema → ilgili alanda alan hatası; alanlar gizlenmez, etiketlerde "PG xx+" ipucu vardır. **[—]**
- [ ] Publication düzenle: tablo çıkar + Geri al (özgün kolon/süzgeçle sona döner); kolon/süzgeç değişimi notu ve DROP + ADD çifti; şema çıkarma ve işlem kapatma Yıkıcı onay ister, işlem açma Safe; alter'da FOR ALL TABLES salt okunur ("Bu yayın tüm tabloları kapsar."); ad değişimi sonrası sekme başlığı ve ağaç; Sil Destructive (CASCADE kutusu yok). **[—]**
- [ ] Subscription oluştur: bağlantı dizgesi tek satır ve noktalı, radio grubu yok; değer girilmeden Uygula kapalı ("Bağlantı dizgesini girin."); önizlemede `CONNECTION '********'`, Kopyala ve Query Tool'da aç kapalı; başarılı oluşturma sonrası alan boş. **[—]**
- [ ] Subscription oluştur yan etkileri: `connect` kapatılınca etkin / slot oluştur / veri kopyala kapanır; "Slot yok" ile slot adı ve etkin kapanır; "Slot yok" kapatılınca özgün slot adı geri gelir ve slot beklemedeyken devre dışı/slot uyarıları görünmez; aynı küme yayıncıda uyarı; süper kullanıcı olmayanla 42501 ipucu; slot adı uyarıları (büyük harf/tire, 64 bayt). **[—]**
- [ ] Subscription düzenle: maskeli mevcut bağlantı (yalnız parola gizli) ve altındaki ipucu; "Dizgede parola var/yok"; "Kaldır" seçeneği yok; yeni dizge ile CONNECTION; create-yalnız alanlar (createSlot, copyData, connect) çizilmez; `two_phase` salt okunur. **[—]**
- [ ] Subscription düzenle: yayın çipi ekle/çıkar (Enter ve düğme, boş ve yinelenen eklenmez, `publications[i]` hatası doğru çipte) + REFRESH önerisi; "Yayınları yenile" kutusu ve `copy_data` alt kutusu (varsayılan `!twoPhase`), transaction dışı rozet; kutu kapanınca önizleme eski haline döner ve sekme kirli görünmez; devre dışı abonelikte yenileme uyarısı ve alan hatası; `two_phase` açık abonelikte copy_data uyarısı. **[—]**
- [ ] Subscription düzenle: etkin abonelikte slot adı değişimi "devre dışı bırakın" uyarısı ve aynı alter'da DISABLE ile geçer; eski slotun kaldığı notu; PG 17+ failover (slotsuz → uyarı); PG 16+ `password_required` ipucu ve 2F003. **[—]**
- [ ] Subscription sil: "Slotu bırakarak sil" kutusu ve uzak/tablesync slot ipucu; yayıncı kapalıyken normal silme başarısız + ipucu kutuyu önerir, kutuyla silme başarılı; slotlu silmede "transaction dışı" rozeti; CASCADE kutusu yok; diğer silme diyalogları (şema CASCADE, veritabanı FORCE, bölüm CONCURRENTLY) aynen. **[—]**
- [ ] Silme önizlemesi: "transaction dışı" rozeti tüm türlerde görünür (DROP DATABASE, DETACH CONCURRENTLY, slotlu DROP SUBSCRIPTION); sıradan transaction içi DROP'ta görünmez. **[—]**
- [ ] Okuma izni: PG 10–13 kısıtlı rolde Düzenle → satır içi "Aboneliği görüntülemek için yetki gerekir." (toast yok); Sil diyaloğunda da satır içi; Inspector nesneyi gösterir; PG 14+ kısıtlı rolde form açılır, maske yerine "görüntülenemiyor" notu. **[—]**
- [ ] Gizli değer: DevTools'ta (geliştirici yapısı) `localStorage` / `sessionStorage`'da dizge yok; hata toast'unda ve sekme hata alanında dizge yok (sabit gizli ileti); sekme kapatma / yeniden yükleme sonrası alan boş. **[—]**
- [ ] Salt okunur: eklentiye ait yayın ve kilitli/salt okunur sekmede tüm denetimler (SecretField, seçici, çipler) kapalı. **[—]**
- [ ] Klavye / erişilebilirlik / tema: çip ve tablo satırı Sil / Geri al klavyeyle ve anlamlı `aria-label`; `publish` ve oluşturma seçenekleri `fieldset`; açık / koyu tema; dar pencere (≈1100 px) bozulmaz. **[—]**

**Bilinen sınırlar:**

- `keepSlot` kutusu `noSlot` aboneliğinde görünür ama etkisizdir.
- Yalnız boşluktan oluşan WHERE metni süzgeç olarak temizlenir.
- Bileşen DOM testi yoktur; davranış model/denetleyici testleri ve bu liste ile doğrulanır.

Ölçümler (Plan 40b sonu): index-*.js = 125191 B (önceki 126006 B), başlangıç kümesi 152864 B (önceki 153679 B); pay sıfır (tavanlar 125,191 / 152,864); `__vite__mapDeps` 44 girdi, açılış `modulepreload` yalnız `solid` + `web`. Telafi B (menü etiketleri → `menu-labels.ts`) uygulandı (−815 B); Task 2–6 ana paketi değiştirmedi. Testler: `npm run test` 2443 geçti (121 dosya; Plan 40a sonunda 2334); `cargo test --workspace` (Docker'sız) 2078 geçti / 0 başarısız / 2 yok sayıldı; `typecheck`, `build`, `bundle:check`, `clippy -D warnings` temiz. Rust kodu değişmedi.

## CSV içe/dışa aktarma arka ucu (Plan 33a)

Bu planda yalnız arka uç vardır: `crates/pgt-csv` ve `src-tauri/src/csv.rs` içindeki altı `csv_*` komutu. Menü ve diyaloglar Plan 33b'dedir. Spec §8'deki elle maddeler 33b'nin "CSV içe/dışa aktarma (Plan 33b)" bölümünde `[—]` olarak yer alır. Bu bölüm yalnız arka ucun bilinen sınırlarını listeler. Arka uç davranışı Docker matrisiyle (PG 10–18) doğrulanır. Sözleşme spec `2026-11-28-csv-import-export-design.md` §13'tedir; testler `docs/testing.md` "CSV içe/dışa aktarma testleri (Plan 33a)" bölümündedir.

**Bilinen sınırlar:**

- **Tek transaction:** içe aktarma ya hep ya hiçtir. Parçalı commit yoktur. Büyük dosyada WAL yükleme boyunca büyür; plan bunu `NOTE_SINGLE_TX` notuyla söyler.
- **TRUNCATE kilidi:** "Önce tabloyu boşalt" tabloyu yükleme bitene dek `ACCESS EXCLUSIVE` kilitler; okuyucular da bekler (`NOTE_TRUNCATE_LOCK`). Başka bir oturum tabloyu tutuyorsa iş `lockTimeoutMs` (varsayılan 5 sn) sonra 55P03 ile biter. `CASCADE` ve `RESTART IDENTITY` yoktur.
- **RLS'li tabloya COPY yok:** RLS etkin ve rol RLS'yi atlamıyorsa (sahip değil ya da FORCE açık, süper kullanıcı değil, `BYPASSRLS` yok) PG yüklemeyi 0A000 ile reddeder. Plan bunu `NOTE_RLS` ile önceden söyler. INSERT yedek yolu backlog'dadır.
- **İstemci-yalnız çok baytlı kodlamalar yok:** SJIS, BIG5, GBK, UHC, GB18030 ve JOHAB desteklenmez. İzin listesi şunlardır: UTF8, LATIN1, LATIN5, LATIN9, WIN1250, WIN1251, WIN1252, WIN1254. Yanlış seçilmiş tek baytlı kodlama hata vermez, yanlış harf yazar; tek savunma önizlemedir.
- **Dışa aktarma satır sonu LF'dir** (`\n`). Query Tool dışa aktarması `\r\n` yazar. CRLF seçeneği yoktur.
- **`GENERATED ALWAYS` kimlik kolonu:** COPY değeri doğrudan yazar ve sequence ilerlemez. Sonraki INSERT'ler çakışabilir (`NOTE_IDENTITY_ALWAYS`). `setval` önerisi yoktur.
- **`FORCE_NULL` yok:** tırnaklı boş alan (`""`) her zaman boş dizgedir, NULL sayılmaz. `FORCE_NOT_NULL` ve `DEFAULT` (PG 16+) seçenekleri de yoktur.
- **Hatalı satır atlama yok:** `ON_ERROR ignore` (PG 17+) ve `REJECT_LIMIT` (PG 18+) kullanılmaz. İlk hatada bütün yükleme geri alınır.
- INSERT yetkisiz rol sunucuya gitmez. Arka uç eşleme alan hatası verir ("Bu kolona yazma yetkiniz yok."); arayüz yetkisiz kolonları seçicide sunmadığı için bunun yerine "Bu tabloya INSERT yetkiniz yok" şeridini gösterir (Plan 33b). 42501 ipucu yalnız istemcinin göremediği yetkilerde çıkar (TRUNCATE, sequence `USAGE`).
- Hatalı kayıt göstergesi PG 10–11'de (çoklu ekleme tamponunda çok satırlı alan) ve PG 10–13'te (`escape = quote` + tırnak içinde NUL baytı) kayabilir. Ayrıntı spec §13.7'dedir.
- PG'nin COPY hatası istemciye `finish`'te ulaşır. Büyük dosyada hata ancak dosya sonunda bildirilir.
- Dışa aktarmada `rename` Windows paylaşım/kilit ihlalinde (32/33; AV ya da dizinleyici `.tmp`'yi tutuyor) 5 × 100 ms yeniden denenir; sürerse "Hedef dosya başka bir uygulamada açık; kapatıp yeniden deneyin." verir. Excel'in açık tuttuğu hedef ise bu makinede 5 (erişim reddi) döndürdü; o durum bugün "Dosya yazılırken hata oluştu; hedef dosyaya dokunulmadı." verir (spec §13.2, takip kararı).
- `\` ve `.` ayırıcı olarak seçilemez ("Ayırıcı ters bölü (\) ya da nokta (.) olamaz."): PG 10–17'de iki alanlı bir kayıt tam `\.` satırı olur ve yükleme orada sessizce biterdi (spec §13.6).
- Başlatmadan hemen sonra (iş kaydından önce) gelen iptal kaybolmaz: iş dosya ve bağlantı açmadan `cancelled` biter (spec §13.4).

Ölçümler (Plan 33a sonu, Task 10 `bundle:check`): ana paket 125,191 B, başlangıç kümesi 152,864 B, `__vite__mapDeps` 44 girdi; değişmedi. Ön yüz kaynağı değişmedi, yalnız yeni bindingler eklendi. Tam matris (PG 10–18, `-SkipPerf`, port tabanı 55600 kopyasıyla) Task 9'da `744d988` üzerinde koşuldu: 79 ikili, 2241 geçti / 0 başarısız / 2 yok sayıldı. Task 10 yalnız belge içerdiğinden matris yeniden koşulmadı. Docker'sız: `cargo test --workspace` 2242 geçti / 0 başarısız / 2 yok sayıldı; `npm run test` 2444 geçti (121 dosya); `typecheck`, `build` ve `clippy -D warnings` temiz.

## CSV içe/dışa aktarma (Plan 33b)

Ön koşul: Docker PG 16 ve PG 10; `t(id serial, ad text not null, sehir text default 'x', g int generated always as (id*2) stored)` tablosu (`g` kolonu PG 12+); bölümlü tablo ve bir bölümü; başka bir tablonun FK ile başvurduğu tablo; "üretim" etiketli sunucu; salt okunur kilitli sunucu; tabloda INSERT yetkisi olmayan rol. Dosyalar: Query Tool'dan dışa aktarılmış BOM'lu `;` ayırıcılı dosya, Excel'den kaydedilmiş WIN1254 CSV, 1234. kaydı bozuk dosya, ~200 MB üretilmiş dosya, satır sonları CR/LF karışık dosya, bidi denetim karakterli (ör. U+202E) hücre içeren dosya. Arka uç sınırları "CSV içe/dışa aktarma arka ucu (Plan 33a)" bölümündedir. Kod görevlerinde GUI elle denenmedi; bu bölümdeki her madde ilk elle denemedir.

- [ ] Menü: tablo düğümünde "CSV'den içe aktar…" ve "CSV'ye aktar…" görünür (bölümlü tablonun bölümünde de); görünüm, MV, yabancı tablo ve sistem tablosunda görünmez; kilitli sunucuda içe aktarma gerekçeyle kapalı, dışa aktarma açık; yedekleme / geri yükleme diyalogları önceki gibi açılır. **[—]**
- [ ] Query Tool'dan dışa aktarılmış (BOM'lu, `;` ayırıcılı) dosya: öneriler UTF8 ve `;` olarak uygulanır; başlık eşlemesi kendiliğinden yapılır; içe aktarma başarılıdır; sonuçta satır sayısı ve süre görünür. **[—]**
- [ ] Excel'den kaydedilmiş WIN1254 CSV: önizlemede Türkçe karakterler doğrudur; UTF8 seçilince bozulur ve "Bazı baytlar seçili kodlamada tanımsız; kodlama yanlış olabilir." uyarısı çıkar. **[—]**
- [ ] Bir CSV kolonu "— atla —", bir tablo kolonu eşlenmemiş: eşlenmeyen kolonlar listesi görünür, varsayılan değerler (`sehir = 'x'`, `id` sequence) dolar; NOT NULL ve varsayılansız eşlenmemiş kolonda uyarı çıkar. **[—]**
- [ ] Bozuk satırlı dosya (1234. kayıt): hata paneli kayıt ve satır numarasını gösterir, ham metin görünür, önizleme satırı vurgulanır (aşağıdaki görünürlük maddesine bakın), tablo değişmez; "Ayarlara dön" 3. adıma dosya, biçim ve eşleme korunmuş döner. Başarılı içe aktarmadan sonra "Ayarlara dön" düğmesi yoktur (aynı dosyanın yeniden yüklenmesi satırları çoğaltırdı); başarı sonucunda satır sayısı `tr-TR` biçimlidir (ör. "1.234.567 satır"). **[—]**
- [ ] TRUNCATE + üretim etiketli sunucu: sunucu adı yazılmadan düğme kapalıdır (gerekçe düğmenin `title`'ında ve altında); yükleme başarısız olursa eski satırlar durur; FK ile başvurulan tabloda TRUNCATE hatası okunur biçimde gösterilir. **[—]**
- [ ] Büyük dosyada (~200 MB) iptal: "İptal edildi; tablo değişmedi."; Dashboard'da `pg-tools csv` oturumu kalmaz. **[—]**
- [ ] İş sürerken Esc / × "İş sürüyor; iptal edilsin mi? (Değişiklikler geri alınır)" sorusunu getirir; "Hayır" işi sürdürür, "Evet" iptal eder ve iş `cancelled` biterse diyalog kendiliğinden kapanır; iptal geç kalırsa (iş başarıyla biter), iş başarısız olursa ya da sonuç bilinmiyorsa diyalog açık kalır ve sonucu gösterir (kullanıcı "Kapat" ile kapatır); dışa aktarmada soru "(Dosya yazılmaz)" der. **[—]**
- [ ] Dışa aktarma: var olan dosyada Windows üzerine yazmayı sorar; "Klasörü göster" çalışır; dosya Excel'de açılır (LF satır sonu, BOM'lu UTF8'de Türkçe karakterler doğru). **[—]**
- [ ] Telafi A gerilemesi: Nesne ara → sonuca git (filtre temizlenir, ağaç açılır, düğüm seçilir, odak ağaçta); silinmiş / bulunamayan sonuçta "bulunamadı" bildirimi. **[—]**
- [ ] Ayırıcı "Diğer" + `\` ya da `.` girilince alan hatası ("Ayırıcı ters bölü (\) ya da nokta (.) olamaz.") çıkar ve önizleme istenmez (önceki önizleme soluk kalır). **[—]**
- [ ] Kodlama değişince önizlemede Türkçe karakterler değişir; BOM'lu dosyada LATIN5 seçilince "Dosya UTF-8 BOM ile başlıyor; kodlama UTF8 olmalı." uyarısı çıkar. **[—]**
- [ ] INSERT yetkisiz rol (tabloda INSERT yok): her adımda "Bu tabloya INSERT yetkiniz yok; içe aktarma yapılamaz." şeridi görünür, 3. adımda plan istenmez, "İçe aktar" kapalıdır ve gerekçesi aynı metindir; eşleme seçicilerinde yalnız "— atla —" vardır. Yalnız bazı kolonlarda INSERT yetkisi olan rolde (`GRANT INSERT (ad) ON t TO rol`; tablo düzeyi `canInsert` false olsa da) şerit çıkmaz, plan istenir ve içe aktarma başlatılabilir; yetkisiz kolonlar seçicilerde yoktur ve "Eşlenmeyen tablo kolonları" listesinde "— yetki yok" etiketiyle görünür. **[—]**
- [ ] Dosya önizlemeden sonra değiştirilir (Not Defteri ile satır ekle, kaydet): içe aktar denince "Dosya önizlemeden sonra değişti; önizleme yenileniyor." bilgisi çıkar, önizleme kendiliğinden yenilenir ve onay kutuları sıfırlanır (yeniden işaretlenmeden başlamaz); yeniden önizleme başarısız olursa (dosya kilitli) hata 3. adımda da görünür. **[—]**
- [ ] İş başlar başlamaz "İptal et" (ön iptal): iş `cancelled` biter, "İptal edildi; tablo değişmedi."; düğme `started` beklemeden görünür ve tıklama kaybolmaz. **[—]**
- [ ] Dışa aktarma hedefi Excel'de açıkken: ileti gösterilir. Os error 5 beklenir ("Dosya yazılırken hata oluştu; hedef dosyaya dokunulmadı."); gözlenen metni buraya not et (spec §13.2 takip kararı). **[—]**
- [ ] Geç iptal (çok küçük dosyada iptal): içe aktarmada "İptal geç kaldı; veri kaydedildi." notu, dışa aktarmada "İptal geç kaldı; dosya yazıldı." notu. **[—]**
- [ ] Tablo yapısı iş öncesinde değişirse (başka oturumdan `ALTER TABLE ... ADD COLUMN`): içe aktarmada eşleme yenilenir ve bilgi çıkar, ikinci ardışık değişimde plan hatası görünür; dışa aktarmada "Tablo yapısı değişti; kolon listesi yenilendi." çıkar, seçimler adla korunur, kullanıcı yeniden "Dışa aktar"a basar. **[—]**
- [ ] Eşleme `select`'i seçilen seçeneği gösterir (`ad · tip · NOT NULL`; "— atla —" ve sonradan yeniden eşleme / "Ada göre yeniden eşle" / "Sıraya göre eşle" sonrası görünen değer eşlemeyle tutarlı); yinelenen eşlemede "Bu kolon başka bir CSV kolonuna da eşlendi."; belirsiz başlıkta ⚠ simgesi ve ipucu. **[—]**
- [ ] Kilit süresi sayı girişi: kısmi / geçersiz girdi ("1." yazıp 5 ya da boş bırakmak, -1, 601, 2,5) yazı kaybolmadan "0 ile 600 arasında bir tam sayı girin." uyarısı verir ve düğmeyi kapatır; 0 = sınırsız ipucu görünür; geçerli değer plan yenilemesini ve onay sıfırlamasını tetikler. **[—]**
- [ ] Vurgulu satır görünürlüğü: hatalı kaydın önizleme satırı `bg-danger/10` zemin ve kontur ile hem açık hem koyu temada okunur; satır "Ayarlara dön" sonrası `scrollIntoView` ile görünür alana kayar; "Önizlemede vurgulandı." notu görünür. **[—]**
- [ ] Hücre kısaltma: 240 px üstü hücreler `…` ile kısalır, tam metin `title`'da; `[NULL]` soluk italik; bidi / denetim karakterli hücre görünür biçimde (kaçışla) gösterilir, satırı ters çevirmez; başlık adı 40 karakterde kısalır, tam ad `title`'da. **[—]**
- [ ] Dışa aktarma diyalogu yerleşimi: biçim alanları, "Başlık satırı yaz", "BOM yaz" (yalnız UTF8'de etkin; LATIN5 seçilince kapalı ve işaretsiz), kolon onay kutuları + "Tümü" / "Hiçbiri", "Satır sonları LF'dir." ipucu; hiç kolon seçilmeyince "En az bir kolon seçilmeli." ve düğme kapalı; kaydet diyaloğunda varsayılan ad `<tablo>-YYYYMMDD-HHmm.csv` (ör. `kisi-20261129-0907.csv`); "Dışa aktar"a hızlı çift tıklama tek kaydet diyaloğu açar (diyalog açıkken düğme kapalı); `plan_changed` sonrası kolon listesi yeniden okunurken düğme kapalı ve gerekçesi "Hazırlanıyor…"; kaydet diyaloğundan vazgeçilince hiçbir şey olmaz; hata sonrası "Ayarlara dön" ile biçim, BOM ve kolon seçimi korunur. **[—]**
- [ ] Bellek: diyalog kapatılıp yeniden açılınca yol, önizleme, eşleme ve sonuç boş gelir; yalnız biçim (ve atla kararları / BOM) aynı tablo için oturum içinde hatırlanır, uygulama yeniden açılınca hatırlanmaz. **[—]**
- [ ] Klavye / erişilebilirlik / tema: adım göstergesi (`aria-current="step"`), eşleme seçicileri, onay kutuları ve kilit süresi girişi klavyeyle erişilir; **dışa aktarma kolon listesinde** bir onay kutusuna Tab ile gelip Boşluk'a basınca kutu değişir ve odak aynı kutuda kalır (art arda birkaç kolon yalnız Boşluk / Tab ile seçilebilir); içe aktarma 3. adımında plan hazırlanırken onay kutuları ve sunucu adı girişi kapalıdır, plan gelince açılır; ilerleme / sonuç / hata ekran okuyucuya duyurulur (`role="status"` / `role="alert"`); açık / koyu tema; dar pencere (≈1100 px) bozulmaz, önizleme ızgarası yatay kayar. **[—]**
- [ ] **Gizlilik:** DevTools'ta (geliştirici yapısı) `localStorage` / `sessionStorage` / IndexedDB'de yol ya da hücre değeri yok; toast'larda hücre, yol ya da PG iletisi yok ("Klasörü göster" hatasının sabit iletisi hariç); konsolda hücre / yol yok; sonuç ve hata metni yapay zekâ asistanına ve panoya kendiliğinden gitmez. **[—]**
- [ ] **Performans (yalnız `tauri build` exe'si; sonuçlar `docs/performance.md`'ye):** spec §7'nin dört ölçümü: 1 GB içe aktarma süresi ve bellek, 10M satır dışa aktarma, önizleme < 50 ms, iptal < 1 sn. **[—]**

Ölçümler (Plan 33b sonu): `bundle:check`: ana paket **124,734 B** (önce 125,191 B; −457 B), başlangıç kümesi **152,407 B** (önce 152,864 B; −457 B), `__vite__mapDeps` **44**, açılış `modulepreload` yalnız `solid` + `web`. Tavanlar Task 1'de ölçülene indirildi (124,734 / 152,407; pay sıfır); Task 2–6 ana paketi değiştirmedi. Telafi A (`ExplorerController.reveal` → `search-reveal.ts`) uygulandı, aday B gerekmedi; arama davranışı değişmedi (taşınan 6 test aynı beklentilerle). Testler: vitest 135 dosya / 2702 test (Plan 40b sonunda 123 dosya / 2443; son inceleme düzeltme turu sonunda 135 dosya / 2721, paket ölçümleri değişmedi); Rust değişmedi (`cargo test --workspace` Docker'sız ve `clippy -D warnings` sonuçları spec §14.1'dedir).

Elle kontrol (genel not): bileşen DOM testi yoktur; bu bölümdeki tüm maddeler GUI'de ilk elle denemedir.

## Bağımlılıklar (Plan 42)

Ön koşul: Docker PG 16 ve PG 10; Plan 41 fikstürü benzeri nesneler: tablo ← view ← view; FK; serial ve identity kolon; default'unda fonksiyon olan kolon; trigger; domain ve enum kolon; bölümlü tablo; eklenti; policy rolü; başka veritabanında nesnesi olan rol; tablespace'te tablo.

Kod görevlerinde GUI elle denenmedi; bu bölümdeki tüm maddeler ilk elle denemedir.

- [ ] **1. Sekmeler:** tabloda dört sekme var. Sunucu, grup ve koleksiyon düğümünde son ikisi yok. "Bağımlılıklar" seçiliyken sunucu seçilince Özellikler görünür; tabloya dönünce "Bağımlılıklar" yeniden seçili gelir. **[—]**
- [ ] **2. Tablo "Bağımlılıklar":** şema ve sahip rol görünür (düz tabloda tip satırı yoktur, spec §5); typed table'da (`CREATE TABLE t OF some_type`) tip görünür. Kolon düğümünde domain ve enum tipi görünür. Fonksiyon default'lu kolonda fonksiyon görünür. **[—]**
- [ ] **3. Tablo "Bağımlı nesneler":** view, FK constraint ve serial sequence (Otomatik) görünür; kimlik sequence'ı, satır tipi ve TOAST gizlidir ("N iç bağımlılık gizli · Göster"); Göster/Gizle yeni istek atmaz ve sekme türü başına oturum boyunca hatırlanır. **[—]**
- [ ] **4. CASCADE:** kutu işaretlenince view üstündeki view derinlik 2 ile görünür, Derinlik sütunu ve yaklaşıklık notu çıkar; başka düğüm seçilince kutu kapanır ve yeni düğüm için CASCADE isteği atılmaz (rol / tablespace'te `invalid` hatası çıkmaz); ilk düğüme geri dönünce kutu kapalı gelir; 200 view zincirinde < 1 sn (spec §4; süre: ______). **[—]**
- [ ] **5. Veritabanı / rol / tablespace:** veritabanı "Bağımlı nesneler": sabit not görünür, istek atılmaz, CASCADE kutusu yoktur. Rol ve tablespace'te CASCADE kutusu yoktur. Rol "Bağımlılıklar"da üyelik notu çıkar. **[—]**
- [ ] **6. Başka veritabanında nesnesi olan rol:** "`<db>` veritabanında N nesne" özet satırı soluk görünür ve çift tıklanamaz. **[—]**
- [ ] **7. Ağaçta gösterme:** çift tık ve Enter ilgili düğümü ağaçta açıp seçer, Inspector yeni düğüme geçer; başarılı gösterimden sonra odak Explorer ağacındadır (↓ / ↑ ile ağaçta sürdürülebilir); kapalı koleksiyonlar sırayla açılır, süzgeç temizlenir; sistem nesnesi gizliyken "Nesne ağaçta bulunamadı; listeyi yenileyin." bildirimi çıkar; `hit` olmayan satır soluktur ve `title`'ı "Bu nesne ağaçta gösterilmez." olur. **[—]**
- [ ] **8. Klavye:** ↓ / ↑ / Home / End gezinir ve seçili satır görünür kalır. Ctrl+C `identity`'yi kopyalar (Query Tool'a yapıştırarak doğrula); hücre metni fareyle seçiliyken Ctrl+C seçili metni kopyalar (`identity`'yi değil). Seçili sekmedeyken başka düğüm seçilince sekme düğmeleri yeniden kurulmaz (sekme şeridindeki klavye odağı kaybolmaz). **[—]**
- [ ] **9. Yenileme ve hata:** bir nesne diyaloğunda değişiklik uygulanınca (ör. tabloya kolon ekle → Uygula) `refreshInspector` görünür bağımlılık sekmesini yeniden yükler; başka oturumdan düşürülen nesnede hata gösterilir ve ağaç düğümüne hata rozeti konur (`nodeGone` düğümü kaldırmaz); sunucu bağlantısı kesilince bağlantısız durumu görünür. **[—]**
- [ ] **10. Telafi gerilemesi:** Özellikler sekmesi (tembel `PropertiesPanel`) ilk seçimde ve sonraki seçimlerde önceki gibi görünür (ilk seçimde kısa "Yükleniyor…" kabul). DDL "Kopyala" düğmesi (`DdlCopy`, `DdlView` parçasında; simge Inspector'dan `children` ile gelir) önceki gibi çalışır: simge görünür, "Kopyalandı" geri bildirimi çıkar ve panoya DDL gider. Bilinen küçük davranış: "Kopyalandı" geri bildirimi sekme değişince sıfırlanır. **[—]**
- [ ] **11. Tema ve yerleşim:** açık ve koyu tema; dar Inspector panelinde şerit sarılır; 1000 satırlık CASCADE listesinde kaydırma akıcıdır. Kırpılan listede "Liste kırpıldı; ilk N nesne" sayısı gizli iç bağımlılıklar dahil toplamdır; şeritteki "N nesne" ise görünür satır sayısıdır (gizliler varken ikisi farklı olabilir, beklenen). **[—]**
- [ ] **12. Gizlilik:** konsolda nesne adı ya da kimliği yoktur; `localStorage` / `sessionStorage`'da bağımlılık verisi yoktur. **[—]**

Ölçümler (Plan 42 sonu, son inceleme turu dahil): `bundle:check`: ana paket **124,705 B** (önce 124,734 B), açılış kümesi **152,378 B** (önce 152,407 B), `__vite__mapDeps` **45** (önce 44); tavanlar değişmedi (124,734 / 152,407; pay 29 B). Vitest 139 dosya / 2792 test. Rust değişmedi.

## Editörde arama (Plan 43)

Ön koşul: bir sunucu bağlantısı; 5.000+ satırlık DDL'i olan bir nesne (ör. çok kolonlu tablo ya da uzun fonksiyon); JSON ve XML değerli bir kolon.

Kod görevlerinde GUI elle denenmedi; bu bölümdeki tüm maddeler ilk elle denemedir.

- [ ] **1. Sorgu Aracı bul:** Ctrl+F panel üstte açılır, metinler Türkçe; yazdıkça eşleşmeler vurgulanır; Enter/Shift+Enter ve F3/Shift+F3 gezinir; ilk Ctrl+F'de panel gecikmesiz açılır (tembel parça). **[—]**
- [ ] **2. Sorgu Aracı değiştir:** Ctrl+H değiştir kutusuna odaklanır; "Değiştir" ve "Tümünü değiştir" çalışır; Ctrl+Z geri alır; sekme "değişti" durumuna geçer. **[—]**
- [ ] **3. Seçenekler:** büyük/küçük harf, düzenli ifade (ör. `\bid\b`), tam kelime seçenekleri doğru süzer; geçersiz düzenli ifade hata vermez. **[—]**
- [ ] **4. Esc:** Esc paneli kapatır ve odak editöre döner; panel kapalıyken Esc sonra Tab ile editörden çıkılabilir (tab-odak kipi bozulmamış). **[—]**
- [ ] **5. Salt okunur sorgu:** sunucusu silinmiş (salt okunur) bir sorgu sekmesinde Ctrl+H yalnız bul açar; değiştir satırı görünmez. **[—]**
- [ ] **6. DDL bul:** Inspector DDL: görünüme tıklayıp Ctrl+F ile panel açılır; odak ağaç filtre kutusuna **kaçmaz**; değiştir satırı yoktur; Ctrl+H de yalnız bul açar. **[—]**
- [ ] **7. DDL odak:** DDL: Tab ile görünüme odak gelir ve odak çerçevesi görünür; fareyle tıklama mevcut seçim/kopyalama davranışını bozmaz; DDL "Kopyala" düğmesi çalışır. **[—]**
- [ ] **8. Gövde editörü:** fonksiyon diyaloğu/sekmesi: bul + değiştir çalışır; salt okunur kipte değiştir satırı yok; Esc paneli kapatırken diyalog/sekme kapanmaz; panel kapalıyken Esc diyaloğu eskisi gibi kapatır. **[—]**
- [ ] **9. Hücre görüntüleyici:** JSON ve XML: Ctrl+F çalışır, katlanmış bölgedeki eşleşmeye gidince bölge açılır (paket davranışı); yalnız bul. **[—]**
- [ ] **10. Ağaç filtresi:** ağaç veya ızgara odaktayken Ctrl+F eskisi gibi ağaç filtre kutusuna gider (Sorgu paneli dışında); Sorgu panelinde ızgara odaktayken davranış değişmez. **[—]**
- [ ] **11. Tema:** açık ve koyu temada panel, kutular, düğmeler ve eşleşme renkleri okunaklı; geçerli eşleşme diğerlerinden ve seçimden ayırt edilir. **[—]**
- [ ] **12. Büyük DDL:** büyük bir DDL'de (ör. 5.000+ satırlık tablo/fonksiyon) arama yazarken takılma yok. **[—]**
