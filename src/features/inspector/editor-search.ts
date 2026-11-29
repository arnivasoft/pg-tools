/**
 * Editörlerde bul / değiştir (Plan 43; spec `2026-11-29-editor-search-design.md`).
 *
 * `@codemirror/search` YALNIZ bu modülden içe aktarılır: başka bir tembel modül de doğrudan içe aktarırsa Rolldown
 * paketi ayrı bir paylaşılan parçaya bölebilir ve ana paketin `__vite__mapDeps` listesi bir girdi büyür (bütçe
 * aşılır; bkz. `codemirror-setup.ts` `bodyEditingExtensions` notu). Bu modül ana paket modüllerini içe aktarmaz.
 *
 * Paketin `searchKeymap`'i kullanılmaz (Mod-d, Mod-g, satıra git kapsam dışı). Bağlar `stopPropagation` taşır:
 * `App.tsx`'in pencere Ctrl+F işleyicisi (ağaç filtresine odak) Sorgu paneli dışındaki editörlerde (Inspector DDL)
 * olayı görmez; Esc diyalog/üst katman kapatıcılarına sızmaz; F3 / Ctrl+H WebView2'nin bul / geçmiş davranışını
 * tetiklemez.
 */
import { closeSearchPanel, findNext, findPrevious, openSearchPanel, search } from "@codemirror/search";
import { EditorState, Prec, type Extension } from "@codemirror/state";
import { EditorView, keymap, type Command, type KeyBinding } from "@codemirror/view";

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
 * Ctrl+H: paneli açar; düzenlenebilirse değiştir alanına odaklanır. Panel `showPanel` güncellemesi içinde eşzamanlı
 * kurulur, alan `openSearchPanel` döndüğünde DOM'dadır. Salt okunurda panel değiştir satırını hiç kurmaz.
 */
export const openReplacePanel: Command = (view) => {
  openSearchPanel(view);
  if (!view.state.readOnly) {
    const field = view.dom.querySelector<HTMLInputElement>(".cm-search [name=replace]");
    if (field) {
      field.focus();
      field.select();
    }
  }
  return true;
};

const bind = (b: Omit<KeyBinding, "scope" | "preventDefault" | "stopPropagation">): KeyBinding => ({
  ...b,
  scope: "editor search-panel",
  preventDefault: true,
  stopPropagation: true,
});

export const SEARCH_KEYS: readonly KeyBinding[] = [
  bind({ key: "Mod-f", run: openSearchPanel }),
  bind({ key: "Mod-h", run: openReplacePanel }),
  bind({ key: "F3", run: findNext, shift: findPrevious }),
  bind({ key: "Escape", run: closeSearchPanel }),
];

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

/** Dört editörün ortak arama uzantısı (spec §5.1). */
export function searchExtensions(): Extension[] {
  return [search({ top: true }), Prec.high(keymap.of(SEARCH_KEYS)), EditorState.phrases.of(SEARCH_PHRASES_TR), searchTheme];
}
