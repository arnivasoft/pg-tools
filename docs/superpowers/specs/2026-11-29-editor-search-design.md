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
- Bu bağların hepsi `scope: "editor search-panel"`, `preventDefault: true`, **`stopPropagation: true`** taşır. Gerekçe:
  - `App.tsx`'teki pencere düzeyi Ctrl+F işleyicisi, odak `[data-query-panel]` dışındaysa ağaç filtre kutusuna odak çalar. Inspector DDL bu panelin dışındadır. CodeMirror bağı işlediğinde olay pencereye ulaşmaz; `App.tsx` değişmez (ana paket baytı yok).
  - Esc'in diyalog/üst katman kapatıcılarına sızmaması için (panel kapanırken diyalog da kapanmasın).
  - F3 ve Ctrl+H WebView2'de tarayıcının bul / geçmiş davranışını tetiklemesin.
- Bağlar `Prec.high` ile editörlerin kendi keymap'lerinden önce gelir. Sorgu editörünün `Prec.highest` uygulama kısayolları (F5, Ctrl+Enter, Ctrl+Shift+F, F7…) bunlarla çakışmaz ve önce kalır. Esc bağı `closeSearchPanel` panel kapalıyken `false` döner; editörün kendi Esc'i (tab-odak kipi) aynen çalışır.

### 4.2 Panel

- Paketin hazır paneli kullanılır; **üstte** (`search({ top: true })`).
- Seçenekler: büyük/küçük harf, düzenli ifade, tam kelime; düğmeler: Sonraki, Önceki, Tümünü seç; düzenlenebilirse ikinci satırda Değiştir kutusu + Değiştir + Tümünü değiştir; sağda kapat (×).
- Salt okunur durum (`EditorState.readOnly`) değiştir satırını paketin kendisi gizler. Sorgu editörünün çalışma sırasındaki salt okunur durumu da buna dahildir.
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

### 5.1 Yeni modül: `src/features/inspector/editor-search.ts`

- `@codemirror/search` **yalnızca bu modülden** içe aktarılır.
- Dışa aktarır:
  - `searchExtensions(): Extension[]` — `search({ top: true })`, `Prec.high(keymap.of(SEARCH_KEYS))`, `EditorState.phrases.of(SEARCH_PHRASES_TR)`, `searchTheme`.
  - `SEARCH_PHRASES_TR: Record<string, string>` (test için).
  - `SEARCH_KEYS: readonly KeyBinding[]` (test için).
- Ctrl+H komutu: `openSearchPanel(view)` çağırır; durum salt okunur değilse panelin `[name=replace]` alanına odaklanır ve içeriğini seçer. Her durumda `true` döner.
- Neden `inspector/` altında: `codemirror-setup.ts`'in yanında, aynı CodeMirror ortak parçasına düşmesi için (bkz. §6). Bu modül ana paket modüllerini içe aktarmaz.

### 5.2 Editörlere bağlama

| Editör | Dosya | Değişiklik |
|---|---|---|
| Sorgu Aracı | `src/features/query/editor.ts` (`createQueryEditor`) | `extensions` dizisine `searchExtensions()` |
| DDL (ve designer önizlemesi) | `src/features/inspector/codemirror-setup.ts` (`createReadOnlyEditor`) | `searchExtensions()` + odaklanabilirlik (§5.3) |
| Gövde editörü | `codemirror-setup.ts` (`bodyEditingExtensions`) | `searchExtensions()` |
| Hücre görüntüleyici | `src/features/query/cell-code.ts` (`createCodeViewer`) | `searchExtensions()` + odaklanabilirlik (§5.3) |

`createReadOnlyEditor` designer'ın SQL önizlemesinde de kullanılır; orada da arama gelir (istenen davranış, ek iş yok).

### 5.3 Salt okunur görünümlerin odaklanabilirliği

- DDL ve hücre görüntüleyici `EditorView.editable.of(false)` kullanır: içerik `contenteditable` değildir ve klavye odağı almaz, yani Ctrl+F'yi göremez.
- Çözüm: `editable(false)` korunur, `EditorView.contentAttributes.of({ tabindex: "0" })` eklenir. Görünüm tıklanınca veya Tab ile odak alır; imleç çizilmez (mevcut görünüş aynı kalır).
- Plan, CodeMirror 6.43 kaynağından keymap'in `editable(false)` iken de çalıştığını doğrular. Çalışmıyorsa yedek: `editable(false)` kaldırılır, yalnızca `EditorState.readOnly` kalır (gövde editörünün salt okunur kipiyle aynı desen; imleç görünür). Bu bir plan kararı olarak kayda geçer.
- Odak halkası: mevcut tema `&.cm-focused { outline: none }`. Klavyeyle gelen odak için `.cm-content:focus-visible` ince bir çerçeve alır (yalnızca bu iki görünüm; tema `extra` uzantısı).

## 6. Paket bütçesi

