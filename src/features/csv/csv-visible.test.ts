import { describe, expect, it } from "vitest";
import { visibleControls as original } from "../data/data-apply-model";
import { visibleControls } from "./csv-visible";

describe("visibleControls (kopya)", () => {
  it("düz metin değişmez", () => expect(visibleControls("select 1; ğüşiöç")).toBe("select 1; ğüşiöç"));
  it("RLO", () => expect(visibleControls("a‮b")).toBe("a⟦U+202E⟧b"));
  it("ZWSP", () => expect(visibleControls("a​b")).toBe("a⟦U+200B⟧b"));
  it("BOM", () => expect(visibleControls("﻿x")).toBe("⟦U+FEFF⟧x"));
  it("NEL (C1)", () => expect(visibleControls("a\u0085b")).toBe("a⟦U+0085⟧b"));
  it("C0", () => expect(visibleControls("a\u0001b\u007F")).toBe("a⟦U+0001⟧b⟦U+007F⟧"));
  it("U+2028/2029/061C/2066/2069", () =>
    expect(visibleControls("  ؜⁦⁩")).toBe("⟦U+2028⟧⟦U+2029⟧⟦U+061C⟧⟦U+2066⟧⟦U+2069⟧"));
  it("WJ, U+206A, U+206F, SHY, CGJ, MVS kaçışlanır", () =>
    expect(visibleControls("a⁠b⁪c⁯d­e͏f᠎g")).toBe(
      "a⟦U+2060⟧b⟦U+206A⟧c⟦U+206F⟧d⟦U+00AD⟧e⟦U+034F⟧f⟦U+180E⟧g",
    ));
  it("NBSP, varyasyon seçicisi ve etiket karakterleri korunur", () => {
    expect(visibleControls("a b")).toBe("a b");
    expect(visibleControls("❤️")).toBe("❤️");
    expect(visibleControls("🏴\u{E0067}\u{E0062}\u{E007F}")).toBe("🏴\u{E0067}\u{E0062}\u{E007F}");
    expect(visibleControls("a😀\u{1F3FD}b")).toBe("a😀\u{1F3FD}b");
  });
  it("\\t \\n \\r korunur", () => expect(visibleControls("a\tb\nc\rd")).toBe("a\tb\nc\rd"));
  it("emoji korunur", () => expect(visibleControls("a😀b")).toBe("a😀b"));
  it("yalnız vekil", () => {
    expect(visibleControls("a\uD800b")).toBe("a⟦U+D800⟧b");
    expect(visibleControls("a\uDC00")).toBe("a⟦U+DC00⟧");
  });
  it("eşlik: özgün işlevle aynı çıktı", () => {
    const inputs = ["", "abc", "a‮b", "﻿x", "a\u0085b", "a\u0001b\u007F", "  ", "a⁠b", "a😀b", "a\uD800b", "\uDC00", "a\tb\nc\rd", "❤️", "ğüş­", "x᠎y"];
    expect(inputs.length).toBeGreaterThanOrEqual(10);
    for (const s of inputs) expect(visibleControls(s)).toBe(original(s));
  });
});
