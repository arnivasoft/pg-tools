// Publication formunun saf modeli (Plan 40b Task 4; tembel parça; Solid ve metin içe aktarmaz — yalnız PublicationForm ve
// testler içe aktarır, spec §16.1 rolldown kuralı): daraltıcı ve yama, FOR ALL TABLES yaması (Karar 5), tablo satırı ekle /
// güncelle / sil / geri al (satır kimliği `(schema, name)`; şema/ad düzenlenmez — Karar 6), kolon listesi ve seçici
// seçenekleri, TABLES IN SCHEMA şema kümesi (Karar 7), publish_generated_columns select anahtarı (Karar 8), satır uyarıları
// ve alter notları (Karar 9). SQL üretmez; WHERE metni olduğu gibi taşınır (boş → null formda `normalizeEmpty` ile).
// Karşılaştırma arka uçla aynı anlamdadır (spec §15.1/§15.3): tablolar anahtara göre küme, kolon listesi küme (`null` ≠
// `[]`), süzgeç birebir metin, şemalar küme.
import type { LookupItem } from "../../ipc/bindings/LookupItem";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { PublicationDef } from "../../ipc/bindings/PublicationDef";
import type { PublicationTable } from "../../ipc/bindings/PublicationTable";
import type { PublishGeneratedColumns } from "../../ipc/bindings/PublishGeneratedColumns";

export function asPublication(d: ObjectDef | null): (PublicationDef & { kind: "publication" }) | null {
  return d && d.kind === "publication" ? d : null;
}

/** Taslağa alan yaması (yeni nesne; `kind` korunur). Tür uyuşmazlığında aynı nesne (Plan 35 kalıbı). */
export function publicationPatch(d: ObjectDef, patch: Partial<PublicationDef>): ObjectDef {
  return d.kind === "publication" ? { ...d, ...patch, kind: "publication" } : d;
}

/**
 * Karar 5: açılınca tablo ve şema listeleri boşaltılır (arka uç birlikteliği alan hatası sayar; create'te yüklü veri
 * yoktur); kapanınca listelere dokunulmaz.
 */
export function publicationAllTablesPatch(on: boolean): Partial<PublicationDef> {
  return on ? { allTables: true, tables: [], schemas: [] } : { allTables: false };
}

/** Tablo anahtarı `JSON.stringify([schema, name])` (nokta içeren adlar çakışmaz). */
export function publicationTableKey(t: { schema: string; name: string }): string {
  return JSON.stringify([t.schema, t.name]);
}

/** Karar 6: sona `{ schema, name, columns: null, where: null }`; boş ad ya da aynı anahtar → aynı tanım. Girdi değişmez. */
export function addPublicationTable<T extends PublicationDef>(d: T, schema: string, name: string): T {
  if (name === "" || schema === "") return d;
  const key = publicationTableKey({ schema, name });
  if (d.tables.some((t) => publicationTableKey(t) === key)) return d;
  return { ...d, tables: [...d.tables, { schema, name, columns: null, where: null }] };
}

export function removePublicationTable<T extends PublicationDef>(d: T, i: number): T {
  if (i < 0 || i >= d.tables.length) return d;
  return { ...d, tables: d.tables.filter((_, k) => k !== i) };
}

/** Yalnız `columns` / `where`; şema ve ad yamada olsa bile (tip dışı çağrı) korunur; indeks dışı → aynı tanım. */
export function updatePublicationTable<T extends PublicationDef>(
  d: T,
  i: number,
  patch: Partial<Pick<PublicationTable, "columns" | "where">>,
): T {
  const t = d.tables[i];
  if (!t) return d;
  const tables = [...d.tables];
  tables[i] = { ...t, ...patch, schema: t.schema, name: t.name };
  return { ...d, tables };
}

/** Yüklü olup taslakta anahtarı kalmayan tablolar (özgün sırayla). Kolon/süzgeci değişen tablo silinmiş sayılmaz. */
export function removedPublicationTables(original: PublicationDef | null, d: PublicationDef): PublicationTable[] {
  if (!original) return [];
  const live = new Set(d.tables.map(publicationTableKey));
  return original.tables.filter((t) => !live.has(publicationTableKey(t)));
}

/** Yüklü tabloyu özgün değerleriyle (kopya) sona geri ekler (sıra fark sayılmaz — küme); zaten varsa ya da özgünde yoksa no-op. */
export function restorePublicationTable<T extends PublicationDef>(d: T, original: PublicationDef, key: string): T {
  if (d.tables.some((t) => publicationTableKey(t) === key)) return d;
  const src = original.tables.find((t) => publicationTableKey(t) === key);
  if (!src) return d;
  return { ...d, tables: [...d.tables, structuredClone(src)] };
}

/** Kolon listesi aç (→ mevcut ya da `[]`) / kapa (→ `null` = tüm kolonlar). */
export function setColumnList(t: PublicationTable, on: boolean): PublicationTable {
  if (on) return t.columns !== null ? t : { ...t, columns: [] };
  return t.columns === null ? t : { ...t, columns: null };
}

/** `columns === null` iken no-op; on → yoksa sona; off → çıkar. */
export function togglePublicationColumn(t: PublicationTable, column: string, on: boolean): PublicationTable {
  if (t.columns === null) return t;
  const has = t.columns.includes(column);
  if (on) return has ? t : { ...t, columns: [...t.columns, column] };
  return has ? { ...t, columns: t.columns.filter((c) => c !== column) } : t;
}

