// Ekran okuyucu bölgeleri (Plan 33b Karar 15): kalıcı `role="status"` aşama ve başarı/iptal sonucunu, `role="alert"`
// hata ve kapatma sorusunu duyurur. Saf; yedekleme `job-live` kalıbı (kopyalanmaz). Gizlilik: yalnız diyalogda gösterilir.
import { tc } from "../../app/strings-csv";
import type { CsvPhase } from "../../ipc/bindings/CsvPhase";
import type { ResultView } from "./csv-result-model";

export type CsvMode = "import" | "export";

/** İlerleme aşamasının metni (`null`: `started` öncesi ya da ilk `phase` olayı gelmedi). */
export function stageText(mode: CsvMode, phase: CsvPhase | null): string {
  switch (phase) {
    case null:
      return tc.progress.starting;
    case "truncate":
      return tc.progress.truncate;
    case "copy":
      return mode === "import" ? tc.progress.copyImport : tc.progress.copyExport;
    case "commit":
      return tc.progress.commit;
  }
}

/**
 * `phase`: iş sürerken aşama metni (`stageText`), aksi `""`. `mode` yalnız kapatma sorusunun metnini seçer (varsayılan içe aktarma).
 * `cancelRequested`: "İptal et"e basıldı (iş sürerken); sonuç gelene dek status "İptal ediliyor…" duyurur.
 */
export function liveTexts(i: {
  phase: string;
  closeAsk: boolean;
  closing: boolean;
  cancelRequested?: boolean;
  result: ResultView | null;
  startError: string | null;
  loadError: string | null;
  mode?: CsvMode;
}): { status: string; alert: string } {
  let status = i.phase;
  if (i.closing) status = tc.progress.cancelling;
  else if (i.result) status = i.result.tone === "error" ? "" : i.result.title;
  else if (i.cancelRequested) status = tc.progress.cancelling;

  let alert = "";
  if (i.closeAsk) alert = i.mode === "export" ? tc.progress.closeAskExport : tc.progress.closeAsk;
  else if (i.result?.tone === "error") alert = i.result.title;
  else if (i.startError) alert = i.startError;
  else if (i.loadError) alert = i.loadError;
  return { status, alert };
}
