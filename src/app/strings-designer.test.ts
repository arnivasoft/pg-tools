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

  it("Plan 40b Karar 10: bağlantı dizgesi niyet etiketleri ve durum satırı", () => {
    expect(tdes.secret.choice("keep", "alter", "connection")).toBe("Değiştirme");
    expect(tdes.secret.choice("set", "alter", "connection")).toBe("Yeni bağlantı dizgesi");
    expect(tdes.secret.choice("set", "create", "connection")).toBe("Bağlantı dizgesi");
    // optionPassword açıkça verildiğinde de mevcut metinler (gerileme)
    expect(tdes.secret.choice("keep", "create", "optionPassword")).toBe("Parola yok");
    expect(tdes.secret.choice("set", "alter", "optionPassword")).toBe("Yeni parola");
    expect(tdes.secret.connectionState).toEqual({
      set: "Dizgede parola var",
      unset: "Dizgede parola yok",
      unknown: "Bilinmiyor (okunamadı)",
    });
    expect(tdes.secret.hint.connection).toContain("Kısmi düzenleme yoktur");
    expect(tdes.secret.privacy.connection.startsWith("Dizgenin tamamı gizlidir")).toBe(true);
  });

  it("Plan 40b Karar 12: connectionMissing bağlantı dizgesine özgü, parola demez", () => {
    expect(tdes.gate.connectionMissing).toBe("Bağlantı dizgesi gönderilmedi; dizgeyi yeniden girip uygulayın.");
    expect(tdes.gate.connectionMissing.startsWith("Bağlantı dizgesi")).toBe(true);
    expect(tdes.gate.connectionMissing).not.toContain("Parola");
    expect(tdes.gate.connectionMissing).not.toContain("parola");
  });

  it("Plan 40b Karar 21: geçici formMissing metni kaldırıldı (her tür için form var)", () => {
    expect("formMissing" in tdes.view).toBe(false);
  });
});
