// CSV içe aktarma diyaloğu (Plan 33b Karar 11–12, 14): 1. adım dosya, 2. adım biçim ve önizleme, 3. adım eşleme,
// seçenekler, plan ve onay; çalıştırma (ilerleme, iptal, kapatma sorusu) ve sonuç/hatalı kayıt paneli (Karar 11, 15).
// Kobalte Esc/× (`onOpenChange(false)`) → `requestClose()`; iş sürerken soru sorulur. Kalıcı `role="status"`/`role="alert"`
// bölgeleri (`csv-live.ts`) her zaman bağlıdır; ilerleme, sonuç ve başlatma hatası kutuları çift duyuru olmasın diye rol taşımaz.
import { createSignal, For, Match, Show, Switch, type JSX } from "solid-js";
import { tc } from "../../app/strings-csv";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { inputClass } from "../../ui/Field";
import { CsvFormatFields } from "./CsvFormatFields";
import { CsvPreviewGrid } from "./CsvPreviewGrid";
import { CsvProgress } from "./CsvProgress";
import type { ImportController, ImportState, ImportStep } from "./csv-import-controller";
import { baseName, formatBytes } from "./csv-format-text";
import { issueSlot, needsName } from "./csv-gate-model";
import { liveTexts, stageText } from "./csv-live";
import { duplicates, targetColumns, unmappedColumns } from "./csv-mapping-model";
import { importResultView, type ResultView } from "./csv-result-model";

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
  const step = () => s()?.step ?? 1;
  const canNext = () => {
    const st = s();
    if (!st || st.phase !== "ready" || !st.preview) return false;
    if (st.step === 1) return true;
    return st.step === 2 && st.formIssues.length === 0 && st.preview.fieldCount > 0 && !st.previewBusy && !st.previewError;
  };
  const gate = () => props.ctl.gate();
  const result = (): ResultView | null => {
    const st = s();
    return st?.phase === "done" && st.summary ? importResultView(st.summary, st.preview) : null;
  };
  const live = () => {
    const st = s();
    return liveTexts({
      phase: st?.phase === "running" && st.job ? stageText("import", st.job.phase) : "",
      closeAsk: st?.closeAsk ?? false,
      closing: st?.closing ?? false,
      cancelRequested: st?.phase === "running" && st.cancelRequested,
      result: result(),
      startError: st?.phase === "ready" ? st.startError : null,
      loadError: st?.phase === "loadError" ? st.loadError : null,
    });
  };

  const footer = (
    <>
      <Show when={ready() && step() === 3 && gate().reason}>
        {(r) => <span class="mr-auto text-[12px] text-muted">{r()}</span>}
      </Show>
      <Show when={ready() && step() > 1}>
        <Button onClick={() => props.ctl.back()}>{tc.step.back}</Button>
      </Show>
      <Show when={ready() && step() < 3}>
        <Button variant="primary" disabled={!canNext()} onClick={() => props.ctl.next()}>{tc.step.next}</Button>
      </Show>
      <Show when={ready() && step() === 3}>
        <Button variant="primary" disabled={!gate().can} title={gate().reason ?? undefined} onClick={() => void props.ctl.start()}>
          {tc.gate.start}
        </Button>
      </Show>
      {/* Başarıdan sonra sunulmaz: aynı dosya ve eşlemeyle yeniden yükleme satırları çoğaltır (M2). */}
      <Show when={s()?.phase === "done" && s()?.summary?.outcome !== "success"}>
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
      width="min(1100px, 95vw)"
      footer={footer}
    >
      <div class="sr-only" role="status">{live().status}</div>
      <div class="sr-only" role="alert">{live().alert}</div>
      <Show when={s()}>
        {(st) => (
          <Switch>
            <Match when={st().phase === "loading"}>
              <p class="text-[13px] text-muted" role="status">{tc.preparing}</p>
            </Match>
            <Match when={st().phase === "loadError"}>
              <p class="rounded border border-danger px-3 py-2 text-[13px] text-danger">{st().loadError}</p>
            </Match>
            <Match when={st().phase === "running" && st().job}>
              {(job) => (
                <div class="flex flex-col gap-4">
                  <CsvProgress
                    mode="import"
                    job={job()}
                    elapsedMs={st().elapsedMs}
                    cancelRequested={st().cancelRequested}
                    onCancel={() => props.ctl.cancel()}
                  />
                  <Show when={st().closeAsk}>
                    <div class="flex flex-wrap items-center gap-3 rounded border border-danger px-3 py-2 text-[13px]">
                      <span class="flex-1">{tc.progress.closeAsk}</span>
                      <Button variant="primary" onClick={() => props.ctl.answerClose(true)}>{tc.progress.yes}</Button>
                      <Button onClick={() => props.ctl.answerClose(false)}>{tc.progress.no}</Button>
                    </div>
                  </Show>
                </div>
              )}
            </Match>
            <Match when={st().phase === "done" && result()}>
              {(v) => <ResultPanel view={v()} />}
            </Match>
            <Match when={st().phase === "ready"}>
              <div class="flex flex-col gap-4">
                <Steps step={st().step} />
                <Show when={st().target?.source.locked}>
                  <p class="rounded border border-danger px-3 py-2 text-[13px] text-danger">{tc.gate.locked}</p>
                </Show>
                <Show when={gate().input.noInsert}>
                  <p class="rounded border border-danger px-3 py-2 text-[13px] text-danger">{tc.gate.noInsert}</p>
                </Show>
                <Show when={st().target?.rlsActive}>
                  <p class="rounded border border-border bg-panel px-3 py-2 text-[13px] text-warn-text">{tc.notes.rls}</p>
                </Show>
                <Notice st={st()} ctl={props.ctl} />
                <Show when={st().startError}>
                  {(e) => <p class="rounded border border-danger px-3 py-2 text-[13px] text-danger">{e()}</p>}
                </Show>
                <Switch>
                  <Match when={st().step === 1}>
                    <FileStep st={st()} ctl={props.ctl} />
                  </Match>
                  <Match when={st().step === 2}>
                    <FormatStep st={st()} ctl={props.ctl} />
                  </Match>
                  <Match when={st().step === 3}>
                    <RunStep st={st()} ctl={props.ctl} />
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

/** Sonuç ve hatalı kayıt paneli (Karar 11). Ham metin `visibleControls`'tan geçmiştir; `innerHTML` yok. */
function ResultPanel(props: { view: ResultView }): JSX.Element {
  const v = () => props.view;
  return (
    <div class="flex flex-col gap-3">
      <div
        class="flex flex-col gap-1 rounded border px-3 py-2 text-[13px]"
        classList={{ "border-danger": v().tone === "error", "border-border": v().tone !== "error" }}
      >
        <p class="font-semibold" classList={{ "text-danger": v().tone === "error", "text-muted": v().tone === "info" }}>{v().title}</p>
        <For each={v().lines}>{(l) => <p class="whitespace-pre-wrap">{l}</p>}</For>
      </div>
      <Show when={v().failed}>
        {(f) => (
          <section class="flex flex-col gap-1.5" aria-labelledby="csv-import-failed">
            <h3 id="csv-import-failed" class="text-[13px] font-semibold">{tc.result.failedHeading}</h3>
            <p class="text-[12px]">
              {f().location}
              <Show when={f().inPreview}>
                <span class="text-muted"> — {tc.preview.highlighted}</span>
              </Show>
            </p>
            <Show when={f().raw} fallback={<p class="text-[12px] text-muted">{tc.result.rawEmpty}</p>}>
              {(raw) => (
                <pre class="max-h-[18em] select-text overflow-auto whitespace-pre-wrap break-all rounded border border-border bg-panel px-3 py-2 font-mono text-[12px] leading-normal">
                  {raw()}
                </pre>
              )}
            </Show>
            <Show when={f().rawTruncated}>
              <p class="text-[11px] text-muted">{tc.result.rawTruncated}</p>
            </Show>
          </section>
        )}
      </Show>
    </div>
  );
}

function Notice(props: { st: ImportState; ctl: ImportController }): JSX.Element {
  const text = () => (props.st.notice === "table" ? tc.result.tableChanged : props.st.notice === "file" ? tc.file.changed : null);
  return (
    <Show when={text()}>
      {(t) => (
        <div class="flex items-center gap-3 rounded border border-border bg-panel px-3 py-2 text-[13px] text-warn-text" role="status">
          <span class="flex-1">{t()}</span>
          <Button variant="ghost" onClick={() => props.ctl.dismissNotice()}>{tc.result.ok}</Button>
        </div>
      )}
    </Show>
  );
}

function ErrorBox(props: { error: { message: string; hint: string | null } | null }): JSX.Element {
  return (
    <Show when={props.error}>
      {(e) => (
        <div class="rounded border border-danger px-3 py-2 text-[13px]" role="alert">
          <p class="text-danger">{e().message}</p>
          <Show when={e().hint}>{(h) => <p class="text-muted">{h()}</p>}</Show>
        </div>
      )}
    </Show>
  );
}

/** Alanla eşleşmeyen sunucu hataları (`path`, `format` kökü, `object`, ayrıntısız). */
function GeneralIssues(props: { st: ImportState }): JSX.Element {
  const list = () => props.st.serverIssues.filter((i) => issueSlot(i.path).kind === "general");
  return (
    <Show when={list().length > 0}>
      <ul class="flex flex-col gap-0.5 rounded border border-danger px-3 py-2 text-[13px] text-danger" role="alert">
        <For each={list()}>{(i) => <li>{i.message}</li>}</For>
      </ul>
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
      <ErrorBox error={props.st.previewError} />
      <GeneralIssues st={props.st} />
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
        mode="import"
        idPrefix="csv-import"
      />
      <ErrorBox error={props.st.previewError} />
      <GeneralIssues st={props.st} />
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

// ---- 3. adım ---------------------------------------------------------------------------------------------------

const ID = "csv-import-run";

function columnLabel(c: { name: string; typeDisplay: string; notNull: boolean }): string {
  return `${c.name} · ${c.typeDisplay}${c.notNull ? ` · ${tc.mapping.notNull}` : ""}`;
}

function MappingSelect(props: { st: ImportState; ctl: ImportController; index: number; dup: boolean }): JSX.Element {
  const cols = () => targetColumns(props.st.target?.source.columns ?? []);
  const value = () => props.st.mapping[props.index] ?? null;
  const ambiguous = () => props.st.ambiguous.includes(props.index);
  const errors = () => {
    const out = props.st.serverIssues
      .filter((i) => {
        const slot = issueSlot(i.path);
        return slot.kind === "mappingAt" && slot.index === props.index;
      })
      .map((i) => i.message);
    if (props.dup && !out.includes(tc.mapping.duplicate)) out.push(tc.mapping.duplicate);
    return out;
  };
  const errId = `${ID}-map-${props.index}-err`;
  return (
    <div class="mt-1 flex min-w-[140px] flex-col gap-0.5 font-normal">
      <div class="flex items-center gap-1">
        <select
          class={inputClass}
          aria-label={tc.mapping.selectLabel(props.index + 1)}
          aria-describedby={errors().length > 0 ? errId : undefined}
          aria-invalid={errors().length > 0 ? true : undefined}
          onChange={(e) => props.ctl.setMapping(props.index, e.currentTarget.value === "" ? null : e.currentTarget.value)}
        >
          <option value="" selected={value() === null}>{tc.mapping.skip}</option>
          <For each={cols()}>{(c) => <option value={c.name} selected={c.name === value()}>{columnLabel(c)}</option>}</For>
        </select>
        <Show when={ambiguous()}>
          <span class="text-warn-text" title={tc.mapping.ambiguous} aria-label={tc.mapping.ambiguous} role="img">⚠</span>
        </Show>
      </div>
      <Show when={errors().length > 0}>
        <p id={errId} class="whitespace-normal text-[11px] text-danger">{errors().join(" ")}</p>
      </Show>
    </div>
  );
}

function RunStep(props: { st: ImportState; ctl: ImportController }): JSX.Element {
  const st = () => props.st;
  const dups = () => duplicates(st().mapping);
  const issuesOf = (kind: "mapping" | "lockTimeout" | "format") =>
    st().serverIssues.filter((i) => issueSlot(i.path).kind === kind).map((i) => i.message);
  const unmapped = () => unmappedColumns(st().target?.source.columns ?? [], st().mapping);
  const rel = () => {
    const src = st().target?.source;
    return src ? `${src.schema}.${src.name}` : "";
  };
  const lockErr = () => [...(st().lockTimeoutIssue !== null ? [st().lockTimeoutIssue!] : []), ...issuesOf("lockTimeout")];
  const gateInput = () => props.ctl.gate().input;
  // Plan gelince `gateKey` değişip onaylar sıfırlanır; arada yapılan işaret sessizce kaybolmasın diye kapalı (M3).
  const confirmOff = () => st().planBusy || st().plan === null;
  // Kilit süresinin ham metni yerelde tutulur ("1." yazılırken yeniden yazılmasın); denetleyiciden yalnız bağlanışta
  // (3. adıma giriş, sonuçtan dönüş — RunStep her seferinde yeniden kurulur) okunur.
  const initialLock = props.st.lockTimeoutSec;
  const [lockText, setLockText] = createSignal(Number.isFinite(initialLock) ? String(initialLock) : "");

  return (
    <div class="flex flex-col gap-4">
      <Show when={st().formIssues.length > 0 || issuesOf("format").length > 0}>
        <p class="rounded border border-danger px-3 py-2 text-[13px] text-danger" role="alert">
          {tc.step.formatIssues} {issuesOf("format").join(" ")}
        </p>
      </Show>
      <ErrorBox error={st().previewError} />
      <GeneralIssues st={st()} />

      <section class="flex flex-col gap-2" aria-labelledby={`${ID}-mapping`}>
        <div class="flex flex-wrap items-center gap-2">
          <h3 id={`${ID}-mapping`} class="mr-auto text-[13px] font-semibold">{tc.step.mapping}</h3>
          <Button onClick={() => props.ctl.remapByName()} disabled={st().preview?.header == null}>{tc.mapping.byName}</Button>
          <Button onClick={() => props.ctl.mapByOrderNow()}>{tc.mapping.byOrder}</Button>
        </div>
        <Show when={issuesOf("mapping").length > 0}>
          <ul class="flex flex-col gap-0.5 text-[12px] text-danger" role="alert">
            <For each={issuesOf("mapping")}>{(m) => <li>{m}</li>}</For>
          </ul>
        </Show>
        <Show when={st().preview}>
          {(p) => (
            <CsvPreviewGrid
              preview={p()}
              encoding={st().form.encoding}
              busy={st().previewBusy}
              dim={st().previewBusy}
              highlight={st().highlight}
              headerSlot={(i) => <MappingSelect st={st()} ctl={props.ctl} index={i} dup={dups().has(i)} />}
            />
          )}
        </Show>
        <Show when={unmapped().length > 0}>
          <div class="flex flex-col gap-1">
            <span class="text-xs text-muted">{tc.mapping.unmapped}</span>
            <ul class="flex flex-col gap-0.5 text-[12px]">
              <For each={unmapped()}>
                {(u) => (
                  <li>
                    <span class="font-mono">{u.column.name} · {u.column.typeDisplay}</span>
                    <Show when={u.warn === "noPrivilege"}>
                      <span class="text-muted"> — {tc.mapping.noPrivilege}</span>
                    </Show>
                    <Show when={u.warn === "notNull"}>
                      <span class="text-danger"> — {tc.mapping.notNullNoDefault}</span>
                    </Show>
                    <Show when={u.warn === null && (u.column.hasDefault || u.column.identity !== "none")}>
                      <span class="text-muted"> — {tc.mapping.hasDefault}</span>
                    </Show>
                  </li>
                )}
              </For>
            </ul>
          </div>
        </Show>
      </section>

      <section class="flex flex-col gap-2" aria-labelledby={`${ID}-options`}>
        <h3 id={`${ID}-options`} class="text-[13px] font-semibold">{tc.step.options}</h3>
        <label class="flex items-center gap-1.5 text-[13px]">
          <input type="checkbox" checked={st().truncate} onChange={(e) => props.ctl.setTruncate(e.currentTarget.checked)} />
          {tc.options.truncate}
        </label>
        <div class="flex flex-col gap-1">
          <label class="text-xs text-muted" for={`${ID}-lock`}>{tc.options.lockTimeout}</label>
          <input
            id={`${ID}-lock`}
            type="number"
            min="0"
            max="600"
            step="1"
            class={`${inputClass} w-28`}
            value={lockText()}
            aria-describedby={`${ID}-lock-hint${lockErr().length > 0 ? ` ${ID}-lock-err` : ""}`}
            aria-invalid={lockErr().length > 0 ? true : undefined}
            onInput={(e) => {
              const raw = e.currentTarget.value;
              setLockText(raw);
              props.ctl.setLockTimeoutSec(raw.trim() === "" ? Number.NaN : Number(raw));
            }}
          />
          <span id={`${ID}-lock-hint`} class="text-xs text-muted">{tc.options.lockTimeoutHint}</span>
          <Show when={lockErr().length > 0}>
            <p id={`${ID}-lock-err`} class="text-[12px] text-danger">{lockErr().join(" ")}</p>
          </Show>
        </div>
      </section>

      <section class="flex flex-col gap-2" aria-labelledby={`${ID}-plan`}>
        <div class="flex items-center gap-2">
          <h3 id={`${ID}-plan`} class="text-[13px] font-semibold">{tc.plan.statements}</h3>
          <Show when={st().plan && st().plan!.errors.length === 0 && !st().planBusy}>
            <span
              class="rounded border px-1.5 text-[11px]"
              classList={{
                "border-danger text-danger": st().plan?.risk !== "safe",
                "border-border text-muted": st().plan?.risk === "safe",
              }}
              title={tc.plan.risk}
            >
              {st().plan?.risk === "safe" ? tc.plan.safe : tc.plan.destructive}
            </span>
          </Show>
        </div>
        <Show when={st().planBusy}>
          <p class="text-[12px] text-muted" role="status">{tc.plan.busy}</p>
        </Show>
        <ErrorBox error={st().planError} />
        <Show when={st().plan && st().plan!.statements.length > 0}>
          <pre
            class="max-h-[200px] select-text overflow-auto whitespace-pre rounded border border-border bg-panel px-3 py-2 font-mono text-[12px]"
            classList={{ "opacity-50": st().planBusy }}
          >
            {st().plan!.statements.join("\n")}
          </pre>
        </Show>
        <Show when={(st().plan?.notes.length ?? 0) > 0}>
          <div class="flex flex-col gap-1">
            <span class="text-xs text-muted">{tc.plan.notes}</span>
            <ul class="list-disc pl-5 text-[12px] text-warn-text">
              <For each={st().plan!.notes}>{(n) => <li>{n}</li>}</For>
            </ul>
          </div>
        </Show>
      </section>

      <section class="flex flex-col gap-2 rounded border border-border px-3 py-2">
        <label class="flex items-start gap-1.5 text-[13px]">
          <input
            type="checkbox"
            class="mt-0.5"
            checked={st().checks.insert}
            disabled={confirmOff()}
            onChange={(e) => props.ctl.setCheck("insert", e.currentTarget.checked)}
          />
          <span>{tc.gate.insert(baseName(st().path ?? ""), formatBytes(st().preview?.fileSize ?? 0), rel())}</span>
        </label>
        <Show when={st().truncate}>
          <label class="flex items-start gap-1.5 text-[13px] text-danger">
            <input
              type="checkbox"
              class="mt-0.5"
              checked={st().checks.truncate}
              disabled={confirmOff()}
              onChange={(e) => props.ctl.setCheck("truncate", e.currentTarget.checked)}
            />
            <span>{tc.gate.truncate}</span>
          </label>
        </Show>
        <Show when={needsName(gateInput())}>
          <div class="flex flex-col gap-1">
            <label class="text-[13px]" for={`${ID}-name`}>{tc.gate.typeName(st().serverName)}</label>
            <input
              id={`${ID}-name`}
              class={`${inputClass} max-w-[320px]`}
              value={st().checks.typedName}
              disabled={confirmOff()}
              autocomplete="off"
              spellcheck={false}
              onInput={(e) => props.ctl.setTypedName(e.currentTarget.value)}
            />
          </div>
        </Show>
      </section>
    </div>
  );
}
