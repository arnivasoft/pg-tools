// CSV biçim denetimleri (içe ve dışa aktarmada ortak; Plan 33b Karar 12/16). Her alanın hatası altında, `aria-describedby` ile.
import { For, Show, type JSX } from "solid-js";
import { tc } from "../../app/strings-csv";
import type { CsvEncoding } from "../../ipc/bindings/CsvEncoding";
import { inputClass } from "../../ui/Field";
import { ENCODINGS, type DelimiterChoice, type FieldIssue, type FormatForm } from "./csv-format-model";
import type { CsvMode } from "./csv-live";

const DELIMS: { value: DelimiterChoice; label: string }[] = [
  { value: ",", label: tc.format.comma },
  { value: ";", label: tc.format.semicolon },
  { value: "\t", label: tc.format.tab },
  { value: "|", label: tc.format.pipe },
  { value: "other", label: tc.format.other },
];
const charClass = `${inputClass} w-12 text-center font-mono`;

export function CsvFormatFields(props: {
  form: FormatForm;
  /** `formIssues` + `serverIssues`; alan başına ilk ileti gösterilir. */
  issues: FieldIssue[];
  onChange: (patch: Partial<FormatForm>) => void;
  /** Başlık onay kutusunun metnini seçer (içe aktarma "İlk satır başlık", dışa aktarma "Başlık satırı yaz"). */
  mode: CsvMode;
  idPrefix: string;
  disabled?: boolean;
}): JSX.Element {
  const id = (k: string) => `${props.idPrefix}-${k}`;
  const issueOf = (path: string) => props.issues.find((i) => i.path === path)?.message ?? null;
  const errId = (k: string) => (issueOf(`format.${k}`) !== null ? id(`${k}-err`) : undefined);
  const Err = (p: { k: string }) => (
    <Show when={issueOf(`format.${p.k}`)}>{(m) => <p id={id(`${p.k}-err`)} class="text-[12px] text-danger">{m()}</p>}</Show>
  );
  const one = (e: { currentTarget: HTMLInputElement }) => e.currentTarget.value;

  return (
    <div class="grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-x-4 gap-y-3">
      <div class="flex flex-col gap-1">
        <label class="text-xs text-muted" for={id("delimiter")}>{tc.format.delimiter}</label>
        <div class="flex gap-2">
          <select
            id={id("delimiter")}
            class={inputClass}
            value={props.form.delimiter}
            disabled={props.disabled}
            aria-describedby={errId("delimiter")}
            onChange={(e) => props.onChange({ delimiter: e.currentTarget.value as DelimiterChoice })}
          >
            <For each={DELIMS}>{(d) => <option value={d.value}>{d.label}</option>}</For>
          </select>
          <Show when={props.form.delimiter === "other"}>
            <input
              class={charClass}
              maxLength={1}
              value={props.form.delimiterOther}
              disabled={props.disabled}
              aria-label={tc.format.delimiterOther}
              aria-describedby={errId("delimiter")}
              spellcheck={false}
              autocomplete="off"
              onInput={(e) => props.onChange({ delimiterOther: one(e) })}
            />
          </Show>
        </div>
        <Err k="delimiter" />
      </div>

      <div class="flex flex-col gap-1">
        <label class="text-xs text-muted" for={id("quote")}>{tc.format.quote}</label>
        <input
          id={id("quote")}
          class={charClass}
          maxLength={1}
          value={props.form.quote}
          disabled={props.disabled}
          aria-describedby={errId("quote")}
          spellcheck={false}
          autocomplete="off"
          onInput={(e) => props.onChange({ quote: one(e) })}
        />
        <Err k="quote" />
      </div>

      <div class="flex flex-col gap-1">
        <label class="text-xs text-muted" for={id("escape")}>{tc.format.escape}</label>
        <div class="flex items-center gap-2">
          <label class="flex items-center gap-1.5 text-[13px]">
            <input
              type="checkbox"
              checked={props.form.escapeSameAsQuote}
              disabled={props.disabled}
              onChange={(e) => props.onChange({ escapeSameAsQuote: e.currentTarget.checked })}
            />
            {tc.format.escapeSame}
          </label>
          <input
            id={id("escape")}
            class={charClass}
            maxLength={1}
            value={props.form.escapeSameAsQuote ? props.form.quote : props.form.escape}
            disabled={props.disabled || props.form.escapeSameAsQuote}
            aria-describedby={errId("escape")}
            spellcheck={false}
            autocomplete="off"
            onInput={(e) => props.onChange({ escape: one(e) })}
          />
        </div>
        <Err k="escape" />
      </div>

      <div class="flex flex-col gap-1">
        <label class="text-xs text-muted" for={id("nullString")}>{tc.format.nullString}</label>
        <input
          id={id("nullString")}
          class={`${inputClass} font-mono`}
          value={props.form.nullString}
          placeholder={tc.format.nullPlaceholder}
          disabled={props.disabled}
          aria-describedby={errId("nullString")}
          spellcheck={false}
          autocomplete="off"
          onInput={(e) => props.onChange({ nullString: one(e) })}
        />
        <Err k="nullString" />
      </div>

      <div class="flex flex-col gap-1">
        <label class="text-xs text-muted" for={id("encoding")}>{tc.format.encoding}</label>
        <select
          id={id("encoding")}
          class={inputClass}
          value={props.form.encoding}
          disabled={props.disabled}
          aria-describedby={errId("encoding")}
          onChange={(e) => props.onChange({ encoding: e.currentTarget.value as CsvEncoding })}
        >
          <For each={ENCODINGS}>{(enc) => <option value={enc}>{enc}</option>}</For>
        </select>
        <Err k="encoding" />
      </div>

      <div class="flex items-end pb-1">
        <label class="flex items-center gap-1.5 text-[13px]">
          <input
            type="checkbox"
            checked={props.form.header}
            disabled={props.disabled}
            onChange={(e) => props.onChange({ header: e.currentTarget.checked })}
          />
          {props.mode === "export" ? tc.format.writeHeader : tc.format.header}
        </label>
      </div>
    </div>
  );
}
