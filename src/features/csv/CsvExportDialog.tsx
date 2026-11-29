// CSV dışa aktarma diyaloğu (Plan 33b Karar 16): biçim (ortak `CsvFormatFields`, "Başlık satırı yaz"), BOM (yalnız UTF8'de
// etkin; başka kodlamada kapalı ve işaretsiz gösterilir, form değeri korunur), kolon seçimi, kaydet diyaloğu, ilerleme,
// iptal, kapatma sorusu ve sonuç ("Klasörü göster"). Kobalte Esc/× (`onOpenChange(false)`) → `requestClose()`.
// Kalıcı `role="status"`/`role="alert"` bölgeleri (`csv-live.ts`) her zaman bağlıdır; kutular çift duyuru olmasın diye rol taşımaz.
import { For, Index, Match, Show, Switch, type JSX } from "solid-js";
import { tc } from "../../app/strings-csv";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { CsvFormatFields } from "./CsvFormatFields";
import { CsvProgress } from "./CsvProgress";
import { effectiveBom, type ExportController, type ExportState } from "./csv-export-controller";
import { issueSlot } from "./csv-gate-model";
import { liveTexts, stageText } from "./csv-live";
import { exportResultView, type ResultView } from "./csv-result-model";

const ID = "csv-export";

function titleOf(s: ExportState | null): string {
  const src = s?.target?.source;
  return src ? tc.title.exportOf(`${src.schema}.${src.name}`) : tc.title.export;
}

export function CsvExportDialog(props: { ctl: ExportController }): JSX.Element {
  const s = () => props.ctl.state();
  const ready = () => s()?.phase === "ready";
  const gate = () => props.ctl.gate();
  const result = (): ResultView | null => {
    const st = s();
    return st?.phase === "done" && st.summary ? exportResultView(st.summary) : null;
  };
  const live = () => {
    const st = s();
    return liveTexts({
      phase: st?.phase === "running" && st.job ? stageText("export", st.job.phase) : "",
      closeAsk: st?.closeAsk ?? false,
      closing: st?.closing ?? false,
      cancelRequested: st?.phase === "running" && st.cancelRequested,
      result: result(),
      startError: st?.phase === "ready" ? st.startError : null,
      loadError: st?.phase === "loadError" ? st.loadError : null,
      mode: "export",
    });
  };

  const footer = (
    <>
      <Show when={ready() && gate().reason}>
        {(r) => <span class="mr-auto text-[12px] text-muted">{r()}</span>}
      </Show>
      <Show when={ready()}>
        <Button variant="primary" disabled={!gate().can} title={gate().reason ?? undefined} onClick={() => void props.ctl.start()}>
          {tc.gate.startExport}
        </Button>
      </Show>
      <Show when={props.ctl.canReveal()}>
        <Button variant="primary" onClick={() => void props.ctl.reveal()}>{tc.export.reveal}</Button>
      </Show>
      <Show when={s()?.phase === "done"}>
        <Button onClick={() => props.ctl.backToSettings()}>{tc.result.backToSettings}</Button>
      </Show>
      <Button onClick={() => props.ctl.requestClose()}>{tc.close}</Button>
    </>
  );

  return (
    <Dialog
      open={s() !== null}
      onOpenChange={(o) => o || props.ctl.requestClose()}
      title={titleOf(s())}
      width="min(820px, 95vw)"
      footer={footer}
    >
      <div class="sr-only" role="status">{live().status}</div>
      <div class="sr-only" role="alert">{live().alert}</div>
      <Show when={s()}>
        {(st) => (
          <Switch>
            <Match when={st().phase === "loading"}>
              <p class="text-[13px] text-muted">{tc.preparing}</p>
            </Match>
            <Match when={st().phase === "loadError"}>
              <p class="rounded border border-danger px-3 py-2 text-[13px] text-danger">{st().loadError}</p>
            </Match>
            <Match when={st().phase === "running" && st().job}>
              {(job) => (
                <div class="flex flex-col gap-4">
                  <CsvProgress
                    mode="export"
                    job={job()}
                    elapsedMs={st().elapsedMs}
                    cancelRequested={st().cancelRequested}
                    onCancel={() => props.ctl.cancel()}
                  />
                  <Show when={st().closeAsk}>
                    <div class="flex flex-wrap items-center gap-3 rounded border border-danger px-3 py-2 text-[13px]">
                      <span class="flex-1">{tc.progress.closeAskExport}</span>
                      <Button variant="primary" onClick={() => props.ctl.answerClose(true)}>{tc.progress.yes}</Button>
                      <Button onClick={() => props.ctl.answerClose(false)}>{tc.progress.no}</Button>
                    </div>
                  </Show>
                </div>
              )}
            </Match>
            <Match when={st().phase === "done" && result()}>
              {(v) => <ResultBox view={v()} />}
            </Match>
            <Match when={st().phase === "ready"}>
              <Settings st={st()} ctl={props.ctl} />
            </Match>
          </Switch>
        )}
      </Show>
    </Dialog>
  );
}

