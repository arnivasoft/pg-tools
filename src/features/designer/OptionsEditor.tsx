// Ortak genel seçenek düzenleyicisi (`OPTIONS (ad 'değer', …)`; FDW, Server, User Mapping, Foreign Table ve foreign
// kolonlar paylaşır; tembel parça — Plan 40a Karar 10). Satır = ad + değer (değer düz metin; gizli adlar burada yazılamaz).
// Ekle sona yazar, Sil satırı çıkarır; silinen yüklü satırlar "Kaldırılacaklar"da "Geri al" ile döner (SettingsEditor
// kalıbı). Sıra değişikliği yoktur (fark ada göredir). Uyarılar engellemez; alan hataları arka uçtan gelir
// (`<path>[i].name|value`, liste düzeyi `<path>`). İstemci SQL üretmez.
import { Trash2, Undo } from "lucide-solid";
import { For, Index, Show, createUniqueId } from "solid-js";
import { tfdw } from "../../app/strings-fdw";
import type { GenericOption } from "../../ipc/bindings/GenericOption";
import { Button } from "../../ui/Button";
import { inputClass } from "../../ui/Field";
import { issuesFor } from "./designer-model";
import { invalidClass, type FormProps } from "./FormParts";
import { exactIssues, orphanRowIssues } from "./forms-model";
import {
  addOption, isRenamedOption, optionValueInputType, optionWarnings, removeOption, removedOptions, restoreOption, updateOption,
  type OptionScope, type OptionWarning,
} from "./options-model";

const t = tfdw.options;

function warningText(w: OptionWarning, scope: OptionScope): string {
  return w === "secretKey" ? t.warn.secretKey[scope] : t.warn[w];
}

