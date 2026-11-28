// Foreign Table formu (tembel parça; Plan 40a Task 6): Genel (şema `schemas` lookup'ından `select` — alter'da SET SCHEMA —,
// ad — alter'da yeniden adlandırma —, server: create'te `foreign_servers` lookup'ından `select`, alter'da salt okunur —
// Karar 14 —, sahip, yorum), Kolonlar (`RowList`, sıra değiştirilemez, yeni kolon yalnız sona; satır: ad, tip, NOT NULL,
// DEFAULT, COLLATE ve iç içe kolon seçenekleri), silinen yüklü kolonların "Geri al" ile özgün konumuna dönüşü
// (`restoreForeignColumn`) ve tablo seçenekleri (`OptionsEditor`, `noSecret`). Explorer kolon odağı `attnum` ile eşlenir
// (Karar 15). İstemci SQL üretmez; tip/DEFAULT/COLLATE metinleri olduğu gibi gider. `attnum`, `original`, `editable`,
// `unsupported` formda yazılmaz. `editable = false` (INHERITS, PARTITION OF, üretilmiş kolon, CHECK…) ya da `readOnly`
// sekme tamamen salt okunurdur. Kobalte yok; metinler tembel `strings-fdw`.
import { Undo } from "lucide-solid";
import { For, Show, createEffect, createMemo, createResource, createSignal, createUniqueId, type JSX } from "solid-js";
import { tfdw } from "../../app/strings-fdw";
import type { ForeignColumnDef } from "../../ipc/bindings/ForeignColumnDef";
import type { ForeignTableDef } from "../../ipc/bindings/ForeignTableDef";
import type { LookupItem } from "../../ipc/bindings/LookupItem";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import { Button } from "../../ui/Button";
import { inputClass } from "../../ui/Field";
import { issuesFor, parseFocusField } from "./designer-model";
import { asForeignTable, foreignTablePatch } from "./fdw-model";
import {
  foreignColumnIndexByAttnum, foreignColumnNotes, foreignServerChoices, newForeignColumn, originalForeignColumn,
  removedForeignColumns, restoreForeignColumn, updateForeignColumn,
} from "./foreign-table-model";
import { CheckRow, CommentField, FieldRow, FreeSqlNote, OwnerSelect, createFocusOnRequest, invalidClass, type FormProps } from "./FormParts";
import { exactIssues, normalizeEmpty, orphanRowIssues } from "./forms-model";
import { OptionsEditor } from "./OptionsEditor";
import { ReadOnlyReasons } from "./ReadOnlyReasons";
import { RowList } from "./RowList";
import { TypeInput } from "./TypeInput";

const t = tfdw.table;

/** Satırda kendi alanı olan yollar; satırın geri kalan (seçenek dışı) hataları satır altında toplanır. */
const COLUMN_FIELDS = ["name", "typeName", "default", "collation", "notNull"];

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