/** Lookup sırası + lookup'ta olmayan mevcut kolonlar sonda (yüklü değer kaybolmaz; yinelenmez). */
export function publicationColumnChoices(lookup: readonly LookupItem[], current: readonly string[] | null): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const it of lookup) {
    if (seen.has(it.value)) continue;
    seen.add(it.value);
    out.push(it.value);
  }
  for (const c of current ?? []) {
    if (seen.has(c)) continue;
    seen.add(c);
    out.push(c);
  }
  return out;
}

/** Seçici: şemanın tabloları (lookup sırası; `detail` = şema, başka şemanın öğesi atlanır), zaten ekli olanlar `taken`. */
export function publicationTableChoices(
  lookup: readonly LookupItem[],
  d: PublicationDef,
  schema: string,
): Array<{ name: string; taken: boolean }> {
  const taken = new Set(d.tables.map(publicationTableKey));
  const out: Array<{ name: string; taken: boolean }> = [];
  const seen = new Set<string>();
  for (const it of lookup) {
    if ((it.detail !== null && it.detail !== schema) || seen.has(it.value)) continue;
    seen.add(it.value);
    out.push({ name: it.value, taken: taken.has(publicationTableKey({ schema, name: it.value })) });
  }
  return out;
}

/** Karar 7: boş ya da yinelenen şema → aynı tanım. */
export function addPublicationSchema<T extends PublicationDef>(d: T, schema: string): T {
  if (schema === "" || d.schemas.includes(schema)) return d;
  return { ...d, schemas: [...d.schemas, schema] };
}

export function removePublicationSchema<T extends PublicationDef>(d: T, schema: string): T {
  if (!d.schemas.includes(schema)) return d;
  return { ...d, schemas: d.schemas.filter((s) => s !== schema) };
}

/** Karar 8: select anahtarı; `null` ↔ "" ("Varsayılan"). */
export function generatedColumnsKey(v: PublishGeneratedColumns | null): "" | PublishGeneratedColumns {
  return v ?? "";
}

/** Bilinmeyen anahtar → `null`. */
export function generatedColumnsFromKey(k: string): PublishGeneratedColumns | null {
  return k === "none" || k === "stored" ? k : null;
}

/** Karar 7: satır başına engellemeyen uyarı (arka uç `tables[i].columns` alan hatası döner). */
export type PublicationTableWarning = "columnsWithSchemas" | "emptyColumnList";

/** `columns !== null` + herhangi bir şema → `columnsWithSchemas` (öncelikli); boş kolon listesi → `emptyColumnList`. */
export function publicationTableWarnings(d: PublicationDef): Array<PublicationTableWarning | null> {
  return d.tables.map((t) => {
    if (t.columns === null) return null;
    if (d.schemas.length > 0) return "columnsWithSchemas";
    return t.columns.length === 0 ? "emptyColumnList" : null;
  });
}

/** Karar 9 (alter; create → []): yalnız gerçekten olan durumlar, sabit sırayla. */
export type PublicationNote = "tablesRemoved" | "schemasRemoved" | "publishNarrowed" | "tableRebuilt" | "viaRootChanged";

/** Kolon listesi küme olarak eşit mi (`null` yalnız `null`'a eşittir; `[]` ≠ `null`). */
function sameColumns(a: readonly string[] | null, b: readonly string[] | null): boolean {
  if (a === null || b === null) return a === b;
  const sa = new Set(a);
  const sb = new Set(b);
  return sa.size === sb.size && [...sa].every((c) => sb.has(c));
}

/** Kolon kümesi ya da süzgeci (birebir metin) değişen ortak tabloların anahtarları (taslak sırasıyla; satır notu). */
export function rebuiltPublicationTables(original: PublicationDef | null, d: PublicationDef): string[] {
  if (!original) return [];
  const before = new Map(original.tables.map((t) => [publicationTableKey(t), t] as const));
  const out: string[] = [];
  for (const t of d.tables) {
    const key = publicationTableKey(t);
    const o = before.get(key);
    if (o && (!sameColumns(o.columns, t.columns) || o.where !== t.where)) out.push(key);
  }
  return out;
}

export function publicationNotes(original: PublicationDef | null, d: PublicationDef): PublicationNote[] {
  if (!original) return [];
  const out: PublicationNote[] = [];
  if (removedPublicationTables(original, d).length > 0) out.push("tablesRemoved");
  if (original.schemas.some((s) => !d.schemas.includes(s))) out.push("schemasRemoved");
  const ops = ["insert", "update", "delete", "truncate"] as const;
  if (ops.some((op) => original.publish[op] && !d.publish[op])) out.push("publishNarrowed");
  if (rebuiltPublicationTables(original, d).length > 0) out.push("tableRebuilt");
  if (original.viaPartitionRoot !== d.viaPartitionRoot) out.push("viaRootChanged");
  return out;
}

/** Karar 5 bilgi notu: create → `allTables || schemas > 0`; alter → özgünde olmayan şema eklendi. */
export function publicationNeedsSuperuser(original: PublicationDef | null, d: PublicationDef): boolean {
  if (!original) return d.allTables || d.schemas.length > 0;
  return d.schemas.some((s) => !original.schemas.includes(s));
}
