import { describe, expect, it } from "vitest";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { SubOrigin } from "../../ipc/bindings/SubOrigin";
import type { SubStreaming } from "../../ipc/bindings/SubStreaming";
import type { SubSyncCommit } from "../../ipc/bindings/SubSyncCommit";
import type { SubscriptionDef } from "../../ipc/bindings/SubscriptionDef";
import {
  SUB_ORIGIN_VALUES, SUB_STREAMING_VALUES, SUB_SYNC_COMMIT_VALUES, addSubPublication, asSubscription, removeSubPublication,
  slotNameIssue, subPublicationsChanged, subSlotChanged, subSlotPending, subscriptionConnectPatch, subscriptionCreateIntentFix,
  subscriptionNoSlotPatch, subscriptionNotes, subscriptionPatch, subscriptionRefreshPatch, subscriptionWarnings,
} from "./subscription-model";

const sub = (p: Partial<SubscriptionDef> = {}): SubscriptionDef & { kind: "subscription" } => ({
  kind: "subscription", name: "sub", owner: "alice", connection: "keep", connectionMasked: "host=x password=********",
  passwordSet: true, publications: ["p"], enabled: true, slotName: "sub", noSlot: false, createSlot: true, copyData: true,
  connect: true, synchronousCommit: "off", binary: false, streaming: "off", twoPhase: false, disableOnError: false,
  origin: "any", passwordRequired: true, runAsOwner: false, failover: false, comment: null, editable: true, unsupported: [], ...p,
});
const schema = (): ObjectDef => ({ kind: "schema", name: "app", owner: null, comment: null });

describe("asSubscription / subscriptionPatch", () => {
  it("başka türde null; kendi türünü döndürür", () => {
    expect(asSubscription(schema())).toBeNull();
    expect(asSubscription(null)).toBeNull();
    const d = sub();
    expect(asSubscription(d)).toBe(d);
  });
  it("tür uyuşmazlığında aynı nesne; aksi yeni nesne, girdi değişmez", () => {
    const s = schema();
    expect(subscriptionPatch(s, { name: "x" })).toBe(s);
    const d = sub();
    const out = subscriptionPatch(d, { name: "x" });
    expect(out).not.toBe(d);
    expect(out).toMatchObject({ kind: "subscription", name: "x" });
    expect(d.name).toBe("sub");
  });
});

describe("değer dizileri", () => {
  it("birlik türlerinin tamamı, yinelenmez", () => {
    const sync: Record<SubSyncCommit, true> = { off: true, local: true, remote_write: true, remote_apply: true, on: true };
    const streaming: Record<SubStreaming, true> = { off: true, on: true, parallel: true };
    const origin: Record<SubOrigin, true> = { any: true, none: true };
    expect([...SUB_SYNC_COMMIT_VALUES].sort()).toEqual(Object.keys(sync).sort());
    expect([...SUB_STREAMING_VALUES].sort()).toEqual(Object.keys(streaming).sort());
    expect([...SUB_ORIGIN_VALUES].sort()).toEqual(Object.keys(origin).sort());
    for (const a of [SUB_SYNC_COMMIT_VALUES, SUB_STREAMING_VALUES, SUB_ORIGIN_VALUES]) expect(new Set(a).size).toBe(a.length);
    expect(SUB_SYNC_COMMIT_VALUES).toEqual(["off", "local", "remote_write", "remote_apply", "on"]);
    expect(SUB_STREAMING_VALUES).toEqual(["off", "on", "parallel"]);
    expect(SUB_ORIGIN_VALUES).toEqual(["any", "none"]);
  });
});

describe("subscriptionConnectPatch (Karar 14)", () => {
  it("false → dört alan kapanır", () => {
    expect(subscriptionConnectPatch(sub(), false)).toEqual({ connect: false, enabled: false, createSlot: false, copyData: false });
  });
  it("true + slotlu → üçü true", () => {
    expect(subscriptionConnectPatch(sub({ connect: false }), true)).toEqual({ connect: true, copyData: true, enabled: true, createSlot: true });
  });
  it("true + noSlot → enabled/createSlot false, copyData true", () => {
    expect(subscriptionConnectPatch(sub({ noSlot: true }), true)).toEqual({ connect: true, copyData: true, enabled: false, createSlot: false });
  });
});

