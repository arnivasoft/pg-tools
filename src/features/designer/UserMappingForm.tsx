// User Mapping formu (tembel parça; Plan 40a Task 5): Genel (server salt okunur; rol create'te `select` — ilk seçenek
// PUBLIC → taslakta `role: null`, ardından `roles` lookup'ı, `public` adı öğe olarak sunulmaz —, alter'da salt okunur
// metin — Karar 13), genel seçenekler (`OptionsEditor`, `withSecretField`) ve gizli `password` seçeneği (`SecretField`;
// değer yalnız alanın yerel sinyalinde ve denetleyicinin `secrets` haritasında, taslağa yalnız niyet girer — Karar 6–8).
// Ad/sahip/yorum alanı yoktur (yeniden adlandırma da yok; ad odağı istenmez). Seçenekleri okunamayan eşleme
// (`editable = false`) salt okunur açılır ve ek not gösterilir. `passwordSet` formda yazılmaz. Metinler `strings-fdw`.
import { For, Show, createMemo, createResource, createUniqueId, type JSX } from "solid-js";
import { tfdw } from "../../app/strings-fdw";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import { inputClass } from "../../ui/Field";
import { issuesFor } from "./designer-model";
import {
  PUBLIC_ROLE_KEY, asUserMapping, userMappingOptionsUnreadable, userMappingPatch, userMappingRoleChoices, userMappingRolePatch,
} from "./fdw-model";
import { FieldRow, invalidClass, type FormProps } from "./FormParts";
import { OptionsEditor } from "./OptionsEditor";
import { ReadOnlyReasons } from "./ReadOnlyReasons";
import { SecretField } from "./SecretField";

const t = tfdw.userMapping;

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

/** Create'te rol seçicisi: PUBLIC + `roles` lookup'ı; lookup hatasında yalnız PUBLIC + mevcut değer (ve bilgi notu). */
function RoleSelect(props: FormProps & { value: string | null; disabled: boolean; onChange: (key: string) => void }) {
  const [items] = createResource(
    () => props.tabId,
    (tabId) => props.designer.lookup(tabId, { kind: "roles" }).catch(() => null),
  );
  const failed = () => items.state === "ready" && items() === null;
  const choices = createMemo(() => userMappingRoleChoices((items() ?? []).map((i) => i.value), props.value));
  return (
    <FieldRow label={t.role} path="role" issues={props.issues} warning={failed() ? t.roleLookupFailed : null}>
      {(f) => (
        <select
          id={f.id}
          class={inputClass + invalidClass(f.invalid)}
          aria-describedby={f.describedBy}
          aria-invalid={f.invalid}
          disabled={props.disabled}
          onChange={(ev) => props.onChange(ev.currentTarget.value)}
        >
          <option value={PUBLIC_ROLE_KEY} selected={props.value === null}>
            {t.publicChoice}
          </option>
          <For each={choices()}>
            {(r) => (
              <option value={r} selected={r === props.value}>
                {r}
              </option>
            )}
          </For>
        </select>
      )}
    </FieldRow>
  );
}

export default function UserMappingForm(props: FormProps) {
  const draft = () => asUserMapping(props.model.draft);
  const original = () => asUserMapping(props.model.original);
  const alter = () => props.model.mode === "alter";
  const locked = () => props.readOnly || !(draft()?.editable ?? true);
  const edit = (fn: (x: ObjectDef) => ObjectDef) => props.designer.edit(props.tabId, fn);
  const setRole = (key: string) =>
    edit((x) => {
      const u = asUserMapping(x);
      return u ? userMappingRolePatch(u, key) : x;
    });

  return (
    <Show when={draft()}>
      {(d) => (
        <form class="flex max-w-xl flex-col gap-5" onSubmit={(ev) => ev.preventDefault()}>
          <ReadOnlyReasons def={d()} />
          <Show when={userMappingOptionsUnreadable(d())}>
            <p role="note" class="text-xs text-muted">
              {t.optionsUnreadable}
            </p>
          </Show>
          <Show when={issuesFor(props.issues, "object").length > 0}>
            <p role="alert" class="text-xs text-danger">
              {issuesFor(props.issues, "object").join(" ")}
            </p>
          </Show>

          <Section title={t.sections.general}>
            <FieldRow label={t.server} path="server" issues={props.issues}>
              {(f) => (
                <input
                  id={f.id}
                  class={`${inputClass} text-muted${invalidClass(f.invalid)}`}
                  readOnly
                  aria-readonly="true"
                  aria-describedby={f.describedBy}
                  aria-invalid={f.invalid}
                  value={d().server}
                />
              )}
            </FieldRow>
            <Show
              when={alter()}
              fallback={<RoleSelect {...props} value={d().role} disabled={locked()} onChange={setRole} />}
            >
              <FieldRow label={t.role} path="role" issues={props.issues} hint={t.roleAlterHint}>
                {(f) => (
                  <input
                    id={f.id}
                    class={`${inputClass} text-muted${invalidClass(f.invalid)}`}
                    readOnly
                    aria-readonly="true"
                    aria-describedby={f.describedBy}
                    aria-invalid={f.invalid}
                    value={d().role ?? t.publicLabel}
                  />
                )}
              </FieldRow>
            </Show>
          </Section>

          <div class="flex flex-col gap-1">
            <OptionsEditor
              {...props}
              readOnly={locked()}
              path="options"
              label={t.sections.options}
              list={d().options}
              original={original()?.options ?? null}
              scope="withSecretField"
              onChange={(l) => edit((x) => userMappingPatch(x, { options: l }))}
            />
            <p class="text-xs text-muted">{t.optionsHint}</p>
          </div>

          <Section title={t.sections.password}>
            <SecretField
              {...props}
              kind="optionPassword"
              mode={alter() ? "alter" : "create"}
              path="password"
              intent={d().password}
              passwordSet={alter() ? d().passwordSet : null}
              disabled={locked()}
              onIntent={(c) => edit((x) => userMappingPatch(x, { password: c }))}
            />
          </Section>
        </form>
      )}
    </Show>
  );
}
