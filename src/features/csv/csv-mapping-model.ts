// Eşleme modeli: Rust `mapping.rs`'in (crates/pgt-csv/src/mapping.rs) aynası (Plan 33b Karar 9).
import type { DataColumn } from "../../ipc/bindings/DataColumn";

export type MapColumn = Pick<DataColumn, "name" | "insertable" | "generated">;
export interface AutoMap { mapping: (string | null)[]; ambiguous: number[] }

/** insertable kolonlar, dizi (attnum) sırasıyla. */
export function targetColumns<C extends MapColumn>(cols: C[]): C[] {
  return cols.filter((c) => c.insertable);
}

/** Yalnız ASCII boşluk (JS trim() DEĞİL). */
export function asciiTrim(s: string): string {
  return s.replace(/^[ \t\n\f\r]+|[ \t\n\f\r]+$/g, "");
}

type Candidate = { kind: "none" } | { kind: "one"; name: string } | { kind: "ambiguous" };

function candidate(header: string, cols: MapColumn[]): Candidate {
  const trimmed = asciiTrim(header);
  const lower = trimmed.toLowerCase();
  const tiers: ((c: MapColumn) => boolean)[] = [
    (c) => c.name === header,
    (c) => c.name === trimmed,
    (c) => c.name.toLowerCase() === lower,
  ];
  for (const tier of tiers) {
    const hits = cols.filter(tier);
    if (hits.length === 0) continue;
    return hits.length === 1 ? { kind: "one", name: hits[0].name } : { kind: "ambiguous" };
  }
  return { kind: "none" };
}

export function autoMapByName(header: string[], cols: MapColumn[]): AutoMap {
  const targets = targetColumns(cols);
  const picks = header.map((h) => candidate(h, targets));
  const mapping: (string | null)[] = [];
  const ambiguous: number[] = [];
  picks.forEach((p, i) => {
    if (p.kind === "none") mapping.push(null);
    else if (p.kind === "ambiguous") {
      mapping.push(null);
      ambiguous.push(i);
    } else {
      const taken = picks.filter((x) => x.kind === "one" && x.name === p.name).length;
      if (taken > 1) {
        mapping.push(null);
        ambiguous.push(i);
      } else mapping.push(p.name);
    }
  });
  return { mapping, ambiguous };
}

export function mapByOrder(k: number, cols: MapColumn[]): AutoMap {
  const targets = targetColumns(cols);
  return { mapping: Array.from({ length: k }, (_, i) => targets[i]?.name ?? null), ambiguous: [] };
}

/** Aynı ada düşen her konum. */
export function duplicates(mapping: (string | null)[]): Set<number> {
  const count = new Map<string, number>();
  for (const m of mapping) if (m !== null) count.set(m, (count.get(m) ?? 0) + 1);
  const out = new Set<number>();
  mapping.forEach((m, i) => {
    if (m !== null && (count.get(m) ?? 0) > 1) out.add(i);
  });
  return out;
}

/** insertable ∧ eşlenmemiş kolonlar; warn = NOTE_NOT_NULL_UNMAPPED koşulu. */
export function unmappedColumns(cols: DataColumn[], mapping: (string | null)[]): { column: DataColumn; warn: "notNull" | null }[] {
  const mapped = new Set(mapping.filter((m): m is string => m !== null));
  return targetColumns(cols)
    .filter((c) => !mapped.has(c.name))
    .map((column) => ({
      column,
      warn: column.notNull && !column.hasDefault && column.identity === "none" && !column.generated ? ("notNull" as const) : null,
    }));
}

/** Başlık adı hatırlanan "atla" kümesindeyse null; başlık yoksa değişmez. */
export function remembered(mapping: (string | null)[], header: string[] | null, skipped: ReadonlySet<string>): (string | null)[] {
  if (header === null) return mapping;
  return mapping.map((m, i) => (i < header.length && skipped.has(header[i]) ? null : m));
}
