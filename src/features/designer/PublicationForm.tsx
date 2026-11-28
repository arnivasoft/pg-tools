// Publication formu (tembel parça; Plan 40b Task 4): Genel (ad — alter'da yeniden adlandırma —, "Tüm tablolar" yalnız
// create'te düzenlenir — Karar 5 —, sahip, yorum), Tablolar (şema/tablo seçicisiyle eklenen satırlar; satırın şema/adı
// düzenlenmez — Karar 6 —; kolon listesi ve WHERE PG 15+; silinen yüklü satır "Geri al" ile özgün değerleriyle döner),
// Şemalar (TABLES IN SCHEMA çipleri; Karar 7), Yayınlanan işlemler, Bölümler ve üretilmiş kolonlar (Karar 8) ve alter
// notları (Karar 9). Arayüz sunucu sürümünü bilmez: sürüme bağlı alanlar hep görünür, eski sürümde arka uç alan hatası
// döner (Karar 4). İstemci SQL üretmez; WHERE olduğu gibi gider (boş → null). `editable`, `unsupported` formda yazılmaz.
// `editable = false` ya da `readOnly` sekme tamamen salt okunurdur. Kobalte yok; `publication-model` ve `strings-publication`
// yalnız bu dosyadan içe aktarılır (spec §16.1: ayrı parçaya bölünmesinler).
import { Undo } from "lucide-solid";
import { For, Show, createMemo, createResource, createSignal, createUniqueId, type JSX } from "solid-js";
import { tpub } from "../../app/strings-publication";
import type { PublicationDef } from "../../ipc/bindings/PublicationDef";
import type { PublicationTable } from "../../ipc/bindings/PublicationTable";
import { Button } from "../../ui/Button";
import { inputClass } from "../../ui/Field";
import { issuesFor, type FieldIssues } from "./designer-model";
import { CheckRow, CommentField, FieldRow, FreeSqlNote, OwnerSelect, createFocusOnRequest, invalidClass, type FormProps } from "./FormParts";
import { exactIssues, normalizeEmpty, orphanRowIssues } from "./forms-model";
import {
  addPublicationSchema, addPublicationTable, asPublication, generatedColumnsFromKey, generatedColumnsKey,
  publicationAllTablesPatch, publicationColumnChoices, publicationNeedsSuperuser, publicationNotes, publicationPatch,
  publicationTableChoices, publicationTableKey, publicationTableWarnings, rebuiltPublicationTables, removePublicationSchema,
  removedPublicationTables, restorePublicationTable, setColumnList, togglePublicationColumn, updatePublicationTable,
  type PublicationTableWarning,
} from "./publication-model";
import { ReadOnlyReasons } from "./ReadOnlyReasons";
import { RowList } from "./RowList";

function Section(props: { title: string; children: JSX.Element }) {
  const id = createUniqueId();
  return (
    <section aria-labelledby={id} class="flex flex-col gap-3">
      <h3 id={id} class="text-[13px] font-medium">
        {props.title}
      </h3>
      {props.children}
    </section>
  );
}

function ListErrors(props: { messages: string[]; id?: string }) {
  return (
    <Show when={props.messages.length > 0}>
      <p id={props.id} role="alert" class="text-xs text-danger">
        {props.messages.join(" ")}
      </p>
    </Show>
  );
}

/** Yalnız tam yolun hataları (alt yollar — ör. `tables[i].columns[k]` — kendi yerlerinde gösterilir; tekrarlanmasın). */
function onlyExact(issues: FieldIssues, path: string): FieldIssues {
  const msgs = exactIssues(issues, path);
  return { byPath: new Map(msgs.length > 0 ? [[path, msgs]] : []), general: [], generalPaths: [] };
}

const tableLabel = (t: { schema: string; name: string }) => `${t.schema}.${t.name}`;
const OPS = ["insert", "update", "delete", "truncate"] as const;

