import { describe, expect, it } from "vitest";
import { serverDeleteText } from "./server-delete-text";

// Plan 40a telafisi: metinler `t.menu`'den birebir taşındı; davranış değişmez.
describe("serverDeleteText", () => {
  it("başlık, ileti ve onay etiketi eski t.menu metinleriyle aynı", () => {
    expect(serverDeleteText.title).toBe("Sunucu silinsin mi?");
    expect(serverDeleteText.message("x")).toBe("‘x’ kaydı ve kayıtlı parolası silinir. PostgreSQL sunucusundaki hiçbir şey etkilenmez.");
    expect(serverDeleteText.confirm).toBe("Sil");
  });
});
