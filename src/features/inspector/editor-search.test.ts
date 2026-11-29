import { closeSearchPanel, findPrevious, getSearchQuery, replaceAll, SearchQuery, setSearchQuery } from "@codemirror/search";
import { EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { editorKeys } from "../query/editor-keys";
import { SEARCH_KEYS, SEARCH_PHRASES_TR, searchExtensions } from "./editor-search";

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
  it("3. yalnız Mod-f, Mod-h, F3, Escape; hepsi panel kapsamında, varsayılanı ve yayılımı keser", () => {
    expect(SEARCH_KEYS.map((b) => b.key)).toEqual(["Mod-f", "Mod-h", "F3", "Escape"]);
    for (const b of SEARCH_KEYS) {
      expect(b.scope, b.key).toBe("editor search-panel");
      expect(b.preventDefault, b.key).toBe(true);
      expect(b.stopPropagation, b.key).toBe(true);
    }
    expect(SEARCH_KEYS.find((b) => b.key === "F3")!.shift).toBe(findPrevious);
    expect(SEARCH_KEYS.find((b) => b.key === "Escape")!.run).toBe(closeSearchPanel);
  });

  it("4. Sorgu Aracı uygulama kısayollarıyla kesişmez", () => {
    const app = new Set(editorKeys({ onRun() {}, onCancel() {} }).map((k) => k.key));
    app.add("Mod-/");
    for (const b of SEARCH_KEYS) expect(app.has(b.key!), b.key).toBe(false);
  });
});

describe("editor-search: durum", () => {
  it("5. uzantı arama durumunu kurar", () => {
    const s = stateWith("select id from t").update({ effects: setSearchQuery.of(new SearchQuery({ search: "id" })) }).state;
    expect(getSearchQuery(s).search).toBe("id");
  });

  it("6. panel kapalıyken Escape bağı false döner (editörün kendi Esc'i çalışır)", () => {
    const s = stateWith("x");
    const fakeView = { state: s } as unknown as Parameters<typeof closeSearchPanel>[0];
    expect(closeSearchPanel(fakeView)).toBe(false);
  });

  it("7. salt okunur durumda Tümünü değiştir hiçbir şey yapmaz", () => {
    let dispatched = false;
    const s = stateWith("a a a", true).update({
      effects: setSearchQuery.of(new SearchQuery({ search: "a", replace: "b" })),
    }).state;
    const fakeView = { state: s, dispatch: () => (dispatched = true) } as unknown as Parameters<typeof replaceAll>[0];
    expect(replaceAll(fakeView)).toBe(false);
    expect(dispatched).toBe(false);
  });
});
