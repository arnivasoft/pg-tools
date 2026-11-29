# Editörlerde Bul / Değiştir (Plan 43) Uygulama Planı

> **Ajan çalıştırıcılar için:** ZORUNLU ALT-BECERİ: superpowers:subagent-driven-development (önerilen) ya da superpowers:executing-plans ile görev görev uygulayın. Adımlar `- [ ]` ile izlenir.

**Hedef:** Sorgu Aracı SQL editörü, Inspector DDL görünümü (ve designer önizlemesi), fonksiyon/trigger gövde editörü ve hücre görüntüleyicide Ctrl+F bul, Ctrl+H değiştir (yalnız düzenlenebilir editörlerde), F3/Shift+F3, Esc. Türkçe panel, uygulama temasına uyan renkler. Ana paket ve açılış kümesi **0 B** değişir; tavanlar **yükseltilmez**. Rust değişikliği yoktur.

**Mimari:**
- Tek yeni modül `src/features/inspector/editor-search.ts`: `@codemirror/search` yalnız buradan içe aktarılır. `searchExtensions()` panel yapılandırması, kısayollar, Türkçe ifadeler ve temayı tek uzantı dizisinde döner.
- Dört editör bu uzantıyı ekler. Salt okunur iki görünüm (DDL, hücre görüntüleyici) `tabindex="0"` ile klavye odağı alır (`editable(false)` korunur).
- Kısayollar `stopPropagation` taşır: `App.tsx`'in pencere Ctrl+F işleyicisi Inspector DDL'de odağı ağaç filtresine çalamaz; `App.tsx` değişmez.

**Teknoloji:** CodeMirror 6 (`@codemirror/view` 6.43.13, `@codemirror/state`), yeni `@codemirror/search` 6.7.2, SolidJS, vitest (ortam `node`, DOM yok; yalnız `*.test.ts`).

**Spec:** `docs/superpowers/specs/2026-11-29-editor-search-design.md` (bağlayıcı: §3–§8).

