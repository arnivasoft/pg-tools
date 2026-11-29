// Tablo başına oturum hafızası (Plan 33b Karar 13): yalnız uygulama oturumu, `localStorage` yok.
// Anahtar `${serverId}/${databaseOid}/${oid}`. Yalnız `success` sonrası yazılır; yol, önizleme, eşleme ve özet hatırlanmaz.
import type { FormatForm } from "./csv-format-model";

export interface ImportMemory { form: FormatForm; skipped: ReadonlySet<string> }
export interface ExportMemory { form: FormatForm; bom: boolean }

const imports = new Map<string, ImportMemory>();
const exports_ = new Map<string, ExportMemory>();

export const memoryKey = (serverId: string, databaseOid: number, oid: number) => `${serverId}/${databaseOid}/${oid}`;

export function importMemory(key: string): ImportMemory | undefined {
  const m = imports.get(key);
  return m && { form: { ...m.form }, skipped: new Set(m.skipped) };
}
export function rememberImport(key: string, m: ImportMemory): void {
  imports.set(key, { form: { ...m.form }, skipped: new Set(m.skipped) });
}
export function exportMemory(key: string): ExportMemory | undefined {
  const m = exports_.get(key);
  return m && { form: { ...m.form }, bom: m.bom };
}
export function rememberExport(key: string, m: ExportMemory): void {
  exports_.set(key, { form: { ...m.form }, bom: m.bom });
}

/** Yalnız testler için. */
export function __resetCsvMemory(): void {
  imports.clear();
  exports_.clear();
}
