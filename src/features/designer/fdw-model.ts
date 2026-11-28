// FDW / Foreign Server / User Mapping / Foreign Table formlarının saf modeli (Plan 40a; tembel parça; Solid içe
// aktarmaz): dört türün daraltıcıları ve yamaları, FDW HANDLER/VALIDATOR seçicisinin `ProcRef` yardımcıları ve alter
// notları. SQL üretmez; `ProcRef` ad ve şema ayrı taşınır, birleşik metin ayrıştırılmaz (spec §14.1, Karar 11).
// Arayüz metni içermez (metinler formlarda `tfdw.*`; yalnız arka ucun sabit gerekçe metni karşılaştırılır).
import type { ForeignDataWrapperDef } from "../../ipc/bindings/ForeignDataWrapperDef";
import type { ForeignServerDef } from "../../ipc/bindings/ForeignServerDef";
import type { ForeignTableDef } from "../../ipc/bindings/ForeignTableDef";
import type { LookupItem } from "../../ipc/bindings/LookupItem";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { ProcRef } from "../../ipc/bindings/ProcRef";
import type { UserMappingDef } from "../../ipc/bindings/UserMappingDef";

export function asFdw(d: ObjectDef | null): (ForeignDataWrapperDef & { kind: "foreign_data_wrapper" }) | null {
  return d && d.kind === "foreign_data_wrapper" ? d : null;
}

export function asForeignServer(d: ObjectDef | null): (ForeignServerDef & { kind: "foreign_server" }) | null {
  return d && d.kind === "foreign_server" ? d : null;
}

export function asUserMapping(d: ObjectDef | null): (UserMappingDef & { kind: "user_mapping" }) | null {
  return d && d.kind === "user_mapping" ? d : null;
}

export function asForeignTable(d: ObjectDef | null): (ForeignTableDef & { kind: "foreign_table" }) | null {
  return d && d.kind === "foreign_table" ? d : null;
}

/** Taslağa alan yaması (yeni nesne; `kind` korunur). Tür uyuşmazlığında aynı nesne (Plan 35 kalıbı). */
export function fdwPatch(d: ObjectDef, patch: Partial<ForeignDataWrapperDef>): ObjectDef {
  return d.kind === "foreign_data_wrapper" ? { ...d, ...patch, kind: "foreign_data_wrapper" } : d;
}

export function foreignServerPatch(d: ObjectDef, patch: Partial<ForeignServerDef>): ObjectDef {
  return d.kind === "foreign_server" ? { ...d, ...patch, kind: "foreign_server" } : d;
}

export function userMappingPatch(d: ObjectDef, patch: Partial<UserMappingDef>): ObjectDef {
  return d.kind === "user_mapping" ? { ...d, ...patch, kind: "user_mapping" } : d;
}

export function foreignTablePatch(d: ObjectDef, patch: Partial<ForeignTableDef>): ObjectDef {
  return d.kind === "foreign_table" ? { ...d, ...patch, kind: "foreign_table" } : d;
}

/** Karar 11: seçenek etiketi `şema.ad` (null → ""). Yalnız gösterim; geri ayrıştırılmaz. */
export function procRefLabel(p: ProcRef | null): string {
  return p ? `${p.schema}.${p.name}` : "";
}

/** Seçenek anahtarı (`JSON.stringify([schema, name])`; noktalı ad/şema çakışmaz), "" = (yok). */
export function procRefKey(p: ProcRef | null): string {
  return p ? JSON.stringify([p.schema, p.name]) : "";
}

/**
 * Seçici seçenekleri: lookup (`value` = ad, `detail` = şema; şemasız öğe atlanır) lookup sırasıyla; mevcut değer listede
 * yoksa başa eklenir (yüklü referans kaybolmaz), listedeyse yinelenmez. `pg_catalog` öğeleri listede kalır.
 */
export function procChoices(
  items: readonly LookupItem[],
  current: ProcRef | null,
): Array<{ key: string; ref: ProcRef; label: string }> {
  const out: Array<{ key: string; ref: ProcRef; label: string }> = [];
  const seen = new Set<string>();
  for (const it of items) {
    if (it.detail === null) continue;
    const ref: ProcRef = { schema: it.detail, name: it.value };
    const key = procRefKey(ref);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ key, ref, label: procRefLabel(ref) });
  }
  if (current && !seen.has(procRefKey(current))) {
    out.unshift({ key: procRefKey(current), ref: { schema: current.schema, name: current.name }, label: procRefLabel(current) });
  }
  return out;
}

/** Anahtardan referans: "" → null (yok); bilinmeyen anahtar → null. */
export function procFromKey(choices: ReadonlyArray<{ key: string; ref: ProcRef }>, key: string): ProcRef | null {
  if (key === "") return null;
  const c = choices.find((x) => x.key === key);
  return c ? { schema: c.ref.schema, name: c.ref.name } : null;
}

/** Alter notları (create → []): yalnız gerçekten değişen yan tümce (spec §14.3; ikisi de Yıkıcı). */
export type FdwNote = "handlerChanged" | "validatorChanged";

export function fdwNotes(original: ForeignDataWrapperDef | null, d: ForeignDataWrapperDef): FdwNote[] {
  if (!original) return [];
  const out: FdwNote[] = [];
  if (procRefKey(original.handler) !== procRefKey(d.handler)) out.push("handlerChanged");
  if (procRefKey(original.validator) !== procRefKey(d.validator)) out.push("validatorChanged");
  return out;
}

/** User Mapping rol seçicisinde PUBLIC'in select değeri; taslakta `role: null` (Karar 13). */
export const PUBLIC_ROLE_KEY = "";

/**
 * Karar 13: rol lookup'ı (ad sırası korunur; yalnız birebir küçük harfli `public` ve `none` çıkarılır — PUBLIC ayrı
 * seçenektir, arka uç yalnız bu iki adı reddeder; `"PUBLIC"`/`"None"` gibi tırnaklı gerçek roller seçilebilir) + listede
 * olmayan mevcut rol (başa; yüklü değer kaybolmaz). Yinelenen ad bir kez.
 */
export function userMappingRoleChoices(lookup: readonly string[], current: string | null): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const r of lookup) {
    if (r === "public" || r === "none" || seen.has(r)) continue;
    seen.add(r);
    out.push(r);
  }
  if (current !== null && !seen.has(current)) out.unshift(current);
  return out;
}

/** Seçici anahtarından rol yaması: `PUBLIC_ROLE_KEY` ("") → `null` (PUBLIC), aksi ad olduğu gibi. Girdi değişmez. */
export function userMappingRolePatch<T extends UserMappingDef>(d: T, key: string): T {
  return { ...d, role: key === PUBLIC_ROLE_KEY ? null : key };
}

/** Arka ucun sabit gerekçe metni (spec §14.1; `load.rs` `OPTIONS_UNREADABLE_REASON`). Arayüz metni değildir. */
const OPTIONS_UNREADABLE_REASON = "seçenekler okunamadı (yetki)";

/** Seçenekleri okunamayan eşleme (spec §14.1 gerekçesi; sabit metin `seçenekler okunamadı (yetki)` ile başlar). */
export function userMappingOptionsUnreadable(d: UserMappingDef): boolean {
  return d.unsupported.some((u) => u.startsWith(OPTIONS_UNREADABLE_REASON));
}
