// İçe aktarma onay kapısı (Plan 33b Karar 10; spec §4.2, §5, §13.4). Saf: Solid içe aktarmaz.
// Arka uç onayları yeniden denetler; bu model yalnız düğmenin açık/kapalı durumunu ve gerekçesini üretir.
import { tc } from "../../app/strings-csv";
import type { CsvFormat } from "../../ipc/bindings/CsvFormat";
import type { CsvPlan } from "../../ipc/bindings/CsvPlan";
import type { FileStamp } from "../../ipc/bindings/FileStamp";

export interface GateInput {
  plan: CsvPlan | null;
  planBusy: boolean;
  truncate: boolean;
  production: boolean;
  serverName: string;
  locked: boolean;
  /** Hedefte INSERT yetkisi yok (`insertBlocked`; I1). */
  noInsert: boolean;
  /** Biçim hataları + seçenek (kilit süresi) hataları. */
  formIssues: number;
  /** Yinelenen eşleme konumları. */
  mappingIssues: number;
}
export interface GateChecks { insert: boolean; truncate: boolean; typedName: string }

export const EMPTY_CHECKS: GateChecks = { insert: false, truncate: false, typedName: "" };

export function needsName(i: GateInput): boolean {
  return i.truncate && i.production;
}

/** Yedekleme kuralıyla aynı: kırpılmış yazım birebir (büyük/küçük harf duyarlı); boş beklenen ad hiç eşleşmez. */
export function nameMatches(expected: string, typed: string): boolean {
  return expected !== "" && typed.trim() === expected;
}

/**
 * İlk eksik koşulun metni; başlatılabilirse `null`. Sıra Task 4 brief'indeki gibidir; `options` (biçim/kilit süresi
 * hatası) ve `noPlan` (plan yok, istenmiyor ya da hata verdi) ek koşullardır ve sırayı bozmadan araya girer. `noInsert`
 * (INSERT yetkisi yok; I1) her şeyden önce gelir: bu durumda plan istenmez ve başka koşul anlamlı değildir.
 */
export function gateReason(i: GateInput, c: GateChecks): string | null {
  const R = tc.gate.reason;
  if (i.noInsert) return R.noInsert;
  if (i.planBusy) return R.planBusy;
  if (i.plan !== null && i.plan.errors.length > 0) return R.planErrors;
  if (i.formIssues > 0) return R.options;
  if (i.mappingIssues > 0) return R.mapping;
  if (i.plan === null) return R.noPlan;
  if (!c.insert) return R.insert;
  if (i.truncate && !c.truncate) return R.truncate;
  if (needsName(i) && !nameMatches(i.serverName, c.typedName)) return R.name;
  if (i.locked) return R.locked;
  return null;
}

export function canStart(i: GateInput, c: GateChecks): boolean {
  return (
    !i.locked && !i.noInsert && i.plan !== null && !i.planBusy && i.plan.errors.length === 0 && i.formIssues === 0 && i.mappingIssues === 0 &&
    c.insert && (!i.truncate || c.truncate) && (!needsName(i) || nameMatches(i.serverName, c.typedName))
  );
}

export function startFlags(i: GateInput, c: GateChecks): { confirmed: boolean; confirmedProduction: boolean } {
  return {
    confirmed: c.insert && (!i.truncate || c.truncate),
    confirmedProduction: needsName(i) ? nameMatches(i.serverName, c.typedName) : false,
  };
}

/**
 * Onayların bağlı olduğu girdi; değişince onaylar `EMPTY_CHECKS`'e döner. Plan notları ve hataları anahtara girmez.
 * Dosya damgası (`preview.fileStamp`) da anahtardadır: `file_changed` sonrası yeniden önizleme onayları sıfırlar.
 */
export function gateKey(
  fmt: CsvFormat, mapping: (string | null)[], truncate: boolean, lockTimeoutMs: number, plan: CsvPlan | null, path: string | null,
  stamp: FileStamp | null,
): string {
  const f = [fmt.delimiter, fmt.quote, fmt.escape, fmt.header, fmt.nullString, fmt.encoding];
  return JSON.stringify([f, mapping, truncate, lockTimeoutMs, plan ? [plan.statements, plan.risk] : null, path,
    stamp ? [stamp.size, stamp.modifiedMs] : null]);
}

/** Sunucu alan hatasının görüneceği yer (Karar 11 "Adım geçişleri"). */
export type IssueSlot =
  | { kind: "format" }
  | { kind: "mappingAt"; index: number }
  | { kind: "mapping" }
  | { kind: "lockTimeout" }
  | { kind: "general" };

const FORMAT_FIELDS = new Set(["format.delimiter", "format.quote", "format.escape", "format.nullString", "format.encoding"]);

export function issueSlot(path: string): IssueSlot {
  if (FORMAT_FIELDS.has(path)) return { kind: "format" };
  if (path === "mapping") return { kind: "mapping" };
  if (path === "lockTimeoutMs") return { kind: "lockTimeout" };
  const m = /^mapping\[(\d+)\]$/.exec(path);
  if (m) return { kind: "mappingAt", index: Number(m[1]) };
  return { kind: "general" };
}
