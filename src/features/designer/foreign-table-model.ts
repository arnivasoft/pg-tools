// Foreign Table formunun saf modeli (Plan 40a Task 6; tembel parça; Solid içe aktarmaz): kolon ekle/güncelle/sil, silinen
// yüklü kolonların listesi ve özgün konumuna geri alınması (Karar 14), `attnum` ile satır bulma (Karar 15), satır notları
// ve server seçicisinin seçenekleri. SQL üretmez; tip/default/collation metinleri olduğu gibi taşınır. `attnum` ve
// `original` formda yazılmaz (yeni kolonda `null`; güncelleme yaması bu iki alanı tip düzeyinde ve çalışma anında korur).
// Kolon sırası değiştirilemez: yeni kolonlar yalnız sona eklenir (arka uç yüklü kolonların yeniden sıralanmasını reddeder).
import type { ForeignColumnDef } from "../../ipc/bindings/ForeignColumnDef";
import type { ForeignTableDef } from "../../ipc/bindings/ForeignTableDef";
import type { LookupItem } from "../../ipc/bindings/LookupItem";

export function newForeignColumn(): ForeignColumnDef {
  return { attnum: null, name: "", typeName: "", notNull: false, default: null, collation: null, options: [], original: null };
}

/** Yeni kolon yalnız sona (Karar 14). Girdi değişmez. */
export function addForeignColumn<T extends ForeignTableDef>(d: T): T {
  return { ...d, columns: [...d.columns, newForeignColumn()] };
}

/** Satır yaması; `attnum` ve `original` yamada olsa bile (tip dışı çağrı) korunur. Geçersiz indeks → aynı nesne. */
export function updateForeignColumn<T extends ForeignTableDef>(
  d: T,
  i: number,
  patch: Partial<Omit<ForeignColumnDef, "attnum" | "original">>,
): T {
  const c = d.columns[i];
  if (!c) return d;
  const columns = [...d.columns];
  columns[i] = { ...c, ...patch, attnum: c.attnum, original: c.original };
  return { ...d, columns };
}

export function removeForeignColumn<T extends ForeignTableDef>(d: T, i: number): T {
  if (i < 0 || i >= d.columns.length) return d;
  return { ...d, columns: d.columns.filter((_, k) => k !== i) };
}

/** Yüklü olup taslakta `attnum`'u kalmayan kolonlar (attnum sırasıyla). Ad değişen yüklü kolon kaldırılmış sayılmaz. */
export function removedForeignColumns(original: ForeignTableDef | null, d: ForeignTableDef): ForeignColumnDef[] {
  if (!original) return [];
  const live = new Set(d.columns.map((c) => c.attnum).filter((a): a is number => a !== null));
  return original.columns
    .filter((o): o is ForeignColumnDef & { attnum: number } => o.attnum !== null && !live.has(o.attnum))
    .sort((a, b) => a.attnum - b.attnum);
}

/**
 * Karar 14: yüklü kolonu özgün haliyle (kopya) kalan yüklü kolonlar arasında attnum sırasındaki yerine koyar — ilk yeni
 * kolondan ya da kendisinden büyük attnum'lu ilk yüklü kolondan önce. Zaten varsa ya da özgünde yoksa no-op (aynı nesne).
 */
export function restoreForeignColumn<T extends ForeignTableDef>(d: T, original: ForeignTableDef, attnum: number): T {
  if (d.columns.some((c) => c.attnum === attnum)) return d;
  const src = original.columns.find((c) => c.attnum === attnum);
  if (!src) return d;
  let at = d.columns.findIndex((c) => c.attnum === null || c.attnum > attnum);
  if (at < 0) at = d.columns.length;
  const columns = [...d.columns];
  columns.splice(at, 0, structuredClone(src));
  return { ...d, columns };
}

/** Karar 15: `attnum` → satır indeksi; yoksa -1 (yeni kolonlar `null` olduğundan eşleşmez). */
export function foreignColumnIndexByAttnum(d: ForeignTableDef, attnum: number): number {
  return d.columns.findIndex((c) => c.attnum === attnum);
}

/** Satır notları (yalnız yüklü kolon; create → hepsi boş). */
export type ForeignColumnNote = "typeChanged";

/** Satır `i` yüklü ve özgündeki aynı attnum'lu kolonun `typeName` ya da `collation`'ı farklıysa `["typeChanged"]`. */
export function foreignColumnNotes(original: ForeignTableDef | null, d: ForeignTableDef): ForeignColumnNote[][] {
  return d.columns.map((c) => {
    if (!original || c.attnum === null) return [];
    const o = original.columns.find((k) => k.attnum === c.attnum);
    return o && (o.typeName !== c.typeName || o.collation !== c.collation) ? ["typeChanged"] : [];
  });
}

/** Özgündeki aynı attnum'lu kolon (yeni kolonda ya da create'te `null`). */
export function originalForeignColumn(original: ForeignTableDef | null, c: ForeignColumnDef): ForeignColumnDef | null {
  if (!original || c.attnum === null) return null;
  return original.columns.find((k) => k.attnum === c.attnum) ?? null;
}

/**
 * `foreign_servers` lookup'ı (`value` = ad, `detail` = FDW adı) → `{ value: ad, label: "ad (FDW)" }` lookup sırasıyla
 * (yinelenen ad bir kez); listede olmayan boş olmayan mevcut server başa eklenir (yüklü değer kaybolmaz).
 */
export function foreignServerChoices(items: readonly LookupItem[], current: string): Array<{ value: string; label: string }> {
  const out: Array<{ value: string; label: string }> = [];
  const seen = new Set<string>();
  for (const it of items) {
    if (seen.has(it.value)) continue;
    seen.add(it.value);
    out.push({ value: it.value, label: it.detail ? `${it.value} (${it.detail})` : it.value });
  }
  if (current !== "" && !seen.has(current)) out.unshift({ value: current, label: current });
  return out;
}