function ResultBox(props: { view: ResultView }): JSX.Element {
  const v = () => props.view;
  return (
    <div
      class="flex flex-col gap-1 rounded border px-3 py-2 text-[13px]"
      classList={{ "border-danger": v().tone === "error", "border-border": v().tone !== "error" }}
    >
      <p class="font-semibold" classList={{ "text-danger": v().tone === "error", "text-muted": v().tone === "info" }}>{v().title}</p>
      <For each={v().lines}>{(l) => <p class="whitespace-pre-wrap">{l}</p>}</For>
    </div>
  );
}

function Settings(props: { st: ExportState; ctl: ExportController }): JSX.Element {
  const st = () => props.st;
  const issues = () => [...st().formIssues, ...st().serverIssues];
  const general = () => st().serverIssues.filter((i) => issueSlot(i.path).kind !== "format");
  const utf8 = () => st().form.encoding === "UTF8";
  const noneChecked = () => !st().columns.some((c) => c.checked);
  const colErrId = `${ID}-cols-err`;

  return (
    <div class="flex flex-col gap-4">
      <Show when={st().notice === "table"}>
        <div class="flex items-center gap-3 rounded border border-border bg-panel px-3 py-2 text-[13px] text-warn-text">
          <span class="flex-1">{tc.export.tableChanged}</span>
          <Button variant="ghost" onClick={() => props.ctl.dismissNotice()}>{tc.result.ok}</Button>
        </div>
      </Show>
      <Show when={st().startError}>
        {(e) => <p class="rounded border border-danger px-3 py-2 text-[13px] text-danger">{e()}</p>}
      </Show>
      <Show when={general().length > 0}>
        <ul class="flex flex-col gap-0.5 rounded border border-danger px-3 py-2 text-[13px] text-danger">
          <For each={general()}>{(i) => <li>{i.message}</li>}</For>
        </ul>
      </Show>

      <CsvFormatFields form={st().form} issues={issues()} onChange={(p) => props.ctl.setForm(p)} mode="export" idPrefix={ID} />
      <div class="flex flex-col gap-1">
        <label class="flex items-center gap-1.5 text-[13px]" classList={{ "text-muted": !utf8() }}>
          <input
            type="checkbox"
            checked={effectiveBom(st())}
            disabled={!utf8()}
            onChange={(e) => props.ctl.setBom(e.currentTarget.checked)}
          />
          {tc.format.bom}
        </label>
        <span class="text-xs text-muted">{tc.format.lf}</span>
      </div>

      <section class="flex flex-col gap-2" aria-labelledby={`${ID}-cols`}>
        <div class="flex flex-wrap items-center gap-2">
          <h3 id={`${ID}-cols`} class="mr-auto text-[13px] font-semibold">{tc.export.columns}</h3>
          <Button onClick={() => props.ctl.setAllColumns(true)}>{tc.export.all}</Button>
          <Button onClick={() => props.ctl.setAllColumns(false)}>{tc.export.none}</Button>
        </div>
        <ul
          class="grid max-h-[240px] grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-x-4 gap-y-1 overflow-auto rounded border border-border px-3 py-2"
          aria-describedby={noneChecked() ? colErrId : undefined}
        >
          {/* `Index` (konuma göre): `toggleColumn` kolon nesnesini yeniler; `For` öğeyi yeniden kurup odağı düşürürdü (I3). */}
          <Index each={st().columns}>
            {(c) => (
              <li>
                <label class="flex items-center gap-1.5 text-[13px]">
                  <input type="checkbox" checked={c().checked} onChange={() => props.ctl.toggleColumn(c().name)} />
                  <span class="truncate font-mono" title={tc.export.columnLabel(c().name, c().typeDisplay)}>
                    {tc.export.columnLabel(c().name, c().typeDisplay)}
                  </span>
                </label>
              </li>
            )}
          </Index>
        </ul>
        <Show when={noneChecked()}>
          <p id={colErrId} class="text-[12px] text-danger">{tc.export.atLeastOne}</p>
        </Show>
      </section>
    </div>
  );
}
