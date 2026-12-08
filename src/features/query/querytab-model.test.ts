import { describe, expect, it } from "vitest";
import { MAX_TAB_ROWS } from "./result-model";
import { DEFAULT_ROW_LIMIT, UNLIMITED_ROWS, loadMoreCap, parseRowLimit, rowLimitArg } from "./querytab-model";

describe("satır sınırı", () => {
  it("saklanan değer: geçerli seçenek korunur, geçersiz/boş varsayılana döner", () => {
    expect(parseRowLimit(null)).toBe(DEFAULT_ROW_LIMIT);
    expect(parseRowLimit("")).toBe(DEFAULT_ROW_LIMIT);
    expect(parseRowLimit("abc")).toBe(DEFAULT_ROW_LIMIT);
    expect(parseRowLimit("1234")).toBe(DEFAULT_ROW_LIMIT);
    expect(parseRowLimit("0")).toBe(0);
    expect(parseRowLimit("100000")).toBe(100_000);
  });

  it("sınırsız arka uca u32::MAX olarak gider", () => {
    expect(rowLimitArg(0)).toBe(UNLIMITED_ROWS);
    expect(UNLIMITED_ROWS).toBe(2 ** 32 - 1);
    expect(rowLimitArg(1000)).toBe(1000);
  });

  it("daha fazla yükleme tavanı: en az bellek sınırı, sınırsızda sonsuz", () => {
    expect(loadMoreCap(1000)).toBe(MAX_TAB_ROWS);
    expect(loadMoreCap(500_000)).toBe(500_000);
    expect(loadMoreCap(0)).toBe(Number.POSITIVE_INFINITY);
  });
});
