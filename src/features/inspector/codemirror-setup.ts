import { defaultKeymap, history, historyKeymap, indentWithTab, temporarilySetTabFocusMode } from "@codemirror/commands";
import { PostgreSQL, sql } from "@codemirror/lang-sql";
import { HighlightStyle, bracketMatching, indentService, indentUnit, syntaxHighlighting } from "@codemirror/language";
import { Compartment, EditorState, Prec, countColumn, type Extension, type StateEffect } from "@codemirror/state";
import { EditorView, drawSelection, keymap, lineNumbers, type Command, type KeyBinding } from "@codemirror/view";
import { tags } from "@lezer/highlight";

export const sharedHighlight = HighlightStyle.define([
  { tag: tags.keyword, color: "var(--syn-keyword)" },
  { tag: [tags.string, tags.special(tags.string)], color: "var(--syn-string)" },
  { tag: tags.number, color: "var(--syn-number)" },
  { tag: [tags.comment, tags.lineComment, tags.blockComment], color: "var(--syn-comment)", fontStyle: "italic" },
  { tag: [tags.typeName, tags.standard(tags.name)], color: "var(--syn-type)" },
]);

export const sharedTheme = EditorView.theme({
  "&": { height: "100%", backgroundColor: "var(--bg)", color: "var(--fg)", fontSize: "12.5px" },
  ".cm-scroller": { fontFamily: '"Cascadia Mono", Consolas, monospace', lineHeight: "1.5" },
  ".cm-gutters": { backgroundColor: "var(--panel)", color: "var(--muted)", border: "none" },
  "&.cm-focused": { outline: "none" },
  // Seçim: `drawSelection` temel teması `&light.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground`
  // (5 sınıf) ile sabit açık lavanta (#d7d4f0) basar; uygulama temayı CSS değişkenleriyle değiştirdiği için editör hep
  // "light" sayılır. Kısa seçici bu kuralı yenemiyordu: koyu temada açık metin açık zeminde kalıyordu. `.cm-editor`
  // eklenerek özgüllük temel temanın üstüne çıkarılır (odaklı 6, odaksız 5 sınıf).
  "&.cm-editor > .cm-scroller > .cm-selectionLayer .cm-selectionBackground": {
    background: "var(--editor-selection-inactive)",
  },
  "&.cm-editor.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground": {
    background: "var(--editor-selection)",
  },
  // `drawSelection` olmayan görünümler (hücre görüntüleyici) yerel seçimi kullanır; varsa `drawSelection`'ın
  // `!important` gizleme kuralı bunu ezer.
  ".cm-content ::selection, .cm-content::selection": { backgroundColor: "var(--editor-selection)" },
  // Parantez eşleşmesi: temel tema (`&.cm-focused .cm-matchingBracket`, 3 sınıf) yarı saydam sabit renk basar;
  // seçimden ayırt edilsin diye ayrı ton + çerçeve.
  "&.cm-editor.cm-focused .cm-matchingBracket": {
    backgroundColor: "var(--editor-bracket)",
    outline: "1px solid var(--syn-string)",
  },
  "&.cm-editor.cm-focused .cm-nonmatchingBracket": {
    backgroundColor: "var(--editor-bracket-bad)",
    outline: "1px solid var(--danger)",
  },
});

/**
 * Salt okunur görünümler (DDL, hücre görüntüleyici) `editable(false)` ile `contenteditable` değildir ve klavye odağı
 * almaz; Ctrl+F'yi göremezler. `tabindex="0"` içeriği odaklanabilir yapar (imleç çizilmez; view `tabIndex > -1`'i
 * düzenlenemez içerik için destekler). Klavye odağı ince bir çerçeveyle görünür (Plan 43, spec §5.3).
 */
export const focusableReadOnly: Extension = [
  EditorView.contentAttributes.of({ tabindex: "0" }),
  EditorView.theme({
    "&.cm-editor .cm-content:focus-visible": { outline: "1px solid var(--accent)", outlineOffset: "-1px" },
  }),
];

/** SQL dili + vurgulama + tema: salt okunur DDL görünümü ile Sorgu Aracı editörünün ortak kaynağı. */
export function sqlLookExtensions(): Extension[] {
  return [sql({ dialect: PostgreSQL }), syntaxHighlighting(sharedHighlight), sharedTheme];
}

