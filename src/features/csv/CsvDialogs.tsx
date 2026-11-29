// CSV içe/dışa aktarma diyalogları (tembel parça; Plan 33b). Yalnız `BackupDialogs` parçasından dinamik içe aktarılır.
// Rolldown kuralı (Karar 5): yalnız `features/csv/*`, `app/strings-csv`, `ui/Dialog|Button|Field`, `ipc/commands`, `ipc/errors`,
// `solid-js`, `lucide-solid` ve `ipc/bindings/*` türlerini içe aktarır; yedekleme/sorgu/veri/explorer modüllerinin gerekenleri
// `BackupDialogs`'tan props (`CsvDialogDeps`) ile gelir. İskelet: gövdeyi Task 3 (içe aktarma) ve Task 6 (dışa aktarma) doldurur.
import type { JSX } from "solid-js";
import { tc } from "../../app/strings-csv";
import type { ToastKind } from "../../app/toast-model";
import type { DdlTarget } from "../../ipc/bindings/DdlTarget";
import type { ServerConfig } from "../../ipc/bindings/ServerConfig";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";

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
  return (
    <Dialog
      open={props.job !== null}
      onOpenChange={(o) => o || props.onClose()}
      title={props.job?.mode === "csvExport" ? tc.exportTitle : tc.importTitle}
      footer={<Button onClick={() => props.onClose()}>{tc.close}</Button>}
    >
      <p class="text-[13px] text-muted">{tc.preparing}</p>
    </Dialog>
  );
}
