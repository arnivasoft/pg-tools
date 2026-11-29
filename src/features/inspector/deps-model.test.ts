import { describe, expect, it } from "vitest";
import type { DepRow } from "../../ipc/bindings/DepRow";
import type { DepType } from "../../ipc/bindings/DepType";
import type { SearchHit } from "../../ipc/bindings/SearchHit";
import {
  canReveal,
  cascadeAllowed,
  cascadeOn,
  current,
  depText,
  hiddenCount,
  hiddenPref,
  keyAction,
  moveSel,
  nameText,
  notes,
  requestNeeded,
  typeText,
  visibleRows,
} from "./deps-model";
import { ALL_KINDS } from "./all-kinds.test-helper";
import { td } from "./strings-deps";

const row = (p: Partial<DepRow> = {}): DepRow => ({
  typeLabel: "table",
  identity: "public.t",
  deptype: "normal",
  code: "n",
  depth: 1,
  hidden: false,
  hit: null,
  otherDb: null,
  count: null,
  schema: "public",
  ...p,
});
const hit = (kind: SearchHit["kind"]): SearchHit => ({ id: "x", path: [], kind, searchKind: "table", name: "t", schema: null, owner: null, system: false });

describe("requestNeeded", () => {
  it("veritabanının bağımlıları istenmez", () => {
    expect(requestNeeded("dependents", "database")).toBe(false);
    expect(requestNeeded("dependencies", "database")).toBe(true);
    for (const k of ["table", "role", "tablespace"] as const) expect(requestNeeded("dependents", k)).toBe(true);
  });
});

describe("cascadeAllowed", () => {
  it("veritabanı, rol, tablespace hariç", () => {
    for (const k of ["database", "role", "tablespace"] as const) expect(cascadeAllowed(k)).toBe(false);
    for (const k of ["table", "view", "column", "schema", "function", "extension", "subscription"] as const) expect(cascadeAllowed(k)).toBe(true);
  });
});

describe("current", () => {
  const e = { id: "A", cascade: false, value: 7 };
  it("eşit kimlik ve cascade değeri verir", () => expect(current(e, "A", false)).toBe(7));
  it("farklı kimlik undefined", () => expect(current(e, "B", false)).toBeUndefined());
  it("aynı kimlik farklı cascade undefined", () => expect(current(e, "A", true)).toBeUndefined());
  it("undefined girdi undefined", () => expect(current<number>(undefined, "A", false)).toBeUndefined());
});

describe("visibleRows / hiddenCount", () => {
  const rows = [row({ identity: "a" }), row({ identity: "b", hidden: true }), row({ identity: "c" })];
  it("kapalıyken gizliler çıkar, sıra korunur", () => {
    expect(visibleRows(rows, false).map((r) => r.identity)).toEqual(["a", "c"]);
    expect(hiddenCount(rows)).toBe(1);
  });
  it("açıkken hepsi", () => expect(visibleRows(rows, true).map((r) => r.identity)).toEqual(["a", "b", "c"]));
});

describe("moveSel", () => {
  it("seçim yokken", () => {
    expect(moveSel(-1, 5, "ArrowDown")).toBe(0);
    expect(moveSel(-1, 5, "ArrowUp")).toBe(4);
  });
  it("sınırda kalır", () => {
    expect(moveSel(4, 5, "ArrowDown")).toBe(4);
    expect(moveSel(0, 5, "ArrowUp")).toBe(0);
  });
  it("Home / End", () => {
    expect(moveSel(2, 5, "Home")).toBe(0);
    expect(moveSel(2, 5, "End")).toBe(4);
  });
  it("boş liste -1; bilinmeyen tuş sel", () => {
    for (const k of ["ArrowDown", "ArrowUp", "Home", "End", "x"]) expect(moveSel(3, 0, k)).toBe(-1);
    expect(moveSel(2, 5, "PageDown")).toBe(2);
  });
});

describe("canReveal", () => {
  it("hit'e bağlı", () => {
    expect(canReveal(row())).toBe(false);
    expect(canReveal(row({ hit: hit("table") }))).toBe(true);
  });
});

describe("typeText", () => {
  it("hit türü, typeLabel, özet satırı", () => {
    expect(typeText(row({ hit: hit("view") }))).toBe("View");
    expect(typeText(row({ typeLabel: "cast" }))).toBe("cast");
    expect(typeText(row({ otherDb: "crm", count: 3 }))).toBe("Database");
  });
});

describe("nameText", () => {
  it("normal ve özet satırı", () => {
    expect(nameText(row())).toBe("public.t");
    expect(nameText(row({ otherDb: "crm", count: 1234 }))).toBe("crm veritabanında 1.234 nesne");
  });
});

