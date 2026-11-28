// Subscription formunun saf modeli (Plan 40b Task 5; tembel parça; Solid ve metin içe aktarmaz — yalnız SubscriptionForm
// ve testler içe aktarır, spec §16.1 rolldown kuralı): daraltıcı ve yama, değer dizileri, bağımlı alan yamaları (Karar 14:
// `connect`, `noSlot`), REFRESH PUBLICATION niyeti (Karar 15), yayın çip listesi ve slot adı ön uyarısı (Karar 13), alter
// notları ve engellemeyen uyarılar (Karar 15–16), create niyet koruması (bağlantı dizgesi create'te hep `set`).
// SQL üretmez; slot adı ve yayın adları olduğu gibi taşınır (boş slot adı → null formda `normalizeEmpty` ile).
// `connectionMasked` ve `passwordSet` salt okunurdur: buradaki hiçbir yama bu iki alana dokunmaz.
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { SubOrigin } from "../../ipc/bindings/SubOrigin";
import type { SubStreaming } from "../../ipc/bindings/SubStreaming";
import type { SubSyncCommit } from "../../ipc/bindings/SubSyncCommit";
import type { SubscriptionDef } from "../../ipc/bindings/SubscriptionDef";

export const SUB_SYNC_COMMIT_VALUES: readonly SubSyncCommit[] = ["off", "local", "remote_write", "remote_apply", "on"];
export const SUB_STREAMING_VALUES: readonly SubStreaming[] = ["off", "on", "parallel"];
export const SUB_ORIGIN_VALUES: readonly SubOrigin[] = ["any", "none"];

export function asSubscription(d: ObjectDef | null): (SubscriptionDef & { kind: "subscription" }) | null {
  return d && d.kind === "subscription" ? d : null;
}

/** Taslağa alan yaması (yeni nesne; `kind` korunur). Tür uyuşmazlığında aynı nesne (Plan 35 kalıbı). */
export function subscriptionPatch(d: ObjectDef, patch: Partial<SubscriptionDef>): ObjectDef {
  return d.kind === "subscription" ? { ...d, ...patch, kind: "subscription" } : d;
}

/**
 * Karar 14: `connect = false` → etkinleştirme, slot oluşturma ve veri kopyalama kapanır (spec §16.6); `true` → kopyalama
 * açılır, `enabled`/`createSlot` slot varsa açılır.
 */
export function subscriptionConnectPatch(d: SubscriptionDef, connect: boolean): Partial<SubscriptionDef> {
  return connect
    ? { connect: true, copyData: true, enabled: !d.noSlot, createSlot: !d.noSlot }
    : { connect: false, enabled: false, createSlot: false, copyData: false };
}

/**
 * Karar 14: `noSlot = true` → slot adı `null`, `enabled = false` (+ create'te `createSlot = false`); `false` → `noSlot`
 * (+ create'te `enabled`/`createSlot` = `connect`). Alter'da `createSlot` yazılmaz (katalogda yok).
 * Alter'da "Slot yok" yeniden kapatılınca slot adı yüklü tanımdaki özgün değere döner (`original.slotName`; Plan 40a
 * `restore*` kalıbı: özgün değer `original` argümanıyla gelir). `enabled` de özgün değerine döner (yoksa `false`). Yüklü değer `null` ise (ya da `original` yoksa) boş kalır.
 */
export function subscriptionNoSlotPatch(
  d: SubscriptionDef,
  noSlot: boolean,
  mode: "create" | "alter",
  original: SubscriptionDef | null = null,
): Partial<SubscriptionDef> {
  if (noSlot) return mode === "create" ? { noSlot: true, slotName: null, enabled: false, createSlot: false } : { noSlot: true, slotName: null, enabled: false };
  return mode === "create" ? { noSlot: false, enabled: d.connect, createSlot: d.connect } : { noSlot: false, slotName: original?.slotName ?? null, enabled: original?.enabled ?? false };
}

/**
 * Karar 15: açık → `refreshPublication = { copyData: copyData ?? !d.twoPhase }`; kapalı → anahtar silinir (`undefined`
 * yazılmaz; kirli karşılaştırması ve istek anahtarsız kalır). Her zaman yeni nesne; girdi değişmez.
 */
export function subscriptionRefreshPatch<T extends SubscriptionDef>(d: T, on: boolean, copyData?: boolean): T {
  if (on) return { ...d, refreshPublication: { copyData: copyData ?? !d.twoPhase } };
  const { refreshPublication: _drop, ...rest } = d;
  return rest as T;
}

/**
 * Create niyet koruması (Task 2 incelemesi): create'te bağlantı dizgesi niyeti her zaman `set`tir (tek seçenek; radio grubu
 * yok). Taslak herhangi bir yoldan `keep`/`clear`e düşerse alan kaybolur ve form kilitlenirdi; düzeltici yama döner.
 * Alter'da ve zaten `set` iken `null`.
 */
