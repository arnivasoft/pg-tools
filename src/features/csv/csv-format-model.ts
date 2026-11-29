// Biçim modeli: Rust `validate_format`'ın (crates/pgt-csv/src/validate.rs) aynası (Plan 33b Karar 8).
// "Bayt" = tek ASCII karakter (UTF-16 kod birimi < 0x80).
import { tc } from "../../app/strings-csv";
import type { CsvEncoding } from "../../ipc/bindings/CsvEncoding";
import type { CsvFormat } from "../../ipc/bindings/CsvFormat";
import type { CsvSuggestion } from "../../ipc/bindings/CsvSuggestion";

export type DelimiterChoice = "," | ";" | "\t" | "|" | "other";
export interface FormatForm {
  delimiter: DelimiterChoice;
  delimiterOther: string;
  quote: string;
  escapeSameAsQuote: boolean;
  escape: string;
  header: boolean;
  nullString: string;
  encoding: CsvEncoding;
}
export interface FieldIssue { path: string; message: string }

export const ENCODINGS: CsvEncoding[] = ["UTF8", "LATIN1", "LATIN5", "LATIN9", "WIN1250", "WIN1251", "WIN1252", "WIN1254"];

export const DEFAULT_FORM: FormatForm = {
  delimiter: ",", delimiterOther: "", quote: "\"", escapeSameAsQuote: true, escape: "\"", header: true, nullString: "", encoding: "UTF8",
};

export function toFormat(f: FormatForm): CsvFormat {
  return {
    delimiter: f.delimiter === "other" ? f.delimiterOther : f.delimiter,
    quote: f.quote,
    escape: f.escapeSameAsQuote ? f.quote : f.escape,
    header: f.header,
    nullString: f.nullString,
    encoding: f.encoding,
  };
}

export function applySuggestion(f: FormatForm, s: CsvSuggestion): FormatForm {
  const d = s.delimiter;
  const next: FormatForm = { ...f, encoding: s.encoding };
  if (d === "," || d === ";" || d === "\t" || d === "|") next.delimiter = d;
  return next;
}

/** Tek ASCII karakter ve `ok`'tan geçiyorsa kod değeri, değilse null. */
function single(s: string, ok: (c: number) => boolean): number | null {
  if (s.length !== 1) return null;
  const c = s.charCodeAt(0);
  return c < 0x80 && ok(c) ? c : null;
}
const delimiterOk = (c: number) => c === 0x09 || (c >= 0x20 && c <= 0x7e);
const printableNoSpace = (c: number) => c >= 0x21 && c <= 0x7e;

export function validateFormat(f: CsvFormat): FieldIssue[] {
  const out: FieldIssue[] = [];
  const e = tc.errors;
  const d = single(f.delimiter, delimiterOk);
  if (d === null) out.push({ path: "format.delimiter", message: e.DELIMITER_MSG });
  else if (d === 0x5c || d === 0x2e) out.push({ path: "format.delimiter", message: e.DELIMITER_END_MARKER_MSG });
  const q = single(f.quote, printableNoSpace);
  if (q === null) out.push({ path: "format.quote", message: e.QUOTE_MSG });
  else if (q === d) out.push({ path: "format.quote", message: e.QUOTE_IS_DELIMITER_MSG });
  if (single(f.escape, printableNoSpace) === null) out.push({ path: "format.escape", message: e.ESCAPE_MSG });
  const n = f.nullString;
  let printable = n.length <= 64;
  for (let i = 0; printable && i < n.length; i++) {
    const c = n.charCodeAt(i);
    if (c < 0x20 || c > 0x7e) printable = false;
  }
  if (!printable) out.push({ path: "format.nullString", message: e.NULL_CHARS_MSG });
  else if ((d !== null && n.includes(String.fromCharCode(d))) || (q !== null && n.includes(String.fromCharCode(q)))) {
    out.push({ path: "format.nullString", message: e.NULL_CONTAINS_MSG });
  } else if (n === "\\.") out.push({ path: "format.nullString", message: e.NULL_END_MARKER_MSG });
  return out;
}

export function validateExport(fmt: CsvFormat, bom: boolean): FieldIssue[] {
  const out = validateFormat(fmt);
  if (bom && fmt.encoding !== "UTF8") out.push({ path: "format.encoding", message: tc.errors.BOM_ENCODING_MSG });
  return out;
}
