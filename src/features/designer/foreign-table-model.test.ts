import { describe, expect, it } from "vitest";
import type { ForeignColumnDef } from "../../ipc/bindings/ForeignColumnDef";
import type { ForeignTableDef } from "../../ipc/bindings/ForeignTableDef";
import {
  addForeignColumn, foreignColumnIndexByAttnum, foreignColumnNotes, foreignServerChoices, newForeignColumn, originalForeignColumn,
  removeForeignColumn, removedForeignColumns, restoreForeignColumn, updateForeignColumn,
} from "./foreign-table-model";

const col = (attnum: number | null, name: string, p: Partial<ForeignColumnDef> = {}): ForeignColumnDef => ({
  attnum, name, typeName: "integer", notNull: false, default: null, collation: null, options: [], original: attnum === null ? null : name, ...p,
});
const ft = (columns: ForeignColumnDef[]): ForeignTableDef => ({
  schema: "public", name: "remote", owner: null, server: "srv", columns, options: [], comment: null, editable: true, unsupported: [],
});
const attnums = (d: ForeignTableDef) => d.columns.map((c) => c.attnum);

describe("foreign-table-model: kolon işlemleri", () => {
  it("newForeignColumn alanları", () => {
    expect(newForeignColumn()).toEqual({
      attnum: null, name: "", typeName: "", notNull: false, default: null, collation: null, options: [], original: null,
    });
  });

  it("addForeignColumn yalnız sona ekler; girdi değişmez", () => {
    const d = ft([col(1, "a"), col(2, "b")]);
    const out = addForeignColumn(d);
    expect(attnums(out)).toEqual([1, 2, null]);
    expect(out.columns[2]).toEqual(newForeignColumn());
    expect(d.columns).toHaveLength(2);
  });

  it("updateForeignColumn attnum/original değiştirmez (çalışma anında yamada olsa bile)", () => {
    const d = ft([col(1, "a")]);
    const out = updateForeignColumn(d, 0, { name: "b", typeName: "text" });
    expect(out.columns[0]).toMatchObject({ attnum: 1, original: "a", name: "b", typeName: "text" });
    const sneaky = updateForeignColumn(d, 0, { name: "c", attnum: 9, original: "x" } as never);
    expect(sneaky.columns[0]).toMatchObject({ attnum: 1, original: "a", name: "c" });
    expect(updateForeignColumn(d, 5, { name: "z" })).toBe(d);
    expect(d.columns[0]!.name).toBe("a");
  });

  it("removeForeignColumn", () => {
    const d = ft([col(1, "a"), col(2, "b"), col(null, "n")]);
    expect(attnums(removeForeignColumn(d, 1))).toEqual([1, null]);
    expect(removeForeignColumn(d, 7)).toBe(d);
  });

  it("removedForeignColumns: ad değişen yüklü kolon kaldırılmış sayılmaz; yeni kolon görünmez; attnum sırası", () => {
    const original = ft([col(3, "c"), col(1, "a"), col(2, "b")]);
    const d = ft([col(2, "b2"), col(null, "yeni")]);
    expect(removedForeignColumns(original, d).map((c) => c.attnum)).toEqual([1, 3]);
    expect(removedForeignColumns(null, d)).toEqual([]);
    expect(removedForeignColumns(original, ft([col(1, "a"), col(2, "x"), col(3, "c")]))).toEqual([]);
  });
});

describe("foreign-table-model: restoreForeignColumn (Karar 14)", () => {
  const original = ft([col(1, "a"), col(2, "b", { typeName: "text", options: [{ name: "column_name", value: "B", original: "column_name" }] }), col(3, "c")]);

  it("[1,3,yeni] + 2 → [1,2,3,yeni]; özgün değerlerle döner", () => {
    const d = ft([col(1, "a"), col(3, "c"), col(null, "yeni")]);
    const out = restoreForeignColumn(d, original, 2);
    expect(attnums(out)).toEqual([1, 2, 3, null]);
    expect(out.columns[1]).toEqual(original.columns[1]);
    expect(out.columns[1]).not.toBe(original.columns[1]);
    // ikinci çağrı no-op
    expect(restoreForeignColumn(out, original, 2)).toBe(out);
  });

  it("[3,yeni] + 1 → [1,3,yeni]", () => {
    const d = ft([col(3, "c"), col(null, "yeni")]);
    expect(attnums(restoreForeignColumn(d, original, 1))).toEqual([1, 3, null]);
  });

  it("[yeni] + 3 → [3,yeni]; özgünde olmayan attnum no-op", () => {
    const d = ft([col(null, "yeni")]);
    expect(attnums(restoreForeignColumn(d, original, 3))).toEqual([3, null]);
    expect(restoreForeignColumn(d, original, 99)).toBe(d);
  });

  it("geri gelen kolon taslakta sonradan değişse de özgün etkilenmez", () => {
    const out = restoreForeignColumn(ft([]), original, 2);
    out.columns[0]!.options.push({ name: "x", value: "y", original: null });
    expect(original.columns[1]!.options).toHaveLength(1);
  });
});

describe("foreign-table-model: attnum, notlar, server seçenekleri", () => {
  it("foreignColumnIndexByAttnum: bulunan / yok / yeni kolonlu", () => {
    const d = ft([col(1, "a"), col(null, "yeni"), col(4, "d")]);
    expect(foreignColumnIndexByAttnum(d, 4)).toBe(2);
    expect(foreignColumnIndexByAttnum(d, 1)).toBe(0);
    expect(foreignColumnIndexByAttnum(d, 2)).toBe(-1);
  });

  it("foreignColumnNotes: create → hepsi []; tip ve collation değişimi; yalnız ad değişimi → []; yeni kolon → []", () => {
    const original = ft([col(1, "a"), col(2, "b"), col(3, "c")]);
    const d = ft([
      col(1, "a", { typeName: "bigint" }),
      col(2, "b", { collation: "C" }),
      col(3, "c2"),
      col(null, "yeni", { typeName: "text" }),
    ]);
    expect(foreignColumnNotes(null, d)).toEqual([[], [], [], []]);
    expect(foreignColumnNotes(original, d)).toEqual([["typeChanged"], ["typeChanged"], [], []]);
  });

  it("originalForeignColumn: aynı attnum'lu özgün kolon; yeni kolon / create → null", () => {
    const original = ft([col(1, "a")]);
    expect(originalForeignColumn(original, col(1, "x"))).toBe(original.columns[0]);
    expect(originalForeignColumn(original, col(null, "a"))).toBeNull();
    expect(originalForeignColumn(null, col(1, "a"))).toBeNull();
  });

  it("foreignServerChoices: etiket 'ad (fdw)'; mevcut listede yoksa başta; boş mevcut eklenmez", () => {
    const items = [{ value: "s1", detail: "postgres_fdw" }, { value: "s2", detail: "file_fdw" }, { value: "s1", detail: "postgres_fdw" }];
    expect(foreignServerChoices(items, "s1")).toEqual([
      { value: "s1", label: "s1 (postgres_fdw)" },
      { value: "s2", label: "s2 (file_fdw)" },
    ]);
    expect(foreignServerChoices(items, "eski")[0]).toEqual({ value: "eski", label: "eski" });
    expect(foreignServerChoices(items, "")).toHaveLength(2);
    expect(foreignServerChoices([{ value: "x", detail: null }], "")).toEqual([{ value: "x", label: "x" }]);
  });
});
