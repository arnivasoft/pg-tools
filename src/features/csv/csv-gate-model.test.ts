import { describe, expect, it } from "vitest";
import { tc } from "../../app/strings-csv";
import type { CsvFormat } from "../../ipc/bindings/CsvFormat";
import type { CsvPlan } from "../../ipc/bindings/CsvPlan";
import {
  canStart, EMPTY_CHECKS, gateKey, gateReason, issueSlot, nameMatches, needsName, startFlags, type GateChecks, type GateInput,
} from "./csv-gate-model";

const plan = (p: Partial<CsvPlan> = {}): CsvPlan => ({ statements: ["COPY public.t (a) FROM STDIN"], risk: "safe", notes: [], errors: [], ...p });
const input = (p: Partial<GateInput> = {}): GateInput => ({
  plan: plan(), planBusy: false, truncate: false, production: false, serverName: "prod", locked: false, noInsert: false, formIssues: 0, mappingIssues: 0, ...p,
});
const checks = (p: Partial<GateChecks> = {}): GateChecks => ({ insert: true, truncate: false, typedName: "", ...p });

describe("EMPTY_CHECKS", () => {
  it("hepsi boş", () => {
    expect(EMPTY_CHECKS).toEqual({ insert: false, truncate: false, typedName: "" });
  });
});

describe("needsName", () => {
  it("yalnız truncate ∧ production", () => {
    expect(needsName(input({ truncate: true, production: true }))).toBe(true);
    expect(needsName(input({ truncate: true, production: false }))).toBe(false);
    expect(needsName(input({ truncate: false, production: true }))).toBe(false);
    expect(needsName(input())).toBe(false);
  });
});

describe("nameMatches", () => {
  it("kırpılmış yazım eşleşir", () => {
    expect(nameMatches("prod", "  prod ")).toBe(true);
    expect(nameMatches("prod", "prod")).toBe(true);
  });
  it("boş beklenen ad → false", () => {
    expect(nameMatches("", "")).toBe(false);
    expect(nameMatches("", " ")).toBe(false);
  });
  it("büyük/küçük harf duyarlı", () => {
    expect(nameMatches("prod", "Prod")).toBe(false);
    expect(nameMatches("prod", "pro")).toBe(false);
  });
});

describe("canStart", () => {
  it("tüm koşullar sağlanınca true", () => {
    expect(canStart(input(), checks())).toBe(true);
    expect(canStart(input({ truncate: true }), checks({ truncate: true }))).toBe(true);
    expect(canStart(input({ truncate: true, production: true }), checks({ truncate: true, typedName: " prod" }))).toBe(true);
  });
  it.each<[string, Partial<GateInput>, Partial<GateChecks>]>([
    ["kilitli", { locked: true }, {}],
    ["INSERT yetkisi yok", { noInsert: true }, {}],
    ["plan yok", { plan: null }, {}],
    ["plan hazırlanıyor", { planBusy: true }, {}],
    ["plan hataları", { plan: plan({ errors: [{ path: "mapping[0]", message: "x" }] }) }, {}],
    ["biçim hatası", { formIssues: 1 }, {}],
    ["eşleme hatası", { mappingIssues: 2 }, {}],
    ["onay işaretsiz", {}, { insert: false }],
    ["truncate onayı işaretsiz", { truncate: true }, { truncate: false }],
    ["üretim adı yanlış", { truncate: true, production: true }, { truncate: true, typedName: "Prod" }],
    ["üretim adı boş", { truncate: true, production: true, serverName: "" }, { truncate: true, typedName: "" }],
  ])("%s → false", (_n, i, c) => {
    expect(canStart(input(i), checks(c))).toBe(false);
  });
});

describe("startFlags", () => {
  it("TRUNCATE'siz üretimde confirmedProduction false", () => {
    expect(startFlags(input({ production: true }), checks())).toEqual({ confirmed: true, confirmedProduction: false });
  });
  it("TRUNCATE + üretim + doğru ad → ikisi de true", () => {
    expect(startFlags(input({ truncate: true, production: true }), checks({ truncate: true, typedName: "prod" })))
      .toEqual({ confirmed: true, confirmedProduction: true });
  });
  it("TRUNCATE kutusu işaretsiz → confirmed false", () => {
    expect(startFlags(input({ truncate: true }), checks({ truncate: false }))).toEqual({ confirmed: false, confirmedProduction: false });
  });
  it("insert işaretsiz → confirmed false", () => {
    expect(startFlags(input(), checks({ insert: false })).confirmed).toBe(false);
  });
});

