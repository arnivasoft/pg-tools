// Foreign Server formu (tembel parça; Plan 40a Task 4): Genel (FDW salt okunur, ad — alter'da yeniden adlandırma —, tür
// yalnız create'te düzenlenir, sürüm, sahip, yorum — Karar 12), genel seçenekler (`OptionsEditor`, `withSecretField`) ve
// gizli `password` seçeneği (`SecretField`; değer yalnız alanın yerel sinyalinde ve denetleyicinin `secrets` haritasında,
// taslağa yalnız niyet girer — Karar 6–8). İstemci SQL üretmez; tür/sürüm metni olduğu gibi gider (boş → null).
// `passwordSet` formda yazılmaz. `editable = false` ya da `readOnly` sekme tamamen salt okunurdur. Metinler `strings-fdw`.
import { Show, createUniqueId, type JSX } from "solid-js";
import { tfdw } from "../../app/strings-fdw";
import type { ForeignServerDef } from "../../ipc/bindings/ForeignServerDef";
import { inputClass } from "../../ui/Field";
import { issuesFor } from "./designer-model";
import { asForeignServer, foreignServerPatch } from "./fdw-model";
import { CommentField, FieldRow, OwnerSelect, createFocusOnRequest, invalidClass, type FormProps } from "./FormParts";
import { normalizeEmpty } from "./forms-model";
import { OptionsEditor } from "./OptionsEditor";
import { ReadOnlyReasons } from "./ReadOnlyReasons";
import { SecretField } from "./SecretField";

const t = tfdw.server;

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

export default function ForeignServerForm(props: FormProps) {
  const draft = () => asForeignServer(props.model.draft);
  const original = () => asForeignServer(props.model.original);
  const alter = () => props.model.mode === "alter";
  const locked = () => props.readOnly || !(draft()?.editable ?? true);
  const patch = (p: Partial<ForeignServerDef>) => props.designer.edit(props.tabId, (x) => foreignServerPatch(x, p));
  let nameEl: HTMLInputElement | undefined;
  createFocusOnRequest(props, "name", () => nameEl);

  return (
    <Show when={draft()}>
      {(d) => (
        <form class="flex max-w-xl flex-col gap-5" onSubmit={(ev) => ev.preventDefault()}>
          <ReadOnlyReasons def={d()} />
          <Show when={issuesFor(props.issues, "object").length > 0}>
            <p role="alert" class="text-xs text-danger">
              {issuesFor(props.issues, "object").join(" ")}
            </p>
          </Show>

          <Section title={t.sections.general}>
            <FieldRow label={t.fdw} path="fdw" issues={props.issues}>
              {(f) => (
                <input
                  id={f.id}
                  class={`${inputClass} text-muted${invalidClass(f.invalid)}`}
                  readOnly
                  aria-readonly="true"
                  aria-describedby={f.describedBy}
                  aria-invalid={f.invalid}
                  value={d().fdw}
                />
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
              label={t.serverType}
              path="serverType"
              issues={props.issues}
              hint={alter() ? t.serverTypeAlterHint : undefined}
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
                    value={d().serverType ?? t.serverTypeEmpty}
                  />
                ) : (
                  <input
                    id={f.id}
                    class={inputClass + invalidClass(f.invalid)}
                    autocomplete="off"
                    spellcheck={false}
                    placeholder={t.serverTypePlaceholder}
                    aria-describedby={f.describedBy}
                    aria-invalid={f.invalid}
                    disabled={locked()}
                    value={d().serverType ?? ""}
                    onInput={(ev) => patch({ serverType: normalizeEmpty(ev.currentTarget.value) })}
                  />
                )
              }
            </FieldRow>
            <FieldRow label={t.version} path="version" issues={props.issues} hint={alter() ? t.versionHint : undefined}>
              {(f) => (
                <input
                  id={f.id}
                  class={inputClass + invalidClass(f.invalid)}
                  autocomplete="off"
                  spellcheck={false}
                  placeholder={t.versionPlaceholder}
                  aria-describedby={f.describedBy}
                  aria-invalid={f.invalid}
                  disabled={locked()}
                  value={d().version ?? ""}
                  onInput={(ev) => patch({ version: normalizeEmpty(ev.currentTarget.value) })}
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

          <OptionsEditor
            {...props}
            readOnly={locked()}
            path="options"
            label={t.sections.options}
            list={d().options}
            original={original()?.options ?? null}
            scope="withSecretField"
            onChange={(l) => patch({ options: l })}
          />

          <Section title={t.sections.password}>
            <SecretField
              {...props}
              kind="optionPassword"
              mode={alter() ? "alter" : "create"}
              path="password"
              intent={d().password}
              passwordSet={alter() ? d().passwordSet : null}
              disabled={locked()}
              onIntent={(c) => patch({ password: c })}
            />
            <p class="text-xs text-muted">
              {t.passwordHint}
            </p>
          </Section>
        </form>
      )}
    </Show>
  );
}
