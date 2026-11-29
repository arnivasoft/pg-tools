// CSV IPC sarmalayıcıları (spec §13.1). Tembel: yalnız CsvDialogs parçası içe aktarır.
import type { CsvEvent } from "../../ipc/bindings/CsvEvent";
import type { CsvExportRequest } from "../../ipc/bindings/CsvExportRequest";
import type { CsvFormat } from "../../ipc/bindings/CsvFormat";
import type { CsvImportRequest } from "../../ipc/bindings/CsvImportRequest";
import type { CsvPlan } from "../../ipc/bindings/CsvPlan";
import type { CsvPreview } from "../../ipc/bindings/CsvPreview";
import type { CsvSummary } from "../../ipc/bindings/CsvSummary";
import type { CsvTarget } from "../../ipc/bindings/CsvTarget";
import type { ObjectRef } from "../../ipc/bindings/ObjectRef";
import { call, channel } from "../../ipc/commands";

export const csvCommands = {
  csvInspect: (path: string, format: CsvFormat) => call<CsvPreview>("csv_inspect", { path, format }),
  csvTarget: (serverId: string, databaseOid: number, object: ObjectRef) => call<CsvTarget>("csv_target", { serverId, databaseOid, object }),
  csvImportPlan: (serverId: string, databaseOid: number, request: CsvImportRequest) => call<CsvPlan>("csv_import_plan", { serverId, databaseOid, request }),
  csvImportStart: (serverId: string, databaseOid: number, request: CsvImportRequest, jobId: string, confirmed: boolean, confirmedProduction: boolean, onEvent: (e: CsvEvent) => void) =>
    call<CsvSummary>("csv_import_start", { serverId, databaseOid, request, jobId, confirmed, confirmedProduction, onEvent: channel(onEvent) }),
  csvExportStart: (serverId: string, databaseOid: number, request: CsvExportRequest, jobId: string, onEvent: (e: CsvEvent) => void) =>
    call<CsvSummary>("csv_export_start", { serverId, databaseOid, request, jobId, onEvent: channel(onEvent) }),
  csvCancel: (jobId: string) => call<null>("csv_cancel", { jobId }),
};
export type CsvApi = typeof csvCommands;