/** `extra`: çağıranın ek uzantıları (ör. designer önizlemesinde başarısız ifade vurgusu). */
export function createReadOnlyEditor(parent: HTMLElement, doc: string, extra: Extension[] = []): EditorView {
  return new EditorView({
    parent,
    state: EditorState.create({
      doc,
      extensions: [
        lineNumbers(),
        EditorState.readOnly.of(true),
        EditorView.editable.of(false),
        sqlLookExtensions(),
        searchExtensions(),
        focusableReadOnly,
        extra,
      ],
    }),
  });
}

export function replaceDoc(view: EditorView, doc: string): void {
  view.dispatch({
    changes: { from: 0, to: view.state.doc.length, insert: doc },
    selection: { anchor: 0 },
    effects: EditorView.scrollIntoView(0, { y: "start" }),
  });
}

/**
 * Düzenlenebilir gövde editörünün (designer `SqlBodyEditor`, Plan 23) temel uzantıları: satır numarası, geri alma
 * geçmişi, girinti (`indent` birimi; Tab/Shift+Tab), parantez eşleme; `closeBrackets` yok.
 *
 * Otomatik girinti: SQL dilbilgisi PL/pgSQL bloklarını (BEGIN/IF/LOOP … END) modellemediğinden dilin girintisi yerine
 * `indentService` girinti kopyalar: Enter bulunduğu satırın kendi girintisini, satır boşsa en yakın boş olmayan önceki
 * satırınkini (`bodyIndentColumn`); girintileme komutları önceki dolu satırınkini (`copyIndentColumn`). `indentOnInput` yok (bu servisle anlamsız; dilin yeniden girintileme deseni de yok).
 *
 * Neden burada (paket): `@codemirror/commands` Sorgu Aracı ile ikinci bir tembel tüketiciden (RoutineForm) içe
 * aktarılınca Rolldown onu ayrı bir paylaşılan parçaya böler ve ana paketin `__vite__mapDeps` listesi bir girdi büyür
 * (ana +29 B, bütçe aşılır). Bu ortak modülden içe aktarıldığında commands bu parçayla aynı giriş kümesine düşer ve
 * mevcut CodeMirror parçasına katılır (yeni parça yok). Bu modül ana paket modüllerini içe aktarmamalıdır.
 *
 * Tuzaktan çıkış: Esc → 2 sn tab-odak kipi (`temporarilySetTabFocusMode`); bağ `false` döner ki `defaultKeymap`'teki
 * `simplifySelection` da çalışsın (seçim varken o Esc'i tüketir ve yerleşik Esc işleyicisine sıra gelmez — kip yine de
 * burada açılmış olur). Salt okunurda `indentMore` `false` döner → Tab tarayıcıya kalır, odak doğrudan çıkar.
 */
export function bodyEditingExtensions(indent: string): Extension[] {
  return [
    lineNumbers(),
    history(),
    drawSelection(),
    bracketMatching(),
    indentUnit.of(indent),
    copyIndent,
    keymap.of([
      {
        key: "Escape",
        run: (v) => {
          temporarilySetTabFocusMode(v);
          return false;
        },
      },
      ...defaultKeymap,
      ...historyKeymap,
      indentWithTab,
    ]),
    searchExtensions(),
  ];
}

/**
 * Önceki satırlardan (en yakın önce) ilk boş olmayanın girinti sütunu (`tabSize` ile sekme genişliği); yoksa 0.
 * Saf: `indentService` ve testler kullanır.
 */
export function copyIndentColumn(prevLines: Iterable<string>, tabSize: number): number {
  for (const text of prevLines) {
    if (text.trim() === "") continue;
    const ws = /^[ \t]*/.exec(text)![0];
    return countColumn(ws, tabSize);
  }
  return 0;
}

/**
 * Enter'da yeni satırın girinti sütunu: bulunduğu satır boş değilse (yalnız boşluk dahil) **kendi** baştaki boşluğu —
 * imlecin önündeki boşluk ve arkasındaki metin bu girintiyle yeni satıra taşınır, var olan metnin girintisi değişmez;
 * satır tamamen boşsa (`""`) en yakın boş olmayan önceki satırınki (`copyIndentColumn`). Saf.
 */
export function bodyIndentColumn(lineText: string, prevLines: Iterable<string>, tabSize: number): number {
  if (lineText !== "") return countColumn(/^[ \t]*/.exec(lineText)![0], tabSize);
  return copyIndentColumn(prevLines, tabSize);
}

