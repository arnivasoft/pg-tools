// Bağımlılıklar / Bağımlı nesneler sekmesi (tembel parça; Plan 42 Karar 3). İçe aktarımlar Karar 8 listesiyle sınırlıdır:
// Inspector, app/strings, arama ve ağaç modülü değerleri içe aktarılmaz (ortak parça doğmasın diye).
import { For, Match, Show, Switch, createComputed, createEffect, createMemo, createResource, createSignal, on } from "solid-js";
import { copyText } from "../../app/clipboard";
import type { ToastKind } from "../../app/toast-model";
import type { DepRow } from "../../ipc/bindings/DepRow";
import type { ErrorPayload } from "../../ipc/bindings/ErrorPayload";
import type { TreeNode } from "../../ipc/bindings/TreeNode";
import { toPayload } from "../../ipc/errors";
import { Button } from "../../ui/Button";
import type { TreeState } from "../explorer/tree-model";
import { objectDependencies, objectDependents } from "./deps-commands";
import {
  type DepsMode,
  canReveal,
  cascadeAllowed,
  cascadeOn,
  current,
  depText,
  hiddenCount,
  hiddenPref,
  keyAction,
  moveSel,
  nameText,
  notes,
  requestNeeded,
  typeText,
  visibleRows,
} from "./deps-model";
import { type RevealController, revealNode, serverIdOf } from "./deps-reveal";
import { td } from "./strings-deps";

export interface DepsViewProps {
  mode: DepsMode;
  node: TreeNode;
  /** inspectorRevision(); değişince görünür sekme yeniden yükler. */
  rev: number;
  /** Inspector.guarded (sessionLost / nodeGone). */
  guard: <T>(id: string, call: () => Promise<T>) => Promise<T>;
  explorer: { controller: RevealController; state: () => TreeState };
  notify: (text: string, kind: ToastKind) => void;
}

// Inspector.ErrorView kopyası: DepsView Inspector'dan değer içe aktarmaz.
function ErrorView(props: { error: unknown }) {
  const payload = (): ErrorPayload => toPayload(props.error);
  return (
    <div class="p-3 text-danger">
      <p>{payload().message}</p>
      <Show when={payload().detail}>
        <p class="mt-1 text-xs opacity-80">{payload().detail}</p>
      </Show>
    </div>
  );
}

const Muted = (props: { text: string }) => <p class="p-3 text-muted">{props.text}</p>;

const CELL = "border-b border-border px-3 py-1";

