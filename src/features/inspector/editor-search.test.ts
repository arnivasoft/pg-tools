import { closeSearchPanel, findNext, findPrevious, getSearchQuery, openSearchPanel, replaceAll, SearchQuery, setSearchQuery } from "@codemirror/search";
import { EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import { editorKeys } from "../query/editor-keys";
import cellCodeSrc from "../query/cell-code.ts?raw";
import queryEditorSrc from "../query/editor.ts?raw";
import sqlBodyEditorSrc from "../designer/SqlBodyEditor.tsx?raw";
import { installSearchEffect, SEARCH_KEYS, SEARCH_PHRASES_TR, searchExtensions } from "./codemirror-setup";
import codemirrorSetupSrc from "./codemirror-setup.ts?raw";
import ddlViewSrc from "./DdlView.tsx?raw";
import scriptDialogSrc from "../schema-diff/ScriptDialog.tsx?raw";
import sqlPreviewSrc from "../designer/SqlPreview.tsx?raw";
import { openReplacePanel, SEARCH_COMMANDS, searchConfig } from "./editor-search";

const TR: Record<string, string> = {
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

const stateWith = (doc: string, readOnly = false) =>
  EditorState.create({ doc, extensions: [searchExtensions(), EditorState.readOnly.of(readOnly)] });

describe("editor-search: kısayol saplamaları (paket yüklenmeden)", () => {
  it("5. paket yüklenmeden Escape bağı false döner (editörün kendi Esc'i / diyalog çalışır)", () => {
    // Bu dosyada hiçbir saplamanın `run`'ı başka tuş için çağrılmaz: çağrı modülü yükleyip bu testi bozardı.
    const esc = SEARCH_KEYS.find((b) => b.key === "Escape")!;
    expect(esc.run!({} as unknown as EditorView)).toBe(false);
  });
});

describe("editor-search: Türkçe ifadeler", () => {
  it("1. her anahtar spec §4.3'teki Türkçe karşılığı verir", () => {
    expect(SEARCH_PHRASES_TR).toEqual(TR);
    const s = stateWith("");
    for (const [k, v] of Object.entries(TR)) expect(s.phrase(k)).toBe(v);
    expect(s.phrase("replaced $ matches", 3)).toBe("3 eşleşme değiştirildi");
    expect(s.phrase("replaced match on line $", 12)).toBe("12. satırdaki eşleşme değiştirildi");
  });

  it("2. paketin kullandığı her ifade çevrilmiş (satıra git hariç)", async () => {
    // @types/node projede yok: Node modülleri dinamik (değişken) belirteçle yüklenir, tip denetimine takılmaz.
    const fsId = "node:fs";
    const modId = "node:module";
    const { readFileSync } = (await import(/* @vite-ignore */ fsId)) as {
      readFileSync(path: string, enc: string): string;
    };
    const { createRequire } = (await import(/* @vite-ignore */ modId)) as {
      createRequire(url: string): { resolve(id: string): string };
    };
    const req = createRequire(import.meta.url);
    const src = readFileSync(req.resolve("@codemirror/search"), "utf8");
    const keys = new Set<string>();
    for (const m of src.matchAll(/phrase\((?:view, )?"([^"]+)"/g)) keys.add(m[1]!);
    keys.delete("Go to line");
    keys.delete("go");
    expect(keys.size).toBeGreaterThanOrEqual(15);
    for (const k of keys) expect(SEARCH_PHRASES_TR, k).toHaveProperty([k]);
  });
});

describe("editor-search: kısayollar", () => {
  it("3. yalnız Mod-f, Mod-h, F3, Escape; panel kapsamı, yayılımı keser; Esc varsayılanı kesmez", () => {
    expect(SEARCH_KEYS.map((b) => b.key)).toEqual(["Mod-f", "Mod-h", "F3", "Escape"]);
    for (const b of SEARCH_KEYS) {
      expect(b.scope, b.key).toBe("editor search-panel");
      expect(b.stopPropagation, b.key).toBe(true);
      // Esc'te preventDefault yok: bayraklar tuş başına birleşir; olsaydı hiçbir komut işlemese de Esc yutulurdu.
      expect(b.preventDefault, b.key).toBe(b.key === "Escape" ? undefined : true);
    }
    expect(SEARCH_KEYS.find((b) => b.key === "F3")!.shift).toBeTypeOf("function");
  });

  it("4. Sorgu Aracı uygulama kısayollarıyla kesişmez", () => {
    const app = new Set(editorKeys({ onRun() {}, onCancel() {} }).map((k) => k.key));
    app.add("Mod-/");
    for (const b of SEARCH_KEYS) expect(app.has(b.key!), b.key).toBe(false);
  });
});

describe("editor-search: tembel kurulum ve komutlar", () => {
  it("6. installSearchEffect yalnız yapılandırma yokken efekt verir; kurulunca arama durumu çalışır", () => {
    const s0 = EditorState.create({ extensions: searchExtensions() });
    const fx = installSearchEffect(s0, searchConfig());
    expect(fx).not.toBeNull();
    const s1 = s0.update({ effects: fx! }).state;
    expect(installSearchEffect(s1, searchConfig())).toBeNull();
    const s2 = s1.update({ effects: setSearchQuery.of(new SearchQuery({ search: "x" })) }).state;
    expect(getSearchQuery(s2).search).toBe("x");
    expect(installSearchEffect(EditorState.create({}), searchConfig())).toBeNull();
  });

  it("7. SEARCH_COMMANDS paket komutlarına bağlıdır", () => {
    expect(SEARCH_COMMANDS.open).toBe(openSearchPanel);
    expect(SEARCH_COMMANDS.next).toBe(findNext);
    expect(SEARCH_COMMANDS.previous).toBe(findPrevious);
    expect(SEARCH_COMMANDS.close).toBe(closeSearchPanel);
    expect(SEARCH_COMMANDS.replace).toBe(openReplacePanel);
  });

  it("8. salt okunur durumda Tümünü değiştir hiçbir şey yapmaz", () => {
    let dispatched = false;
    const s = EditorState.create({ doc: "a a a", extensions: [searchConfig(), EditorState.readOnly.of(true)] }).update({
      effects: setSearchQuery.of(new SearchQuery({ search: "a", replace: "b" })),
    }).state;
    const fakeView = { state: s, dispatch: () => (dispatched = true) } as unknown as Parameters<typeof replaceAll>[0];
    expect(replaceAll(fakeView)).toBe(false);
    expect(dispatched).toBe(false);
  });
});

describe("editor-search: parça koruması (statik içe aktarma yasağı)", () => {
  // Statik içerme CodeMirror çekirdeğini yeni paylaşılan parçaya böler (ana paket +35 B); paket yalnız tembel parçada.
  const STATIC = /(?:from\s+|import\s+)["'](?:@codemirror\/search|(?:\.\.\/inspector|\.)\/editor-search(?:\.[tj]s)?)["']/;
  const sources: Record<string, string> = {
    "inspector/codemirror-setup.ts": codemirrorSetupSrc,
    "query/editor.ts": queryEditorSrc,
    "query/cell-code.ts": cellCodeSrc,
    "designer/SqlBodyEditor.tsx": sqlBodyEditorSrc,
    "inspector/DdlView.tsx": ddlViewSrc,
    "designer/SqlPreview.tsx": sqlPreviewSrc,
    "schema-diff/ScriptDialog.tsx": scriptDialogSrc,
  };

  it("9. hiçbir editör modülü paketi ya da editor-search'ü statik içe aktarmaz; codemirror-setup dinamik yükler", () => {
    for (const [name, src] of Object.entries(sources)) expect(STATIC.test(src), name).toBe(false);
    // Tür konumundaki `typeof import(...)` sayılmaz: çalışma zamanı `searchLoad ??= import(...)` aranır.
    expect(codemirrorSetupSrc).toMatch(/searchLoad \?\?= import\("\.\/editor-search"\)/);
  });
});