/**
 * Enter (`insertNewlineAndIndent`) servisi imleç konumuyla ve benzetilmiş satır kırılmasıyla çağırır; girintileme
 * komutları (`indentSelection`) ise satır başıyla ve kırılmasız. Kırılma `ctx.lineAt(pos, -1)`'den anlaşılır: imleç satır
 * başında değilse ya da kırılmadan önceki parça satırın tamamı değilse Enter'dır (satır başında + boş satırda iki yol
 * aynı sonucu verir). Enter → `bodyIndentColumn`; girintileme → önceki dolu satır.
 */
const copyIndent = indentService.of((ctx, pos) => {
  const doc = ctx.state.doc;
  const line = doc.lineAt(pos);
  const enter = pos !== line.from || ctx.lineAt(pos, -1).text !== line.text;
  function* prev(): Generator<string> {
    for (let k = line.number - 1; k >= 1; k--) yield doc.line(k).text;
  }
  return enter ? bodyIndentColumn(line.text, prev(), ctx.state.tabSize) : copyIndentColumn(prev(), ctx.state.tabSize);
});

/**
 * Editörlerde bul / değiştir (Plan 43; spec `2026-11-29-editor-search-design.md`).
 *
 * `@codemirror/search` bu modülden ve başka hiçbir yerden STATİK içe aktarılmaz; yalnız tembel `./editor-search`
 * parçası paketi içe aktarır (`import()` ile). Statik içerme CodeMirror çekirdeğini yeni bir paylaşılan parçaya
 * böler (ölçüldü: ana paket +35 B, mapDeps 46; tavan aşılır). Bu modül yalnız kısayol saplamalarını, Türkçe
 * ifadeleri ve temayı taşır.
 *
 * Paketin `searchKeymap`'i kullanılmaz (Mod-d, Mod-g, satıra git kapsam dışı). Inspector DDL, `QueryTabs`'in
 * `[data-query-panel]` kutusunun içindedir; `App.tsx`'in pencere Ctrl+F işleyicisi onu zaten atlar. Odak eskiden ağaç
 * filtresine kayıyordu, çünkü odaklanamayan DDL görünümü odağı `body`'de bırakıyordu; asıl çözüm `focusableReadOnly`
 * (`tabindex`). Bağlar ayrıca `stopPropagation` taşır (ek güvence): `[data-query-panel]` dışındaki editörler, diyalog/üst
 * katman Esc kapatıcıları, WebView2'nin F3 / Ctrl+H davranışı.
 */

/** Paketin kullandığı ifadeler (6.7.2; "Go to line" / "go" satıra git kapsam dışı). Spec §4.3. */
export const SEARCH_PHRASES_TR: Readonly<Record<string, string>> = {
  Find: "Bul",
  Replace: "Değiştir",
  next: "Sonraki",
  previous: "Önceki",
  all: "Tümünü seç",
  "match case": "Büyük/küçük harf",
  regexp: "Düzenli ifade",
  "by word": "Tam kelime",
  replace: "Değiştir",
  "replace all": "Tümünü değiştir",
  close: "Kapat",
  "current match": "Geçerli eşleşme",
  "on line": "satır:",
  "replaced $ matches": "$ eşleşme değiştirildi",
  "replaced match on line $": "$. satırdaki eşleşme değiştirildi",
};

/**
 * Panel ve eşleşme renkleri. Temel temalar `&light .cm-button` (2 sınıf), `&light .cm-button:active` (3) gibi
 * seçiciler kullanır ve editör hep "light" sayılır: kurallar `&.cm-editor` önekiyle en az 3 sınıfa çıkarılır.
 * Yeni CSS değişkeni yok; eşleşme tonları `color-mix()` ile (spec §4.4).
 */