export default function DepsView(props: DepsViewProps) {
  // Kimlik ve tür memo ile tekilleştirilir: ağaç yenilemesi düğüm nesnesini aynı kimlikle değiştirince istek yinelenmez.
  const id = createMemo(() => props.node.id);
  const kind = createMemo(() => props.node.kind);
  const need = () => requestNeeded(props.mode, kind());
  // CASCADE kutusu işaretlendiği düğüme bağlıdır: başka düğüm seçilince aynı anda kapalı sayılır (sıfırlama etkisi
  // olsaydı kaynak yeni düğüm için bir kez CASCADE isteği atardı; rol/tablespace'te `invalid`).
  const [cascadeFor, setCascadeFor] = createSignal<string | null>(null);
  const cascade = () => cascadeOn(cascadeFor(), id(), kind());
  // Temizlik: düğüm değişince işaret bırakılır (eski düğüme dönünce kutu kapalı gelir). `cascade()` zaten aynı turda
  // false olduğundan bu yalnız durumu sıfırlar, yeni düğüm için CASCADE isteği doğurmaz.
  createComputed(on(id, () => setCascadeFor(null), { defer: true }));

  const [res] = createResource(
    () => (need() ? ([id(), props.rev, cascade()] as const) : undefined),
    async ([nid, , c]) => ({
      id: nid,
      cascade: c,
      value: await props.guard(nid, () => (props.mode === "dependencies" ? objectDependencies(nid) : objectDependents(nid, c))),
    }),
  );
  // Hatalı kaynağın `.latest`'i okunursa Solid fırlatır: önce `.error`. Yanıt yalnız aynı düğüm ve `cascade` için geçerlidir.
  const data = () => current(res.error ? undefined : res.latest, id(), cascade());
  const showHidden = () => hiddenPref.get(props.mode);
  const rows = createMemo(() => {
    const d = data();
    return d ? visibleRows(d.rows, showHidden()) : [];
  });

  const [sel, setSel] = createSignal(-1);
  createEffect(on(rows, () => setSel(-1), { defer: true }));
  let body: HTMLTableSectionElement | undefined;

  const reveal = async (row: DepRow) => {
    const hit = row.hit;
    if (!hit) return;
    const state = () => props.explorer.state();
    const serverId = serverIdOf(state(), id());
    if (serverId === null) return props.notify(td.notFound, "error");
    try {
      if (!(await revealNode(props.explorer.controller, state, serverId, hit.path, hit.id))) return props.notify(td.notFound, "error");
      // Arama diyaloğundaki `onRevealed` ile parite: gösterilen düğüm ağaçta klavyeyle sürdürülebilsin. `tabindex`:
      // Explorer ağacı (TreeView); odaklanamayan EXPLAIN ağacı (PlanView, role="tree") seçilmesin.
      document.querySelector<HTMLElement>('[role="tree"][tabindex="0"]')?.focus();
    } catch (e) {
      props.notify(toPayload(e).message, "error");
    }
  };

  const onKeyDown = (ev: KeyboardEvent) => {
    const row = rows()[sel()];
    const text = !!window.getSelection()?.toString();
    // IME bileşimi (keyCode 229 dahil) ve fareyle metin seçiliyken Ctrl+C keyAction'da elenir.
    const act = keyAction(ev.key, ev.ctrlKey, ev.altKey, ev.metaKey, ev.shiftKey, ev.isComposing || ev.keyCode === 229, !!row, text);
    if (!act) return;
    ev.preventDefault();
    if (act === "copy") copyText(row.identity).catch(() => undefined);
    else if (act === "reveal") void reveal(row);
    else {
      const next = moveSel(sel(), rows().length, ev.key);
      setSel(next);
      body?.children[next]?.scrollIntoView({ block: "nearest" });
    }
  };

  return (
    <div>
      <Show when={need()}>
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-border px-3 py-1.5 text-xs">
          <Show when={data()}>
            {(d) => (
              <>
                <span>{td.count(rows().length)}</span>
                <Show when={hiddenCount(d().rows)}>
                  {(n) => (
                    <>
                      <span class="text-muted">{showHidden() ? td.shownHidden(n()) : td.hidden(n())}</span>
                      <Button variant="ghost" class="h-6 text-xs" onClick={() => hiddenPref.set(props.mode, !showHidden())}>
                        {showHidden() ? td.hide : td.show}
                      </Button>
                    </>
                  )}
                </Show>
              </>
            )}
          </Show>
          <Show when={props.mode === "dependents" && cascadeAllowed(kind())}>
            <label class="flex items-center gap-1.5">
              <input type="checkbox" checked={cascade()} onChange={(e) => setCascadeFor(e.currentTarget.checked ? id() : null)} />
              {td.cascade}
            </label>
          </Show>
          <Show when={cascade()}>
            <span class="text-muted">{td.approx}</span>
          </Show>
          <Show when={data()?.truncated}>
            <span class="text-danger">{td.truncated(data()?.rows.length ?? 0)}</span>
          </Show>
        </div>
      </Show>
      <For each={notes(props.mode, kind())}>{(n) => <p class="px-3 py-2 text-xs text-muted">{n}</p>}</For>
      <Show when={need()}>
        <Switch>
          <Match when={res.error}>
            <ErrorView error={res.error} />
          </Match>
          <Match when={data() === undefined}>
            <Muted text={td.loading} />
          </Match>
          <Match when={rows().length === 0}>
            <Muted text={td.empty(props.mode)} />
          </Match>
          <Match when={true}>
            <div
              tabindex="0"
              class="outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-accent"
              onKeyDown={onKeyDown}
            >
              <table role="grid" aria-label={td.label(props.mode)} class="w-full border-collapse text-[13px]">
                <thead class="sticky top-0 bg-panel text-left text-xs text-muted">
                  <tr>
                    <th class={CELL}>{td.colType}</th>
                    <th class={CELL}>{td.colName}</th>
                    <th class={CELL}>{td.colDep}</th>
                    <Show when={cascade()}>
                      <th class={CELL}>{td.colDepth}</th>
                    </Show>
                  </tr>
                </thead>
                <tbody ref={body}>
                  <For each={rows()}>
                    {(r, i) => (
                      <tr
                        aria-selected={sel() === i()}
                        classList={{ "scroll-mt-8": true, "bg-accent/10": sel() === i(), "opacity-60": !canReveal(r) }}
                        title={canReveal(r) || r.otherDb !== null ? undefined : td.notInTree}
                        onClick={() => setSel(i())}
                        onDblClick={() => {
                          setSel(i());
                          void reveal(r);
                        }}
                      >
                        <td class={CELL}>{typeText(r)}</td>
                        <td class={`${CELL} break-all`}>{nameText(r)}</td>
                        <td class={CELL}>{depText(r)}</td>
                        <Show when={cascade()}>
                          <td class={CELL}>{r.depth}</td>
                        </Show>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
            </div>
          </Match>
        </Switch>
      </Show>
    </div>
  );
}
