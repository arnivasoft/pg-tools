import { describe, expect, it } from "vitest";
import { tc } from "../../app/strings-csv";
import type { CsvFormat } from "../../ipc/bindings/CsvFormat";
import { applySuggestion, DEFAULT_FORM, ENCODINGS, toFormat, validateExport, validateFormat } from "./csv-format-model";

const E = tc.errors;
// Rust validate.rs ile birebir metinler (sabit dizge olarak da yazılır).
const DELIMITER_MSG = "Ayırıcı tek bir ASCII karakter olmalı (satır sonu olamaz).";
const DELIMITER_END_MARKER_MSG = "Ayırıcı ters bölü (\\) ya da nokta (.) olamaz.";
const QUOTE_MSG = "Tırnak tek bir yazdırılabilir ASCII karakter olmalı.";
const QUOTE_IS_DELIMITER_MSG = "Ayırıcı ile tırnak aynı olamaz.";
const ESCAPE_MSG = "Kaçış karakteri tek bir yazdırılabilir ASCII karakter olmalı.";
const NULL_CHARS_MSG = "NULL dizgesi en çok 64 yazdırılabilir ASCII karakter olabilir.";
const NULL_CONTAINS_MSG = "NULL dizgesi ayırıcıyı ya da tırnak karakterini içeremez.";
const NULL_END_MARKER_MSG = "NULL dizgesi \\. olamaz.";
const BOM_ENCODING_MSG = "BOM yalnız UTF8 ile yazılabilir.";

const fmt = (o: Partial<CsvFormat> = {}): CsvFormat => ({ ...toFormat(DEFAULT_FORM), ...o });
const issues = (o: Partial<CsvFormat>) => validateFormat(fmt(o));

describe("iletiler Rust ile aynı", () => {
  it("sabitler", () => {
    expect(E.DELIMITER_MSG).toBe(DELIMITER_MSG);
    expect(E.DELIMITER_END_MARKER_MSG).toBe(DELIMITER_END_MARKER_MSG);
    expect(E.QUOTE_MSG).toBe(QUOTE_MSG);
    expect(E.QUOTE_IS_DELIMITER_MSG).toBe(QUOTE_IS_DELIMITER_MSG);
    expect(E.ESCAPE_MSG).toBe(ESCAPE_MSG);
    expect(E.NULL_CHARS_MSG).toBe(NULL_CHARS_MSG);
    expect(E.NULL_CONTAINS_MSG).toBe(NULL_CONTAINS_MSG);
    expect(E.NULL_END_MARKER_MSG).toBe(NULL_END_MARKER_MSG);
    expect(E.BOM_ENCODING_MSG).toBe(BOM_ENCODING_MSG);
  });
});

describe("toFormat / form", () => {
  it("varsayılan", () => {
    expect(toFormat(DEFAULT_FORM)).toEqual({ delimiter: ",", quote: "\"", escape: "\"", header: true, nullString: "", encoding: "UTF8" });
    expect(ENCODINGS).toHaveLength(8);
  });
  it("kaçış tırnağı izler", () => {
    expect(toFormat({ ...DEFAULT_FORM, quote: "'" })).toMatchObject({ quote: "'", escape: "'" });
    expect(toFormat({ ...DEFAULT_FORM, quote: "'", escapeSameAsQuote: false, escape: "\\" })).toMatchObject({ quote: "'", escape: "\\" });
  });
  it("diğer ayırıcı", () => {
    expect(toFormat({ ...DEFAULT_FORM, delimiter: "other", delimiterOther: ":" }).delimiter).toBe(":");
  });
  it("öneri uygulanır", () => {
    const a = applySuggestion(DEFAULT_FORM, { encoding: "WIN1254", delimiter: ";" });
    expect(a).toMatchObject({ encoding: "WIN1254", delimiter: ";" });
    expect(applySuggestion(DEFAULT_FORM, { encoding: "UTF8", delimiter: "\t" }).delimiter).toBe("\t");
    expect(applySuggestion(DEFAULT_FORM, { encoding: "UTF8", delimiter: "|" }).delimiter).toBe("|");
    expect(applySuggestion({ ...DEFAULT_FORM, delimiter: ";" }, { encoding: "UTF8", delimiter: "x" }).delimiter).toBe(";");
  });
});

