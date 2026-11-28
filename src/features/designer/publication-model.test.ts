import { describe, expect, it } from "vitest";
import type { LookupItem } from "../../ipc/bindings/LookupItem";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { PublicationDef } from "../../ipc/bindings/PublicationDef";
import type { PublicationTable } from "../../ipc/bindings/PublicationTable";
import {
  addPublicationSchema, addPublicationTable, asPublication, generatedColumnsFromKey, generatedColumnsKey,
  publicationAllTablesPatch, publicationColumnChoices, publicationNeedsSuperuser, publicationNotes, publicationPatch,
  publicationTableChoices, publicationTableKey, publicationTableWarnings, rebuiltPublicationTables, removePublicationSchema,
  removePublicationTable, removedPublicationTables, restorePublicationTable, setColumnList, togglePublicationColumn,
  updatePublicationTable,
} from "./publication-model";

const tbl = (schema: string, name: string, p: Partial<PublicationTable> = {}): PublicationTable => ({
  schema, name, columns: null, where: null, ...p,
});
const pub = (p: Partial<PublicationDef> = {}): PublicationDef & { kind: "publication" } => ({
  kind: "publication", name: "p", owner: null, allTables: false, tables: [], schemas: [],
  publish: { insert: true, update: true, delete: true, truncate: true }, viaPartitionRoot: false,
  publishGeneratedColumns: null, comment: null, editable: true, unsupported: [], ...p,
});
const schema = (): ObjectDef => ({ kind: "schema", name: "app", owner: null, comment: null });
const item = (value: string, detail: string | null = null): LookupItem => ({ value, detail });

describe("asPublication / publicationPatch", () => {
  it("başka türde null; kendi türünü döndürür", () => {
    expect(asPublication(schema())).toBeNull();
    expect(asPublication(null)).toBeNull();
    const d = pub();
    expect(asPublication(d)).toBe(d);
  });
  it("tür uyuşmazlığında aynı nesne; aksi yeni nesne, girdi değişmez", () => {
    const s = schema();
    expect(publicationPatch(s, { name: "x" })).toBe(s);
    const d = pub();
    const out = publicationPatch(d, { name: "x" });
    expect(out).not.toBe(d);
    expect(out).toMatchObject({ kind: "publication", name: "x" });
    expect(d.name).toBe("p");
  });
});

describe("publicationAllTablesPatch (Karar 5)", () => {
  it("açınca listeler boşalır; kapatınca listelere dokunulmaz", () => {
    expect(publicationAllTablesPatch(true)).toEqual({ allTables: true, tables: [], schemas: [] });
    expect(publicationAllTablesPatch(false)).toEqual({ allTables: false });
  });
});

describe("publicationTableKey", () => {
  it("nokta içeren adlar çakışmaz", () => {
    expect(publicationTableKey({ schema: "a.b", name: "c" })).not.toBe(publicationTableKey({ schema: "a", name: "b.c" }));
  });
});

describe("tablo satırları (Karar 6)", () => {
  it("addPublicationTable: sona ekler, columns/where null; girdi değişmez", () => {
    const d = pub({ tables: [tbl("public", "a")] });
    const out = addPublicationTable(d, "app", "b");
    expect(out.tables).toEqual([tbl("public", "a"), { schema: "app", name: "b", columns: null, where: null }]);
    expect(d.tables).toHaveLength(1);
  });
  it("aynı anahtar ve boş ad → aynı nesne; büyük/küçük harf farklı ad ayrı tablo", () => {
    const d = pub({ tables: [tbl("public", "a")] });
    expect(addPublicationTable(d, "public", "a")).toBe(d);
    expect(addPublicationTable(d, "public", "")).toBe(d);
    expect(addPublicationTable(d, "public", "A").tables).toHaveLength(2);
  });
  it("removePublicationTable: indeksteki satır; indeks dışı no-op", () => {
    const d = pub({ tables: [tbl("s", "a"), tbl("s", "b")] });
    expect(removePublicationTable(d, 0).tables).toEqual([tbl("s", "b")]);
    expect(removePublicationTable(d, 5)).toBe(d);
    expect(removePublicationTable(d, -1)).toBe(d);
  });
  it("updatePublicationTable: yalnız columns/where; şema/ad korunur; indeks dışı no-op", () => {
    const d = pub({ tables: [tbl("s", "a")] });
    const out = updatePublicationTable(d, 0, { columns: ["x"], where: "id > 0" });
    expect(out.tables[0]).toEqual(tbl("s", "a", { columns: ["x"], where: "id > 0" }));
    // Tip dışı çağrı: şema/ad yamada olsa bile korunur.
    const sneaky = updatePublicationTable(d, 0, { schema: "z", name: "q", where: "w" } as never);
    expect(sneaky.tables[0]).toEqual(tbl("s", "a", { where: "w" }));
    expect(updatePublicationTable(d, 3, { where: "w" })).toBe(d);
    expect(d.tables[0]).toEqual(tbl("s", "a"));
  });
});