describe("depText", () => {
  it("her tür için td.depType; other kodu; özet boş", () => {
    const types = Object.keys(td.depType).filter((k) => k !== "other") as DepType[];
    expect(types).toHaveLength(13);
    for (const t of types) expect(depText(row({ deptype: t }))).toBe(td.depType[t]);
    expect(depText(row({ deptype: "other", code: "z" }))).toBe("z");
    expect(depText(row({ otherDb: "crm", count: 1 }))).toBe("");
  });
});

describe("notes", () => {
  it("rol ve veritabanı notları", () => {
    expect(notes("dependencies", "role")).toEqual([td.roleNote]);
    expect(notes("dependents", "database")).toEqual([td.dbDependents]);
    expect(notes("dependents", "role")).toEqual([]);
    expect(notes("dependencies", "table")).toEqual([]);
  });
});

describe("hiddenPref", () => {
  it("kip başına bağımsız", () => {
    expect(hiddenPref.get("dependencies")).toBe(false);
    expect(hiddenPref.get("dependents")).toBe(false);
    hiddenPref.set("dependents", true);
    try {
      expect(hiddenPref.get("dependents")).toBe(true);
      expect(hiddenPref.get("dependencies")).toBe(false);
    } finally {
      hiddenPref.set("dependents", false);
    }
    expect(hiddenPref.get("dependents")).toBe(false);
  });
});

describe("requestNeeded / cascadeAllowed: 53 türün tamamı", () => {
  const noCascade = new Set(["database", "role", "tablespace"]);
  it("cascadeAllowed yalnız database/role/tablespace için false", () => {
    for (const k of ALL_KINDS) expect(cascadeAllowed(k), k).toBe(!noCascade.has(k));
  });
  it("requestNeeded: dependents yalnız database'de false, dependencies hep true", () => {
    for (const k of ALL_KINDS) {
      expect(requestNeeded("dependents", k), k).toBe(k !== "database");
      expect(requestNeeded("dependencies", k), k).toBe(true);
    }
  });
});

describe("cascadeOn", () => {
  it("farklı kimlikte ya da işaretsizken false", () => {
    expect(cascadeOn("a", "b", "table")).toBe(false);
    expect(cascadeOn(null, "a", "table")).toBe(false);
  });
  it("aynı kimlik + database/role/tablespace false", () => {
    for (const k of ["database", "role", "tablespace"] as const) expect(cascadeOn("a", "a", k), k).toBe(false);
  });
  it("aynı kimlik + table true", () => {
    expect(cascadeOn("a", "a", "table")).toBe(true);
  });
});

describe("keyAction", () => {
  // [key, ctrl, alt, meta, shift, composing, hasSel, textSelected] → beklenen
  const cases: [string, boolean, boolean, boolean, boolean, boolean, boolean, boolean, ReturnType<typeof keyAction>][] = [
    ["ArrowDown", false, false, false, false, true, true, false, null],
    ["Enter", false, false, false, false, true, true, false, null],
    ["c", true, false, false, false, true, true, false, null],
    ["ArrowDown", false, false, false, false, false, false, false, "move"],
    ["ArrowUp", false, false, false, false, false, true, false, "move"],
    ["Home", false, false, false, false, false, true, false, "move"],
    ["End", false, false, false, false, false, false, false, "move"],
    ["ArrowDown", false, false, false, true, false, true, false, null],
    ["ArrowDown", true, false, false, false, false, true, false, null],
    ["Home", false, true, false, false, false, true, false, null],
    ["End", false, false, true, false, false, true, false, null],
    ["Enter", false, false, false, false, false, true, false, "reveal"],
    ["Enter", false, false, false, false, false, false, false, null],
    ["Enter", true, false, false, false, false, true, false, null],
    ["Enter", false, false, false, true, false, true, false, null],
    ["c", true, false, false, false, false, true, false, "copy"],
    ["C", true, false, false, false, false, true, false, "copy"],
    ["c", true, false, false, false, false, false, false, null],
    ["c", true, false, false, false, false, true, true, null],
    ["c", true, false, false, true, false, true, false, null],
    ["c", true, true, false, false, false, true, false, null],
    ["c", true, false, true, false, false, true, false, null],
    ["c", false, false, false, false, false, true, false, null],
    ["a", false, false, false, false, false, true, false, null],
    ["PageDown", false, false, false, false, false, true, false, null],
  ];
  it.each(cases)("%s ctrl=%s alt=%s meta=%s shift=%s ime=%s sel=%s metin=%s → %s", (k, c, a, m, s, ime, sel, txt, want) => {
    expect(keyAction(k, c, a, m, s, ime, sel, txt)).toBe(want);
  });
});