export function subscriptionCreateIntentFix(d: SubscriptionDef, mode: "create" | "alter"): Partial<SubscriptionDef> | null {
  return mode === "create" && d.connection !== "set" ? { connection: "set" } : null;
}

/** Karar 13: boş (yalnız boşluk dahil) ya da birebir yinelenen ad → aynı içerik; aksi sona eklenir (ad olduğu gibi). */
export function addSubPublication(list: readonly string[], name: string): string[] {
  if (name.trim() === "" || list.includes(name)) return [...list];
  return [...list, name];
}

export function removeSubPublication(list: readonly string[], i: number): string[] {
  return list.filter((_, k) => k !== i);
}

/** Karar 13: `[a-z0-9_]` dışı → "pattern"; > 63 UTF-8 bayt → "tooLong"; boş → null. Engellemez (arka uç doğrular). */
export function slotNameIssue(name: string): "pattern" | "tooLong" | null {
  if (name === "") return null;
  if (!/^[a-z0-9_]+$/.test(name)) return "pattern";
  return new TextEncoder().encode(name).length > 63 ? "tooLong" : null;
}

/** Yayın kümesi değişti mi (sıra farkı değişim değildir; create → false). */
export function subPublicationsChanged(original: SubscriptionDef | null, d: SubscriptionDef): boolean {
  if (!original) return false;
  const a = new Set(original.publications);
  const b = new Set(d.publications);
  return a.size !== b.size || [...a].some((p) => !b.has(p));
}

/**
 * Yarım slot durumu (alter): "Slot yok" kapalı ama slot adı boş (`null`). Hedef slot henüz seçilmemiştir; arka uç
 * `slotName` alan hatasıyla bildirir. Bu durumda slota bağlı uyarı/not (`disableFirst`'ün slot payı, `slotLeft`)
 * gösterilmez — yanıltıcı olurdu.
 */
export function subSlotPending(d: SubscriptionDef): boolean {
  return !d.noSlot && d.slotName === null;
}

/**
 * Slot değişimi: `noSlot` farkı ya da (ikisi de slotlu ve) slot adı farkı; create → false. Yarım slot durumunda
 * (`subSlotPending`) false.
 */
export function subSlotChanged(original: SubscriptionDef | null, d: SubscriptionDef): boolean {
  if (!original || subSlotPending(d)) return false;
  if (original.noSlot !== d.noSlot) return true;
  return !d.noSlot && original.slotName !== d.slotName;
}

/** Karar 16 (alter; create → []): yalnız gerçekten olan durumlar, sabit sırayla. */
export type SubscriptionNote = "disabling" | "publicationsChanged" | "slotLeft";

export function subscriptionNotes(original: SubscriptionDef | null, d: SubscriptionDef): SubscriptionNote[] {
  if (!original) return [];
  const out: SubscriptionNote[] = [];
  if (original.enabled && !d.enabled) out.push("disabling");
  if (subPublicationsChanged(original, d)) out.push("publicationsChanged");
  if (!original.noSlot && !subSlotPending(d) && (d.noSlot || d.slotName !== original.slotName)) out.push("slotLeft");
  return out;
}

/** Karar 15–16: engellemeyen istemci uyarıları (arka uç asıl doğrulamayı yapar). */
export type SubscriptionWarning =
  | "disableFirst" | "failoverNoSlot" | "refreshNeedsEnabled" | "refreshTwoPhaseCopy" | "refreshSuggested" | "noPublications";

/**
 * Sabit sıra: `noPublications, disableFirst, failoverNoSlot, refreshNeedsEnabled, refreshTwoPhaseCopy, refreshSuggested`.
 * `noPublications` ve `failoverNoSlot` iki kipte; diğerleri yalnız alter'da (`original` var).
 */
export function subscriptionWarnings(original: SubscriptionDef | null, d: SubscriptionDef): SubscriptionWarning[] {
  const out: SubscriptionWarning[] = [];
  if (d.publications.length === 0) out.push("noPublications");
  if (original && original.enabled && d.enabled && (subSlotChanged(original, d) || original.failover !== d.failover)) {
    out.push("disableFirst");
  }
  if (d.failover && d.noSlot) out.push("failoverNoSlot");
  if (original) {
    const r = d.refreshPublication;
    if (r && !d.enabled) out.push("refreshNeedsEnabled");
    if (r?.copyData && d.twoPhase) out.push("refreshTwoPhaseCopy");
    if (!r && d.enabled && subPublicationsChanged(original, d)) out.push("refreshSuggested");
  }
  return out;
}