describe("removedPublicationTables / restorePublicationTable", () => {
  const original = pub({ tables: [tbl("s", "a", { columns: ["x"] }), tbl("s", "b"), tbl("s", "c", { where: "k = 1" })] });
  it("silinen yüklü tablo özgün sırayla; eklenen görünmez; değişen silinmiş sayılmaz; create → []", () => {
    const d = pub({ tables: [tbl("s", "b", { columns: ["y"] }), tbl("s", "new")] });
    expect(removedPublicationTables(original, d)).toEqual([original.tables[0], original.tables[2]]);
    expect(removedPublicationTables(null, d)).toEqual([]);
  });
  it("özgün columns/where ile sona döner; ikinci çağrı ve bilinmeyen anahtar no-op", () => {
    const d = pub({ tables: [tbl("s", "b")] });
    const key = publicationTableKey({ schema: "s", name: "c" });
    const once = restorePublicationTable(d, original, key);
    expect(once.tables).toEqual([tbl("s", "b"), tbl("s", "c", { where: "k = 1" })]);
    expect(once.tables[1]).not.toBe(original.tables[2]);
    expect(restorePublicationTable(once, original, key)).toBe(once);
    expect(restorePublicationTable(d, original, publicationTableKey({ schema: "s", name: "zz" }))).toBe(d);
  });
});

describe("kolon listesi", () => {
  it("setColumnList: kapalı→açık []; açık→açık değişmez; açık→kapalı null", () => {
    expect(setColumnList(tbl("s", "a"), true).columns).toEqual([]);
    const on = tbl("s", "a", { columns: ["a"] });
    expect(setColumnList(on, true)).toBe(on);
    expect(setColumnList(on, false).columns).toBeNull();
  });
  it("togglePublicationColumn: null iken no-op; ekleme sona; yinelenmez; çıkarma", () => {
    const off = tbl("s", "a");
    expect(togglePublicationColumn(off, "x", true)).toBe(off);
    const t = tbl("s", "a", { columns: ["b"] });
    expect(togglePublicationColumn(t, "a", true).columns).toEqual(["b", "a"]);
    expect(togglePublicationColumn(t, "b", true)).toBe(t);
    expect(togglePublicationColumn(t, "b", false).columns).toEqual([]);
  });
  it("publicationColumnChoices: lookup sırası; lookup'ta olmayan mevcut sonda; null → yalnız lookup", () => {
    const lk = [item("id", "integer"), item("name", "text")];
    expect(publicationColumnChoices(lk, ["gone", "name"])).toEqual(["id", "name", "gone"]);
    expect(publicationColumnChoices(lk, null)).toEqual(["id", "name"]);
  });
});

describe("publicationTableChoices", () => {
  it("ekli tablo taken; başka şemadaki aynı ad taken değil", () => {
    const d = pub({ tables: [tbl("app", "t1"), tbl("other", "t2")] });
    expect(publicationTableChoices([item("t1", "app"), item("t2", "app")], d, "app")).toEqual([
      { name: "t1", taken: true }, { name: "t2", taken: false },
    ]);
  });
});

describe("şemalar (Karar 7)", () => {
  it("add/remove; boş ve yinelenen no-op", () => {
    const d = pub({ schemas: ["a"] });
    expect(addPublicationSchema(d, "b").schemas).toEqual(["a", "b"]);
    expect(addPublicationSchema(d, "a")).toBe(d);
    expect(addPublicationSchema(d, "")).toBe(d);
    expect(removePublicationSchema(d, "a").schemas).toEqual([]);
    expect(removePublicationSchema(d, "zz")).toBe(d);
  });
});

describe("generatedColumnsKey / FromKey (Karar 8)", () => {
  it("null ↔ \"\", none, stored; bilinmeyen → null", () => {
    expect(generatedColumnsKey(null)).toBe("");
    expect(generatedColumnsKey("none")).toBe("none");
    expect(generatedColumnsKey("stored")).toBe("stored");
    expect(generatedColumnsFromKey("")).toBeNull();
    expect(generatedColumnsFromKey("none")).toBe("none");
    expect(generatedColumnsFromKey("stored")).toBe("stored");
    expect(generatedColumnsFromKey("virtual")).toBeNull();
  });
});