export default function PublicationForm(props: FormProps) {
  const draft = () => asPublication(props.model.draft);
  const original = () => asPublication(props.model.original);
  const alter = () => props.model.mode === "alter";
  /** Sekme salt okunur ya da tanım düzenlenemez: her denetim kapalı, seçiciler kapalı. */
  const locked = () => props.readOnly || !(draft()?.editable ?? true);
  const patch = (p: Partial<PublicationDef>) => props.designer.edit(props.tabId, (x) => publicationPatch(x, p));
  /** Taslağın güncel hâli üzerinde işlem (satır/çip ekle-çıkar, geri al). */
  const update = (f: (d: PublicationDef) => PublicationDef) =>
    props.designer.edit(props.tabId, (x) => {
      const prev = asPublication(x);
      return prev ? publicationPatch(x, f(prev)) : x;
    });
  let nameEl: HTMLInputElement | undefined;
  let tablesEl: HTMLDivElement | undefined;
  createFocusOnRequest(props, "name", () => nameEl);

  // Karar 6: seçici. Lookup hatası `null` → "Tablo listesi alınamadı." ve seçici kapalı; yüklü satırlar etkilenmez.
  const [schemaItems] = createResource(
    () => props.tabId,
    (tabId) => props.designer.lookup(tabId, { kind: "schemas" }).catch(() => null),
  );
  const [pickSchema, setPickSchema] = createSignal("");
  const [pickTable, setPickTable] = createSignal("");
  const [tableItems] = createResource(
    () => pickSchema() || null,
    (s) => props.designer.lookup(props.tabId, { kind: "tables", schema: s }).catch(() => null),
  );
  const lookupFailed = () =>
    (schemaItems.state === "ready" && schemaItems() === null) || (tableItems.state === "ready" && tableItems() === null);
  const [pickNewSchema, setPickNewSchema] = createSignal("");

  const pickSchemaId = createUniqueId();
  const pickTableId = createUniqueId();
  const schemaPickId = createUniqueId();
  const schemasHintId = createUniqueId();
  const schemasErrId = createUniqueId();

  return (
    <Show when={draft()}>
      {(d) => {
        const schemaList = createMemo(() => (schemaItems() ?? []).map((s) => s.value));
        const tableChoices = createMemo(() =>
          pickSchema() === "" ? [] : publicationTableChoices(tableItems() ?? [], d(), pickSchema()),
        );
        const canAdd = () => {
          const c = tableChoices().find((x) => x.name === pickTable());
          return !locked() && !lookupFailed() && c !== undefined && !c.taken;
        };
        const warnings = createMemo(() => publicationTableWarnings(d()));
        const rebuilt = createMemo(() => new Set(rebuiltPublicationTables(original(), d())));
        const removed = createMemo(() => removedPublicationTables(original(), d()));
        const notes = createMemo(() => (alter() ? publicationNotes(original(), d()) : []));
        /** Alter'da yüklü yayın FOR ALL TABLES: Tablolar/Şemalar yerine not; create'te seçiliyse kapalı + not. */
        const loadedAllTables = () => alter() && (original()?.allTables ?? d().allTables);
        const listsVisible = () => !d().allTables && !loadedAllTables();
        const schemaChoices = () => schemaList().filter((s) => !d().schemas.includes(s));
        // Çip başına hata (`schemas[k]`) şema adıyla; listenin kendi hataları olduğu gibi.
        const schemaErrors = () => {
          const out: string[] = [];
          for (const [p, msgs] of props.issues.byPath) {
            const m = /^schemas\[(\d+)\]$/.exec(p);
            if (m) {
              const k = Number(m[1]);
              const name = d().schemas[k];
              for (const msg of msgs) out.push(`${name ?? "#" + (k + 1)}: ${msg}`);
            } else if (p === "schemas" || p.startsWith("schemas.") || p.startsWith("schemas[")) {
              out.push(...msgs);
            }
          }
          return out;
        };
        const addTable = () => {
          const s = pickSchema();
          const n = pickTable();
          if (!canAdd()) return;
          update((x) => addPublicationTable(x, s, n));
          setPickTable("");
        };
        const addSchema = () => {
          const s = pickNewSchema();
          if (s === "" || locked()) return;
          update((x) => addPublicationSchema(x, s));
          setPickNewSchema("");
        };
        return (
          <form class="flex max-w-3xl flex-col gap-5" onSubmit={(ev) => ev.preventDefault()}>
            <ReadOnlyReasons def={d()} />
            <ListErrors messages={issuesFor(props.issues, "object")} />
            <Show when={publicationNeedsSuperuser(original(), d())}>
              <p role="note" class="text-xs text-muted">
                {tpub.superuser}
              </p>
            </Show>

            <Section title={tpub.sections.general}>
              <FieldRow label={alter() ? tpub.rename : tpub.name} path="name" issues={props.issues}>
                {(f) => (
                  <input
                    id={f.id}
                    ref={nameEl}
                    class={inputClass + invalidClass(f.invalid)}
                    autocomplete="off"
                    spellcheck={false}
                    required
                    aria-required="true"
                    placeholder={tpub.namePlaceholder}
                    aria-describedby={f.describedBy}
                    aria-invalid={f.invalid}
                    disabled={locked()}
                    value={d().name}
                    onInput={(ev) => patch({ name: ev.currentTarget.value })}
                  />
                )}
              </FieldRow>
              <Show
                when={alter()}
                fallback={
                  <CheckRow
                    label={tpub.allTables}
                    path="allTables"
                    issues={props.issues}
                    checked={d().allTables}
                    disabled={locked()}
                    onChange={(v) => patch(publicationAllTablesPatch(v))}
                  />
                }
              >
                <FieldRow label={tpub.allTablesAlterLabel} path="allTables" issues={props.issues} hint={tpub.allTablesHint}>
                  {(f) => (
                    <input
                      id={f.id}
                      class={`${inputClass} text-muted${invalidClass(f.invalid)}`}
                      readOnly
                      aria-readonly="true"
                      aria-describedby={f.describedBy}
                      aria-invalid={f.invalid}
                      value={tpub.allTablesAlter(d().allTables)}
                    />
                  )}
                </FieldRow>
              </Show>
              <OwnerSelect
                designer={props.designer}
                tabId={props.tabId}
                value={d().owner}
                issues={props.issues}
                disabled={locked()}
                onChange={(v) => patch({ owner: v })}
              />
              <CommentField
                value={d().comment}
                issues={props.issues}
                disabled={locked()}
                onChange={(v) => patch({ comment: v === null ? null : normalizeEmpty(v) })}
              />
            </Section>

            <Show when={!listsVisible()}>
              <p role="note" class="rounded border border-border px-3 py-2 text-[13px] text-muted">
                {loadedAllTables() ? tpub.allTablesLoaded : tpub.allTablesNote}
              </p>
              {/* Kapalı bölümlerin alan hataları kaybolmasın. */}
              <ListErrors messages={[...issuesFor(props.issues, "tables"), ...issuesFor(props.issues, "schemas")]} />
            </Show>

            <Show when={listsVisible()}>
              <Section title={tpub.sections.tables}>
                <div ref={tablesEl} class="flex flex-col gap-2">
                  <div class="grid grid-cols-1 items-end gap-2 sm:grid-cols-[1fr_1fr_auto]">
                    <div class="flex flex-col gap-1">
                      <label for={pickSchemaId} class="text-xs text-muted">
                        {tpub.tables.schema}
                      </label>
                      <select
                        id={pickSchemaId}
                        class={inputClass}
                        disabled={locked() || lookupFailed()}
                        onChange={(ev) => {
                          setPickSchema(ev.currentTarget.value);
                          setPickTable("");
                        }}
                      >
                        <option value="" selected={pickSchema() === ""}>
                          {tpub.tables.pickSchema}
                        </option>
                        <For each={schemaList()}>
                          {(s) => (
                            <option value={s} selected={s === pickSchema()}>
                              {s}
                            </option>
                          )}
                        </For>
                      </select>
                    </div>
                    <div class="flex flex-col gap-1">
                      <label for={pickTableId} class="text-xs text-muted">
                        {tpub.tables.table}
                      </label>
                      <select
                        id={pickTableId}
                        class={inputClass}
                        disabled={locked() || lookupFailed() || pickSchema() === ""}
                        onChange={(ev) => setPickTable(ev.currentTarget.value)}
                      >
                        <option value="" selected={pickTable() === ""}>
                          {tpub.tables.pickTable}
                        </option>
                        <For each={tableChoices()}>
                          {(c) => (
                            <option value={c.name} disabled={c.taken} selected={c.name === pickTable()}>
                              {c.name}
                            </option>
                          )}
                        </For>
                      </select>
                    </div>
                    <Button type="button" disabled={!canAdd()} onClick={addTable}>
                      {tpub.tables.add}
                    </Button>
                  </div>
                  <Show when={lookupFailed()}>
                    <p role="status" class="text-xs text-warn-text">
                      {tpub.tables.lookupFailed}
                    </p>
                  </Show>
                  {/* Üst-düzey `tables` hatası ve artık var olmayan satırlarınkiler liste düzeyinde. */}
                  <ListErrors
                    messages={[...exactIssues(props.issues, "tables"), ...orphanRowIssues(props.issues, "tables", d().tables.length)]}
                  />
                  <RowList<PublicationTable>
                    label={tpub.tables.label}
                    items={d().tables}
                    onChange={(l) => patch({ tables: l })}
                    name={tableLabel}
                    reorderable={false}
                    readOnly={locked()}
                    emptyText={tpub.tables.empty}
                  >
                    {(t, i) => (
                      <TableRow
                        {...props}
                        table={t()}
                        index={i}
                        warning={warnings()[i] ?? null}
                        rebuilt={rebuilt().has(publicationTableKey(t()))}
                        locked={locked()}
                        onEdit={(p) => update((x) => updatePublicationTable(x, i, p))}
                      />
                    )}
                  </RowList>
                  <Show when={removed().length > 0}>
                    <div class="flex flex-col gap-1">
                      <span class="text-xs font-medium">{tpub.tables.removed}</span>
                      <ul role="list" aria-label={tpub.tables.removed} class="flex flex-col gap-1">
                        <For each={removed()}>
                          {(r) => (
                            <li class="flex items-center gap-2 rounded border border-border px-2 py-1 text-[13px]">
                              <span class="font-mono line-through">{tableLabel(r)}</span>
                              <Show when={!locked() && original()}>
                                {(o) => (
                                  <div class="ml-auto">
                                    <Button
                                      type="button"
                                      variant="ghost"
                                      aria-label={tpub.tables.restore(tableLabel(r))}
                                      title={tpub.tables.restore(tableLabel(r))}
                                      onClick={() => {
                                        const key = publicationTableKey(r);
                                        update((x) => restorePublicationTable(x, o(), key));
                                        queueMicrotask(() => {
                                          const rows = tablesEl?.querySelectorAll<HTMLElement>("li[data-row]");
                                          rows?.[rows.length - 1]?.focus();
                                        });
                                      }}
                                    >
                                      <Undo size={14} aria-hidden="true" />
                                    </Button>
                                  </div>
                                )}
                              </Show>
                            </li>
                          )}
                        </For>
                      </ul>
                    </div>
                  </Show>
                </div>
              </Section>

              <Section title={tpub.sections.schemas}>
                <div
                  class="flex flex-col gap-2"
                  role="group"
                  aria-label={tpub.schemas.label}
                  aria-describedby={schemaErrors().length > 0 ? `${schemasHintId} ${schemasErrId}` : schemasHintId}
                >
                  <Show when={d().schemas.length > 0} fallback={<p class="text-[13px] text-muted">{tpub.schemas.empty}</p>}>
                    <ul role="list" aria-label={tpub.schemas.label} class="flex flex-wrap gap-1.5">
                      <For each={d().schemas}>
                        {(s) => (
                          <li class="inline-flex h-6 items-center gap-1 rounded-full border border-border px-2 font-mono text-[12px]">
                            {s}
                            <button
                              type="button"
                              class="text-muted hover:text-danger focus-visible:text-danger disabled:opacity-50"
                              aria-label={tpub.schemas.remove(s)}
                              disabled={locked()}
                              onClick={() => update((x) => removePublicationSchema(x, s))}
                            >
                              ×
                            </button>
                          </li>
                        )}
                      </For>
                    </ul>
                  </Show>
                  <div class="grid grid-cols-1 items-end gap-2 sm:grid-cols-[1fr_auto]">
                    <div class="flex flex-col gap-1">
                      <label for={schemaPickId} class="text-xs text-muted">
                        {tpub.schemas.label}
                      </label>
                      <select
                        id={schemaPickId}
                        class={inputClass}
                        disabled={locked() || schemaChoices().length === 0}
                        onChange={(ev) => setPickNewSchema(ev.currentTarget.value)}
                      >
                        <option value="" selected={pickNewSchema() === ""}>
                          {tpub.schemas.pick}
                        </option>
                        <For each={schemaChoices()}>
                          {(s) => (
                            <option value={s} selected={s === pickNewSchema()}>
                              {s}
                            </option>
                          )}
                        </For>
                      </select>
                    </div>
                    <Button type="button" disabled={locked() || pickNewSchema() === ""} onClick={addSchema}>
                      {tpub.schemas.add}
                    </Button>
                  </div>
                  <p id={schemasHintId} class="text-xs text-muted">
                    {tpub.schemas.hint}
                  </p>
                  <ListErrors id={schemasErrId} messages={schemaErrors()} />
                </div>
              </Section>
            </Show>

            <Section title={tpub.sections.publish}>
              <fieldset class="flex flex-col gap-2">
                <legend class="mb-1 text-xs text-muted">{tpub.publish.legend}</legend>
                <For each={OPS}>
                  {(op) => (
                    <CheckRow
                      label={tpub.publish[op]}
                      path={`publish.${op}`}
                      issues={props.issues}
                      hint={op === "truncate" ? tpub.publish.truncateHint : undefined}
                      checked={d().publish[op]}
                      disabled={locked()}
                      onChange={(v) => update((x) => ({ ...x, publish: { ...x.publish, [op]: v } }))}
                    />
                  )}
                </For>
                <ListErrors messages={exactIssues(props.issues, "publish")} />
              </fieldset>
            </Section>

            <Section title={tpub.sections.partitions}>
              <CheckRow
                label={tpub.viaRoot}
                path="viaPartitionRoot"
                issues={props.issues}
                hint={tpub.viaRootHint}
                checked={d().viaPartitionRoot}
                disabled={locked()}
                onChange={(v) => patch({ viaPartitionRoot: v })}
              />
              <FieldRow label={tpub.generated.label} path="publishGeneratedColumns" issues={props.issues} hint={tpub.generated.hint}>
                {(f) => (
                  <select
                    id={f.id}
                    class={inputClass + invalidClass(f.invalid)}
                    aria-describedby={f.describedBy}
                    aria-invalid={f.invalid}
                    disabled={locked()}
                    onChange={(ev) => patch({ publishGeneratedColumns: generatedColumnsFromKey(ev.currentTarget.value) })}
                  >
                    <option value="" selected={generatedColumnsKey(d().publishGeneratedColumns) === ""}>
                      {tpub.generated.default}
                    </option>
                    <option value="none" selected={generatedColumnsKey(d().publishGeneratedColumns) === "none"}>
                      {tpub.generated.none}
                    </option>
                    <option value="stored" selected={generatedColumnsKey(d().publishGeneratedColumns) === "stored"}>
                      {tpub.generated.stored}
                    </option>
                  </select>
                )}
              </FieldRow>
            </Section>

            <Show when={notes().length > 0}>
              <Section title={tpub.sections.notes}>
                <ul role="note" class="flex flex-col gap-1">
                  <For each={notes()}>{(n) => <li class="text-xs text-warn-text">{tpub.notes[n]}</li>}</For>
                </ul>
              </Section>
            </Show>
          </form>
        );
      }}
    </Show>
  );
}