export function OptionsEditor(
  props: FormProps & {
    path: string;
    label: string;
    list: GenericOption[];
    original: GenericOption[] | null;
    scope: OptionScope;
    onChange: (l: GenericOption[]) => void;
  },
) {
  const headingId = createUniqueId();
  let root: HTMLDivElement | undefined;
  const editable = () => !props.readOnly;
  const removed = () => removedOptions(props.original, props.list);
  const warnings = () => optionWarnings(props.list, props.scope);
  const listErrors = () => [...exactIssues(props.issues, props.path), ...orphanRowIssues(props.issues, props.path, props.list.length)];

  const focusLastName = () =>
    queueMicrotask(() => {
      const els = root?.querySelectorAll<HTMLInputElement>("[data-option-name]");
      els?.[els.length - 1]?.focus();
    });

  return (
    <div ref={root} role="group" aria-labelledby={headingId} class="flex flex-col gap-3">
      <h3 id={headingId} class="text-[13px] font-medium">
        {props.label}
      </h3>
      <p class="text-xs text-muted">{t.hint}</p>
      <Show when={props.list.length === 0}>
        <p class="text-xs text-muted">{t.empty}</p>
      </Show>
      <ul role="list" class="flex flex-col gap-2">
        <Index each={props.list}>
          {(o, i) => {
            const id = createUniqueId();
            const nameErrors = () => issuesFor(props.issues, `${props.path}[${i}].name`);
            const valueErrors = () => issuesFor(props.issues, `${props.path}[${i}].value`);
            const nameWarning = () => {
              const w = warnings()[i]?.name;
              return w ? warningText(w, props.scope) : null;
            };
            const valueWarning = () => {
              const w = warnings()[i]?.value;
              return w ? warningText(w, props.scope) : null;
            };
            const renamed = () => isRenamedOption(o());
            const rowName = () => o().name || t.rowName(i + 1);
            const nameDesc = () =>
              [
                nameErrors().length > 0 ? `${id}-nerr` : null,
                nameWarning() ? `${id}-nwarn` : null,
                renamed() ? `${id}-ren` : null,
              ]
                .filter(Boolean)
                .join(" ") || undefined;
            const valueDesc = () =>
              [valueErrors().length > 0 ? `${id}-verr` : null, valueWarning() ? `${id}-vwarn` : null].filter(Boolean).join(" ") ||
              undefined;
            return (
              <li class="flex flex-col gap-1 rounded border border-border px-2 py-2">
                <div class="flex items-start gap-2">
                  <input
                    data-option-name
                    class={`${inputClass} min-w-0 flex-1 font-mono${invalidClass(nameErrors().length > 0)}`}
                    autocomplete="off"
                    spellcheck={false}
                    aria-label={t.nameLabel(i + 1)}
                    aria-describedby={nameDesc()}
                    aria-invalid={nameErrors().length > 0}
                    disabled={!editable()}
                    value={o().name}
                    onInput={(ev) => props.onChange(updateOption(props.list, i, { name: ev.currentTarget.value }))}
                  />
                  {/* Gizli anahtar adlı satırın değeri maskelenir ve yazılamaz: model değeri boşaltır (updateOption),
                      alan kapalıdır; değer taslağa/önizlemeye girmez, uyarı parola alanına yönlendirir. */}
                  <input
                    type={optionValueInputType(o().name)}
                    class={`${inputClass} min-w-0 flex-1 font-mono${invalidClass(valueErrors().length > 0)}`}
                    autocomplete={optionValueInputType(o().name) === "password" ? "new-password" : "off"}
                    spellcheck={false}
                    aria-label={t.valueLabel(rowName())}
                    aria-describedby={valueDesc()}
                    aria-invalid={valueErrors().length > 0}
                    disabled={!editable() || optionValueInputType(o().name) === "password"}
                    value={o().value}
                    onInput={(ev) => props.onChange(updateOption(props.list, i, { value: ev.currentTarget.value }))}
                  />
                  <Button
                    variant="ghost"
                    disabled={!editable()}
                    aria-label={t.remove(o().name || i + 1)}
                    title={t.remove(o().name || i + 1)}
                    onClick={() => props.onChange(removeOption(props.list, i))}
                  >
                    <Trash2 size={14} aria-hidden="true" />
                  </Button>
                </div>
                <Show when={nameErrors().length > 0}>
                  <span id={`${id}-nerr`} class="text-xs text-danger">
                    {nameErrors().join(" ")}
                  </span>
                </Show>
                <Show when={nameWarning()}>
                  <span id={`${id}-nwarn`} class="text-xs text-warn-text">
                    {nameWarning()}
                  </span>
                </Show>
                <Show when={renamed()}>
                  <span id={`${id}-ren`} class="text-xs text-muted">
                    {t.renamed}
                  </span>
                </Show>
                <Show when={valueErrors().length > 0}>
                  <span id={`${id}-verr`} class="text-xs text-danger">
                    {valueErrors().join(" ")}
                  </span>
                </Show>
                <Show when={valueWarning()}>
                  <span id={`${id}-vwarn`} class="text-xs text-warn-text">
                    {valueWarning()}
                  </span>
                </Show>
              </li>
            );
          }}
        </Index>
      </ul>
      <Show when={listErrors().length > 0}>
        <span role="alert" class="text-xs text-danger">
          {listErrors().join(" ")}
        </span>
      </Show>
      <div>
        <Button
          disabled={!editable()}
          onClick={() => {
            props.onChange(addOption(props.list));
            focusLastName();
          }}
        >
          {t.add}
        </Button>
      </div>
      <Show when={removed().length > 0}>
        <div class="flex flex-col gap-1">
          <span class="text-xs font-medium">{t.removed}</span>
          <ul role="list" aria-label={t.removed} class="flex flex-col gap-1">
            <For each={removed()}>
              {(r) => (
                <li class="flex items-center gap-2 rounded border border-border px-2 py-1 text-[13px]">
                  <span class="font-mono font-medium line-through">{r.name}</span>
                  <span class="min-w-0 truncate font-mono text-muted">{r.value}</span>
                  <Show when={props.original}>
                    {(orig) => (
                      <div class="ml-auto">
                        <Button
                          variant="ghost"
                          disabled={!editable()}
                          aria-label={t.restore(r.name)}
                          title={t.restore(r.name)}
                          onClick={() => props.onChange(restoreOption(props.list, orig(), r.original ?? r.name))}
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
  );
}
