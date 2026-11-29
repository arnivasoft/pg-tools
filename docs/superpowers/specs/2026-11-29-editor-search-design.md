# Editörlerde Bul / Değiştir — Tasarım

Tarih: 2026-11-29 · Dal: `feat/editor-search` · Plan: 43 (tek plan; arka uç yok)

## 1. Amaç

pgAdmin'deki gibi CodeMirror tabanlı tüm metin görünümlerinde metin içi arama:

- **Sorgu Aracı SQL editörü:** bul + değiştir.
- **Inspector DDL görünümü:** yalnızca bul (salt okunur).
- **Fonksiyon/trigger gövde editörü** (designer `SqlBodyEditor`): bul + değiştir; salt okunur kipte yalnızca bul.
- **Hücre görüntüleyici** (JSON/XML/HTML kod görüntüleyicisi): yalnızca bul (salt okunur).

## 2. Kullanıcı kararları (2026-11-29)

1. Yeni dış bağımlılık onaylandı: CodeMirror'ın resmî `@codemirror/search` paketi.
2. Kapsam: yukarıdaki dört editörün hepsi.
3. Düzenlenebilir editörlerde bul + değiştir (Ctrl+H, "Tümünü değiştir" dahil); salt okunurda yalnızca bul.

## 3. Bağımlılık

