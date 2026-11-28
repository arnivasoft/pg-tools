// Subscription formu (tembel parça; Plan 40b Task 5): sabit bilgi notu (Karar 16), Genel (ad — alter'da yeniden
// adlandırma —, sahip, yorum), Bağlantı (alter'da salt okunur maske — Karar 11 — ve gizli bağlantı dizgesi `SecretField`,
// Karar 10), Yayınlar (uzak adlar; çip listesi + metin girişi, lookup yok — Karar 13), Durum ve slot, Oluşturma seçenekleri
// (yalnız create; alter'da çizilmez — Karar 13/14), Seçenekler (sürüme bağlı alanlar hep görünür, etiketin yanında sürüm
// ipucu — Karar 4), Yayınları yenile (yalnız alter; REFRESH PUBLICATION niyeti — Karar 15) ve engellemeyen uyarılar/notlar.
// Bağımlı alanları yalnız `subscriptionConnectPatch` / `subscriptionNoSlotPatch` değiştirir (Karar 14). `connectionMasked`,
// `passwordSet`, `editable`, `unsupported` formda yazılmaz; bağlantı dizgesinin değeri yalnız `SecretField`'in yerel
// sinyalinde ve denetleyicinin `secrets` haritasındadır (taslağa yalnız niyet girer; ekrandaki tek dizge sunucunun maskesidir).
// `editable = false` ya da `readOnly` sekme tamamen salt okunurdur (SecretField dahil). Kobalte yok; `subscription-model` ve
// `strings-subscription` yalnız bu dosyadan içe aktarılır (spec §16.1: ayrı parçaya bölünmesinler).
import { For, Show, createEffect, createMemo, createSignal, createUniqueId, type JSX } from "solid-js";
import { tsub } from "../../app/strings-subscription";
import type { SubscriptionDef } from "../../ipc/bindings/SubscriptionDef";
import { Button } from "../../ui/Button";
import { inputClass } from "../../ui/Field";
import { issuesFor, type FieldIssues } from "./designer-model";
import { CheckRow, CommentField, FieldRow, OwnerSelect, createFocusOnRequest, invalidClass, type FormProps } from "./FormParts";
import { exactIssues, normalizeEmpty, orphanRowIssues } from "./forms-model";
import { ReadOnlyReasons } from "./ReadOnlyReasons";
import { SecretField } from "./SecretField";
import {
  SUB_ORIGIN_VALUES, SUB_STREAMING_VALUES, SUB_SYNC_COMMIT_VALUES, addSubPublication, asSubscription, removeSubPublication,
  slotNameIssue, subscriptionConnectPatch, subscriptionCreateIntentFix, subscriptionNoSlotPatch, subscriptionNotes,
  subscriptionRefreshPatch, subscriptionWarnings,
} from "./subscription-model";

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

/** Alt denetimin kendi hatası yok (üst satır `issuesFor` ile alt yolları zaten gösterir; tekrarlanmasın). */
const NO_ISSUES: FieldIssues = { byPath: new Map(), general: [], generalPaths: [] };

/** Karar 4: sürüm ipucu etiketin yanında. */
const withVersion = (label: string, v: string) => `${label} (${v})`;

/** Değer listesinden `select` (`synchronous_commit`, `streaming`, `origin`); değerler olduğu gibi gösterilir. */
function ValueSelect<T extends string>(props: {
  label: string;
  path: string;
  issues: FieldIssues;
  hint?: string;
  values: readonly T[];
  value: T;
  disabled: boolean;
  onChange: (v: T) => void;
}) {
  return (
    <FieldRow label={props.label} path={props.path} issues={props.issues} hint={props.hint}>
      {(f) => (
        <select
          id={f.id}
          class={inputClass + invalidClass(f.invalid)}
          aria-describedby={f.describedBy}
          aria-invalid={f.invalid}
          disabled={props.disabled}
          onChange={(ev) => {
            const v = props.values.find((x) => x === ev.currentTarget.value);
            if (v !== undefined) props.onChange(v);
          }}
        >
          <For each={props.values}>
            {(v) => (
              <option value={v} selected={v === props.value}>
                {v}
              </option>
            )}
          </For>
        </select>
      )}
    </FieldRow>
  );
}