const searchTheme = EditorView.theme({
  "&.cm-editor .cm-panels": { backgroundColor: "var(--panel)", color: "var(--fg)" },
  "&.cm-editor .cm-panels.cm-panels-top": { borderBottom: "1px solid var(--border)" },
  "&.cm-editor .cm-search": { fontSize: "12px" },
  "&.cm-editor .cm-search label": { fontSize: "12px", color: "var(--fg)" },
  "&.cm-editor .cm-textfield": {
    backgroundColor: "var(--bg)",
    color: "var(--fg)",
    border: "1px solid var(--border)",
    borderRadius: "3px",
    padding: "1px 4px",
    fontSize: "12px",
  },
  "&.cm-editor .cm-textfield:focus": { outline: "1px solid var(--accent)", outlineOffset: "-1px" },
  "&.cm-editor .cm-button": {
    backgroundImage: "none",
    backgroundColor: "var(--panel)",
    color: "var(--fg)",
    border: "1px solid var(--border)",
    borderRadius: "3px",
    fontSize: "12px",
  },
  "&.cm-editor .cm-button:hover, &.cm-editor .cm-button:active": {
    backgroundImage: "none",
    backgroundColor: "var(--selected)",
  },
  "&.cm-editor .cm-search [name=close]": { color: "var(--muted)", cursor: "pointer" },
  "&.cm-editor .cm-searchMatch": {
    backgroundColor: "color-mix(in srgb, var(--syn-number) 28%, transparent)",
  },
  "&.cm-editor .cm-searchMatch.cm-searchMatch-selected": {
    backgroundColor: "color-mix(in srgb, var(--accent) 50%, transparent)",
    outline: "1px solid var(--accent)",
  },
});

type SearchModule = typeof import("./editor-search");
type SearchCommand = keyof SearchModule["SEARCH_COMMANDS"];

let searchModule: SearchModule | undefined;
let searchLoad: Promise<SearchModule> | undefined;
const loadSearch = (): Promise<SearchModule> =>
  (searchLoad ??= import("./editor-search").then(
    (m) => (searchModule = m),
    (e: unknown) => {
      searchLoad = undefined; // sonraki tuş yeniden dener
      throw e;
    },
  ));

/** Paket yüklenene dek boş; ilk kullanımda `searchConfig()` ile doldurulur (görünüm başına). */
const searchSlot = new Compartment();
const NO_SEARCH: Extension = [];

/** Saf: durumda arama yapılandırması yoksa kuran efekt; varsa ya da durum `searchExtensions` içermiyorsa `null`. */
export function installSearchEffect(state: EditorState, config: Extension): StateEffect<unknown> | null {
  return searchSlot.get(state) === NO_SEARCH ? searchSlot.reconfigure(config) : null;
}

function runSearch(view: EditorView, m: SearchModule, name: SearchCommand): boolean {
  if (name !== "close") {
    const fx = installSearchEffect(view.state, m.searchConfig());
    if (fx) view.dispatch({ effects: fx });
  }
  return m.SEARCH_COMMANDS[name](view);
}

/**
 * Kısayol saplaması: paket yüklüyse komutu hemen çalıştırır; değilse yükler, sonra çalıştırır (ilk Ctrl+F birkaç ms
 * gecikebilir) ve tuşu tüketir. Esc paket yüklenmeden hiçbir panel açık olamayacağı için `false` döner.
 * Yükleme hatası sessizce yutulur (tuş etkisiz kalır; günlüğe içerik yazılmaz); sonraki tuşta yeniden denenir.
 */
function lazySearch(name: SearchCommand): Command {
  return (view) => {
    if (searchModule) return runSearch(view, searchModule, name);
    if (name === "close") return false;
    loadSearch().then(
      (m) => {
        if (view.dom.isConnected) runSearch(view, m, name);
      },
      () => {},
    );
    return true;
  };
}

const searchKey = (key: string, run: Command, shift?: Command, preventDefault = true): KeyBinding => ({
  key,
  run,
  ...(shift ? { shift } : {}),
  scope: "editor search-panel",
  ...(preventDefault ? { preventDefault: true } : {}),
  stopPropagation: true,
});

export const SEARCH_KEYS: readonly KeyBinding[] = [
  searchKey("Mod-f", lazySearch("open")),
  searchKey("Mod-h", lazySearch("replace")),
  searchKey("F3", lazySearch("next"), lazySearch("previous")),
  // preventDefault YOK: CodeMirror bağ bayraklarını tuş başına birleştirir; olsaydı hiçbir komut işlemediğinde de
  // Esc yutulurdu (ör. diyalogdaki gövde editöründe Esc diyaloğa ulaşmazdı). stopPropagation yalnız bir komut
  // `true` döndüğünde uygulanır.
  searchKey("Escape", lazySearch("close"), undefined, false),
];

/** Dört editörün ortak arama uzantısı (spec §5.1). Paket tembel yüklenir. */
export function searchExtensions(): Extension[] {
  return [
    searchSlot.of(NO_SEARCH),
    Prec.high(keymap.of(SEARCH_KEYS)),
    EditorState.phrases.of(SEARCH_PHRASES_TR),
    searchTheme,
  ];
}