- `@codemirror/search` **tam sürüm `6.7.2`** (şapkasız; `lang-html`/`lang-json`/`lang-xml` gibi sabitlenir). 6.7.3 (2026-11-25) iki haftalık değil; 6.7.2 (2026-08-31) seçildi.
- Bağımlılıkları (`@codemirror/view ^6.37`, `@codemirror/state ^6`, `crelt ^1.0.5`) zaten kurulu (view 6.43.13); yeni geçişli paket beklenmez. Kurulum `bun add @codemirror/search@6.7.2 --exact`; `bun.lock` değişir. Plan, kilit dosyasında yalnızca bu paketin eklendiğini (view/state'in ikinci kopyası yok) doğrular.

## 4. Davranış

### 4.1 Kısayollar (dört editörde aynı)

| Tuş | Odak editördeyken | Odak arama panelindeyken |
|---|---|---|
| Ctrl+F | Paneli açar, bul kutusuna odaklanır, içeriği seçer (tek satırlık seçim varsa kutuya gelir — paketin davranışı) | Bul kutusuna döner ve içeriğini seçer |
| Ctrl+H | Düzenlenebilirse paneli açar ve **değiştir** kutusuna odaklanır; salt okunurda Ctrl+F ile aynı | Aynı |
| F3 / Shift+F3 | Sonraki / önceki eşleşme (panel kapalıyken de, son aramayla) | Aynı |
| Enter / Shift+Enter | — | Bul kutusunda sonraki / önceki; değiştir kutusunda "Değiştir" |
| Esc | Panel açıksa kapatır, odak editöre döner; kapalıysa editörün mevcut Esc davranışı (tab-odak kipi) sürer | Paneli kapatır, odak editöre döner |

- Paketin `searchKeymap`'i **kullanılmaz**; yalnızca yukarıdaki bağlar tanımlanır. `Mod-d` (sonraki eşleşmeyi seç), `Mod-Shift-l`, `Mod-Alt-g` (satıra git) ve `Mod-g` kapsam dışıdır.
- Bu bağların hepsi `scope: "editor search-panel"` ve **`stopPropagation: true`** taşır; `Mod-f`, `Mod-h`, `F3` ayrıca `preventDefault: true` taşır, **`Escape` taşımaz** (aşağıda). İlk Ctrl+F arama parçasını yükler (§5.1); paket yüklüyken komut eşzamanlı çalışır. Gerekçe:
  - Inspector DDL, `QueryTabs`'in `<div data-query-panel>` kutusunun (OBJECT sekmesi) içindedir; `App.tsx`'teki pencere düzeyi Ctrl+F işleyicisi odak bu kutudayken ağaç filtresine odak çalmaz. Odak eskiden filtreye kayıyordu, çünkü odaklanamayan DDL görünümü odağı `body`'de bırakıyordu; asıl çözüm görünümü odaklanabilir yapmaktır (§5.3). `stopPropagation` ek güvencedir: `[data-query-panel]` dışındaki editörler, diyalog Esc kapatıcıları, WebView2 F3 / Ctrl+H. `App.tsx` değişmez (ana paket baytı yok).
  - Esc'in diyalog/üst katman kapatıcılarına sızmaması için (panel kapanırken diyalog da kapanmasın).
  - Sorgu editörünün uygulama kısayolları (Ctrl+Enter, F7 …) yalnız editör kapsamındadır; odak arama panelindeyken çalışmaz (orada Enter = sonraki eşleşme). F5 çalışmaya devam eder (pencere yakalama işleyicisi).
  - F3 ve Ctrl+H WebView2'de tarayıcının bul / geçmiş davranışını tetiklemesin.
  - Esc'te `preventDefault` yok: CodeMirror bağ bayraklarını tuş başına birleştirir (`@codemirror/view` `runHandlers`); `preventDefault: true` olsaydı hiçbir komut işlemese de Esc yutulurdu (ör. diyalogdaki gövde editöründe, seçim yokken Esc diyaloğa ulaşmazdı). `stopPropagation` yalnız bir komut `true` döndüğünde uygulanır.
- Bağlar `Prec.high` ile editörlerin kendi keymap'lerinden önce gelir. Sorgu editörünün `Prec.highest` uygulama kısayolları (F5, Ctrl+Enter, Ctrl+Shift+F, F7…) bunlarla çakışmaz ve önce kalır. Esc bağı panel kapalıyken (ve paket yüklenmeden önce) `false` döner; editörün kendi Esc'i (tab-odak kipi) aynen çalışır.

### 4.2 Panel

- Paketin hazır paneli kullanılır; **üstte** (`search({ top: true })`).
- Seçenekler: büyük/küçük harf, düzenli ifade, tam kelime; düğmeler: Sonraki, Önceki, Tümünü seç; düzenlenebilirse ikinci satırda Değiştir kutusu + Değiştir + Tümünü değiştir; sağda kapat (×).
- Salt okunur durum (`EditorState.readOnly`) değiştir satırını paketin kendisi gizler. Sorgu editörü yalnız sunucusu silindiğinde (`serverGone`) salt okunur olur (sorgu çalışırken değildir); gövde editörünün salt okunur kipi de buna dahildir.
- Değiştirmeler normal kullanıcı düzenlemesidir: geri alınabilir (Ctrl+Z), sorgu sekmesinin "değişti" durumunu ve `onChange`'i tetikler.
- Eşleşmeler vurgulanır (`.cm-searchMatch`); geçerli eşleşme daha koyu (`.cm-searchMatch-selected`). Salt okunur görünümlerde `drawSelection` olmadığı için odak paneldeyken geçerli eşleşmeyi bu vurgu gösterir.

### 4.3 Türkçe metinler

`EditorState.phrases` ile; ana `strings.ts`'e değil, tembel modüle konur (ana paket baytı yok). Paketin kullandığı 15 ifade (6.7.2 kaynağı; `Go to line` / `go` satıra git kapsam dışı olduğundan yok):

| Anahtar | Türkçe |
|---|---|
| `Find` | Bul |
| `Replace` | Değiştir |
| `next` | Sonraki |
| `previous` | Önceki |
| `all` | Tümünü seç |
| `match case` | Büyük/küçük harf |
| `regexp` | Düzenli ifade |
| `by word` | Tam kelime |
| `replace` | Değiştir |
| `replace all` | Tümünü değiştir |
| `close` | Kapat |
| `current match` | Geçerli eşleşme |
| `on line` | satır: |
| `replaced $ matches` | $ eşleşme değiştirildi |
| `replaced match on line $` | $. satırdaki eşleşme değiştirildi |

Son üçü ekran okuyucu duyurularıdır ("Geçerli eşleşme. … satır: 12.").

### 4.4 Tema

- Panel uygulama temasına uyar (açık/koyu; mevcut CSS değişkenleri): `.cm-panels` zemin `--panel`, yazı `--fg`, alt çizgi `--border`; `.cm-textfield` zemin `--bg`, çerçeve `--border`; `.cm-button` paketin degrade zemini kaldırılır (`backgroundImage: none`), zemin `--panel`, üstüne gelince `--selected`.
- Eşleşme renkleri **yeni CSS değişkeni eklemeden** `color-mix()` ile mevcut değişkenlerden türetilir (WebView2 Chromium destekler). Kesin değerleri plan belirler; koşul: iki temada da eşleşme, geçerli eşleşme ve seçim birbirinden ayırt edilebilir.
- Değişken adları plan sırasında `src/styles` (tema CSS'i) üzerinden doğrulanır; olmayan değişken kullanılmaz.

## 5. Mimari

### 5.1 Modül bölünmesi (tembel arama parçası)

- **`src/features/inspector/codemirror-setup.ts`** (statik; `@codemirror/search` içe aktarmaz, `./editor-search`'ü statik içe aktarmaz):
  - `searchExtensions(): Extension[]` — boş bir `Compartment` yuvası (`searchSlot`), `Prec.high(keymap.of(SEARCH_KEYS))`, `EditorState.phrases.of(SEARCH_PHRASES_TR)`, `searchTheme`.
  - `SEARCH_KEYS` — kısayol saplamaları: paket yüklüyse komutu hemen çalıştırır; değilse `import("./editor-search")` ile yükler, sonra çalıştırır ve tuşu tüketir (ilk Ctrl+F birkaç ms gecikebilir). Esc paket yüklenmeden `false` döner. Yükleme hatası sessizce yutulur.
  - `installSearchEffect(state, config)` — saf: yuva boşsa kuran efekt, değilse `null`. Komut çalışmadan önce `searchConfig()` yuvaya görünüm başına kurulur (Esc/kapat hariç).
  - `SEARCH_PHRASES_TR`, `searchTheme`, `focusableReadOnly` (§5.3).
- **`src/features/inspector/editor-search.ts`** (tembel parça; `@codemirror/search`'ü YALNIZ bu modül içe aktarır): `SEARCH_COMMANDS` (`open`, `replace`, `next`, `previous`, `close`), `searchConfig()` (`search({ top: true })`), `openReplacePanel`. Yalnız dinamik `import()` ile yüklenir (§6).
- Ctrl+H komutu (`openReplacePanel`): `openSearchPanel(view)` çağırır; durum salt okunur değilse panelin `[name=replace]` alanına odaklanır ve içeriğini seçer. Her durumda `true` döner.
- Durum değişimi (`setState` / `resyncState`) **yeni** bir durum kurarsa `searchSlot` boş başlar: açık panel kapanır ve sonraki kullanımda yeniden kurulur (kabul edilir). Bir sekmenin saklı durumu geri yüklenirse o durumun kendi arama paneli/sorgusu geri gelir.

### 5.2 Editörlere bağlama

| Editör | Dosya | Değişiklik |
|---|---|---|
| Sorgu Aracı | `src/features/query/editor.ts` (`createQueryEditor`) | `extensions` dizisine `searchExtensions()` (`codemirror-setup`'tan) |
| DDL (ve designer önizlemesi) | `src/features/inspector/codemirror-setup.ts` (`createReadOnlyEditor`) | `searchExtensions()` + odaklanabilirlik (§5.3) |
| Gövde editörü | `codemirror-setup.ts` (`bodyEditingExtensions`) | `searchExtensions()` |
| Hücre görüntüleyici | `src/features/query/cell-code.ts` (`createCodeViewer`) | `searchExtensions()` + `focusableReadOnly` (§5.3; ikisi de `codemirror-setup`'tan) |

`createReadOnlyEditor` designer'ın SQL önizlemesinde de kullanılır; orada da arama gelir (istenen davranış, ek iş yok).

### 5.3 Salt okunur görünümlerin odaklanabilirliği

- DDL ve hücre görüntüleyici `EditorView.editable.of(false)` kullanır: içerik `contenteditable` değildir ve klavye odağı almaz, yani Ctrl+F'yi göremez.
- Çözüm: `editable(false)` korunur, `EditorView.contentAttributes.of({ tabindex: "0" })` eklenir. Görünüm tıklanınca veya Tab ile odak alır; imleç çizilmez (mevcut görünüş aynı kalır).
- Plan, CodeMirror 6.43 kaynağından keymap'in `editable(false)` iken de çalıştığını doğrular. Çalışmıyorsa yedek: `editable(false)` kaldırılır, yalnızca `EditorState.readOnly` kalır (gövde editörünün salt okunur kipiyle aynı desen; imleç görünür). Bu bir plan kararı olarak kayda geçer.
- Odak halkası: mevcut tema `&.cm-focused { outline: none }`. Klavyeyle gelen odak için `.cm-content:focus-visible` ince bir çerçeve alır (yalnızca bu iki görünüm; tema `extra` uzantısı).

## 6. Paket bütçesi

- Tavanlar değişmez: ana 124,734 B, açılış 152,407 B (şu an 124,705 / 152,378; pay 29 B).
- Sonuç (ölçüldü): **ana paket ve açılış kümesi 0 B değişti**; `__vite__mapDeps` girdi sayısı 45 kaldı.
- Neden tembel `import()`: `@codemirror/search`'ü statik içermek (hem `editor-search.ts`'ten hem `codemirror-setup.ts`'ten denendi) Rolldown'un CodeMirror çekirdeğini yeni bir paylaşılan `dist-*.js` parçasına bölmesine yol açtı: ana paket +35 B (124,740 > 124,734), mapDeps 46. `codemirror-setup.ts`'ten dinamik `import("./editor-search")` çekirdeği `codemirror-setup-*.js`'te tutar, paketi kendi tembel parçasına (`editor-search-*.js`) koyar (`cell-code.ts`'teki dil paketleriyle aynı desen). Bu yüzden `@codemirror/search` hiçbir modülden statik içe aktarılmaz; test 9 bunu korur.
- Tembel parçalar bütçeye girmez; boyutlar §9'da.

## 7. Test

vitest (node ortamı, DOM yok). `src/features/inspector/editor-search.test.ts` (9 test):

1. **İfadeler:** `EditorState.create({ extensions: searchExtensions() })` ile her anahtar için `state.phrase(k)` tablodaki Türkçe değeri döner; `$` yer tutucusu korunur.
2. **Kapsam koruması:** `@codemirror/search` paket kaynağı okunur (Node modülleri değişken belirteçle yüklenir; `@types/node` yok); `phrase(...)` anahtarlarının tümü (`Go to line`, `go` hariç) `SEARCH_PHRASES_TR`'de vardır. Paket güncellenip yeni ifade eklenirse test kırılır.
3. **Kısayollar:** `SEARCH_KEYS` tam olarak `Mod-f`, `Mod-h`, `F3` (shift var), `Escape`; hepsinde `scope === "editor search-panel"` ve `stopPropagation === true`; `preventDefault` ilk üçünde `true`, `Escape`'te tanımsız.
4. **Çakışma:** `editorKeys()` ve `Mod-/` ile `SEARCH_KEYS` arasında ortak tuş yoktur.
5. **Yüklenmeden Esc:** Esc saplaması sahte görünümle `false` döner (dosyada başka hiçbir saplamanın `run`'ı çağrılmaz; çağrı modülü yükler).
6. **`installSearchEffect`:** `searchExtensions()` durumunda efekt verir; uygulanınca `null`; sonra `setSearchQuery` / `getSearchQuery` çalışır; `searchExtensions()` içermeyen durumda `null`.
7. **`SEARCH_COMMANDS`:** paketin `openSearchPanel`, `findNext`, `findPrevious`, `closeSearchPanel` komutlarına ve `openReplacePanel`'e bağlıdır.
8. **Salt okunur:** `replaceAll` `false` döner ve hiçbir işlem göndermez.
9. **Parça koruması:** `codemirror-setup.ts`, `query/editor.ts`, `query/cell-code.ts`, `designer/SqlBodyEditor.tsx`, `inspector/DdlView.tsx` kaynakları (`?raw`) `@codemirror/search` ya da `editor-search`'ü statik içe aktarmaz; `codemirror-setup.ts` `import("./editor-search")` içerir.

`codemirror-setup.test.ts`: `focusableReadOnly` içeriğe `tabindex="0"` verir.

Panelin DOM davranışı, odak ve tema elle kontrol listesine girer (`[—]`).

## 8. Elle kontrol (smoke-test, "Editörde arama (Plan 43)")

1. Sorgu Aracı: Ctrl+F panel üstte açılır, metinler Türkçe; yazdıkça eşleşmeler vurgulanır; Enter/Shift+Enter ve F3/Shift+F3 gezinir.
2. Sorgu Aracı: Ctrl+H değiştir kutusuna odaklanır; "Değiştir" ve "Tümünü değiştir" çalışır; Ctrl+Z geri alır; sekme "değişti" durumuna geçer.
3. Büyük/küçük harf, düzenli ifade (ör. `\bid\b`), tam kelime seçenekleri doğru süzer; geçersiz düzenli ifade hata vermez.
4. Esc paneli kapatır ve odak editöre döner; panel kapalıyken Esc sonra Tab ile editörden çıkılabilir (tab-odak kipi bozulmamış).
5. Sunucusu silinmiş (salt okunur) bir sorgu sekmesinde Ctrl+H yalnız bul açar; değiştir satırı görünmez.
6. Inspector DDL: görünüme tıklayıp Ctrl+F ile panel açılır; odak ağaç filtre kutusuna **kaçmaz**; değiştir satırı yoktur; Ctrl+H de yalnız bul açar.
7. DDL: Tab ile görünüme odak gelir ve odak çerçevesi görünür; fareyle tıklama mevcut seçim/kopyalama davranışını bozmaz; DDL "Kopyala" düğmesi çalışır.
8. Gövde editörü (fonksiyon diyaloğu/sekmesi): bul + değiştir çalışır; salt okunur kipte değiştir satırı yok; Esc paneli kapatırken diyalog/sekme kapanmaz.
9. Hücre görüntüleyici (JSON ve XML): Ctrl+F çalışır, katlanmış bölgedeki eşleşmeye gidince bölge açılır (paket davranışı); yalnız bul.
10. Ağaç veya ızgara odaktayken Ctrl+F eskisi gibi ağaç filtre kutusuna gider (Sorgu paneli dışında); Sorgu panelinde ızgara odaktayken davranış değişmez.
11. Açık ve koyu temada panel, kutular, düğmeler ve eşleşme renkleri okunaklı; geçerli eşleşme diğerlerinden ve seçimden ayırt edilir.
12. Büyük bir DDL'de (ör. 5.000+ satırlık tablo/fonksiyon) arama yazarken takılma yok.

## 9. Plan notları

- **Ölçüm:** ana paket 124,705 B, açılış kümesi 152,378 B (değişmedi), mapDeps 45; parça adı farkı yalnız yeni `editor-search.js`. `codemirror-setup-*.js` 397,263 B -> 402,783 B (+5,520 B; bağlama, saplamalar, tema), `editor-search-*.js` 16,732 B (tembel; ilk Ctrl+F'te yüklenir). Statik içerme denemesi: ana +35 B, mapDeps 46 (bkz. §6).
- **Odak doğrulaması:** `@codemirror/view` 6.43.13 kaynağında (a) içerik DOM'unun `tabIndex > -1` olması, `editable` yokken de seçim/odak kabulü için sayılır (`selectionNotFocus` koşulu); (b) keymap `keydown` işleyicisi (`runHandlers(getKeymap(...), event, view, "editor")`) `editable` facet'ine bakmaz. İkisi tuttuğundan Karar 8 uygulandı (`editable(false)` + `tabindex="0"`); `readOnly` yedeğine gerek kalmadı. GUI'de elle doğrulanır (smoke 7).
- **Kesin renkler:** `.cm-searchMatch` `color-mix(in srgb, var(--syn-number) 28%, transparent)`; geçerli eşleşme `color-mix(in srgb, var(--accent) 50%, transparent)` + `1px solid var(--accent)` çerçeve (değişmedi).
- **Bilinen davranış:** gövde editörü salt okunur kipe `ro` bölmesiyle geçer (`SqlBodyEditor.tsx`); açık kalan panelin değiştir satırı panel yeniden açılana dek görünür kalır, değiştirme komutları salt okunurda hiçbir şey yapmaz (`replaceNext` / `replaceAll` `false`). Sorgu editöründe salt okunur geçiş (`serverGone`) yeni durumla yapılır; panel kapanır.
- **Durum değişimi:** `setState` (sorgu editörü) / `resyncState` (gövde editörü) yeni durumla çağrılırsa arama yuvası boş başlar; açık panel kapanır, sonraki Ctrl+F yeniden kurar. Saklı bir durum geri yüklenirse o durumun kendi paneli/sorgusu döner.
- **Esc yayılımı:** bayraklar tuş başına birleştiği için Esc'i işleyen herhangi bir editör komutu (ör. seçimi daraltma) artık olayın yayılımını da durdurur; hiçbir komut işlemezse Esc diyaloğa ulaşır. Sorgu editörünün kendi Esc'i (`temporarilySetTabFocusMode`) her zaman `true` döndüğünden sorgu editöründen Esc artık hiç yayılmaz; mevcut hiçbir dinleyici buna dayanmaz, ileride eklenecek pencere düzeyi Escape işleyicileri bunu hesaba katmalıdır.

## 10. Kapsam dışı

- Satıra git (Ctrl+G / `Mod-Alt-g`), `Mod-d` ile sonraki eşleşmeyi seçme, seçili kelimenin tüm geçişlerini vurgulama (`highlightSelectionMatches`).
- Araç çubuğunda "Bul" düğmesi (yalnız kısayol; keşfedilebilirlik ileride gerekirse eklenir).
- Sorgu sekmeleri arasında veya tüm dosyalarda arama; arama geçmişi; panel durumunun sekmeler arasında kalıcılığı.
- Sonuç ızgarasında (DataGrid) arama — ayrı özellik.
- Inspector Özellikler sekmesi ve Bağımlılıklar tablolarında arama (CodeMirror değil).
