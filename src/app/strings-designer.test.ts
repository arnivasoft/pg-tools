import { describe, expect, it } from "vitest";
import { secretGateText, tdes } from "./strings-designer";

describe("strings-designer: gizli değer kapı metni (Plan 40a Karar 9)", () => {
  it("türe göre metin; rol ve null mevcut iki alan metnini korur", () => {
    expect(secretGateText("rolePassword")).toBe(tdes.gate.password);
    expect(secretGateText(null)).toBe(tdes.gate.password);
    expect(secretGateText("optionPassword")).toBe("Parolayı girin.");
    expect(secretGateText("connection")).toBe("Bağlantı dizgesini girin.");
    expect(tdes.gate.password).toBe("Parolayı iki alana aynı girin.");
  });

  it("niyet etiketleri ve durum satırı", () => {
    expect(tdes.secret.choice("keep", "create")).toBe("Parola yok");
    expect(tdes.secret.choice("set", "create")).toBe("Parola ayarla");
    expect(tdes.secret.choice("keep", "alter")).toBe("Değiştirme");
    expect(tdes.secret.choice("set", "alter")).toBe("Yeni parola");
    expect(tdes.secret.choice("clear", "alter")).toBe("Parolayı kaldır");
    expect(tdes.secret.state.unknown).toBe("Bilinmiyor (okunamadı)");
  });
});