describe("validateFormat", () => {
  it("varsayılan geçerli", () => expect(validateFormat(fmt())).toEqual([]));
  it.each(["", "ab", "ğ", "\n", "\r", "\0"])("ayırıcı %j geçersiz", (d) => {
    expect(issues({ delimiter: d }).filter((i) => i.path === "format.delimiter")).toEqual([{ path: "format.delimiter", message: DELIMITER_MSG }]);
  });
  it.each(["\\", "."])("ayırıcı %j uç işaret", (d) => {
    expect(issues({ delimiter: d })).toEqual([{ path: "format.delimiter", message: DELIMITER_END_MARKER_MSG }]);
  });
  it.each(["\t", " "])("ayırıcı %j kabul", (d) => expect(issues({ delimiter: d })).toEqual([]));
  it("tırnak boşluk", () => expect(issues({ quote: " " })).toEqual([{ path: "format.quote", message: QUOTE_MSG }]));
  it("tırnak = ayırıcı", () => {
    expect(issues({ delimiter: ";", quote: ";" })).toEqual([{ path: "format.quote", message: QUOTE_IS_DELIMITER_MSG }]);
  });
  it("uç işaret ayırıcı + aynı tırnak: iki hata", () => {
    expect(issues({ delimiter: "\\", quote: "\\" })).toEqual([
      { path: "format.delimiter", message: DELIMITER_END_MARKER_MSG },
      { path: "format.quote", message: QUOTE_IS_DELIMITER_MSG },
    ]);
  });
  it("geçersiz ayırıcı tırnağı etkilemez", () => {
    expect(issues({ delimiter: "ab", quote: "a" })).toEqual([{ path: "format.delimiter", message: DELIMITER_MSG }]);
  });
  it("kaçış", () => expect(issues({ escape: "" })).toEqual([{ path: "format.escape", message: ESCAPE_MSG }]));
  it("NULL kuralları", () => {
    expect(issues({ nullString: "a".repeat(65) })).toEqual([{ path: "format.nullString", message: NULL_CHARS_MSG }]);
    expect(issues({ nullString: "a".repeat(64) })).toEqual([]);
    expect(issues({ nullString: "ğ" })).toEqual([{ path: "format.nullString", message: NULL_CHARS_MSG }]);
    expect(issues({ nullString: "a,b" })).toEqual([{ path: "format.nullString", message: NULL_CONTAINS_MSG }]);
    expect(issues({ nullString: "a\"b" })).toEqual([{ path: "format.nullString", message: NULL_CONTAINS_MSG }]);
    expect(issues({ nullString: "\\." })).toEqual([{ path: "format.nullString", message: NULL_END_MARKER_MSG }]);
    expect(issues({ nullString: "\\N" })).toEqual([]);
  });
  it("NULL kuralı uç işaret ayırıcının d'sini kullanır", () => {
    expect(issues({ delimiter: ".", nullString: "a.b" })).toEqual([
      { path: "format.delimiter", message: DELIMITER_END_MARKER_MSG },
      { path: "format.nullString", message: NULL_CONTAINS_MSG },
    ]);
  });
  it("birden çok alan hatası, alan başına bir", () => {
    const r = issues({ delimiter: "", quote: "", escape: "", nullString: "ğ" });
    expect(r.map((i) => i.path)).toEqual(["format.delimiter", "format.quote", "format.escape", "format.nullString"]);
  });
});

describe("validateExport", () => {
  it("BOM + LATIN5", () => {
    expect(validateExport(fmt({ encoding: "LATIN5" }), true)).toEqual([{ path: "format.encoding", message: BOM_ENCODING_MSG }]);
    expect(validateExport(fmt({ encoding: "LATIN5" }), false)).toEqual([]);
    expect(validateExport(fmt(), true)).toEqual([]);
  });
});