describe("publicationTableWarnings", () => {
  it("şemasız/şemalı, dolu/boş liste, null", () => {
    const rows = [tbl("s", "a", { columns: ["x"] }), tbl("s", "b", { columns: [] }), tbl("s", "c")];
    expect(publicationTableWarnings(pub({ tables: rows }))).toEqual([null, "emptyColumnList", null]);
    expect(publicationTableWarnings(pub({ tables: rows, schemas: ["k"] }))).toEqual(["columnsWithSchemas", "columnsWithSchemas", null]);
  });
});

describe("publicationNotes / rebuiltPublicationTables (Karar 9)", () => {
  const loaded = pub({
    tables: [tbl("s", "a", { columns: ["x", "y"] }), tbl("s", "b"), tbl("s", "c", { where: "k = 1" })],
    schemas: ["m", "n"],
    publish: { insert: true, update: true, delete: true, truncate: false },
  });
  const edit = (f: (d: PublicationDef) => PublicationDef) => f(structuredClone(loaded));
  it("create → []; alter(loaded, loaded) → []", () => {
    expect(publicationNotes(null, loaded)).toEqual([]);
    expect(publicationNotes(loaded, structuredClone(loaded))).toEqual([]);
    expect(rebuiltPublicationTables(loaded, structuredClone(loaded))).toEqual([]);
  });
  it("tablo ve şema çıkarma", () => {
    expect(publicationNotes(loaded, removePublicationTable(loaded, 1))).toEqual(["tablesRemoved"]);
    expect(publicationNotes(loaded, removePublicationSchema(loaded, "n"))).toEqual(["schemasRemoved"]);
  });
  it("publish daralması: update true→false not; truncate false→true not değil", () => {
    expect(publicationNotes(loaded, edit((d) => ({ ...d, publish: { ...d.publish, update: false } })))).toEqual(["publishNarrowed"]);
    expect(publicationNotes(loaded, edit((d) => ({ ...d, publish: { ...d.publish, truncate: true } })))).toEqual([]);
  });
  it("kolon kümesi sırası fark değil; kolon ekleme, süzgeç değişimi, null→[...] tableRebuilt", () => {
    expect(publicationNotes(loaded, updatePublicationTable(loaded, 0, { columns: ["y", "x"] }))).toEqual([]);
    const added = updatePublicationTable(loaded, 0, { columns: ["x", "y", "z"] });
    expect(publicationNotes(loaded, added)).toEqual(["tableRebuilt"]);
    expect(rebuiltPublicationTables(loaded, added)).toEqual([publicationTableKey({ schema: "s", name: "a" })]);
    const filt = updatePublicationTable(loaded, 2, { where: "k = 2" });
    expect(publicationNotes(loaded, filt)).toEqual(["tableRebuilt"]);
    expect(rebuiltPublicationTables(loaded, filt)).toEqual([publicationTableKey({ schema: "s", name: "c" })]);
    const cols = updatePublicationTable(loaded, 1, { columns: ["q"] });
    expect(rebuiltPublicationTables(loaded, cols)).toEqual([publicationTableKey({ schema: "s", name: "b" })]);
    // null ≠ []
    expect(rebuiltPublicationTables(loaded, updatePublicationTable(loaded, 1, { columns: [] }))).toHaveLength(1);
  });
  it("viaPartitionRoot değişimi; birden çok not sabit sırayla", () => {
    expect(publicationNotes(loaded, { ...loaded, viaPartitionRoot: true })).toEqual(["viaRootChanged"]);
    let d: PublicationDef = { ...loaded, viaPartitionRoot: true, publish: { ...loaded.publish, insert: false } };
    d = updatePublicationTable(d, 2, { where: null });
    d = removePublicationSchema(d, "m");
    d = removePublicationTable(d, 1);
    expect(publicationNotes(loaded, d)).toEqual(["tablesRemoved", "schemasRemoved", "publishNarrowed", "tableRebuilt", "viaRootChanged"]);
  });
});

describe("publicationNeedsSuperuser", () => {
  it("create: allTables / şema → true; yalnız tablo → false", () => {
    expect(publicationNeedsSuperuser(null, pub({ allTables: true }))).toBe(true);
    expect(publicationNeedsSuperuser(null, pub({ schemas: ["a"] }))).toBe(true);
    expect(publicationNeedsSuperuser(null, pub({ tables: [tbl("s", "a")] }))).toBe(false);
  });
  it("alter: eklenen şema → true; yalnız şema çıkarma → false", () => {
    const o = pub({ schemas: ["a", "b"] });
    expect(publicationNeedsSuperuser(o, addPublicationSchema(o, "c"))).toBe(true);
    expect(publicationNeedsSuperuser(o, removePublicationSchema(o, "a"))).toBe(false);
  });
});
