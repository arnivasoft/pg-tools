import { describe, expect, it } from "vitest";
import { defaultFileName as original, sanitizeFileBase as originalBase } from "../query/export";
import { defaultFileName, sanitizeFileBase } from "./csv-file-name";

describe("defaultFileName (kopya)", () => {
  const d = new Date(2026, 9, 6, 9, 5);
  it("tablo ya da varsayılan ad + tarih", () => {
    expect(defaultFileName("kullanicilar", d)).toBe("kullanicilar-20261006-0905.csv");
    expect(defaultFileName(null, d)).toBe("sorgu-20261006-0905.csv");
    expect(defaultFileName("a/b:c", d)).toBe("a_b_c-20261006-0905.csv");
  });
  it("ters eğik çizgi, kontrol karakteri, ayrılmış ad, sondaki nokta/boşluk, uzunluk", () => {
    expect(defaultFileName("a\x5cb", d)).toBe("a_b-20261006-0905.csv");
    expect(defaultFileName("a\u0001b", d)).toBe("a_b-20261006-0905.csv");
    for (const n of ["CON", "con", "nul", "COM1", "lpt9", "CON.txt", "aux"]) expect(defaultFileName(n, d)).toBe("_" + n + "-20261006-0905.csv");
    expect(defaultFileName("COM10", d)).toBe("COM10-20261006-0905.csv");
    expect(defaultFileName("tablo. . ", d)).toBe("tablo-20261006-0905.csv");
    expect(defaultFileName("x".repeat(300), d)).toBe("x".repeat(100) + "-20261006-0905.csv");
  });
  it("eşlik: özgün işlevlerle aynı çıktı", () => {
    const inputs = ["kullanicilar", "a/b:c", "a\x5cb", "a\u0001b", "CON", "nul", "COM1", "COM10", "tablo. . ", "x".repeat(300), "", "   ", "***", "Ünİcode", "a|b?c"];
    expect(inputs.length).toBeGreaterThanOrEqual(10);
    const d2 = new Date(2026, 0, 2, 3, 4);
    for (const s of inputs) {
      expect(sanitizeFileBase(s)).toBe(originalBase(s));
      expect(defaultFileName(s, d2)).toBe(original(s, d2));
    }
    expect(defaultFileName(null, d2)).toBe(original(null, d2));
  });
});