function TableRow(
  props: FormProps & {
    table: PublicationTable;
    index: number;
    warning: PublicationTableWarning | null;
    rebuilt: boolean;
    locked: boolean;
    onEdit: (p: Parameters<typeof updatePublicationTable>[2]) => void;
  },
) {
  const p = (f: string) => `tables[${props.index}].${f}`;
  const freeSqlId = createUniqueId();
  const rowErrId = createUniqueId();
  /** Satırın kendi alanı olmayan hataları (`tables[i]`, `tables[i].name`, `tables[i].schema`, …). */
  const rowErrors = () => {
    const root = `tables[${props.index}]`;
    const out: string[] = [...exactIssues(props.issues, root)];
    for (const [path, msgs] of props.issues.byPath) {
      if (!path.startsWith(`${root}.`)) continue;
      const rest = path.slice(root.length + 1);
      if (rest === "columns" || rest.startsWith("columns[") || rest === "where") continue;
      out.push(...msgs);
    }
    return out;
  };
  return (
    <div class="flex flex-col gap-2" aria-describedby={rowErrors().length > 0 ? rowErrId : undefined}>
      <span class="font-mono text-[13px]">{tableLabel(props.table)}</span>
      <CheckRow
        label={tpub.tables.columns}
        path={p("columns")}
        issues={onlyExact(props.issues, p("columns"))}
        hint={tpub.tables.columnsHint}
        warning={props.warning ? tpub.warnings[props.warning] : null}
        checked={props.table.columns !== null}
        disabled={props.locked}
        onChange={(v) => props.onEdit({ columns: setColumnList(props.table, v).columns })}
      />
      <Show when={props.table.columns !== null}>
        <PublicationColumns {...props} />
      </Show>
      <FieldRow label={tpub.tables.where} path={p("where")} issues={props.issues} exact>
        {(a) => (
          <textarea
            id={a.id}
            rows={2}
            class={`${inputClass} !h-auto resize-y py-1 font-mono${invalidClass(a.invalid)}`}
            spellcheck={false}
            aria-describedby={[a.describedBy, freeSqlId].filter(Boolean).join(" ")}
            aria-invalid={a.invalid}
            disabled={props.locked}
            value={props.table.where ?? ""}
            onInput={(ev) => props.onEdit({ where: normalizeEmpty(ev.currentTarget.value) })}
          />
        )}
      </FieldRow>
      <FreeSqlNote id={freeSqlId} />
      <Show when={props.rebuilt}>
        <p class="text-xs text-warn-text">{tpub.tables.rebuilt}</p>
      </Show>
      <Show when={rowErrors().length > 0}>
        <span id={rowErrId} class="text-xs text-danger">
          {rowErrors().join(" ")}
        </span>
      </Show>
    </div>
  );
}

