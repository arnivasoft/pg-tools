import { Copy } from "lucide-solid";
import { Match, Show, Suspense, Switch, createMemo, createResource, createSignal, lazy } from "solid-js";
import { createDebounced } from "../../app/debounce";
import { t } from "../../app/strings";
import type { ToastKind } from "../../app/toast-model";
import type { ErrorPayload } from "../../ipc/bindings/ErrorPayload";
import type { TreeNode } from "../../ipc/bindings/TreeNode";
import { commands } from "../../ipc/commands";
import { toPayload } from "../../ipc/errors";
import { TabStrip, TabStripPanel } from "../../ui/TabStrip";
import type { Explorer } from "../explorer/explorer-store";
import type { DepsMode } from "./deps-model";
import { hasDeps, shownTab } from "./deps-kinds";
import { forNode } from "./for-node";
import { inspectorRevision } from "./inspector-revision";
import { kindLabel } from "./labels";

const DdlView = lazy(() => import("./DdlView"));
const DdlCopy = lazy(() => import("./DdlView").then((m) => ({ default: m.DdlCopy })));
// PropertiesView ve DepsView tek tembel parçada: tek __vite__mapDeps girdisi (Plan 42 Karar 9 Aday A).
const loadViews = () => import("./inspector-views");
const PropertiesPanel = lazy(() => loadViews().then((m) => ({ default: m.PropertiesPanel })));
const DepsView = lazy(() => loadViews().then((m) => ({ default: m.DepsView })));

function ErrorView(props: { error: unknown }) {
  const payload = (): ErrorPayload => toPayload(props.error);
  return (
    <div class="p-3 text-danger">
      <p>{payload().message}</p>
      <Show when={payload().detail}>
        <p class="mt-1 text-xs opacity-80">{payload().detail}</p>
      </Show>
    </div>
  );
}

const Muted = (props: { text: string }) => <p class="p-3 text-muted">{props.text}</p>;

// Sabit sekme nesneleri: TabStrip'in `For`'u öğeleri kimlikle karşılaştırır; seçim değişince düğmeler (ve odak) korunur.
const TABS = [
  { value: "properties", label: t.inspector.properties },
  { value: "ddl", label: t.inspector.ddl },
];
const TABS_DEPS = [...TABS, { value: "deps", label: t.inspector.deps }, { value: "dependents", label: t.inspector.dependents }];

export function Inspector(props: { explorer: Explorer; notify: (text: string, kind: ToastKind) => void }) {
  const [tab, setTab] = createSignal("properties");
  const selected = createDebounced(() => props.explorer.selectedNode(), 150);

  // Backend çağrısı oturum kaybıyla başarısız olursa ağaç da sunucuyu bağlantısız göstermeli.
  const guarded = async <T,>(id: string, call: () => Promise<T>): Promise<T> => {
    try {
      return await call();
    } catch (e) {
      const payload = toPayload(e);
      if (!props.explorer.controller.sessionLost(id, payload)) props.explorer.controller.nodeGone(id, payload);
      throw e;
    }
  };

  // Kaynak `[id, sayaç]`: uygulama sonrası `refreshInspector` aynı düğümü de yeniden okutur. Kimlik önce memo ile
  // tekilleştirilir: ağaç yenilemesi düğüm nesnesini (aynı kimlikle) değiştirdiğinde yeni demet, dolayısıyla gereksiz
  // istek oluşmaz (`createResource` kaynağı kimlik eşitliğiyle karşılaştırır).
  const selectedId = createMemo(() => selected()?.id);
  const ddlId = createMemo(() => (tab() === "ddl" ? selectedId() : undefined));
  const keyed = (id: string | undefined) => (id === undefined ? undefined : ([id, inspectorRevision()] as const));
  const [properties] = createResource(
    () => keyed(selectedId()),
    async ([id]) => ({ id, value: await guarded(id, () => commands.getProperties(id)) }),
  );
  const [ddl] = createResource(
    () => keyed(ddlId()),
    async ([id]) => ({ id, value: await guarded(id, () => commands.getDdl(id)) }),
  );

  // Hatalı bir resource'un `.latest` değeri okunursa Solid hatayı fırlatır; bu yüzden önce `.error` kontrol edilir.
  // Değer yalnızca şu an seçili düğümü üreten istekten geliyorsa geçerlidir (aksi halde "yükleniyor").
  const propsData = () => forNode(properties.error ? undefined : properties.latest, selected()?.id);
  const ddlText = () => forNode(ddl.error ? undefined : ddl.latest, selected()?.id);

  // Bağımlılık panelleri: seçili olmayan panel DOM'dan kalktığı için gizli sekme istek atmaz (Karar 2). Düğüm erişimci
  // olarak geçer ve yalnız DepsView prop'unun içinde okunur: düğüm değişince panel yeniden kurulmaz, yalnız prop güncellenir.
  const deps = (value: string, mode: DepsMode, node: () => TreeNode) => (
    <TabStripPanel value={value} class="min-h-0 flex-1 overflow-auto">
      <Suspense fallback={<Muted text={t.inspector.loading} />}>
        <DepsView
          mode={mode}
          node={node()}
          rev={inspectorRevision()}
          guard={guarded}
          explorer={props.explorer}
          notify={props.notify}
        />
      </Suspense>
    </TabStripPanel>
  );

  return (
    <Show when={selected()} fallback={<Muted text={t.inspector.nothingSelected} />}>
      {(node) => (
        <div class="flex h-full flex-col">
          <div class="flex h-9 shrink-0 items-center gap-2 border-b border-border px-3">
            <span class="min-w-0 truncate font-semibold" title={node().label}>{node().label}</span>
            <span class="shrink-0 whitespace-nowrap text-muted">· {kindLabel(node().kind)}</span>
            <div class="flex-1" />
            <Show when={tab() === "ddl" && ddlText()}>
              {(text) => (
                <Suspense>
                  <DdlCopy text={text()}>
                    <Copy size={14} />
                  </DdlCopy>
                </Suspense>
              )}
            </Show>
          </div>
          <TabStrip
            value={shownTab(tab(), node().kind)}
            onChange={setTab}
            class="min-h-0 flex-1"
            tabs={hasDeps(node().kind) ? TABS_DEPS : TABS}
          >
            <TabStripPanel value="properties" class="min-h-0 flex-1 overflow-auto">
              <Suspense fallback={<Muted text={t.inspector.loading} />}>
                <PropertiesPanel error={properties.error} data={propsData()} />
              </Suspense>
            </TabStripPanel>
            <TabStripPanel value="ddl" class="relative min-h-0 flex-1">
              <Switch>
                <Match when={ddl.error}>
                  <ErrorView error={ddl.error} />
                </Match>
                <Match when={ddlText() === undefined}>
                  <Muted text={t.inspector.loading} />
                </Match>
                <Match when={ddlText() === ""}>
                  <Muted text={t.inspector.noDdl} />
                </Match>
                <Match when={ddlText()}>
                  {(text) => (
                    <Suspense fallback={<Muted text={t.inspector.loading} />}>
                      <DdlView text={text()} />
                    </Suspense>
                  )}
                </Match>
              </Switch>
            </TabStripPanel>
            {deps("deps", "dependencies", node)}
            {deps("dependents", "dependents", node)}
          </TabStrip>
        </div>
      )}
    </Show>
  );
}
