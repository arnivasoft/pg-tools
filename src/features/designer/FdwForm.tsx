// Foreign Data Wrapper formu (tembel parça; Plan 40a Task 4): Genel (ad — alter'da yeniden adlandırma —, sahip, yorum),
// HANDLER / VALIDATOR (`fdw_handlers` / `fdw_validators` lookup'ından `select`; seçim `ProcRef { schema, name }` yazar,
// birleşik metin ayrıştırılmaz — Karar 11; yüklü referans lookup'ta yoksa seçenek olarak korunur), alter notları (Yıkıcı)
// ve genel seçenekler (`OptionsEditor`, `noSecret`). İstemci SQL üretmez. `editable = false` (ör. eklentiye ait FDW) ya
// da `readOnly` sekme tamamen salt okunurdur. Kobalte yok; metinler tembel `strings-fdw`.
import { For, Show, createMemo, createResource, createUniqueId, type JSX } from "solid-js";
import { tfdw } from "../../app/strings-fdw";
import type { ForeignDataWrapperDef } from "../../ipc/bindings/ForeignDataWrapperDef";
import type { ProcRef } from "../../ipc/bindings/ProcRef";
import { inputClass } from "../../ui/Field";
import { issuesFor } from "./designer-model";
import { asFdw, fdwNotes, fdwPatch, procChoices, procFromKey, procRefKey, procRefLabel } from "./fdw-model";
import { CommentField, FieldRow, OwnerSelect, createFocusOnRequest, invalidClass, type FormProps } from "./FormParts";
import { normalizeEmpty } from "./forms-model";
import { OptionsEditor } from "./OptionsEditor";
import { ReadOnlyReasons } from "./ReadOnlyReasons";

const t = tfdw.fdw;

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

/** HANDLER / VALIDATOR seçicisi; lookup hatasında yalnız "(yok)" + mevcut değer (ve bilgi notu). */
function ProcSelect(
  props: FormProps & {
    path: "handler" | "validator";
    label: string;
    hint: string;
    value: ProcRef | null;
    /** Yüklü değer (alter): seçim değişse de listede kalır. */
    loaded: ProcRef | null;
    disabled: boolean;
    onChange: (v: ProcRef | null) => void;
  },
) {
  const [items] = createResource(
    () => props.tabId,
    (tabId) =>
      props.designer
        .lookup(tabId, { kind: props.path === "handler" ? "fdw_handlers" : "fdw_validators" })
        .catch(() => null),
  );
  const failed = () => items.state === "ready" && items() === null;
  const choices = createMemo(() => procChoices(items() ?? [], props.loaded ?? props.value));
  const current = () => procRefKey(props.value);
  return (
    <FieldRow
      label={props.label}
      path={props.path}
      issues={props.issues}
      hint={props.hint}
      warning={failed() ? t.lookupFailed : null}
    >
      {(f) => (
        <select
          id={f.id}
          class={`${inputClass} font-mono${invalidClass(f.invalid)}`}
          aria-describedby={f.describedBy}
          aria-invalid={f.invalid}
          disabled={props.disabled}
          onChange={(ev) => props.onChange(procFromKey(choices(), ev.currentTarget.value))}
        >
          <option value="" selected={current() === ""}>
            {t.none}
          </option>
          <For each={choices()}>
            {(c) => (
              <option value={c.key} selected={c.key === current()}>
                {c.label}
              </option>
            )}
          </For>
          {/* Mevcut değer listede yoksa (yükleme sürerken) seçili kalsın. */}
          <Show when={current() !== "" && !choices().some((c) => c.key === current())}>
            <option value={current()} selected>
              {procRefLabel(props.value)}
            </option>
          </Show>
        </select>
      )}
    </FieldRow>
  );
}

export default function FdwForm(props: FormProps) {
  const draft = () => asFdw(props.model.draft);
  const original = () => asFdw(props.model.original);
  const alter = () => props.model.mode === "alter";
  const locked = () => props.readOnly || !(draft()?.editable ?? true);
  const patch = (p: Partial<ForeignDataWrapperDef>) => props.designer.edit(props.tabId, (x) => fdwPatch(x, p));
  let nameEl: HTMLInputElement | undefined;
  createFocusOnRequest(props, "name", () => nameEl);

  return (
    <Show when={draft()}>
      {(d) => {
        const notes = createMemo(() => (alter() ? fdwNotes(original(), d()) : []));
        return (
          <form class="flex max-w-xl flex-col gap-5" onSubmit={(ev) => ev.preventDefault()}>
            <ReadOnlyReasons def={d()} />
            <Show when={issuesFor(props.issues, "object").length > 0}>
              <p role="alert" class="text-xs text-danger">
                {issuesFor(props.issues, "object").join(" ")}
              </p>
            </Show>
            <p role="note" class="text-xs text-muted">
              {t.superuserNote}
            </p>

            <Section title={t.sections.general}>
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

            <Section title={t.sections.functions}>
              <ProcSelect
                {...props}
                path="handler"
                label={t.handler}
                hint={t.handlerHint}
                value={d().handler}
                loaded={original()?.handler ?? null}
                disabled={locked()}
                onChange={(v) => patch({ handler: v })}
              />
              <ProcSelect
                {...props}
                path="validator"
                label={t.validator}
                hint={t.validatorHint}
                value={d().validator}
                loaded={original()?.validator ?? null}
                disabled={locked()}
                onChange={(v) => patch({ validator: v })}
              />
              <Show when={notes().length > 0}>
                <ul role="note" class="flex flex-col gap-1">
                  <For each={notes()}>{(n) => <li class="text-xs text-warn-text">{t.notes[n]}</li>}</For>
                </ul>
              </Show>
            </Section>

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
