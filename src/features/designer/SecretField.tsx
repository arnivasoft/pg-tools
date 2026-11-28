// Tek alanlı gizli değer girdisi (tembel parça; Plan 40a Karar 6–8): Server/User Mapping `password` seçeneği ve (40b)
// abonelik bağlantı dizgesi. Rol parolasının iki alanlı biçimi (`RoleForm` `PasswordInputs`) değişmez.
// Değer YALNIZCA bu bileşenin yerel sinyalinde ve denetleyicinin `secrets` haritasında (`setSecret`) bulunur; taslağa
// yalnızca niyet (`intent`) girer. Değer hiçbir metne, `title`'a, `aria-*`'a ya da iletiye konmaz (yalnız `input.value`
// özelliği); depolamaya ve günlüğe yazılmaz. Geçersiz değer denetleyiciye verilmez (kapı `password` nedeniyle kapalı kalır).
import { For, Show, createEffect, createSignal, createUniqueId, on, onCleanup } from "solid-js";
import { tdes } from "../../app/strings-designer";
import type { PasswordChange } from "../../ipc/bindings/PasswordChange";
import { inputClass } from "../../ui/Field";
import { issuesFor } from "./designer-model";
import { invalidClass, type FormProps } from "./FormParts";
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
  const [value, setValue] = createSignal("");
  // Yerel ileti yalnız alan bir kez değiştikten sonra gösterilir (boş alan açılışta hata göstermez).
  const [touched, setTouched] = createSignal(false);
  // Denetleyicide bu alandan saklanan değer var mı (yalnızca bayrak; değerin kopyası tutulmaz).
  let sentReady = false;
  const clearInput = () => {
    setValue("");
    setTouched(false);
  };
  const forget = () => {
    if (sentReady) {
      sentReady = false;
      props.designer.setSecret(props.tabId, null);
    }
  };
  // Geçerli değer her girdide denetleyiciye yeniden verilir (değişmeyen değer dürtme yapmaz); geçersizleşince, daha
  // önce verilmişse silinir.
  const sync = () => {
    if (props.intent !== "set") return;
    const v = value();
    if (secretValueIssue(props.kind, v) === null) {
      props.designer.setSecret(props.tabId, v);
      sentReady = props.designer.secretReady(props.tabId);
    } else {
      forget();
    }
  };
  // (1) Denetleyici değeri kendisi sildiyse (başarılı uygulama, yeniden yükleme, bağlantı kaybı): alan temizlenir.
  createEffect(
    on(
      () => props.designer.secretReady(props.tabId),
      (ready) => {
        if (!ready && sentReady) {
          sentReady = false;
          clearInput();
        }
      },
      { defer: true },
    ),
  );
  // (2) Niyet `set` dışına çıktı ya da sekme düzenlenemez duruma (yükleniyor/kesik/yok) geçti: alan temizlenir.
  createEffect(
    on(
      () => props.intent !== "set" || props.model.status !== "ready",
      (leave) => {
        if (!leave) return;
        clearInput();
        forget();
      },
    ),
  );
  // (3) Bileşen kalkınca (sekme kapanışı, form değişimi): alan temizlenir, değer silinir.
  onCleanup(() => {
    clearInput();
    forget();
  });

  const errors = () => issuesFor(props.issues, props.path);
  const local = () => (props.intent === "set" && touched() ? secretValueIssue(props.kind, value()) : null);
  const choices = () => secretChoices(props.mode, props.passwordSet);
  const state = () => (props.passwordSet === null ? s.state.unknown : props.passwordSet ? s.state.set : s.state.unset);
  return (
    <fieldset class="flex flex-col gap-2" aria-describedby={join(errors().length > 0 && `${id}-err`, `${id}-privacy`)}>
      <legend class="mb-1 text-xs text-muted">{s.legend[props.kind]}</legend>
      <Show when={props.mode === "alter"}>
        <p class="text-xs text-muted">{state()}</p>
      </Show>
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
              {s.choice(c, props.mode)}
            </label>
          )}
        </For>
      </div>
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
            aria-describedby={join(local() !== null && `${id}-local`, errors().length > 0 && `${id}-err`, `${id}-privacy`)}
            aria-invalid={local() !== null || errors().length > 0}
            disabled={props.disabled}
            value={value()}
            onInput={(ev) => {
              setValue(ev.currentTarget.value);
              setTouched(true);
              sync();
            }}
          />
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