- Tavanlar değişmez: ana 124,734 B, açılış 152,407 B (şu an 124,705 / 152,378; pay 29 B).
- Hedef: **ana paket ve açılış kümesi 0 B değişir**; `__vite__mapDeps` girdi sayısı 45 kalır.
- Risk: Rolldown `@codemirror/search`'ü ayrı bir paylaşılan parçaya bölerse ana paketin `mapDeps`'i bir girdi büyür (~30 B) ve bütçe aşılır (Plan 23'teki `@codemirror/commands` vakası). Önlem: paket yalnızca `editor-search.ts`'ten içe aktarılır ve bu modülü çağıran dört tüketicinin hepsi zaten `codemirror-setup.ts`'i içe aktarır, yani aynı giriş kümesine düşer. Plan ilk görevde ölçer.
  - Ayrı parça oluşursa: `searchExtensions` `codemirror-setup.ts` içine taşınır ve yeniden ölçülür.
  - Yine aşılırsa durulur ve kullanıcıya sorulur; tavan yükseltilmez.
- Tembel CodeMirror parçası büyür (beklenen ~10–15 KB küçültülmüş); bu bütçeye girmez, plan ölçüp spec §9'a yazar.

## 7. Test

vitest (node ortamı, DOM yok). `src/features/inspector/editor-search.test.ts`:

1. **İfadeler:** `EditorState.create({ extensions: searchExtensions() })` ile her anahtar için `state.phrase(k)` tablodaki Türkçe değeri döner; `$` yer tutucusu `replaced $ matches` ve `replaced match on line $` çevirilerinde korunur.
2. **Kapsam koruması:** `node_modules/@codemirror/search/dist/index.js` okunur; `phrase(view, "…")` ve `state.phrase("…")` çağrılarındaki tüm anahtarlar (`Go to line`, `go` hariç) `SEARCH_PHRASES_TR`'de vardır. Paket güncellenip yeni ifade eklenirse test kırılır.
3. **Kısayollar:** `SEARCH_KEYS` tam olarak `Mod-f`, `Mod-h`, `F3` (shift: önceki), `Escape` içerir; hepsinde `scope === "editor search-panel"`, `preventDefault === true`, `stopPropagation === true`. `Mod-d`, `Mod-g`, `Mod-Shift-l`, `Mod-Alt-g` yoktur.
4. **Çakışma:** `editorKeys()` (Sorgu Aracı uygulama kısayolları) ile `SEARCH_KEYS` arasında ortak tuş yoktur.
5. **Durum düzeyinde arama:** `setSearchQuery` + `SearchQuery` ile kurulan durumda `getSearchQuery(state).search` beklenen değeri verir (uzantının durum alanını kurduğunu doğrular).

Panelin DOM davranışı, odak ve tema elle kontrol listesine girer (`[—]`).

## 8. Elle kontrol (smoke-test, "Editörde arama (Plan 43)")

1. Sorgu Aracı: Ctrl+F panel üstte açılır, metinler Türkçe; yazdıkça eşleşmeler vurgulanır; Enter/Shift+Enter ve F3/Shift+F3 gezinir.
2. Sorgu Aracı: Ctrl+H değiştir kutusuna odaklanır; "Değiştir" ve "Tümünü değiştir" çalışır; Ctrl+Z geri alır; sekme "değişti" durumuna geçer.
3. Büyük/küçük harf, düzenli ifade (ör. `\bid\b`), tam kelime seçenekleri doğru süzer; geçersiz düzenli ifade hata vermez.
4. Esc paneli kapatır ve odak editöre döner; panel kapalıyken Esc sonra Tab ile editörden çıkılabilir (tab-odak kipi bozulmamış).
5. Sorgu çalışırken (salt okunur) panelde değiştir satırı görünmez.
6. Inspector DDL: görünüme tıklayıp Ctrl+F ile panel açılır; odak ağaç filtre kutusuna **kaçmaz**; değiştir satırı yoktur; Ctrl+H de yalnız bul açar.
7. DDL: Tab ile görünüme odak gelir ve odak çerçevesi görünür; fareyle tıklama mevcut seçim/kopyalama davranışını bozmaz; DDL "Kopyala" düğmesi çalışır.
8. Gövde editörü (fonksiyon diyaloğu/sekmesi): bul + değiştir çalışır; salt okunur kipte değiştir satırı yok; Esc paneli kapatırken diyalog/sekme kapanmaz.
9. Hücre görüntüleyici (JSON ve XML): Ctrl+F çalışır, katlanmış bölgedeki eşleşmeye gidince bölge açılır (paket davranışı); yalnız bul.
10. Ağaç veya ızgara odaktayken Ctrl+F eskisi gibi ağaç filtre kutusuna gider (Sorgu paneli dışında); Sorgu panelinde ızgara odaktayken davranış değişmez.
11. Açık ve koyu temada panel, kutular, düğmeler ve eşleşme renkleri okunaklı; geçerli eşleşme diğerlerinden ve seçimden ayırt edilir.
12. Büyük bir DDL'de (ör. 5.000+ satırlık tablo/fonksiyon) arama yazarken takılma yok.

## 9. Plan notları

(Plan sırasında ölçülen tembel parça boyutu, odaklanabilirlik doğrulamasının sonucu ve kesin renk değerleri buraya yazılır.)

## 10. Kapsam dışı

- Satıra git (Ctrl+G / `Mod-Alt-g`), `Mod-d` ile sonraki eşleşmeyi seçme, seçili kelimenin tüm geçişlerini vurgulama (`highlightSelectionMatches`).
- Araç çubuğunda "Bul" düğmesi (yalnız kısayol; keşfedilebilirlik ileride gerekirse eklenir).
- Sorgu sekmeleri arasında veya tüm dosyalarda arama; arama geçmişi; panel durumunun sekmeler arasında kalıcılığı.
- Sonuç ızgarasında (DataGrid) arama — ayrı özellik.
- Inspector Özellikler sekmesi ve Bağımlılıklar tablolarında arama (CodeMirror değil).
