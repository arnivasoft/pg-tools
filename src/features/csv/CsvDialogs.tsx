// CSV içe/dışa aktarma diyalogları (tembel parça; Plan 33b). Yalnız `BackupDialogs` parçasından dinamik içe aktarılır.
// Rolldown kuralı (Karar 5): yalnız `features/csv/*`, `app/strings-csv`, `ui/Dialog|Button|Field`, `ipc/commands`, `ipc/errors`,
// `solid-js`, `lucide-solid` ve `ipc/bindings/*` türlerini içe aktarır; yedekleme/sorgu/veri/explorer modüllerinin gerekenleri
// `BackupDialogs`'tan props (`CsvDialogDeps`) ile gelir.
import { createEffect, on, onCleanup, type JSX } from "solid-js";
import { tc } from "../../app/strings-csv";
import type { ToastKind } from "../../app/toast-model";
import type { DdlTarget } from "../../ipc/bindings/DdlTarget";
import type { ServerConfig } from "../../ipc/bindings/ServerConfig";
import { csvCommands } from "./csv-commands";
import { createExportController } from "./csv-export-controller";
import { createImportController } from "./csv-import-controller";
import { CsvExportDialog } from "./CsvExportDialog";
import { CsvImportDialog } from "./CsvImportDialog";

export interface CsvDialogDeps {
  /** Ad (başlık, üretim ad yazdırma): `deps.query.servers()`. */
  servers: () => ServerConfig[];
  connect: (serverId: string) => Promise<boolean>;
  /** `ddlCommands.ddlTargetOf`. */
  ddlTargetOf: (nodeId: string) => Promise<DdlTarget>;
  /** `@tauri-apps/plugin-dialog` `open`/`save`. */
  dialog: { open(o: unknown): Promise<string | string[] | null>; save(o: unknown): Promise<string | null> };
  /** `backupCommands.backupReveal`. */
  reveal: (path: string) => Promise<unknown>;
  notify: (text: string, kind: ToastKind) => void;
  refreshInspector?: () => void;
  newId: () => string;
  now: () => number;
  setTimer: (fn: () => void, ms: number) => unknown;
  clearTimer: (h: unknown) => void;
}

export function CsvDialogs(props: { job: { mode: "csvImport" | "csvExport"; nodeId: string } | null; deps: CsvDialogDeps; onClose: () => void }): JSX.Element {
  const d = props.deps;
  const importCtl = createImportController({
    api: csvCommands,
    ddlTargetOf: (id) => d.ddlTargetOf(id),
    connect: (id) => d.connect(id),
    servers: () => d.servers(),
    pickFile: async () => {
      const r = await d.dialog.open({
        multiple: false,
        directory: false,
        filters: [{ name: tc.file.filterCsv, extensions: ["csv", "txt", "tsv"] }, { name: tc.file.filterAll, extensions: ["*"] }],
      });
      return Array.isArray(r) ? (r[0] ?? null) : r;
    },
    refreshInspector: () => d.refreshInspector?.(),
    newId: () => d.newId(),
    now: () => d.now(),
    setTimer: (fn, ms) => d.setTimer(fn, ms),
    clearTimer: (h) => d.clearTimer(h),
    onClosed: () => props.onClose(),
  });
  onCleanup(() => importCtl.dispose());

  const exportCtl = createExportController({
    api: csvCommands,
    ddlTargetOf: (id) => d.ddlTargetOf(id),
    connect: (id) => d.connect(id),
    servers: () => d.servers(),
    pickSave: (defaultName) => d.dialog.save({ defaultPath: defaultName, filters: [{ name: tc.file.filterCsv, extensions: ["csv"] }] }),
    reveal: (path) => d.reveal(path),
    notify: (text, kind) => d.notify(text, kind),
    newId: () => d.newId(),
    now: () => d.now(),
    setTimer: (fn, ms) => d.setTimer(fn, ms),
    clearTimer: (h) => d.clearTimer(h),
    onClosed: () => props.onClose(),
  });
  onCleanup(() => exportCtl.dispose());

  createEffect(
    on(
      () => (props.job?.mode === "csvImport" ? props.job.nodeId : null),
      (nodeId) => {
        if (nodeId !== null) void importCtl.open(nodeId);
        else if (importCtl.state() !== null) importCtl.dispose();
      },
    ),
  );
  createEffect(
    on(
      () => (props.job?.mode === "csvExport" ? props.job.nodeId : null),
      (nodeId) => {
        if (nodeId !== null) void exportCtl.open(nodeId);
        else if (exportCtl.state() !== null) exportCtl.dispose();
      },
    ),
  );

  return (
    <>
      <CsvImportDialog ctl={importCtl} />
      <CsvExportDialog ctl={exportCtl} />
    </>
  );
}