describe("subscriptionNoSlotPatch (Karar 14)", () => {
  it("create true → slotName null, enabled/createSlot false", () => {
    expect(subscriptionNoSlotPatch(sub(), true, "create")).toEqual({ noSlot: true, slotName: null, enabled: false, createSlot: false });
  });
  it("alter true → createSlot anahtarı yok", () => {
    const p = subscriptionNoSlotPatch(sub(), true, "alter");
    expect(p).toEqual({ noSlot: true, slotName: null, enabled: false });
    expect("createSlot" in p).toBe(false);
  });
  it("create false → enabled/createSlot = connect", () => {
    expect(subscriptionNoSlotPatch(sub({ noSlot: true, connect: false }), false, "create")).toEqual({ noSlot: false, enabled: false, createSlot: false });
    expect(subscriptionNoSlotPatch(sub({ noSlot: true, connect: true }), false, "create")).toEqual({ noSlot: false, enabled: true, createSlot: true });
  });
  it("alter false, original yok → { noSlot: false, slotName: null }", () => {
    expect(subscriptionNoSlotPatch(sub({ noSlot: true, slotName: null }), false, "alter")).toEqual({ noSlot: false, slotName: null, enabled: false });
  });
  it("alter: etkin abonelikte Slot yok açılıp kapatılınca enabled ve slotName özgün değere döner", () => {
    const original = sub({ enabled: true, slotName: "sub_slot" });
    const off = { ...original, ...subscriptionNoSlotPatch(original, true, "alter", original) };
    expect(off.enabled).toBe(false);
    expect(off.slotName).toBeNull();
    const on = { ...off, ...subscriptionNoSlotPatch(off, false, "alter", original) };
    expect(on.enabled).toBe(true);
    expect(on.slotName).toBe("sub_slot");
  });
  it("M2: alter'da Slot yok kapatılınca slot adı yüklü özgün değere döner; özgün null ise boş kalır", () => {
    const original = sub({ slotName: "sub_slot" });
    const off = { ...original, ...subscriptionNoSlotPatch(original, true, "alter", original) };
    expect(off.slotName).toBeNull();
    const back = subscriptionNoSlotPatch(off, false, "alter", original);
    expect(back).toEqual({ noSlot: false, slotName: "sub_slot", enabled: true });
    expect("createSlot" in back).toBe(false);
    // Özgün yüklemede slot yoktu (NONE → slotName null): boş kalır
    const none = sub({ noSlot: true, slotName: null, enabled: false });
    expect(subscriptionNoSlotPatch(none, false, "alter", none)).toEqual({ noSlot: false, slotName: null, enabled: false });
    // Create'te original yok sayılır (mevcut davranış)
    expect(subscriptionNoSlotPatch(sub({ noSlot: true, connect: true }), false, "create", original)).toEqual({ noSlot: false, enabled: true, createSlot: true });
    // Geri dönüş sabit nokta: slot uyarısı/notu kalmaz
    const restored = { ...off, ...back, enabled: true };
    expect(subscriptionNotes(original, restored)).toEqual([]);
    expect(subscriptionWarnings(original, restored)).toEqual([]);
  });
});

describe("subscriptionRefreshPatch (Karar 15)", () => {
  it("on + twoPhase false → copyData true; on + twoPhase true → copyData false", () => {
    expect(subscriptionRefreshPatch(sub(), true).refreshPublication).toEqual({ copyData: true });
    expect(subscriptionRefreshPatch(sub({ twoPhase: true }), true).refreshPublication).toEqual({ copyData: false });
  });
  it("açık copyData verilirse o", () => {
    expect(subscriptionRefreshPatch(sub(), true, false).refreshPublication).toEqual({ copyData: false });
    expect(subscriptionRefreshPatch(sub({ twoPhase: true }), true, true).refreshPublication).toEqual({ copyData: true });
  });
  it("off → anahtar silinir (undefined yazılmaz); girdi değişmez; kind korunur", () => {
    const d = sub({ refreshPublication: { copyData: true } });
    const out = subscriptionRefreshPatch(d, false);
    expect("refreshPublication" in out).toBe(false);
    expect(out.kind).toBe("subscription");
    expect(d.refreshPublication).toEqual({ copyData: true });
    const on = subscriptionRefreshPatch(sub(), true);
    expect(on).not.toBe(d);
    expect(JSON.stringify(subscriptionRefreshPatch(on, false))).not.toContain("refreshPublication");
  });
});

