// Genel seçenek modelinin (Plan 40a Task 3) saf testleri: satır işlemleri, kaldırılanlar/geri al, gizli ad kuralı, uyarılar.
import { describe, expect, it } from "vitest";
import type { GenericOption } from "../../ipc/bindings/GenericOption";
import {
  addOption, isRenamedOption, isSecretOptionName, optionValueInputType, optionWarnings, removeOption, removedOptions, restoreOption, updateOption,
} from "./options-model";

const loaded = (name: string, value: string): GenericOption => ({ name, value, original: name });
const fresh = (name: string, value = ""): GenericOption => ({ name, value, original: null });

describe("addOption", () => {
  it("sona boş yeni satır ekler, girdiyi değiştirmez", () => {
    const list = [loaded("host", "h")];
    const next = addOption(list);
    expect(next).toEqual([loaded("host", "h"), { name: "", value: "", original: null }]);
    expect(list).toHaveLength(1);
  });
});

describe("updateOption", () => {
  it("ad değişiminde original korunur", () => {
    const next = updateOption([loaded("host", "h")], 0, { name: "hostaddr" });
    expect(next[0]).toEqual({ name: "hostaddr", value: "h", original: "host" });
  });
  it("değer güncellenir", () => {
    expect(updateOption([loaded("port", "1")], 0, { value: "5432" })[0]!.value).toBe("5432");
  });
  it("gizli anahtar adlı satırın değeri taslağa girmez (ad tamamlanınca boşalır, sonra yazılan değer de)", () => {
    const step = updateOption([fresh("pass", "s3cret")], 0, { name: "password" });
    expect(step[0]).toEqual({ name: "password", value: "", original: null });
    expect(updateOption(step, 0, { value: "s3cret" })[0]!.value).toBe("");
    expect(updateOption([fresh("x")], 0, { name: "sslpassword" })[0]!.value).toBe("");
    expect(updateOption([loaded("host", "h")], 0, { name: "Password " })[0]).toEqual({ name: "Password ", value: "", original: "host" });
    // Ara durum (`pass`) gizli değildir; değer korunur.
    expect(updateOption([fresh("pas", "v")], 0, { name: "pass" })[0]!.value).toBe("v");
  });
  it("indeks dışı no-op", () => {
    const list = [loaded("a", "1")];
    expect(updateOption(list, 3, { name: "x" })).toEqual(list);
    expect(updateOption(list, -1, { name: "x" })).toEqual(list);
  });
});

describe("removeOption", () => {
  it("satırı çıkarır; indeks dışı no-op", () => {
    const list = [loaded("a", "1"), loaded("b", "2")];
    expect(removeOption(list, 0)).toEqual([loaded("b", "2")]);
    expect(removeOption(list, 5)).toEqual(list);
    expect(list).toHaveLength(2);
  });
});

describe("removedOptions", () => {
  const original = [loaded("a", "1"), loaded("b", "2"), loaded("c", "3")];
  it("original null → []", () => {
    expect(removedOptions(null, [fresh("x")])).toEqual([]);
  });
  it("silinen yüklü satırlar özgün sırayla; yeni satırlar görünmez", () => {
    expect(removedOptions(original, [loaded("b", "2"), fresh("z")])).toEqual([loaded("a", "1"), loaded("c", "3")]);
  });
  it("adı değiştirilmiş yüklü satır kaldırılmış sayılmaz", () => {
    const list = [{ name: "a2", value: "1", original: "a" }, loaded("b", "2"), loaded("c", "3")];
    expect(removedOptions(original, list)).toEqual([]);
  });
  it("aynı adla yazılan yeni satır yüklü satırı geri getirmez", () => {
    expect(removedOptions(original, [fresh("a"), loaded("b", "2"), loaded("c", "3")])).toEqual([loaded("a", "1")]);
  });
});

describe("restoreOption", () => {
  const original = [loaded("a", "1"), loaded("b", "2")];
  it("özgün ad/değerle sona ekler; ikinci çağrı no-op", () => {
    const once = restoreOption([loaded("b", "2"), fresh("n")], original, "a");
    expect(once).toEqual([loaded("b", "2"), fresh("n"), loaded("a", "1")]);
    expect(restoreOption(once, original, "a")).toEqual(once);
  });
  it("yüklü listede olmayan ad no-op", () => {
    const list = [loaded("b", "2")];
    expect(restoreOption(list, original, "zz")).toEqual(list);
  });
});

describe("isRenamedOption", () => {
  it("yalnız yüklü ve adı değişmiş satır", () => {
    expect(isRenamedOption({ name: "x", value: "", original: "a" })).toBe(true);
    expect(isRenamedOption(loaded("a", "1"))).toBe(false);
    expect(isRenamedOption(fresh("a"))).toBe(false);
  });
});

describe("isSecretOptionName", () => {
  it.each([
    ["password", true],
    ["sslpassword", true],
    ["PASSWORD ", true],
    ["password!", true],
    ["PassWord", true],
    ["x password", true],
    ["password ", true],
    ["password_required", false],
    ["passwd", false],
    ["secret", false],
    ["", false],
  ])("%j → %s", (name, want) => {
    expect(isSecretOptionName(name)).toBe(want);
  });
});

describe("optionValueInputType (gizli anahtar satırının değeri maskelenir)", () => {
  it("password / *password → password; diğerleri text", () => {
    expect(optionValueInputType("password")).toBe("password");
    expect(optionValueInputType("sslpassword")).toBe("password");
    expect(optionValueInputType("PASSWORD ")).toBe("password");
    expect(optionValueInputType("password_required")).toBe("text");
    expect(optionValueInputType("host")).toBe("text");
    expect(optionValueInputType("")).toBe("text");
  });
});

describe("optionWarnings", () => {
  const names = (list: GenericOption[], scope: "withSecretField" | "noSecret" = "noSecret") =>
    optionWarnings(list, scope).map((w) => w.name);

  it("'=' içeren ad → hasEquals (gizli değil)", () => {
    expect(names([fresh("a=b")])).toEqual(["hasEquals"]);
  });
  it("'=' denetimi gizli anahtardan önce", () => {
    expect(names([fresh("password=x")])).toEqual(["hasEquals"]);
  });
  it("gizli anahtar her iki kapsamda secretKey", () => {
    expect(names([fresh("sslpassword")], "withSecretField")).toEqual(["secretKey"]);
    expect(names([fresh("sslpassword")], "noSecret")).toEqual(["secretKey"]);
  });
  it("yinelenen ad yalnız ikinci ve sonraki satırda; büyük/küçük harf duyarlı", () => {
    expect(names([fresh("a"), fresh("b"), fresh("a"), fresh("a")])).toEqual([null, null, "duplicate", "duplicate"]);
    expect(names([fresh("A"), fresh("a")])).toEqual([null, null]);
  });
  it("boş ya da yalnız boşluk ad → emptyName", () => {
    expect(names([fresh(""), fresh("  ")])).toEqual(["emptyName", "emptyName"]);
  });
  it("değer: NUL → nul, 8193 bayt → valueTooLong, 8192 bayt → null", () => {
    const w = optionWarnings(
      [fresh("a", "x\u0000y"), fresh("b", "x".repeat(8193)), fresh("c", "x".repeat(8192)), fresh("d", "ğ".repeat(4097))],
      "noSecret",
    ).map((x) => x.value);
    expect(w).toEqual(["nul", "valueTooLong", null, "valueTooLong"]);
  });
  it("temiz satır uyarısız", () => {
    expect(optionWarnings([loaded("host", "localhost")], "noSecret")).toEqual([{ name: null, value: null }]);
  });
});
