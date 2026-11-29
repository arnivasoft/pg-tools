// Sonuç görünümü (Plan 33b Karar 11 "Sonuç görünümü"; spec §13.5). Saf: Solid içe aktarmaz.
// PG `message`/`detail`/`hint` olduğu gibi gösterilir (değer içerebilir; yalnız diyalogda — Karar 18).
// Hatalı kaydın ham metni `visibleControls`'tan geçer; `raw === ""` (yeniden tarama iptali) hata değil, "metin alınamadı".
import { tc } from "../../app/strings-csv";
import type { CsvPreview } from "../../ipc/bindings/CsvPreview";
import type { CsvSummary } from "../../ipc/bindings/CsvSummary";
import { formatBytes, formatElapsed } from "./csv-format-text";
import { visibleControls } from "./csv-visible";

export type ResultTone = "success" | "error" | "info";
export interface ResultFailed { location: string; raw: string | null; rawTruncated: boolean; inPreview: boolean }
export interface ResultView { tone: ResultTone; title: string; lines: string[]; failed: ResultFailed | null }

/** Boş/yinelenen satırları atar (ör. `summary.hint === error.hint`). */
function distinct(xs: (string | null | undefined)[]): string[] {
  const out: string[] = [];
  for (const x of xs) if (x && !out.includes(x)) out.push(x);
  return out;
}

function failedOf(s: CsvSummary, preview: CsvPreview | null): ResultFailed | null {
  const f = s.failedRecord;
  if (!f) return null;
  return {
    location: tc.result.failedRecord(f.record, f.line) + (f.column !== null ? tc.result.failedColumn(visibleControls(f.column)) : ""),
    raw: f.raw === "" ? null : visibleControls(f.raw),
    rawTruncated: f.rawTruncated,
    inPreview: preview?.rows.some((r) => r.record === f.record) ?? false,
  };
}

export function importResultView(s: CsvSummary, preview: CsvPreview | null): ResultView {
  switch (s.outcome) {
    case "success": {
      const lines: string[] = [];
      if (s.truncated) lines.push(tc.result.truncated);
      lines.push(...s.notes);
      const empty = preview?.emptyLinesSkipped ?? 0;
      if (empty > 0) lines.push(tc.preview.emptyLines(empty));
      return { tone: "success", title: tc.result.imported(s.rows ?? s.records, formatElapsed(s.elapsedMs)), lines, failed: null };
    }
    case "cancelled":
      return { tone: "info", title: tc.result.cancelled, lines: [], failed: null };
    case "unknown":
      return { tone: "error", title: s.error?.message || tc.result.unknown, lines: [tc.result.unknownHint], failed: null };
    case "failed":
      return {
        tone: "error",
        title: s.error?.message || tc.result.failed,
        lines: distinct([s.error?.detail, s.error?.hint, s.hint]),
        failed: failedOf(s, preview),
      };
  }
}

/**
 * Dışa aktarma sonucu (Karar 16). Geç iptal: arka uç içe aktarmanın `NOTE_LATE_CANCEL` metnini taşır; dışa aktarmada
 * "dosya yazıldı" metniyle değiştirilir (spec §13.5). `failed` iletileri (`EXPORT_WRITE_MSG`, `EXPORT_TARGET_BUSY_MSG`, PG)
 * olduğu gibi; `unknown` dışa aktarmada beklenmez, hata olarak gösterilir.
 */
export function exportResultView(s: CsvSummary): ResultView {
  switch (s.outcome) {
    case "success":
      return {
        tone: "success",
        title: tc.export.written(s.rows ?? s.records, formatBytes(s.bytes), formatElapsed(s.elapsedMs)),
        lines: s.notes.map((n) => (n === tc.export.lateCancelNote ? tc.export.lateCancel : n)),
        failed: null,
      };
    case "cancelled":
      return { tone: "info", title: tc.export.cancelled, lines: [], failed: null };
    case "failed":
    case "unknown":
      return {
        tone: "error",
        title: s.error?.message || tc.export.failed,
        lines: distinct([s.error?.detail, s.error?.hint, s.hint]),
        failed: null,
      };
  }
}
