// CSV içe aktarma diyaloğu (Plan 33b Karar 11–12): 1. adım dosya, 2. adım biçim ve önizleme. 3. adım (eşleme ve çalıştırma)
// Task 4'te dolar. Kobalte Esc/× (`onOpenChange(false)`) → `requestClose()`.
import { For, Match, Show, Switch, type JSX } from "solid-js";
import { tc } from "../../app/strings-csv";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { CsvFormatFields } from "./CsvFormatFields";
import { CsvPreviewGrid } from "./CsvPreviewGrid";
import type { ImportController, ImportState, ImportStep } from "./csv-import-controller";
import { formatBytes } from "./csv-format-text";

const STEPS: { n: ImportStep; label: string }[] = [
  { n: 1, label: tc.step.file },
  { n: 2, label: tc.step.format },
  { n: 3, label: tc.step.run },
];

function titleOf(s: ImportState | null): string {
  const src = s?.target?.source;
  return src ? tc.title.importOf(`${src.schema}.${src.name}`, s.serverName) : tc.title.import;
}

function Steps(props: { step: ImportStep }): JSX.Element {
  return (
    <ol class="flex gap-4 text-[12px]" aria-label={tc.step.list}>
      <For each={STEPS}>
        {(st) => (
          <li
            aria-current={props.step === st.n ? "step" : undefined}
            classList={{ "font-semibold text-fg": props.step === st.n, "text-muted": props.step !== st.n }}
          >
            {st.n} {st.label}
          </li>
        )}
      </For>
    </ol>
  );
}

export function CsvImportDialog(props: { ctl: ImportController }): JSX.Element {
  const s = () => props.ctl.state();
  const ready = () => s()?.phase === "ready";
  const canNext = () => {
    const st = s();
    if (!st || st.phase !== "ready" || !st.preview) return false;
    if (st.step === 1) return true;
    return st.step === 2 && st.formIssues.length === 0 && st.preview.fieldCount > 0;
  };

  const footer = (
    <>
      <Show when={ready() && (s()?.step ?? 1) > 1}>
        <Button onClick={() => props.ctl.back()}>{tc.step.back}</Button>
      </Show>
      <Show when={ready() && (s()?.step ?? 1) < 3}>
        <Button variant="primary" disabled={!canNext()} onClick={() => props.ctl.next()}>{tc.step.next}</Button>
      </Show>
      <Button onClick={() => props.ctl.requestClose()}>{tc.close}</Button>
    </>
  );

  return (
    <Dialog
      open={s() !== null}
      onOpenChange={(o) => o || props.ctl.requestClose()}
      title={titleOf(s())}
      width="min(1100px, 95vw)"
      footer={footer}
    >
      <Show when={s()}>
        {(st) => (
          <Switch>
            <Match when={st().phase === "loading"}>
              <p class="text-[13px] text-muted" role="status">{tc.preparing}</p>
            </Match>
            <Match when={st().phase === "loadError"}>
              <p class="rounded border border-danger px-3 py-2 text-[13px] text-danger" role="alert">{st().loadError}</p>
            </Match>
            <Match when={st().phase === "ready"}>
              <div class="flex flex-col gap-4">
                <Steps step={st().step} />
                <Show when={st().target?.source.locked}>
                  <p class="rounded border border-danger px-3 py-2 text-[13px] text-danger">{tc.gate.locked}</p>
                </Show>
                <Show when={st().target?.rlsActive}>
                  <p class="rounded border border-border bg-panel px-3 py-2 text-[13px] text-warn-text">{tc.notes.rls}</p>
                </Show>
                <Switch>
                  <Match when={st().step === 1}>
                    <FileStep st={st()} ctl={props.ctl} />
                  </Match>
                  <Match when={st().step === 2}>
                    <FormatStep st={st()} ctl={props.ctl} />
                  </Match>
                </Switch>
              </div>
            </Match>
          </Switch>
        )}
      </Show>
    </Dialog>
  );
}

function PreviewError(props: { st: ImportState }): JSX.Element {
  return (
    <Show when={props.st.previewError}>
      {(e) => (
        <div class="rounded border border-danger px-3 py-2 text-[13px]" role="alert">
          <p class="text-danger">{e().message}</p>
          <Show when={e().hint}>{(h) => <p class="text-muted">{h()}</p>}</Show>
        </div>
      )}
    </Show>
  );
}

function FileStep(props: { st: ImportState; ctl: ImportController }): JSX.Element {
  return (
    <div class="flex flex-col gap-3">
      <div class="flex items-center gap-3">
        <Button onClick={() => void props.ctl.pickFile()} disabled={props.st.previewBusy}>{tc.file.pick}</Button>
        <Show when={props.st.previewBusy}>
          <span class="text-[12px] text-muted" role="status">{tc.preview.busy}</span>
        </Show>
      </div>
      <div class="flex flex-col gap-1">
        <span class="text-xs text-muted">{tc.file.label}</span>
        <Show when={props.st.path} fallback={<span class="text-[13px] text-muted">{tc.file.none}</span>}>
          {(path) => <span class="break-all font-mono text-[13px]">{path()}</span>}
        </Show>
        <Show when={props.st.preview}>
          {(p) => <span class="text-[12px] text-muted">{tc.file.size}: {formatBytes(p().fileSize)}</span>}
        </Show>
      </div>
      <PreviewError st={props.st} />
    </div>
  );
}

function FormatStep(props: { st: ImportState; ctl: ImportController }): JSX.Element {
  const issues = () => [...props.st.formIssues, ...props.st.serverIssues];
  return (
    <div class="flex flex-col gap-4">
      <CsvFormatFields
        form={props.st.form}
        issues={issues()}
        onChange={(p) => props.ctl.setForm(p)}
        headerLabel={tc.format.header}
        idPrefix="csv-import"
      />
      <PreviewError st={props.st} />
      <Show when={props.st.preview}>
        {(p) => (
          <CsvPreviewGrid
            preview={p()}
            encoding={props.st.form.encoding}
            busy={props.st.previewBusy}
            dim={props.st.previewBusy || props.st.formIssues.length > 0}
            highlight={props.st.highlight}
          />
        )}
      </Show>
    </div>
  );
}
