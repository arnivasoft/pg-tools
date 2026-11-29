import { For, Match, Show, Switch } from "solid-js";
import { t } from "../../app/strings";
import { toPayload } from "../../ipc/errors";
import type { PropertySection } from "../../ipc/bindings/PropertySection";

export function PropertiesView(props: { sections: PropertySection[] }) {
  return (
    <div class="flex flex-col gap-4 p-3">
      <For each={props.sections}>
        {(section) => (
          <section>
            <h3 class="mb-1 text-xs font-semibold uppercase tracking-wide text-muted">{section.title}</h3>
            <dl class="grid grid-cols-[minmax(120px,max-content)_1fr] gap-x-4 gap-y-1">
              <For each={section.rows}>
                {(row) => (
                  <>
                    <dt class="text-muted">{row.label}</dt>
                    <dd class="m-0 break-words select-text">{row.value}</dd>
                  </>
                )}
              </For>
            </dl>
          </section>
        )}
      </For>
    </div>
  );
}

/** Özellikler sekmesinin durumları (hata / yükleniyor / boş / bölümler). Inspector'dan bu tembel parçaya taşındı
 * (Plan 42 Karar 9 telafisi C1); hata görünümü Inspector `ErrorView` biçiminin kopyasıdır. Hata önce denetlenir. */
export function PropertiesPanel(props: { error: unknown; data: PropertySection[] | undefined }) {
  return (
    <Switch>
      <Match when={props.error}>
        {(error) => (
          <div class="p-3 text-danger">
            <p>{toPayload(error()).message}</p>
            <Show when={toPayload(error()).detail}>
              {(detail) => <p class="mt-1 text-xs opacity-80">{detail()}</p>}
            </Show>
          </div>
        )}
      </Match>
      <Match when={props.data === undefined}>
        <p class="p-3 text-muted">{t.inspector.loading}</p>
      </Match>
      <Match when={props.data?.length === 0}>
        <p class="p-3 text-muted">{t.inspector.noProperties}</p>
      </Match>
      <Match when={props.data}>{(sections) => <PropertiesView sections={sections()} />}</Match>
    </Switch>
  );
}
