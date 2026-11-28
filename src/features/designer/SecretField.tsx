// Tek alanlı gizli değer girdisi (tembel parça; Plan 40a Karar 6–8): Server/User Mapping `password` seçeneği ve (40b)
// abonelik bağlantı dizgesi. Rol parolasının iki alanlı biçimi (`RoleForm` `PasswordInputs`) değişmez.
// Değer YALNIZCA bu bileşenin yerel sinyalinde (`secret-input.ts`) ve denetleyicinin `secrets` haritasında (`setSecret`) bulunur; taslağa
// yalnızca niyet (`intent`) girer. Değer hiçbir metne, `title`'a, `aria-*`'a ya da iletiye konmaz (yalnız `input.value`
// özelliği); depolamaya ve günlüğe yazılmaz. Geçersiz değer denetleyiciye verilmez (kapı `password` nedeniyle kapalı kalır).
import { For, Show, createUniqueId } from "solid-js";
import { tdes } from "../../app/strings-designer";
import type { PasswordChange } from "../../ipc/bindings/PasswordChange";
import { inputClass } from "../../ui/Field";
import { issuesFor } from "./designer-model";
import { invalidClass, type FormProps } from "./FormParts";
import { createSecretInput } from "./secret-input";
import { secretChoices, secretValueIssue } from "./secret-model";

const join = (...ids: (string | false | null | undefined)[]) => ids.filter(Boolean).join(" ") || undefined;

export function SecretField(
  props: FormProps & {
    kind: "optionPassword" | "connection";
    mode: "create" | "alter";
    intent: PasswordChange;
    passwordSet: boolean | null;
    disabled: boolean;
    onIntent: (c: PasswordChange) => void;
    /** `FieldError.path`: "password" | "connection". */
    path: string;
  },
) {
  const id = createUniqueId();
  const s = tdes.secret;
  // Yaşam döngüsü (girdi, denetleyiciye verme, silinme koşulları) `createSecretInput`'ta (DOM'suz test edilir).
  const secret = createSecretInput(props);
  const value = secret.value;
  const touched = secret.touched;
  const errors = () => issuesFor(props.issues, props.path);
  const local = () => (props.intent === "set" && touched() ? secretValueIssue(props.kind, value()) : null);
  // Plan 40b Karar 10: seçimler, etiketler ve durum satırı türe özgü (bağlantı dizgesi: create tek seçenek, `clear` yok).
  const choices = () => secretChoices(props.mode, props.passwordSet, props.kind);
  const conn = () => props.kind === "connection";
  const state = () => {
    const t = conn() ? s.connectionState : s.state;
    return props.passwordSet === null ? t.unknown : props.passwordSet ? t.set : t.unset;
  };
  return (
    <fieldset class="flex flex-col gap-2" aria-describedby={join(errors().length > 0 && `${id}-err`, `${id}-privacy`)}>
      <legend class="mb-1 text-xs text-muted">{s.legend[props.kind]}</legend>
      <Show when={props.mode === "alter"}>
        <p class="text-xs text-muted">{state()}</p>
      </Show>
      {/* Tek seçenekte (bağlantı dizgesi create) radio grubu çizilmez; girdi doğrudan görünür. */}
      <Show when={choices().length > 1}>
        <div role="radiogroup" aria-label={s.legend[props.kind]} class="flex flex-wrap gap-4">
          <For each={choices()}>
            {(c) => (
              <label class="flex items-center gap-2 text-[13px]">
                <input
                  type="radio"
                  name={`${id}-intent`}
                  value={c}
                  disabled={props.disabled}
                  checked={props.intent === c}
                  aria-invalid={errors().length > 0}
                  onChange={(ev) => {
                    if (ev.currentTarget.checked) props.onIntent(c);
                  }}
                />
                {s.choice(c, props.mode, props.kind)}
              </label>
            )}
          </For>
        </div>
      </Show>
      <Show when={props.intent === "set"}>
        <div class="flex flex-col gap-1">
          <label for={`${id}-v`} class="text-xs text-muted">
            {s.set[props.kind]}
          </label>
          <input
            id={`${id}-v`}
            type="password"
            autocomplete="new-password"
            spellcheck={false}
            autocapitalize="off"
            class={inputClass + invalidClass(local() !== null || errors().length > 0)}
            aria-describedby={join(
              local() !== null && `${id}-local`,
              errors().length > 0 && `${id}-err`,
              conn() && `${id}-hint`,
              `${id}-privacy`,
            )}
            aria-invalid={local() !== null || errors().length > 0}
            disabled={props.disabled}
            value={value()}
            onInput={(ev) => secret.input(ev.currentTarget.value)}
          />
          <Show when={conn()}>
            <span id={`${id}-hint`} class="text-xs text-muted">
              {s.hint.connection}
            </span>
          </Show>
        </div>
        <Show when={local()}>
          {(k) => (
            <span id={`${id}-local`} class="text-xs text-danger">
              {s.issue[k()]}
            </span>
          )}
        </Show>
      </Show>
      <Show when={props.intent === "clear"}>
        <span class="text-xs text-warn-text">{s.clearNote}</span>
      </Show>
      <Show when={errors().length > 0}>
        <span id={`${id}-err`} class="text-xs text-danger">
          {errors().join(" ")}
        </span>
      </Show>
      <p id={`${id}-privacy`} class="text-xs text-muted">
        {s.privacy[props.kind]}
      </p>
    </fieldset>
  );
}
