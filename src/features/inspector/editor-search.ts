/**
 * Editörlerde bul / değiştir: TEMBEL parça (Plan 43; spec `2026-11-29-editor-search-design.md`).
 *
 * `@codemirror/search` YALNIZ bu modülden içe aktarılır ve bu modül yalnız `codemirror-setup.ts` içinden dinamik
 * `import()` ile yüklenir. Herhangi bir yerden STATİK içe aktarma Rolldown'un CodeMirror çekirdeğini yeni bir
 * paylaşılan parçaya bölmesine yol açar (ölçüldü: ana paket +35 B, mapDeps 45 -> 46; tavan aşılır).
 *
 * Paketin `searchKeymap`'i kullanılmaz (Mod-d, Mod-g, satıra git kapsam dışı); kısayol saplamaları
 * `codemirror-setup.ts`'te durur ve komutları `SEARCH_COMMANDS` üzerinden çağırır.
 */
import { closeSearchPanel, findNext, findPrevious, openSearchPanel, search } from "@codemirror/search";
import type { Extension } from "@codemirror/state";
import type { Command } from "@codemirror/view";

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

/** Tembel parçanın komut tablosu (codemirror-setup'taki kısayol saplamaları çağırır). */
export const SEARCH_COMMANDS = {
  open: openSearchPanel,
  replace: openReplacePanel,
  next: findNext,
  previous: findPrevious,
  close: closeSearchPanel,
} satisfies Record<string, Command>;

/** Paketin durum alanı + panel yapılandırması (spec §4.2: panel üstte). */
export function searchConfig(): Extension {
  return search({ top: true });
}
