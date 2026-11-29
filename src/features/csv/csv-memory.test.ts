import { beforeEach, describe, expect, it } from "vitest";
import { DEFAULT_FORM } from "./csv-format-model";
import { __resetCsvMemory, exportMemory, importMemory, memoryKey, rememberExport, rememberImport } from "./csv-memory";

beforeEach(() => __resetCsvMemory());

describe("csv-memory", () => {
  it("anahtar biçimi", () => expect(memoryKey("S1", 5, 42)).toBe("S1/5/42"));

  it("içe aktarma hafızası kopya olarak saklanır ve okunur", () => {
    const skipped = new Set(["a"]);
    const form = { ...DEFAULT_FORM, delimiter: ";" as const };
    rememberImport("k", { form, skipped });
    skipped.add("b");
    form.quote = "'";
    const m = importMemory("k")!;
    expect(m.form.delimiter).toBe(";");
    expect(m.form.quote).toBe("\"");
    expect([...m.skipped]).toEqual(["a"]);
    expect(importMemory("yok")).toBeUndefined();
  });

  it("dışa aktarma hafızası ayrı tutulur", () => {
    rememberExport("k", { form: DEFAULT_FORM, bom: false });
    expect(exportMemory("k")?.bom).toBe(false);
    expect(importMemory("k")).toBeUndefined();
  });

  it("sıfırlama", () => {
    rememberImport("k", { form: DEFAULT_FORM, skipped: new Set() });
    rememberExport("k", { form: DEFAULT_FORM, bom: true });
    __resetCsvMemory();
    expect(importMemory("k")).toBeUndefined();
    expect(exportMemory("k")).toBeUndefined();
  });
});
