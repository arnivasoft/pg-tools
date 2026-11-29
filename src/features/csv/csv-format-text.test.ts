import { describe, expect, it } from "vitest";
import { baseName, formatBytes, formatElapsed } from "./csv-format-text";

describe("formatBytes", () => {
  it("birimler", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1023)).toBe("1023 B");
    expect(formatBytes(1536)).toBe("1,5 kB");
    expect(formatBytes(5 * 1024 ** 2)).toBe("5,0 MB");
    expect(formatBytes(3 * 1024 ** 3)).toBe("3,0 GB");
  });
  it("yuvarlama sonrası eşik", () => {
    expect(formatBytes(1024 * 1024 - 1)).toBe("1,0 MB");
    expect(formatBytes(1024 ** 3 - 1)).toBe("1,0 GB");
    expect(formatBytes(1024 * 1024 - 60)).toBe("1023,9 kB");
  });
});

describe("formatElapsed", () => {
  it("süreler", () => {
    expect(formatElapsed(400)).toBe("0,4 sn");
    expect(formatElapsed(12000)).toBe("12 sn");
    expect(formatElapsed(185000)).toBe("3 dk 05 sn");
  });
  it("yuvarlama sonrası eşik", () => {
    expect(formatElapsed(9960)).toBe("10 sn");
    expect(formatElapsed(9940)).toBe("9,9 sn");
  });
});

describe("baseName", () => {
  it("iki ayırıcı", () => {
    expect(baseName("C:\\a\\b.csv")).toBe("b.csv");
    expect(baseName("/x/y.csv")).toBe("y.csv");
    expect(baseName("z.csv")).toBe("z.csv");
  });
});