/** Kolon onay kutuları (satır başına `table_columns` lookup'ı; anahtar `publicationTableKey`). */
function PublicationColumns(
  props: FormProps & {
    table: PublicationTable;
    index: number;
    locked: boolean;
    onEdit: (p: Parameters<typeof updatePublicationTable>[2]) => void;
  },
) {
  const [items] = createResource(
    () => publicationTableKey(props.table),
    () => {
      const { schema, name } = props.table;
      return props.designer.lookup(props.tabId, { kind: "table_columns", schema, table: name }).catch(() => null);
    },
  );
  const failed = () => items.state === "ready" && items() === null;
  const choices = () => publicationColumnChoices(items() ?? [], props.table.columns);
  /** Kolon hatası (`tables[i].columns[k]`): `k` taslaktaki kolon listesindeki konum. */
  const columnErrors = (c: string) => {
    const k = props.table.columns?.indexOf(c) ?? -1;
    return k < 0 ? [] : exactIssues(props.issues, `tables[${props.index}].columns[${k}]`);
  };
  return (
    <div role="group" aria-label={tpub.tables.columns} class="ml-5 flex flex-col gap-1">
      <Show when={failed()}>
        <p role="status" class="text-xs text-warn-text">
          {tpub.tables.columnsLookupFailed}
        </p>
      </Show>
      <div class="flex flex-wrap gap-x-4 gap-y-1">
        <For each={choices()}>
          {(c) => {
            const errId = createUniqueId();
            return (
              <span class="inline-flex items-center gap-1.5">
                <label class="inline-flex items-center gap-1.5 font-mono text-[12px]">
                  <input
                    type="checkbox"
                    aria-label={c}
                    aria-invalid={columnErrors(c).length > 0}
                    aria-describedby={columnErrors(c).length > 0 ? errId : undefined}
                    disabled={props.locked}
                    checked={props.table.columns?.includes(c) ?? false}
                    onChange={(ev) => props.onEdit({ columns: togglePublicationColumn(props.table, c, ev.currentTarget.checked).columns })}
                  />
                  {c}
                </label>
                <Show when={columnErrors(c).length > 0}>
                  <span id={errId} class="text-xs text-danger">
                    {columnErrors(c).join(" ")}
                  </span>
                </Show>
              </span>
            );
          }}
        </For>
      </div>
    </div>
  );
}
