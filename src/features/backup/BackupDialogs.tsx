// Yedekleme / geri yükleme diyalogları (tembel parça; Plan 27). Tek örnek: `job.mode` hangi diyaloğun açık olduğunu söyler.
// Ana modülleri (`app/strings`, `explorer/*`, `tree-model`, `designer/*`, `maintenance/*`) içe aktarmaz: api/ağaç/bildirim App'ten
// props ile gelir. Durum denetleyicilerdedir; bileşenler yalnız çizer.
// Plan 33b: CSV kipleri (`csvImport`/`csvExport`) bu parçadan tembel `CsvDialogs` parçasına yönlenir (`routeJob`); CSV parçası
// yedekleme/sorgu/veri modüllerini içe aktarmaz, gerekenleri burada `CsvDialogDeps` olarak kurulur.
import { open, save } from "@tauri-apps/plugin-dialog";
import { createEffect, createMemo, createSignal, lazy, on, onCleanup, Show, Suspense, untrack, type Accessor } from "solid-js";
import type { ToastKind } from "../../app/toast-model";
import type { ServerConfig } from "../../ipc/bindings/ServerConfig";
import type { TreeNode } from "../../ipc/bindings/TreeNode";
import type { Api } from "../../ipc/commands";
import { ddlCommands } from "../../ipc/ddl-commands";
import { settingsCommands } from "../../ipc/settings-commands";
import type { CsvDialogDeps } from "../csv/CsvDialogs";
import type { ToolDialogMode } from "../explorer/actions";
import { backupCommands } from "./backup-commands";
import { createBackupController, createRestoreController, type BackupControllerDeps } from "./backup-controller";
import { BackupDialog } from "./BackupDialog";
import { routeJob } from "./job-route";
import { makePicker } from "./picker";
import { RestoreDialog } from "./RestoreDialog";

/** `ExplorerController`'ın yalnız ihtiyaç duyulan kısmı (tür içe aktarımı; çalışma zamanı bağımlılığı yok). */
type ExplorerRefresh = { refresh: (id: string) => Promise<void> };

const CsvDialogs = lazy(() => import("../csv/CsvDialogs").then((m) => ({ default: m.CsvDialogs })));

export interface BackupDialogDeps {
  api: Pick<Api, "listServers" | "listChildren">;
  /** Explorer ağacı: düğüm kimliğinden sunucu/veritabanı/kapsam, sunucu `detail`'i sürüm, `flags.locked` kilit. */
  tree: Accessor<{ nodes: Map<string, TreeNode>; parent: Map<string, string>; children: Map<string, string[]> }>;
  /** Sorgu denetleyicisinin sunucu listesi (üretim etiketi ve ad için). */
  query: { servers: () => ServerConfig[] };
  connect: (serverId: string) => Promise<boolean>;
  notify: (text: string, kind: ToastKind) => void;
  refreshInspector?: () => void;
  explorer: ExplorerRefresh;
}

export function BackupDialogs(props: { job: { mode: ToolDialogMode; nodeId: string } | null; deps: BackupDialogDeps; onClose: () => void }) {
  const deps = untrack(() => props.deps);
  const common: BackupControllerDeps = {
    // Yedekleme komutları bu parçada (backup-commands.ts); ortak komutlar App'ten gelir.
    api: { ...deps.api, ...backupCommands, ...settingsCommands, ddlTargetOf: ddlCommands.ddlTargetOf, ddlLookup: ddlCommands.ddlLookup },
    tree: () => deps.tree(),
    servers: () => deps.query.servers(),
    connect: deps.connect,
    refreshNodes: (ids) => {
      // Sırayla (üstten alta): üst liste önce yenilenir. Yenileme hatası işi etkilemez.
      void (async () => {
        for (const id of ids) {
          try {
            await deps.explorer.refresh(id);
          } catch {
            /* sonraki liste yine denenir */
          }
        }
      })();
    },
    refreshInspector: deps.refreshInspector,
    notify: deps.notify,
    pick: makePicker({ save: (o) => save(o as Parameters<typeof save>[0]), open: (o) => open(o as Parameters<typeof open>[0]) }),
    onClosed: () => props.onClose(),
    newId: () => crypto.randomUUID(),
    now: () => Date.now(),
    setTimer: (fn, ms) => setTimeout(fn, ms),
    clearTimer: (h) => clearTimeout(h as ReturnType<typeof setTimeout>),
  };
  const backupCtl = createBackupController(common);
  const restoreCtl = createRestoreController(common);
  const csvDeps: CsvDialogDeps = {
    servers: () => deps.query.servers(),
    connect: deps.connect,
    ddlTargetOf: ddlCommands.ddlTargetOf,
    dialog: { open: (o) => open(o as Parameters<typeof open>[0]), save: (o) => save(o as Parameters<typeof save>[0]) },
    reveal: (p) => backupCommands.backupReveal(p),
    notify: deps.notify,
    refreshInspector: deps.refreshInspector,
    newId: common.newId,
    now: common.now,
    setTimer: common.setTimer,
    clearTimer: common.clearTimer,
  };

  const route = createMemo(() => routeJob(props.job));
  const [csvEverOpened, setCsvEverOpened] = createSignal(false);
  createEffect(() => route().csv !== null && setCsvEverOpened(true));

  createEffect(
    on(
      () => props.job,
      (job) => {
        const r = routeJob(job);
        if (r.backup !== null) {
          restoreCtl.close();
          backupCtl.open(r.backup);
        } else if (r.restore !== null) {
          backupCtl.close();
          restoreCtl.open(r.restore);
        } else {
          // `csv` doluyken ya da iş yokken yedekleme ve geri yükleme kapalıdır.
          backupCtl.close();
          restoreCtl.close();
        }
      },
    ),
  );
  onCleanup(() => {
    backupCtl.close();
    restoreCtl.close();
  });

  return (
    <>
      <BackupDialog ctl={backupCtl} />
      <RestoreDialog ctl={restoreCtl} tree={() => deps.tree()} />
      <Show when={csvEverOpened()}>
        <Suspense>
          <CsvDialogs job={route().csv} deps={csvDeps} onClose={() => props.onClose()} />
        </Suspense>
      </Show>
    </>
  );
}
