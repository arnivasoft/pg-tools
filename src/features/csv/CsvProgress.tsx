// İlerleme görünümü (Plan 33b Karar 15; içe ve dışa aktarmada ortak). Aşama metni, bayt çubuğu (toplam varsa yüzde,
// yoksa belirsiz çubuk + işlenen bayt), işlenen kayıt, geçen süre ve "İptal et". Duyurular bu bileşende değil, diyaloğun
// kalıcı `role="status"`/`role="alert"` bölgelerindedir (`csv-live.ts`); burada çift duyuru olmasın diye rol verilmez.
import { Show, type JSX } from "solid-js";
import { tc } from "../../app/strings-csv";
import type { CsvPhase } from "../../ipc/bindings/CsvPhase";
import { Button } from "../../ui/Button";
import { formatBytes, formatElapsed } from "./csv-format-text";
import { stageText, type CsvMode } from "./csv-live";

export interface ProgressJob { phase: CsvPhase | null; bytes: number; totalBytes: number | null; records: number }

export function CsvProgress(props: {
  mode: CsvMode;
  job: ProgressJob;
  elapsedMs: number;
  cancelRequested: boolean;
  onCancel: () => void;
}): JSX.Element {
  const total = () => props.job.totalBytes;
  const percent = () => {
    const t = total();
    return t !== null && t > 0 ? Math.min(100, Math.floor((props.job.bytes / t) * 100)) : null;
  };
  return (
    <div class="flex flex-col gap-3">
      <div class="flex items-baseline gap-2 text-[13px]">
        <span class="font-semibold">{stageText(props.mode, props.job.phase)}</span>
        <Show when={percent() !== null}>
          <span class="tabular-nums text-muted">%{percent()}</span>
        </Show>
      </div>
      <Show
        when={total() !== null && total()! > 0}
        fallback={<progress class="w-full" aria-label={tc.progress.label} />}
      >
        <progress class="w-full" aria-label={tc.progress.label} max={total()!} value={Math.min(props.job.bytes, total()!)} />
      </Show>
      <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-[12px]">
        <dt class="text-muted">{tc.file.size}</dt>
        <dd class="tabular-nums">
          {total() !== null
            ? tc.progress.bytesOf(formatBytes(props.job.bytes), formatBytes(total()!))
            : tc.progress.bytesDone(formatBytes(props.job.bytes))}
        </dd>
        <dt class="text-muted">{tc.progress.records}</dt>
        <dd class="tabular-nums">{props.job.records.toLocaleString("tr-TR")}</dd>
        <dt class="text-muted">{tc.progress.elapsed}</dt>
        <dd class="tabular-nums">{formatElapsed(props.elapsedMs)}</dd>
      </dl>
      <div>
        <Button onClick={() => props.onCancel()} disabled={props.cancelRequested}>
          {props.cancelRequested ? tc.progress.cancelling : tc.progress.cancel}
        </Button>
      </div>
    </div>
  );
}
