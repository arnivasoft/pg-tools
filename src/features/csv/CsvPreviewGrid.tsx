// Önizleme ızgarası (Plan 33b Karar 12; 2. ve 3. adımda aynı bileşen). Sanal değil (≤ 50 kayıt).
// Hücre, başlık ve ham metinler `visibleControls`'tan geçer; `innerHTML` yok. Vurgu rengi: styles.css'te hata zemini
// değişkeni olmadığından mevcut `--color-danger` tokenından `bg-danger/10` + `outline-danger` (yeni değişken eklenmez).
// Vurgulu satır (`highlight`, hatalı kayıt) görünür olunca `scrollIntoView({ block: "nearest" })` ile kaydırılır (Karar 11).
import { createEffect, For, Index, on, Show, type JSX } from "solid-js";
import { tc } from "../../app/strings-csv";
import type { CsvEncoding } from "../../ipc/bindings/CsvEncoding";
import type { CsvPreview } from "../../ipc/bindings/CsvPreview";
import type { CsvPreviewCell } from "../../ipc/bindings/CsvPreviewCell";
import { visibleControls } from "./csv-visible";

const HEADER_MAX = 40;

function shortName(name: string): string {
  const chars = Array.from(name);
  return chars.length > HEADER_MAX ? `${chars.slice(0, HEADER_MAX).join("")}…` : name;
}

function Cell(props: { cell: CsvPreviewCell | undefined }): JSX.Element {
  const text = () => {
    const c = props.cell;
    if (!c) return "";
    const v = visibleControls(c.text);
    return c.truncated ? `${v}…` : v;
  };
  return (
    <td class="border-b border-r border-border px-2 py-0.5 font-mono" title={props.cell?.null ? undefined : text()}>
      <div class="max-w-[240px] truncate">
        <Show when={!props.cell?.null} fallback={<span class="italic text-muted">{tc.preview.nullCell}</span>}>
          {text()}
        </Show>
      </div>
    </td>
  );
}

export function CsvPreviewGrid(props: {
  preview: CsvPreview;
  encoding: CsvEncoding;
  /** İstek sürüyor ya da biçim geçersiz: ızgara soluk. */
  dim: boolean;
  busy: boolean;
  highlight: number | null;
  /** 3. adım: başlık hücresine eşleme seçicisi (Task 4). */
  headerSlot?: (index: number) => JSX.Element;
}): JSX.Element {
  const p = () => props.preview;
  let scroller: HTMLDivElement | undefined;
  const highlighted = () => props.highlight !== null && p().rows.some((r) => r.record === props.highlight);
  createEffect(
    on([() => props.highlight, () => p().fieldCount], ([h]) => {
      if (h === null || !scroller) return;
      scroller.querySelector<HTMLElement>(`tr[data-record="${h}"]`)?.scrollIntoView({ block: "nearest" });
    }),
  );
  const columns = () => Array.from({ length: p().fieldCount }, (_, i) => i);
  const headerName = (i: number) => {
    const h = p().header;
    return h && i < h.length ? visibleControls(h[i]) : tc.preview.column(i + 1);
  };
  const warnings = () => {
    const out: string[] = [];
    if (p().invalidBytes) out.push(tc.preview.invalidBytes);
    if (p().bom && props.encoding !== "UTF8") out.push(tc.preview.bomEncoding);
    if (p().truncated) out.push(tc.preview.truncated);
    if (p().emptyLinesSkipped > 0) out.push(tc.preview.emptyLines(p().emptyLinesSkipped));
    if (p().fieldCount === 0) out.push(tc.preview.empty);
    return out;
  };

  return (
    <div class="flex min-h-0 flex-col gap-2">
      <For each={warnings()}>{(w) => <p class="rounded border border-border bg-panel px-2 py-1 text-[12px] text-warn-text">{w}</p>}</For>
      <Show when={p().shapeErrors.length > 0}>
        <ul class="flex flex-col gap-0.5 text-[12px] text-danger">
          <For each={p().shapeErrors.slice(0, 5)}>
            {(e) => <li>{tc.preview.shape(e.record, e.line, e.expected, e.found)}</li>}
          </For>
        </ul>
      </Show>
      <Show when={props.busy}>
        <p class="text-[12px] text-muted" role="status">{tc.preview.busy}</p>
      </Show>
      <Show when={highlighted()}>
        <p class="text-[12px] text-danger">{tc.preview.highlighted}</p>
      </Show>
      <Show when={p().fieldCount > 0}>
        <div ref={scroller} class="max-h-[340px] overflow-auto rounded border border-border" classList={{ "opacity-50": props.dim }} aria-busy={props.busy}>
          <table class="border-separate border-spacing-0 text-[12px]">
            <thead class="sticky top-0 bg-panel">
              <tr>
                <th class="border-b border-r border-border px-2 py-1 text-right font-normal text-muted">{tc.preview.rowNo}</th>
                <For each={columns()}>
                  {(i) => (
                    <th class="max-w-[240px] border-b border-r border-border px-2 py-1 text-left align-top font-medium">
                      <div class="truncate" title={headerName(i)}>{shortName(headerName(i))}</div>
                      <Show when={props.headerSlot}>{(slot) => slot()(i)}</Show>
                    </th>
                  )}
                </For>
              </tr>
            </thead>
            <tbody>
              <For each={p().rows}>
                {(row) => (
                  <tr
                    data-record={row.record}
                    classList={{ "bg-danger/10 outline outline-1 -outline-offset-1 outline-danger": props.highlight === row.record }}
                  >
                    <td class="border-b border-r border-border px-2 py-0.5 text-right tabular-nums text-muted">{row.line}</td>
                    <Index each={columns()}>{(i) => <Cell cell={row.cells[i()]} />}</Index>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </div>
      </Show>
    </div>
  );
}