describe("bağımlı yamalar salt okunur alanlara dokunmaz", () => {
  it("connectionMasked / passwordSet / connection hiçbir yamada yok", () => {
    const d = sub();
    const patches: Partial<SubscriptionDef>[] = [
      subscriptionConnectPatch(d, true), subscriptionConnectPatch(d, false),
      subscriptionNoSlotPatch(d, true, "create"), subscriptionNoSlotPatch(d, false, "create"),
      subscriptionNoSlotPatch(d, true, "alter"), subscriptionNoSlotPatch(d, false, "alter"),
    ];
    for (const p of patches) {
      expect("connectionMasked" in p).toBe(false);
      expect("passwordSet" in p).toBe(false);
      expect("connection" in p).toBe(false);
    }
    for (const out of [subscriptionRefreshPatch(d, true), subscriptionRefreshPatch(d, false), subscriptionRefreshPatch(d, true, false)]) {
      expect(out.connectionMasked).toBe(d.connectionMasked);
      expect(out.passwordSet).toBe(d.passwordSet);
      expect(out.connection).toBe(d.connection);
    }
  });
});

describe("subscriptionCreateIntentFix (create niyet koruması)", () => {
  it("create'te set dışı niyet → { connection: 'set' }; set iken ve alter'da null", () => {
    expect(subscriptionCreateIntentFix(sub({ connection: "keep" }), "create")).toEqual({ connection: "set" });
    expect(subscriptionCreateIntentFix(sub({ connection: "clear" }), "create")).toEqual({ connection: "set" });
    expect(subscriptionCreateIntentFix(sub({ connection: "set" }), "create")).toBeNull();
    expect(subscriptionCreateIntentFix(sub({ connection: "keep" }), "alter")).toBeNull();
    expect(subscriptionCreateIntentFix(sub({ connection: "set" }), "alter")).toBeNull();
  });
});

describe("yayın çip listesi (Karar 13)", () => {
  it("addSubPublication: sona; boş no-op; birebir yinelenen no-op; 'P' ve 'p' ayrı; girdi değişmez", () => {
    const l = ["a"];
    expect(addSubPublication(l, "b")).toEqual(["a", "b"]);
    expect(addSubPublication(l, "")).toEqual(["a"]);
    expect(addSubPublication(l, "  ")).toEqual(["a"]);
    expect(addSubPublication(l, "a")).toEqual(["a"]);
    expect(addSubPublication(["p"], "P")).toEqual(["p", "P"]);
    expect(addSubPublication(l, " a")).toEqual(["a", " a"]); // ad olduğu gibi (kırpılmaz)
    expect(l).toEqual(["a"]);
  });
  it("removeSubPublication: indeksteki öğe; indeks dışı → aynı içerik", () => {
    expect(removeSubPublication(["a", "b", "c"], 1)).toEqual(["a", "c"]);
    expect(removeSubPublication(["a"], 5)).toEqual(["a"]);
  });
});

describe("slotNameIssue (Karar 13)", () => {
  it("desen ve bayt sınırı", () => {
    expect(slotNameIssue("sub_1")).toBeNull();
    expect(slotNameIssue("Sub")).toBe("pattern");
    expect(slotNameIssue("a-b")).toBe("pattern");
    expect(slotNameIssue("ş")).toBe("pattern");
    expect(slotNameIssue("a".repeat(63))).toBeNull();
    expect(slotNameIssue("a".repeat(64))).toBe("tooLong");
    expect(slotNameIssue("")).toBeNull();
  });
});