export default function ForeignTableForm(props: FormProps) {
  const draft = () => asForeignTable(props.model.draft);
  const original = () => asForeignTable(props.model.original);
  const alter = () => props.model.mode === "alter";
  const locked = () => props.readOnly || !(draft()?.editable ?? true);
  const patch = (p: Partial<ForeignTableDef>) => props.designer.edit(props.tabId, (x) => foreignTablePatch(x, p));
  const editColumn = (i: number, p: Parameters<typeof updateForeignColumn>[2]) =>
    props.designer.edit(props.tabId, (x: ObjectDef) => (x.kind === "foreign_table" ? updateForeignColumn(x, i, p) : x));
  let nameEl: HTMLInputElement | undefined;
  let columnsEl: HTMLDivElement | undefined;
  createFocusOnRequest(props, "name", () => nameEl);

  // Lookup hataları: şema listesi boş kalır (mevcut değer seçili kalır); server listesinde uyarı gösterilir.
  const [schemas] = createResource(
    () => props.tabId,
    (tabId) => props.designer.lookup(tabId, { kind: "schemas" }).catch(() => []),
  );
  const [servers] = createResource(
    () => (alter() ? null : props.tabId),
    (tabId) => props.designer.lookup(tabId, { kind: "foreign_servers" }).catch(() => null),
  );
  const serversFailed = () => servers.state === "ready" && servers() === null;
  // Collation listesi ilk odakta bir kez istenir; hata olursa serbest yazım sürer, sonraki odakta yeniden denenir.
  const [collations, setCollations] = createSignal<LookupItem[]>([]);
  let collationsAsked = false;
  const askCollations = () => {
    if (collationsAsked) return;
    collationsAsked = true;
    props.designer.lookup(props.tabId, { kind: "collations" }).then(setCollations, () => (collationsAsked = false));
  };
  const collationList = createUniqueId();

  // Karar 15: kolon odağı. Vurgu ve "bulunamadı" notu isteğin uygulandığı taslağa bağlıdır: yeni düzenleme (ya da yeniden
  // yükleme) taslağı değiştirince kendiliğinden kalkar.
  const [focused, setFocused] = createSignal<{ draft: ObjectDef | null; attnum: number | null } | null>(null);
  const current = () => {
    const f = focused();
    return f && f.draft === props.model.draft ? f : null;
  };
  const highlighted = (attnum: number | null) => attnum !== null && current()?.attnum === attnum;
  createEffect(() => {
    const req = props.designer.focusRequest(props.tabId);
    const d = draft();
    // Ad isteğini Genel'deki ad alanının createFocusOnRequest'i tüketir; yüklenene kadar istek bekler.
    if (!req || !d || props.model.status !== "ready" || req.field === "name") return;
    const f = parseFocusField(req.field);
    if (!f) return;
    props.designer.consumeFocus(props.tabId, req.seq);
    // Foreign table'da kısıt satırı yoktur: kısıt odağı yalnız tüketilir.
    if (f.kind !== "column") return;
    const i = foreignColumnIndexByAttnum(d, f.id);
    setFocused({ draft: props.model.draft, attnum: i < 0 ? null : f.id });
    if (i < 0) return;
    queueMicrotask(() => {
      const input = columnsEl?.querySelector<HTMLInputElement>(`input[data-attnum="${f.id}"]`);
      const row = input?.closest<HTMLElement>("li[data-row]");
      row?.scrollIntoView?.({ block: "nearest" });
      if (input && !input.disabled) input.focus();
      else row?.focus();
    });
  });

  return (
    <Show when={draft()}>
      {(d) => {
        const choices = createMemo(() => foreignServerChoices(servers() ?? [], d().server));
        const schemaChoices = createMemo(() => {
          const list = (schemas() ?? []).map((s) => s.value);
          return list.includes(d().schema) || d().schema === "" ? list : [d().schema, ...list];
        });
        const notes = createMemo(() => foreignColumnNotes(original(), d()));
        const removed = createMemo(() => removedForeignColumns(original(), d()));
        return (
          <form class="flex max-w-3xl flex-col gap-5" onSubmit={(ev) => ev.preventDefault()}>
            <ReadOnlyReasons def={d()} />
            <Show when={issuesFor(props.issues, "object").length > 0}>
              <p role="alert" class="text-xs text-danger">
                {issuesFor(props.issues, "object").join(" ")}
              </p>
            </Show>

            <Section title={t.sections.general}>
              <FieldRow label={t.schema} path="schema" issues={props.issues} hint={alter() ? t.schemaAlterHint : undefined}>
                {(f) => (
                  <select
                    id={f.id}
                    class={inputClass + invalidClass(f.invalid)}
                    aria-describedby={f.describedBy}
                    aria-invalid={f.invalid}
                    disabled={locked()}
                    onChange={(ev) => patch({ schema: ev.currentTarget.value })}
                  >
                    {/* Şemasız taslakta (beklenmez; ddl_defaults doldurur) görünen seçim taslakla uyumlu kalsın. */}
                    <Show when={d().schema === ""}>
                      <option value="" selected />
                    </Show>
                    <For each={schemaChoices()}>
                      {(s) => (
                        <option value={s} selected={s === d().schema}>
                          {s}
                        </option>
                      )}
                    </For>
                  </select>
                )}
              </FieldRow>
              <FieldRow label={alter() ? t.rename : t.name} path="name" issues={props.issues}>
                {(f) => (
                  <input
                    id={f.id}
                    ref={nameEl}
                    class={inputClass + invalidClass(f.invalid)}
                    autocomplete="off"
                    spellcheck={false}
                    required
                    aria-required="true"
                    placeholder={t.namePlaceholder}
                    aria-describedby={f.describedBy}
                    aria-invalid={f.invalid}
                    disabled={locked()}
                    value={d().name}
                    onInput={(ev) => patch({ name: ev.currentTarget.value })}
                  />
                )}
              </FieldRow>
              <FieldRow
                label={t.server}
                path="server"
                issues={props.issues}
                hint={alter() ? t.serverAlterHint : undefined}
                warning={serversFailed() ? t.serverLookupFailed : null}
              >
                {(f) =>
                  alter() ? (
                    <input
                      id={f.id}
                      class={`${inputClass} text-muted${invalidClass(f.invalid)}`}
                      readOnly
                      aria-readonly="true"
                      aria-describedby={f.describedBy}
                      aria-invalid={f.invalid}
                      value={d().server}
                    />
                  ) : (
                    <select
                      id={f.id}
                      class={inputClass + invalidClass(f.invalid)}
                      required
                      aria-required="true"
                      aria-describedby={f.describedBy}
                      aria-invalid={f.invalid}
                      disabled={locked()}
                      onChange={(ev) => patch({ server: ev.currentTarget.value })}
                    >
                      <option value="" selected={d().server === ""}>
                        {t.serverPick}
                      </option>
                      <For each={choices()}>
                        {(c) => (
                          <option value={c.value} selected={c.value === d().server}>
                            {c.label}
                          </option>
                        )}
                      </For>
                    </select>
                  )
                }
              </FieldRow>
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

            <div ref={columnsEl} class="flex flex-col gap-2">
              <p class="text-xs text-muted">{t.orderHint}</p>
              <Show when={current() && current()!.attnum === null}>
                <p role="status" class="rounded border border-border px-3 py-2 text-[13px] text-warn-text">
                  {t.columnMissing}
                </p>
              </Show>
              {/* Üst-düzey `columns` hatası genel şeritte; burada yalnız artık var olmayan satırlarınkiler. */}
              <Show when={orphanRowIssues(props.issues, "columns", d().columns.length).length > 0}>
                <p class="text-xs text-danger">{orphanRowIssues(props.issues, "columns", d().columns.length).join(" ")}</p>
              </Show>
              <datalist id={collationList}>
                <For each={collations()}>{(it) => <option value={it.value} />}</For>
              </datalist>
              <RowList<ForeignColumnDef>
                label={t.sections.columns}
                items={d().columns}
                onChange={(l) => patch({ columns: l })}
                name={(c) => c.name}
                newItem={newForeignColumn}
                addIndex={(l) => l.length}
                addLabel={t.addColumn}
                reorderable={false}
                readOnly={locked()}
                emptyText={t.columnsEmpty}
              >
                {(c, i) => (
                  <ColumnRow
                    {...props}
                    column={c()}
                    index={i}
                    original={originalForeignColumn(original(), c())}
                    notes={notes()[i] ?? []}
                    highlighted={highlighted(c().attnum)}
                    locked={locked()}
                    collationList={collationList}
                    askCollations={askCollations}
                    onEdit={(p) => editColumn(i, p)}
                  />
                )}
              </RowList>
              <Show when={removed().length > 0}>
                <div class="flex flex-col gap-1">
                  <span class="text-xs font-medium">{t.removed}</span>
                  <ul role="list" aria-label={t.removed} class="flex flex-col gap-1">
                    <For each={removed()}>
                      {(c) => (
                        <li class="flex flex-col gap-0.5 rounded border border-border px-2 py-1 text-[13px]">
                          <div class="flex items-center gap-2">
                            <span class="font-medium line-through">{c.name}</span>
                            <span class="font-mono text-muted">{c.typeName}</span>
                            <Show when={!locked() && original()}>
                              {(o) => (
                                <div class="ml-auto">
                                  <Button
                                    variant="ghost"
                                    aria-label={t.restore(c.name)}
                                    title={t.restore(c.name)}
                                    onClick={() => {
                                      const attnum = c.attnum;
                                      if (attnum === null) return;
                                      props.designer.edit(props.tabId, (x: ObjectDef) =>
                                        x.kind === "foreign_table" ? restoreForeignColumn(x, o(), attnum) : x,
                                      );
                                      queueMicrotask(() =>
                                        columnsEl?.querySelector<HTMLInputElement>(`input[data-attnum="${attnum}"]`)?.focus(),
                                      );
                                    }}
                                  >
                                    <Undo size={14} aria-hidden="true" />
                                  </Button>
                                </div>
                              )}
                            </Show>
                          </div>
                          <span class="text-xs text-warn-text">{t.removedNote}</span>
                        </li>
                      )}
                    </For>
                  </ul>
                </div>
              </Show>
            </div>

            <OptionsEditor
              {...props}
              readOnly={locked()}
              path="options"
              label={t.sections.options}
              list={d().options}
              original={original()?.options ?? null}
              scope="noSecret"
              onChange={(l) => patch({ options: l })}
            />
          </form>
        );
      }}
    </Show>
  );
}