**Dal:** `feat/editor-search` (`main` 76884c0'dan; spec commit 93aaa1e). Git worktree kullanılmaz.

## Global Kısıtlar

- Yanıtlar, yorumlar ve commit mesajları Türkçe. Commit sonu: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Dosyalar CRLF; CRLF dosyada `sed -i` kullanılmaz (Edit aracı ya da CRLF koruyan betik).
- Yeni dış bağımlılık yalnız `@codemirror/search@6.7.2` (kullanıcı onaylı, tam sürüm). Başka paket eklenmez.
- Ana paket tavanları (`scripts/bundle-budget.json`: 124,734 / 152,407 B) **yükseltilmez**. Aşım olursa dur ve sor.
- `__vite__mapDeps` girdi sayısı **45** kalır (yeni paylaşılan parça yok).
- `tauri.conf.json` CSP/yetenekleri değişmez. `graphify-out/` ve `.superpowers/` commit edilmez. Crate geneli `cargo fmt` yok.
- Ajanlar GUI'yi deneyemez; elle maddeler `docs/smoke-test.md`'ye `[—]` olarak girer.
- Merge yalnız "main'e yerel birleştir", push yalnız "push et" ile.

## Review Focus

1. **Ctrl+F Inspector DDL'de odağı ağaç filtresine kaçırmamalı** — bağ `stopPropagation: true` olmadan pencere işleyicisi olayı görür. Görev 1 testi 3 bunu bağ düzeyinde sabitler; GUI smoke 6.
2. **Esc panel kapalıyken editörün eski Esc davranışını bozmamalı** (Sorgu editöründe tab-odak kipi, gövde editöründe `simplifySelection` + tab-odak kipi). `closeSearchPanel` kapalı panelde `false` döner; Görev 1 testi 6 bunu durum düzeyinde sabitler.
3. **Salt okunur durumda değiştirme olmamalı** — panel değiştir satırını gizler; Ctrl+H salt okunurda değiştir alanına odaklanmaz. Paketin `replaceNext`/`replaceAll` komutları `state.readOnly`'de `false` döner (6.7.2 kaynağı); Görev 1 testi 7.
4. **Yeni paylaşılan parça doğmamalı** (ana +~30 B → bütçe aşımı). Görev 2 ölçümü.
5. **Tema seçicileri paketin temel temasını yenmeli** (`&light .cm-button` vb. 2–3 sınıf). Görev 1 seçicileri `&.cm-editor` önekiyle yükseltir; GUI smoke 11.

---

## Kararlar

1. **Paket keymap'i kullanılmaz.** Spec §4.1: yalnız `Mod-f`, `Mod-h`, `F3` (shift: önceki), `Escape`. Hepsi `scope: "editor search-panel"`, `preventDefault: true`, `stopPropagation: true`. `view` 6.43 `runHandlers`'ı `stopPropagation`'ı yalnız komut `true` döndüğünde ya da `preventDefault` bağında uygular (kaynak okundu); panel içindeki tuşlar `runScopeHandlers(view, e, "search-panel")` ile aynı yoldan geçer.
2. **`Prec.high`:** arama bağları editörlerin olağan keymap'lerinden önce. Sorgu editörünün `Prec.highest` uygulama kısayolları (F5, Mod-Enter, Ctrl-., Mod-Shift-f, F7, Shift-F7, Mod-/) önde kalır; kesişim yok (test 4).
3. **Ctrl+H komutu (`openReplacePanel`):** `openSearchPanel(view)` çağırır. Panel, `showPanel` eklentisinin güncellemesi içinde eşzamanlı kurulur (view kaynağı: panel `mount()` dispatch sırasında çağrılır), bu yüzden hemen ardından `view.dom.querySelector(".cm-search [name=replace]")` bulunur. Durum salt okunur değilse alana odaklanır ve içeriğini seçer. Her durumda `true` döner.
4. **Türkçe ifadeler** `EditorState.phrases.of(SEARCH_PHRASES_TR)`; tablo spec §4.3'ten birebir (15 anahtar).
5. **Panel üstte:** `search({ top: true })`.
6. **Tema özgüllüğü:** paketin ve view'un temel teması `&light .cm-button` (2 sınıf), `&light .cm-button:active` (3) gibi seçiciler kullanır; uygulama temayı CSS değişkenleriyle değiştirdiği için editör hep "light" sayılır (bkz. `codemirror-setup.ts` seçim yorumu). Bütün kurallar `&.cm-editor` önekiyle yazılır (en az 3 sınıf; `:active` ve geçerli eşleşme 4).
7. **Renkler yeni CSS değişkeni eklemeden** mevcutlardan (`--bg`, `--fg`, `--panel`, `--border`, `--selected`, `--muted`, `--accent`, `--syn-number`; hepsi tema CSS'inde tanımlı, doğrulandı) ve `color-mix()` ile.
8. **Salt okunur görünümlerin odağı:** `EditorView.contentAttributes.of({ tabindex: "0" })` + `.cm-content:focus-visible` çerçevesi. Tek kaynak `codemirror-setup.ts`'te `focusableReadOnly` (DDL ve hücre görüntüleyici paylaşır). view 6.43 `editable(false)` iken `tabIndex > -1` içeriği seçim/odak için açıkça destekler (kaynak satır ~3061); keymap işleyicisi `editable`'a bakmaz. Görev 2 uygulayıcısı bunu `node_modules/@codemirror/view/dist/index.js`'te yeniden doğrular; tutmazsa spec §5.3 yedeği (yalnız `EditorState.readOnly`) uygulanır ve spec §9'a yazılır.
9. **Parça yerleşimi:** `@codemirror/search` yalnız `editor-search.ts`'ten içe aktarılır. Dört tüketicinin hepsi zaten `codemirror-setup.ts`'i içe aktarır (`editor.ts`, `cell-code.ts`, `DdlView.tsx` ve `SqlBodyEditor.tsx` dolaylı). Ölçümde yeni parça çıkarsa: `editor-search.ts`'in içeriği `codemirror-setup.ts` içine taşınır (dışa aktarılan adlar aynı), yeniden ölçülür; yine çıkarsa dur ve sor.

## Dosya Yapısı

| Dosya | Görev | Sorumluluk |
|---|---|---|
| `package.json`, `bun.lock` | 1 | `@codemirror/search` 6.7.2 |
| `src/features/inspector/editor-search.ts` (yeni) | 1 | `searchExtensions`, `SEARCH_KEYS`, `SEARCH_PHRASES_TR`, `openReplacePanel`, tema |
| `src/features/inspector/editor-search.test.ts` (yeni) | 1 | Testler 1–7 |
| `src/features/inspector/codemirror-setup.ts` | 2 | `focusableReadOnly`; `createReadOnlyEditor` ve `bodyEditingExtensions`'a arama |
| `src/features/query/editor.ts` | 2 | `createQueryEditor`'a arama |
| `src/features/query/cell-code.ts` | 2 | `createCodeViewer`'a arama + odak |
| `src/features/inspector/codemirror-setup.test.ts` | 2 | Bağlantı testleri |
| `docs/testing.md`, `docs/smoke-test.md`, spec §9 | 2 | Belgeler, ölçüm |

---

### Task 1: Bağımlılık ve arama modülü

**Files:**
- Modify: `package.json`, `bun.lock`
- Create: `src/features/inspector/editor-search.ts`
- Test: `src/features/inspector/editor-search.test.ts`

**Interfaces:**
- Produces:
  - `export function searchExtensions(): Extension[]`
  - `export const SEARCH_KEYS: readonly KeyBinding[]`
  - `export const SEARCH_PHRASES_TR: Readonly<Record<string, string>>`
  - `export const openReplacePanel: Command`

- [ ] **Step 1: Paketi ekle**

Bun oturum PATH'inde olmayabilir: `~/.bun/bin/bun`.

Run: `~/.bun/bin/bun add @codemirror/search@6.7.2 --exact`

Ardından doğrula:
- `package.json` `dependencies`'te `"@codemirror/search": "6.7.2"` (şapkasız).
- `git diff --stat bun.lock` yalnız bu paketi ekler; `grep -c '"@codemirror/view@' bun.lock` ve `grep -c '"@codemirror/state@' bun.lock` öncekiyle aynı (ikinci kopya yok). Başka paket eklendiyse dur ve bildir.
- `package.json` CRLF ise CRLF kalır (`file package.json` öncesi/sonrası).

- [ ] **Step 2: Başarısız testleri yaz**

`src/features/inspector/editor-search.test.ts`:

```ts
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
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

  it("2. paketin kullandığı her ifade çevrilmiş (satıra git hariç)", () => {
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
```

- [ ] **Step 3: Testin başarısız olduğunu gör**

Run: `npx vitest run src/features/inspector/editor-search.test.ts`
Expected: FAIL — `./editor-search` bulunamadı.

- [ ] **Step 4: Modülü yaz**

`src/features/inspector/editor-search.ts`:

```ts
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
```

Not: `EditorView.theme` rule'larında `"a, b"` virgüllü seçici style-mod'da her parçaya `&` uygulanarak desteklenir. Tip denetimi ya da build bunu reddederse iki ayrı anahtara bölün.

- [ ] **Step 5: Testleri ve tip denetimini koş**

Run: `npx vitest run src/features/inspector/editor-search.test.ts`
Expected: 7 test PASS.

Run: `npm run typecheck`
Expected: hatasız.

Test 2 başarısız olursa (paket 6.7.2'de yeni bir ifade kullanıyor): ifadeyi `SEARCH_PHRASES_TR`'ye ve testteki `TR`'ye ekleyin, spec §4.3 tablosuna satır ekleyin ve raporda belirtin.

- [ ] **Step 6: Commit**

```bash
git add package.json bun.lock src/features/inspector/editor-search.ts src/features/inspector/editor-search.test.ts
git commit -m "feat(editor-search): arama modülü, Türkçe ifadeler ve kısayollar

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: Editörlere bağlama, ölçüm ve belgeler

**Files:**
- Modify: `src/features/inspector/codemirror-setup.ts` (`createReadOnlyEditor`, `bodyEditingExtensions`; yeni `focusableReadOnly`)
- Modify: `src/features/query/editor.ts` (`createQueryEditor`)
- Modify: `src/features/query/cell-code.ts` (`createCodeViewer`)
- Test: `src/features/inspector/codemirror-setup.test.ts`
- Modify: `docs/testing.md`, `docs/smoke-test.md`, `docs/superpowers/specs/2026-11-29-editor-search-design.md` (§9)

**Interfaces:**
- Consumes: `searchExtensions(): Extension[]` (Görev 1).
- Produces: `export const focusableReadOnly: Extension` (`codemirror-setup.ts`).

- [ ] **Step 1: Ölçüm tabanını kaydet (bağlamadan önce)**

```bash
npm run build > /dev/null && npm run bundle:check | grep -E "Ana paket|Açılış"
ls dist/assets | sed -E 's/-[A-Za-z0-9_-]{8}\.(js|css)$/.\1/' | sort > "$SCRATCH/chunks-before.txt"
node -e "const fs=require('fs');const f=fs.readdirSync('dist/assets').find(n=>/^index-.*\.js$/.test(n));const m=fs.readFileSync('dist/assets/'+f,'utf8').match(/m\.f=\[([^\]]*)\]/);console.log('mapDeps',m?m[1].split(',').length:'bulunamadı')"
```

(`$SCRATCH` dispatch'te verilen geçici klasördür.) Expected: 124,705 / 152,378 B, mapDeps 45. `mapDeps` deseni bulunamazsa ana paketteki `__vite__mapDeps` dizisini elle bulun ve sayma komutunu raporda belirtin; aynı komut Step 6'da kullanılır.

- [ ] **Step 2: Başarısız bağlantı testlerini yaz**

`src/features/inspector/codemirror-setup.test.ts` sonuna (mevcut içe aktarımlara `createReadOnlyEditor` eklenmez — DOM gerekir; durum düzeyinde denenir):

```ts
import { getSearchQuery, SearchQuery, setSearchQuery } from "@codemirror/search";
import { EditorView } from "@codemirror/view";
import { focusableReadOnly } from "./codemirror-setup";

describe("codemirror-setup: arama bağlantısı (Plan 43)", () => {
  it("gövde editörü uzantıları arama durumunu ve Türkçe ifadeleri içerir", () => {
    // Arama alanı yoksa efekt yok sayılır ve `getSearchQuery` varsayılan sorguyu ("") döner.
    const s = EditorState.create({ extensions: bodyEditingExtensions("  ") }).update({
      effects: setSearchQuery.of(new SearchQuery({ search: "x" })),
    }).state;
    expect(getSearchQuery(s).search).toBe("x");
    expect(s.phrase("Find")).toBe("Bul");
  });

  it("focusableReadOnly içeriğe tabindex=0 verir", () => {
    const s = EditorState.create({ extensions: focusableReadOnly });
    const attrs = s.facet(EditorView.contentAttributes);
    expect(attrs.some((a) => typeof a !== "function" && a.tabindex === "0")).toBe(true);
  });
});
```

(İçe aktarımlar dosyanın başındaki içe aktarım bloğuna taşınır; mevcut `./codemirror-setup` içe aktarımına `focusableReadOnly` eklenir; `describe/expect/it` ve `EditorState` zaten içe aktarılmıştır.)

Run: `npx vitest run src/features/inspector/codemirror-setup.test.ts`
Expected: FAIL — `focusableReadOnly` dışa aktarılmamış (tip/çalışma hatası); arama sorgusu `""`, ifade `"Find"`.

- [ ] **Step 3: Odak kaynağını doğrula**

`node_modules/@codemirror/view/dist/index.js`'te (a) `tabIndex > -1` koşulunu (`editable` yokken seçim/odak), (b) keymap `keydown` işleyicisinin `editable` facet'ine bakmadığını doğrulayın. İkisi tutuyorsa Karar 8 uygulanır. Tutmuyorsa spec §5.3 yedeği: DDL ve hücre görüntüleyicide `EditorView.editable.of(false)` kaldırılır, `EditorState.readOnly.of(true)` kalır; `focusableReadOnly` yalnız odak çerçevesi temasını taşır. Sonucu Step 7'de spec §9'a yazın.

- [ ] **Step 4: Bağla**

`src/features/inspector/codemirror-setup.ts`:

1. İçe aktarım: `import { searchExtensions } from "./editor-search";`
2. Yeni dışa aktarım (`sharedTheme`'in altına):

```ts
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
```

3. `createReadOnlyEditor` uzantılarına `sqlLookExtensions()`'tan sonra, `extra`'dan önce: `searchExtensions(), focusableReadOnly,`
4. `bodyEditingExtensions` dönüş dizisinin sonuna: `searchExtensions(),`

`src/features/query/editor.ts`:
- İçe aktarım satırını `import { sqlLookExtensions } from "../inspector/codemirror-setup";` yanına: `import { searchExtensions } from "../inspector/editor-search";`
- `createQueryEditor` `extensions` dizisinde `sqlLookExtensions(),` satırından hemen sonra: `searchExtensions(),`

`src/features/query/cell-code.ts`:
- İçe aktarım: `import { focusableReadOnly, sharedHighlight, sharedTheme } from "../inspector/codemirror-setup";` ve `import { searchExtensions } from "../inspector/editor-search";`
- `createCodeViewer` uzantılarında `sharedTheme,` satırından sonra: `searchExtensions(), focusableReadOnly,`

Karar 9 gereği `editor.ts` ve `cell-code.ts` `editor-search.ts`'i doğrudan içe aktarır; bu modül paketi tek yerden içe aktardığı için parça yerleşimi `codemirror-setup.ts` ile aynı giriş kümesindedir. Step 6 bunu ölçer.

- [ ] **Step 5: Testler ve tip denetimi**

Run: `npx vitest run src/features/inspector/ src/features/query/`
Expected: PASS (yeni 2 test dahil).

Run: `npm run typecheck && npx vitest run`
Expected: hatasız; tüm testler geçer (önce 2792 + Görev 1'in 7'si + bu görevin 2'si = 2801).

- [ ] **Step 6: Paket ölçümü**

Step 1'deki komutları yeniden koşun (`chunks-after.txt`):

```bash
npm run build > /dev/null && npm run bundle:check
ls dist/assets | sed -E 's/-[A-Za-z0-9_-]{8}\.(js|css)$/.\1/' | sort > "$SCRATCH/chunks-after.txt"
diff "$SCRATCH/chunks-before.txt" "$SCRATCH/chunks-after.txt"
```

Expected:
- `bundle:check` geçer; ana paket **124,705 B**, açılış **152,378 B** (değişmedi).
- mapDeps **45**.
- `diff` boş (yeni parça adı yok).
- CodeMirror'ı taşıyan tembel parçanın (Step 1'de hangisi olduğu `grep -l "cm-panels" dist/assets/*.js` ile bulunur) öncesi/sonrası bayt farkı not edilir.

Yeni parça çıkarsa ya da ana paket değişirse Karar 9: `editor-search.ts`'in içeriğini `codemirror-setup.ts`'e taşıyın (aynı dışa aktarılan adlar; `editor.ts`/`cell-code.ts`/test içe aktarımları `codemirror-setup`'a döner; `editor-search.ts` silinir, test dosyası `editor-search.test.ts` adını korur ve `./codemirror-setup`'tan içe aktarır). Yeniden ölçün. Yine aşarsa **BLOCKED** bildirin; tavan yükseltmeyin.

- [ ] **Step 7: Belgeler**

`docs/superpowers/specs/2026-11-29-editor-search-design.md` §9 "Plan notları" altındaki parantezli satırın yerine:
- Ölçüm: ana / açılış bayt, mapDeps, CodeMirror parçasının adı (karma hariç) ve bayt farkı.
- Odak doğrulamasının sonucu (Karar 8 ya da yedek).
- Kesin renkler: `.cm-searchMatch` `color-mix(in srgb, var(--syn-number) 28%, transparent)`, geçerli eşleşme `color-mix(in srgb, var(--accent) 50%, transparent)` + `1px solid var(--accent)` çerçeve (değiştirildiyse yeni değer).
- Bilinen davranış: sorgu çalışırken (salt okunur) açık kalan panelin değiştir satırı panel yeniden açılana dek görünür kalır; değiştirme komutları salt okunurda hiçbir şey yapmaz (`replaceNext`/`replaceAll` `false`).

`docs/testing.md` sonuna:

```markdown
## Editörde arama testleri (Plan 43)

`src/features/inspector/`; spec `2026-11-29-editor-search-design.md` §7. Panel DOM'u, odak ve tema GUI'de elle denenir (`docs/smoke-test.md` "Editörde arama (Plan 43)").

- **`editor-search.test.ts`:** 15 Türkçe ifade ve `$` yer tutucusu; paket kaynağındaki her `phrase(...)` anahtarının çevrili olması (satıra git hariç; paket güncellenince kırılır); kısayollar yalnız `Mod-f`, `Mod-h`, `F3` (shift: önceki), `Escape`, hepsi `editor search-panel` kapsamında, `preventDefault` ve `stopPropagation` ile; Sorgu Aracı uygulama kısayollarıyla kesişim yok; arama durumu kurulur; kapalı panelde Esc `false` (editörün kendi Esc'i sürer); salt okunurda Tümünü değiştir etkisiz.
- **`codemirror-setup.test.ts` (Plan 43 bölümü):** gövde editörü uzantıları aramayı içerir; `focusableReadOnly` içeriğe `tabindex="0"` verir.
- **Paket:** tavanlar değişmedi; ana paket ve açılış kümesi değişmedi, mapDeps 45, yeni parça yok. `@codemirror/search` yalnız `editor-search.ts`'ten içe aktarılır; başka bir modül doğrudan içe aktarırsa ayrı paylaşılan parça doğabilir (ana +~30 B).
```

`docs/smoke-test.md` sonuna, spec §8'deki 12 maddeyle:

```markdown
## Editörde arama (Plan 43)

Ön koşul: bir sunucu bağlantısı; 5.000+ satırlık DDL'i olan bir nesne (ör. çok kolonlu tablo ya da uzun fonksiyon); JSON ve XML değerli bir kolon.

Kod görevlerinde GUI elle denenmedi; bu bölümdeki tüm maddeler ilk elle denemedir.
```

ardından spec §8'in 1–12 maddeleri, her biri `- [ ] **N. Başlık:** metin **[—]**` biçiminde (başlık: maddenin ilk birkaç kelimesi, ör. "Sorgu Aracı bul", "Sorgu Aracı değiştir", "Seçenekler", "Esc", "Çalışırken", "DDL bul", "DDL odak", "Gövde editörü", "Hücre görüntüleyici", "Ağaç filtresi", "Tema", "Büyük DDL").

Bu üç dosya CRLF'tir; Edit aracıyla ekleyin ve satır sonlarının CRLF kaldığını `file` ile doğrulayın.

- [ ] **Step 8: Commit**

```bash
git add src/features/inspector/codemirror-setup.ts src/features/inspector/codemirror-setup.test.ts src/features/query/editor.ts src/features/query/cell-code.ts docs/testing.md docs/smoke-test.md docs/superpowers/specs/2026-11-29-editor-search-design.md
git commit -m "feat(editor-search): dört editöre arama, salt okunur odak, ölçüm ve belgeler

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

(Karar 9 yedeği uygulandıysa `git add` listesine `src/features/inspector/editor-search.ts` silinmesi ve `editor-search.test.ts` de eklenir.)