describe("subPublicationsChanged / subSlotChanged", () => {
  it("yayın kümesi: sıra farkı değişim değil; ekleme/çıkarma değişim; create → false", () => {
    const o = sub({ publications: ["a", "b"] });
    expect(subPublicationsChanged(o, sub({ publications: ["b", "a"] }))).toBe(false);
    expect(subPublicationsChanged(o, sub({ publications: ["a", "b", "c"] }))).toBe(true);
    expect(subPublicationsChanged(o, sub({ publications: ["a"] }))).toBe(true);
    expect(subPublicationsChanged(null, sub({ publications: [] }))).toBe(false);
  });
  it("slot: ad değişimi, NONE'a geçiş, NONE'dan ada geçiş; ikisi de NONE → false", () => {
    const o = sub();
    expect(subSlotChanged(o, sub())).toBe(false);
    expect(subSlotChanged(o, sub({ slotName: "baska" }))).toBe(true);
    expect(subSlotChanged(o, sub({ noSlot: true, slotName: null }))).toBe(true);
    const none = sub({ noSlot: true, slotName: null });
    expect(subSlotChanged(none, sub({ noSlot: false, slotName: "yeni" }))).toBe(true);
    expect(subSlotChanged(none, sub({ noSlot: true, slotName: null }))).toBe(false);
    expect(subSlotChanged(null, sub())).toBe(false);
  });
  it("M1: yarım slot (noSlot false + slotName null) → subSlotPending; subSlotChanged false", () => {
    expect(subSlotPending(sub({ noSlot: false, slotName: null }))).toBe(true);
    expect(subSlotPending(sub())).toBe(false);
    expect(subSlotPending(sub({ noSlot: true, slotName: null }))).toBe(false);
    expect(subSlotChanged(sub(), sub({ slotName: null }))).toBe(false);
    expect(subSlotChanged(sub({ noSlot: true, slotName: null, enabled: false }), sub({ noSlot: false, slotName: null }))).toBe(false);
  });
});

describe("subscriptionNotes (Karar 16)", () => {
  it("create → []; sabit nokta → []", () => {
    expect(subscriptionNotes(null, sub({ enabled: false, publications: [] }))).toEqual([]);
    expect(subscriptionNotes(sub(), sub())).toEqual([]);
  });
  it("DISABLE → disabling; ENABLE → yok", () => {
    expect(subscriptionNotes(sub(), sub({ enabled: false }))).toEqual(["disabling"]);
    expect(subscriptionNotes(sub({ enabled: false }), sub({ enabled: true }))).toEqual([]);
  });
  it("yayın değişimi → publicationsChanged", () => {
    expect(subscriptionNotes(sub(), sub({ publications: ["p", "q"] }))).toEqual(["publicationsChanged"]);
  });
  it("slotlu → başka ad ya da NONE → slotLeft; slotsuz → ad → slotLeft yok", () => {
    expect(subscriptionNotes(sub(), sub({ slotName: "baska" }))).toEqual(["slotLeft"]);
    expect(subscriptionNotes(sub(), sub({ noSlot: true, slotName: null, enabled: false }))).toEqual(["disabling", "slotLeft"]);
    expect(subscriptionNotes(sub({ noSlot: true, slotName: null, enabled: false }), sub({ noSlot: false, slotName: "x", enabled: false }))).toEqual([]);
  });
});