function ColumnRow(
  props: FormProps & {
    column: ForeignColumnDef;
    index: number;
    /** Özgündeki aynı attnum'lu kolon (yeni kolonda null). */
    original: ForeignColumnDef | null;
    notes: ReturnType<typeof foreignColumnNotes>[number];
    highlighted: boolean;
    locked: boolean;
    collationList: string;
    askCollations: () => void;
    onEdit: (p: Parameters<typeof updateForeignColumn>[2]) => void;
  },
) {
  const p = (f: string) => `columns[${props.index}].${f}`;
  const typeNoteId = createUniqueId();
  const freeSqlId = createUniqueId();
  const rowErrId = createUniqueId();
  /** Satırın kendi alanı olmayan, seçenek dışı hataları (`columns[i]`, `columns[i].original`, …). */
  const rowErrors = () => {
    const root = `columns[${props.index}]`;
    const own = new Set(COLUMN_FIELDS.map(p));
    const out: string[] = [...exactIssues(props.issues, root)];
    for (const [path, msgs] of props.issues.byPath) {
      if (!path.startsWith(`${root}.`) || own.has(path) || path.startsWith(`${root}.options`)) continue;
      out.push(...msgs);
    }
    return out;
  };
  const typeChanged = () => props.notes.includes("typeChanged");
  return (
    <div
      class="flex flex-col gap-2 rounded"
      classList={{ "ring-1 ring-accent": props.highlighted }}
      aria-describedby={rowErrors().length > 0 ? rowErrId : undefined}
    >
      <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
        <FieldRow label={t.columnName} path={p("name")} issues={props.issues} exact>
          {(a) => (
            <div class="flex items-center gap-1.5">
              <input
                id={a.id}
                data-attnum={props.column.attnum ?? undefined}
                class={inputClass + invalidClass(a.invalid)}
                autocomplete="off"
                spellcheck={false}
                required
                aria-required="true"
                aria-label={t.columnNameLabel(props.index + 1)}
                placeholder={t.columnNamePlaceholder}
                aria-describedby={a.describedBy}
                aria-invalid={a.invalid}
                disabled={props.locked}
                value={props.column.name}
                onInput={(ev) => props.onEdit({ name: ev.currentTarget.value })}
              />
              <Show when={props.column.attnum === null}>
                <span class="inline-flex h-5 items-center rounded border border-border px-1.5 text-[11px]">{t.newBadge}</span>
              </Show>
            </div>
          )}
        </FieldRow>
        <FieldRow label={t.typeName} path={p("typeName")} issues={props.issues} exact>
          {(a) => (
            <TypeInput
              designer={props.designer}
              tabId={props.tabId}
              id={a.id}
              value={props.column.typeName}
              describedBy={[a.describedBy, typeChanged() ? typeNoteId : undefined].filter(Boolean).join(" ") || undefined}
              invalid={a.invalid}
              disabled={props.locked}
              onInput={(v) => props.onEdit({ typeName: v })}
            />
          )}
        </FieldRow>
      </div>
      <Show when={typeChanged()}>
        <p id={typeNoteId} class="text-xs text-warn-text">
          {t.notes.typeChanged}
        </p>
      </Show>
      <div class="grid grid-cols-1 items-start gap-2 sm:grid-cols-[auto_1fr_1fr]">
        <div class="pt-5">
          <CheckRow
            label={t.notNull}
            path={p("notNull")}
            issues={props.issues}
            checked={props.column.notNull}
            disabled={props.locked}
            onChange={(v) => props.onEdit({ notNull: v })}
          />
        </div>
        <FieldRow label={t.default} path={p("default")} issues={props.issues} exact>
          {(a) => (
            <input
              id={a.id}
              class={`${inputClass} font-mono${invalidClass(a.invalid)}`}
              autocomplete="off"
              spellcheck={false}
              placeholder={t.defaultPlaceholder}
              aria-describedby={[a.describedBy, freeSqlId].filter(Boolean).join(" ")}
              aria-invalid={a.invalid}
              disabled={props.locked}
              value={props.column.default ?? ""}
              onInput={(ev) => props.onEdit({ default: normalizeEmpty(ev.currentTarget.value) })}
            />
          )}
        </FieldRow>
        <FieldRow label={t.collation} path={p("collation")} issues={props.issues} exact>
          {(a) => (
            <input
              id={a.id}
              class={inputClass + invalidClass(a.invalid)}
              list={props.collationList}
              autocomplete="off"
              spellcheck={false}
              placeholder={t.collationPlaceholder}
              aria-describedby={a.describedBy}
              aria-invalid={a.invalid}
              disabled={props.locked}
              value={props.column.collation ?? ""}
              onFocus={props.askCollations}
              onInput={(ev) => props.onEdit({ collation: normalizeEmpty(ev.currentTarget.value) })}
            />
          )}
        </FieldRow>
      </div>
      <FreeSqlNote id={freeSqlId} />
      <Show when={rowErrors().length > 0}>
        <span id={rowErrId} class="text-xs text-danger">
          {rowErrors().join(" ")}
        </span>
      </Show>
      <OptionsEditor
        {...props}
        readOnly={props.locked}
        path={`columns[${props.index}].options`}
        label={t.sections.columnOptions}
        list={props.column.options}
        original={props.original?.options ?? null}
        scope="noSecret"
        onChange={(l) => props.onEdit({ options: l })}
      />
    </div>
  );
}