export default function SubscriptionForm(props: FormProps) {
  const draft = () => asSubscription(props.model.draft);
  const original = () => asSubscription(props.model.original);
  const alter = () => props.model.mode === "alter";
  const mode = () => (alter() ? "alter" : "create") as "create" | "alter";
  /** Sekme salt okunur ya da tanım düzenlenemez: her denetim kapalı (SecretField dahil). */
  const locked = () => props.readOnly || !(draft()?.editable ?? true);
  /**
   * Taslağın güncel hâli üzerinde işlem; sonuç tanımın tamamıdır (REFRESH kapatılınca anahtar silinebilsin). Create'te
   * bağlantı dizgesi niyeti her düzenlemede `set`e sabitlenir (`subscriptionCreateIntentFix`).
   */
  const update = (f: (d: SubscriptionDef & { kind: "subscription" }) => SubscriptionDef & { kind: "subscription" }) =>
    props.designer.edit(props.tabId, (x) => {
      const prev = asSubscription(x);
      if (!prev) return x;
      const next = f(prev);
      const fix = subscriptionCreateIntentFix(next, mode());
      return fix ? { ...next, ...fix } : next;
    });
  const patch = (p: Partial<SubscriptionDef>) => update((x) => ({ ...x, ...p, kind: "subscription" }));
  let nameEl: HTMLInputElement | undefined;
  createFocusOnRequest(props, "name", () => nameEl);

  // Create niyet koruması: taslak herhangi bir yoldan `set` dışına düşerse (create'te radio grubu yoktur; alan kaybolur ve
  // form kilitlenirdi) hemen düzeltilir. Düzenlenemeyen sekmede `edit` etkisizdir.
  createEffect(() => {
    const d = draft();
    if (!d || locked() || subscriptionCreateIntentFix(d, mode()) === null) return;
    update((x) => x);
  });

  const [pubInput, setPubInput] = createSignal("");
  const pubInputId = createUniqueId();
  const pubErrId = createUniqueId();
  const maskId = createUniqueId();
  const maskHintId = createUniqueId();

  return (
    <Show when={draft()}>
      {(d) => {
        const warnings = createMemo(() => subscriptionWarnings(alter() ? original() : null, d()));
        const notes = createMemo(() => (alter() ? subscriptionNotes(original(), d()) : []));
        const slotWarning = () => {
          const k = d().noSlot ? null : slotNameIssue(d().slotName ?? "");
          return k ? tsub.slotIssue[k] : null;
        };
        const refreshOn = () => d().refreshPublication !== undefined;
        /** Karar 14: `connect = false` (yalnız create) iken bağımlı kutular kapalı. */
        const noConnect = () => !alter() && !d().connect;
        const pubListErrors = () => [
          ...exactIssues(props.issues, "publications"),
          ...orphanRowIssues(props.issues, "publications", d().publications.length),
        ];
        const addPub = () => {
          const name = pubInput();
          if (locked() || name.trim() === "" || d().publications.includes(name)) return;
          update((x) => ({ ...x, publications: addSubPublication(x.publications, name) }));
          setPubInput("");
        };
        return (
          <form class="flex max-w-3xl flex-col gap-5" onSubmit={(ev) => ev.preventDefault()}>
            <ReadOnlyReasons def={d()} />
            <ListErrors messages={issuesFor(props.issues, "object")} />
            <p role="note" class="rounded border border-border px-3 py-2 text-xs text-muted">
              {tsub.info}
            </p>

            <Section title={tsub.sections.general}>
              <FieldRow label={alter() ? tsub.rename : tsub.name} path="name" issues={props.issues}>
                {(f) => (
                  <input
                    id={f.id}
                    ref={nameEl}
                    class={inputClass + invalidClass(f.invalid)}
                    autocomplete="off"
                    spellcheck={false}
                    required
                    aria-required="true"
                    placeholder={tsub.namePlaceholder}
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

            <Section title={tsub.sections.connection}>
              {/* Karar 11: yalnız sunucunun maskelediği dizge gösterilir; ham değer hiçbir zaman burada değildir. */}
              <Show when={alter()}>
                <Show
                  when={d().connectionMasked}
                  fallback={
                    <p role="note" class="text-xs text-muted">
                      {tsub.maskedUnreadable}
                    </p>
                  }
                >
                  {(masked) => (
                    <div class="flex flex-col gap-1">
                      <label for={maskId} class="text-xs text-muted">
                        {tsub.masked}
                      </label>
                      <input
                        id={maskId}
                        class={`${inputClass} font-mono text-muted`}
                        readOnly
                        aria-readonly="true"
                        aria-describedby={maskHintId}
                        spellcheck={false}
                        value={masked()}
                      />
                      <span id={maskHintId} class="text-xs text-muted">
                        {tsub.maskedHint}
                      </span>
                    </div>
                  )}
                </Show>
              </Show>
              <SecretField
                {...props}
                kind="connection"
                mode={mode()}
                path="connection"
                intent={d().connection}
                passwordSet={alter() ? d().passwordSet : null}
                disabled={locked()}
                onIntent={(c) => patch({ connection: c })}
              />
            </Section>

            <Section title={tsub.sections.publications}>
              <div
                class="flex flex-col gap-2"
                role="group"
                aria-label={tsub.publications.label}
                aria-describedby={pubListErrors().length > 0 ? pubErrId : undefined}
              >
                <Show
                  when={d().publications.length > 0}
                  fallback={<p class="text-[13px] text-muted">{tsub.publications.empty}</p>}
                >
                  <ul role="list" aria-label={tsub.publications.label} class="flex flex-wrap gap-1.5">
                    <For each={d().publications}>
                      {(p, i) => {
                        const errId = createUniqueId();
                        const errs = () => issuesFor(props.issues, `publications[${i()}]`);
                        return (
                          <li class="flex flex-col gap-0.5">
                            <span class="inline-flex h-6 items-center gap-1 rounded-full border border-border px-2 font-mono text-[12px]">
                              {p}
                              <button
                                type="button"
                                class="text-muted hover:text-danger focus-visible:text-danger disabled:opacity-50"
                                aria-label={tsub.publications.remove(p)}
                                aria-describedby={errs().length > 0 ? errId : undefined}
                                disabled={locked()}
                                onClick={() => {
                                  const k = i();
                                  update((x) => ({ ...x, publications: removeSubPublication(x.publications, k) }));
                                }}
                              >
                                ×
                              </button>
                            </span>
                            <Show when={errs().length > 0}>
                              <span id={errId} class="text-xs text-danger">
                                {errs().join(" ")}
                              </span>
                            </Show>
                          </li>
                        );
                      }}
                    </For>
                  </ul>
                </Show>
                <div class="grid grid-cols-1 items-end gap-2 sm:grid-cols-[1fr_auto]">
                  <div class="flex flex-col gap-1">
                    <label for={pubInputId} class="text-xs text-muted">
                      {tsub.publications.label}
                    </label>
                    <input
                      id={pubInputId}
                      class={inputClass}
                      autocomplete="off"
                      spellcheck={false}
                      placeholder={tsub.publications.placeholder}
                      disabled={locked()}
                      value={pubInput()}
                      onInput={(ev) => setPubInput(ev.currentTarget.value)}
                      onKeyDown={(ev) => {
                        if (ev.key === "Enter") {
                          ev.preventDefault();
                          addPub();
                        }
                      }}
                    />
                  </div>
                  <Button
                    type="button"
                    disabled={locked() || pubInput().trim() === "" || d().publications.includes(pubInput())}
                    onClick={addPub}
                  >
                    {tsub.publications.add}
                  </Button>
                </div>
                <ListErrors id={pubErrId} messages={pubListErrors()} />
              </div>
            </Section>

            <Section title={tsub.sections.state}>
              <CheckRow
                label={tsub.enabled}
                path="enabled"
                issues={props.issues}
                checked={d().enabled}
                disabled={locked() || d().noSlot || noConnect()}
                onChange={(v) => patch({ enabled: v })}
              />
              <CheckRow
                label={tsub.noSlot}
                path="noSlot"
                issues={props.issues}
                checked={d().noSlot}
                disabled={locked()}
                onChange={(v) => update((x) => ({ ...x, ...subscriptionNoSlotPatch(x, v, mode(), alter() ? original() : null) }))}
              />
              <FieldRow
                label={tsub.slotName}
                path="slotName"
                issues={props.issues}
                warning={slotWarning()}
              >
                {(f) => (
                  <input
                    id={f.id}
                    class={`${inputClass} font-mono${invalidClass(f.invalid)}`}
                    autocomplete="off"
                    spellcheck={false}
                    placeholder={alter() ? undefined : tsub.slotPlaceholder}
                    aria-describedby={f.describedBy}
                    aria-invalid={f.invalid}
                    disabled={locked() || d().noSlot}
                    value={d().slotName ?? ""}
                    onInput={(ev) => patch({ slotName: normalizeEmpty(ev.currentTarget.value) })}
                  />
                )}
              </FieldRow>
            </Section>

            {/* Karar 13: oluşturma seçenekleri katalogda saklanmaz; alter'da hiç çizilmez. */}
            <Show when={!alter()}>
              <Section title={tsub.sections.create}>
                <fieldset class="flex flex-col gap-2">
                  <legend class="mb-1 text-xs text-muted">{tsub.create.legend}</legend>
                  <CheckRow
                    label={tsub.create.connect}
                    path="connect"
                    issues={props.issues}
                    checked={d().connect}
                    disabled={locked()}
                    onChange={(v) => update((x) => ({ ...x, ...subscriptionConnectPatch(x, v) }))}
                  />
                  <CheckRow
                    label={tsub.create.createSlot}
                    path="createSlot"
                    issues={props.issues}
                    checked={d().createSlot}
                    disabled={locked() || noConnect() || d().noSlot}
                    onChange={(v) => patch({ createSlot: v })}
                  />
                  <CheckRow
                    label={tsub.create.copyData}
                    path="copyData"
                    issues={props.issues}
                    checked={d().copyData}
                    disabled={locked() || noConnect()}
                    onChange={(v) => patch({ copyData: v })}
                  />
                  <CheckRow
                    label={tsub.create.twoPhase}
                    path="twoPhase"
                    issues={props.issues}
                    checked={d().twoPhase}
                    disabled={locked()}
                    onChange={(v) => patch({ twoPhase: v })}
                  />
                </fieldset>
              </Section>
            </Show>

            <Section title={tsub.sections.options}>
              <ValueSelect
                label={tsub.options.synchronousCommit}
                path="synchronousCommit"
                issues={props.issues}
                values={SUB_SYNC_COMMIT_VALUES}
                value={d().synchronousCommit}
                disabled={locked()}
                onChange={(v) => patch({ synchronousCommit: v })}
              />
              <CheckRow
                label={withVersion(tsub.options.binary, tsub.version.pg14)}
                path="binary"
                issues={props.issues}
                checked={d().binary}
                disabled={locked()}
                onChange={(v) => patch({ binary: v })}
              />
              <ValueSelect
                label={withVersion(tsub.options.streaming, tsub.version.pg14)}
                path="streaming"
                issues={props.issues}
                hint={tsub.options.streamingHint}
                values={SUB_STREAMING_VALUES}
                value={d().streaming}
                disabled={locked()}
                onChange={(v) => patch({ streaming: v })}
              />
              <CheckRow
                label={withVersion(tsub.options.disableOnError, tsub.version.pg15)}
                path="disableOnError"
                issues={props.issues}
                checked={d().disableOnError}
                disabled={locked()}
                onChange={(v) => patch({ disableOnError: v })}
              />
              <ValueSelect
                label={withVersion(tsub.options.origin, tsub.version.pg16)}
                path="origin"
                issues={props.issues}
                hint={tsub.options.originHint}
                values={SUB_ORIGIN_VALUES}
                value={d().origin}
                disabled={locked()}
                onChange={(v) => patch({ origin: v })}
              />
              <CheckRow
                label={withVersion(tsub.options.passwordRequired, tsub.version.pg16)}
                path="passwordRequired"
                issues={props.issues}
                hint={tsub.options.passwordRequiredHint}
                checked={d().passwordRequired}
                disabled={locked()}
                onChange={(v) => patch({ passwordRequired: v })}
              />
              <CheckRow
                label={withVersion(tsub.options.runAsOwner, tsub.version.pg16)}
                path="runAsOwner"
                issues={props.issues}
                checked={d().runAsOwner}
                disabled={locked()}
                onChange={(v) => patch({ runAsOwner: v })}
              />
              <CheckRow
                label={withVersion(tsub.options.failover, tsub.version.pg17)}
                path="failover"
                issues={props.issues}
                hint={tsub.options.failoverHint}
                checked={d().failover}
                disabled={locked()}
                onChange={(v) => patch({ failover: v })}
              />
              {/* §15.2: two_phase yalnız oluşturmada; alter'da salt okunur. */}
              <Show when={alter()}>
                <CheckRow
                  label={tsub.create.twoPhase}
                  path="twoPhase"
                  issues={props.issues}
                  hint={tsub.options.twoPhaseAlter}
                  checked={d().twoPhase}
                  disabled={true}
                  onChange={() => {}}
                />
              </Show>
            </Section>

            {/* Karar 15: REFRESH PUBLICATION yalnız alter niyetidir (create'te alan hatası olurdu). */}
            <Show when={alter()}>
              <Section title={tsub.sections.refresh}>
                <CheckRow
                  label={tsub.refresh.label}
                  path="refreshPublication"
                  issues={props.issues}
                  checked={refreshOn()}
                  disabled={locked()}
                  onChange={(v) => update((x) => subscriptionRefreshPatch(x, v))}
                />
                <Show when={d().refreshPublication}>
                  {(r) => (
                    <div class="ml-5">
                      <CheckRow
                        label={tsub.refresh.copyData}
                        path="refreshPublication.copyData"
                        issues={NO_ISSUES}
                        checked={r().copyData}
                        disabled={locked()}
                        onChange={(v) => update((x) => subscriptionRefreshPatch(x, true, v))}
                      />
                    </div>
                  )}
                </Show>
                <p role="note" class="text-xs text-warn-text">
                  {tsub.refresh.note}
                </p>
              </Section>
            </Show>

            <Show when={warnings().length > 0 || notes().length > 0}>
              <Section title={tsub.sections.notes}>
                <Show when={warnings().length > 0}>
                  <ul class="flex flex-col gap-1">
                    <For each={warnings()}>{(w) => <li class="text-xs text-warn-text">{tsub.warnings[w]}</li>}</For>
                  </ul>
                </Show>
                <Show when={notes().length > 0}>
                  <ul role="note" class="flex flex-col gap-1">
                    <For each={notes()}>{(n) => <li class="text-xs text-warn-text">{tsub.notes[n]}</li>}</For>
                  </ul>
                </Show>
              </Section>
            </Show>
          </form>
        );
      }}
    </Show>
  );
}