describe("subscriptionWarnings (Karar 15–16)", () => {
  it("boş yayın listesi (iki kipte)", () => {
    expect(subscriptionWarnings(sub(), sub({ publications: [] }))).toEqual(["noPublications", "refreshSuggested"]);
    expect(subscriptionWarnings(null, sub({ publications: [] }))).toEqual(["noPublications"]);
  });
  it("etkin abonelikte slot değişimi → disableFirst; aynı alter'da enabled: false → yok", () => {
    expect(subscriptionWarnings(sub(), sub({ slotName: "baska" }))).toEqual(["disableFirst"]);
    expect(subscriptionWarnings(sub(), sub({ slotName: "baska", enabled: false }))).toEqual([]);
  });
  it("devre dışıdan etkinleştirirken slot değişimi → disableFirst yok", () => {
    expect(subscriptionWarnings(sub({ enabled: false }), sub({ enabled: true, slotName: "baska" }))).toEqual([]);
  });
  it("M1: alter'da slot adı silinip slot seçilmemişken disableFirst ve slotLeft yok (arka uç alan hatası bildirir)", () => {
    const o = sub();
    const half = sub({ slotName: null });
    expect(subscriptionWarnings(o, half)).toEqual([]);
    expect(subscriptionNotes(o, half)).toEqual([]);
    // Diğer uyarı/notlar etkilenmez: failover değişimi yine disableFirst, DISABLE yine disabling
    expect(subscriptionWarnings(o, sub({ slotName: null, failover: true }))).toEqual(["disableFirst"]);
    expect(subscriptionNotes(o, sub({ slotName: null, enabled: false }))).toEqual(["disabling"]);
    // Ad yazılınca uyarı ve not geri gelir
    expect(subscriptionWarnings(o, sub({ slotName: "yeni" }))).toEqual(["disableFirst"]);
    expect(subscriptionNotes(o, sub({ slotName: "yeni" }))).toEqual(["slotLeft"]);
  });
  it("failover değişimi etkinken → disableFirst", () => {
    expect(subscriptionWarnings(sub(), sub({ failover: true }))).toEqual(["disableFirst"]);
  });
  it("failover && noSlot → failoverNoSlot", () => {
    const o = sub({ enabled: false, noSlot: true, slotName: null });
    expect(subscriptionWarnings(o, sub({ enabled: false, noSlot: true, slotName: null, failover: true }))).toEqual(["failoverNoSlot"]);
  });
  it("refresh + devre dışı → refreshNeedsEnabled", () => {
    const o = sub({ enabled: false });
    expect(subscriptionWarnings(o, sub({ enabled: false, refreshPublication: { copyData: true } }))).toEqual(["refreshNeedsEnabled"]);
  });
  it("refresh copyData + twoPhase → refreshTwoPhaseCopy", () => {
    const o = sub({ twoPhase: true });
    expect(subscriptionWarnings(o, sub({ twoPhase: true, refreshPublication: { copyData: true } }))).toEqual(["refreshTwoPhaseCopy"]);
    expect(subscriptionWarnings(o, sub({ twoPhase: true, refreshPublication: { copyData: false } }))).toEqual([]);
  });
  it("yayın değişti + etkin + refresh yok → refreshSuggested; refresh varken yok", () => {
    expect(subscriptionWarnings(sub(), sub({ publications: ["p", "q"] }))).toEqual(["refreshSuggested"]);
    expect(subscriptionWarnings(sub(), sub({ publications: ["p", "q"], refreshPublication: { copyData: true } }))).toEqual([]);
    expect(subscriptionWarnings(sub({ enabled: false }), sub({ enabled: false, publications: ["p", "q"] }))).toEqual([]);
  });
  it("create'te yalnız noPublications / failoverNoSlot", () => {
    const d = sub({
      publications: [], noSlot: true, slotName: null, failover: true, enabled: false, twoPhase: true,
      refreshPublication: { copyData: true },
    });
    expect(subscriptionWarnings(null, d)).toEqual(["noPublications", "failoverNoSlot"]);
  });
  it("sabit sıra", () => {
    const o = sub({ twoPhase: true });
    const d = sub({
      publications: [], slotName: "baska", failover: true, noSlot: false, twoPhase: true, refreshPublication: { copyData: true },
    });
    expect(subscriptionWarnings(o, d)).toEqual(["noPublications", "disableFirst", "refreshTwoPhaseCopy"]);
    const d2 = sub({ publications: [], enabled: false, noSlot: true, slotName: null, failover: true, refreshPublication: { copyData: false } });
    expect(subscriptionWarnings(sub(), d2)).toEqual(["noPublications", "failoverNoSlot", "refreshNeedsEnabled"]);
  });
});