describe("gateReason", () => {
  const R = tc.gate.reason;
  it("brief metinleri birebir", () => {
    expect(R.planBusy).toBe("Plan hazırlanıyor…");
    expect(R.planErrors).toBe("Plan hataları var.");
    expect(R.mapping).toBe("Eşleme hataları var.");
    expect(R.insert).toBe("Onay kutusunu işaretleyin.");
    expect(R.truncate).toBe("Silme onayını işaretleyin.");
    expect(R.name).toBe("Sunucu adını yazın.");
    expect(R.locked).toBe("Sunucu salt okunur kilitli.");
  });
  it("başlatılabilirse null", () => {
    expect(gateReason(input(), checks())).toBeNull();
  });
  it("ilk eksik koşul, sırayla", () => {
    const all: Partial<GateInput> = {
      planBusy: true, plan: plan({ errors: [{ path: "mapping", message: "x" }] }), mappingIssues: 1, truncate: true, production: true, locked: true,
    };
    const none = checks({ insert: false });
    expect(gateReason(input(all), none)).toBe(R.planBusy);
    expect(gateReason(input({ ...all, planBusy: false }), none)).toBe(R.planErrors);
    expect(gateReason(input({ ...all, planBusy: false, plan: plan() }), none)).toBe(R.mapping);
    expect(gateReason(input({ ...all, planBusy: false, plan: plan(), mappingIssues: 0 }), none)).toBe(R.insert);
    expect(gateReason(input({ ...all, planBusy: false, plan: plan(), mappingIssues: 0 }), checks())).toBe(R.truncate);
    expect(gateReason(input({ ...all, planBusy: false, plan: plan(), mappingIssues: 0 }), checks({ truncate: true }))).toBe(R.name);
    expect(gateReason(input({ ...all, planBusy: false, plan: plan(), mappingIssues: 0 }), checks({ truncate: true, typedName: "prod" })))
      .toBe(R.locked);
  });
  it("INSERT yetkisi yok → her koşuldan önce noInsert (I1)", () => {
    expect(R.noInsert).toBe("Bu tabloya INSERT yetkiniz yok; içe aktarma yapılamaz.");
    expect(gateReason(input({ noInsert: true, planBusy: true, plan: null, formIssues: 1, locked: true }), checks({ insert: false })))
      .toBe(R.noInsert);
    expect(gateReason(input({ noInsert: true }), checks())).toBe(R.noInsert);
  });
  it("biçim/seçenek hatası ve plansızlık", () => {
    expect(gateReason(input({ formIssues: 1 }), checks())).toBe(R.options);
    expect(gateReason(input({ plan: null }), checks())).toBe(R.noPlan);
    expect(gateReason(input({ plan: null, formIssues: 1 }), checks())).toBe(R.options);
  });
  it("gateReason null ⇔ canStart", () => {
    const cases: [Partial<GateInput>, Partial<GateChecks>][] = [
      [{}, {}], [{ locked: true }, {}], [{ truncate: true }, {}], [{ truncate: true, production: true }, { truncate: true, typedName: "prod" }],
      [{ plan: null }, {}], [{ formIssues: 1 }, {}], [{}, { insert: false }], [{ noInsert: true }, {}],
    ];
    for (const [i, c] of cases) expect(gateReason(input(i), checks(c)) === null).toBe(canStart(input(i), checks(c)));
  });
});

describe("gateKey", () => {
  const fmt: CsvFormat = { delimiter: ",", quote: "\"", escape: "\"", header: true, nullString: "", encoding: "UTF8" };
  const ST = { size: 100, modifiedMs: 1 };
  const base = () => gateKey(fmt, ["a", null], false, 5000, plan(), "C:\\a.csv", ST);
  it("aynı girdide aynı", () => {
    expect(base()).toBe(base());
    expect(gateKey({ ...fmt }, ["a", null], false, 5000, plan({ notes: ["n"] }), "C:\\a.csv", { ...ST })).toBe(base());
  });
  it("her bileşen değişince farklı", () => {
    const keys = [
      gateKey({ ...fmt, delimiter: ";" }, ["a", null], false, 5000, plan(), "C:\\a.csv", ST),
      gateKey(fmt, ["a", "b"], false, 5000, plan(), "C:\\a.csv", ST),
      gateKey(fmt, [null, "a"], false, 5000, plan(), "C:\\a.csv", ST),
      gateKey(fmt, ["a", null], true, 5000, plan(), "C:\\a.csv", ST),
      gateKey(fmt, ["a", null], false, 0, plan(), "C:\\a.csv", ST),
      gateKey(fmt, ["a", null], false, 5000, plan({ statements: ["TRUNCATE public.t", "COPY"] }), "C:\\a.csv", ST),
      gateKey(fmt, ["a", null], false, 5000, plan({ risk: "destructive" }), "C:\\a.csv", ST),
      gateKey(fmt, ["a", null], false, 5000, null, "C:\\a.csv", ST),
      gateKey(fmt, ["a", null], false, 5000, plan(), "C:\\b.csv", ST),
      gateKey(fmt, ["a", null], false, 5000, plan(), null, ST),
      // Dosya damgası (Task 4 incelemesi kararı): file_changed → yeniden önizleme onayları sıfırlar.
      gateKey(fmt, ["a", null], false, 5000, plan(), "C:\\a.csv", { size: 101, modifiedMs: 1 }),
      gateKey(fmt, ["a", null], false, 5000, plan(), "C:\\a.csv", { size: 100, modifiedMs: 2 }),
      gateKey(fmt, ["a", null], false, 5000, plan(), "C:\\a.csv", null),
    ];
    for (const k of keys) expect(k).not.toBe(base());
    expect(new Set(keys).size).toBe(keys.length);
  });
});

describe("issueSlot", () => {
  it("alan yolları", () => {
    expect(issueSlot("format.quote")).toEqual({ kind: "format" });
    expect(issueSlot("format.nullString")).toEqual({ kind: "format" });
    expect(issueSlot("mapping[0]")).toEqual({ kind: "mappingAt", index: 0 });
    expect(issueSlot("mapping[12]")).toEqual({ kind: "mappingAt", index: 12 });
    expect(issueSlot("mapping")).toEqual({ kind: "mapping" });
    expect(issueSlot("lockTimeoutMs")).toEqual({ kind: "lockTimeout" });
  });
  it("eşleşmeyen yollar genel", () => {
    for (const p of ["path", "format", "object", "", "format.other", "mapping[x]"]) expect(issueSlot(p)).toEqual({ kind: "general" });
  });
});
