import { describe, expect, it } from "vitest";
import casesJson from "../../../crates/pgt-csv/tests/fixtures/mapping_cases.json?raw";
import type { DataColumn } from "../../ipc/bindings/DataColumn";
import type { Identity } from "../../ipc/bindings/Identity";
import {
  asciiTrim, autoMapByName, duplicates, insertBlocked, mapByOrder, remembered, targetColumns, unmappedColumns,
} from "./csv-mapping-model";

interface Case {
  name: string;
  header: string[] | null;
  k: number;
  columns: { name: string; insertable: boolean; generated: boolean }[];
  expected: (string | null)[];
  ambiguous: number[];
}
const cases: Case[] = JSON.parse(casesJson);

describe("ortak eşleme vakaları (Rust ile)", () => {
  it("13 vaka var", () => expect(cases.length).toBeGreaterThanOrEqual(13));
  for (const c of cases) {
    it(c.name, () => {
      const r = c.header === null ? mapByOrder(c.k, c.columns) : autoMapByName(c.header, c.columns);
      expect(r.mapping).toEqual(c.expected);
      expect(r.ambiguous).toEqual(c.ambiguous);
    });
  }
});

const col = (name: string, o: Partial<DataColumn> = {}): DataColumn => ({
  attnum: 1, name, typeOid: 23, typeDisplay: "integer", notNull: false, hasDefault: false, identity: "none", generated: false, insertable: true, updatable: true, ...o,
});

describe("asciiTrim", () => {
  it("yalnız ASCII boşluk", () => {
    expect(asciiTrim("\u00a0id\u00a0")).toBe("\u00a0id\u00a0");
    expect(asciiTrim("\uFEFFid")).toBe("\uFEFFid");
    expect(asciiTrim(" \t id\r\n")).toBe("id");
  });
});

describe("duplicates", () => {
  it("aynı ada düşen konumlar", () => expect(duplicates(["a", null, "a", "b"])).toEqual(new Set([0, 2])));
});

describe("targetColumns", () => {
  it("insertable olanlar", () => {
    const cols = [col("a"), col("b", { insertable: false }), col("c")];
    expect(targetColumns(cols).map((c) => c.name)).toEqual(["a", "c"]);
  });
});

describe("unmappedColumns", () => {
  it("uyarı ve listeleme kuralları", () => {
    const ids: Identity[] = ["none", "always", "by_default"];
    expect(ids).toHaveLength(3);
    const cols = [
      col("nn", { notNull: true }),
      col("def", { notNull: true, hasDefault: true }),
      col("ia", { notNull: true, identity: "always" }),
      col("ib", { notNull: true, identity: "by_default" }),
      col("gen", { notNull: true, generated: true, insertable: false }),
      col("noPriv", { notNull: true, insertable: false }),
      col("nullable"),
      col("mapped", { notNull: true }),
    ];
    const r = unmappedColumns(cols, ["mapped"]);
    expect(r.map((x) => [x.column.name, x.warn])).toEqual([
      ["nn", "notNull"], ["def", null], ["ia", null], ["ib", null], ["noPriv", "noPrivilege"], ["nullable", null],
    ]);
  });
});

describe("insertBlocked (I1)", () => {
  it("tablo düzeyi canInsert false ama kolon düzeyi yetki var → engelli değil (GRANT INSERT (a))", () => {
    expect(insertBlocked({ columns: [col("a"), col("b", { insertable: false })] })).toBe(false);
  });
  it("insertable kolon yok → engelli (üretilmiş kolonlar sayılmaz)", () => {
    expect(insertBlocked({ columns: [col("a", { insertable: false }), col("g", { generated: true, insertable: false })] }))
      .toBe(true);
    expect(insertBlocked({ columns: [] })).toBe(true);
  });
  it("en az bir insertable kolon → engelli değil (kısmi yetki)", () => {
    expect(insertBlocked({ columns: [col("a", { insertable: false }), col("b")] })).toBe(false);
  });
});

describe("remembered", () => {
  it("hatırlanan atla adı null olur", () => {
    expect(remembered(["a", "b", "c"], ["x", "y", "z"], new Set(["y"]))).toEqual(["a", null, "c"]);
  });
  it("başlık yoksa değişmez", () => {
    expect(remembered(["a", "b"], null, new Set(["a"]))).toEqual(["a", "b"]);
  });
  it("kümede olmayan değişmez", () => {
    expect(remembered(["a", null], ["x", "y"], new Set())).toEqual(["a", null]);
  });
});
