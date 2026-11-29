import { beforeEach, describe, expect, it, vi } from "vitest";

const call = vi.fn(async (..._a: unknown[]) => null);
const channel = vi.fn((fn: unknown) => ({ ch: fn }));
vi.mock("../../ipc/commands", () => ({
  call: (...a: unknown[]) => call(...a),
  channel: (fn: unknown) => channel(fn),
}));

import { csvCommands } from "./csv-commands";

const obj = { kind: "table", schema: "public", name: "t", oid: 1 } as never;
const fmt = { delimiter: ",", quote: "\"", escape: "\"", header: true, nullString: "", encoding: "UTF8" } as const;
const keys = (i: number) => Object.keys(call.mock.calls[0][i === 0 ? 1 : 1] as object).sort();

describe("csvCommands", () => {
  beforeEach(() => {
    call.mockClear();
    channel.mockClear();
  });

  it("csvInspect", async () => {
    await csvCommands.csvInspect("C:\\a.csv", fmt);
    expect(call).toHaveBeenCalledWith("csv_inspect", { path: "C:\\a.csv", format: fmt });
    expect(keys(0)).toEqual(["format", "path"]);
  });
  it("csvTarget", async () => {
    await csvCommands.csvTarget("s1", 5, obj);
    expect(call).toHaveBeenCalledWith("csv_target", { serverId: "s1", databaseOid: 5, object: obj });
    expect(keys(0)).toEqual(["databaseOid", "object", "serverId"]);
  });
  it("csvImportPlan", async () => {
    const request = { r: 1 } as never;
    await csvCommands.csvImportPlan("s1", 5, request);
    expect(call).toHaveBeenCalledWith("csv_import_plan", { serverId: "s1", databaseOid: 5, request });
    expect(keys(0)).toEqual(["databaseOid", "request", "serverId"]);
  });
  it("csvImportStart", async () => {
    const request = { r: 1 } as never;
    const onEvent = vi.fn();
    await csvCommands.csvImportStart("s1", 5, request, "j1", true, false, onEvent);
    expect(channel).toHaveBeenCalledWith(onEvent);
    expect(call).toHaveBeenCalledWith("csv_import_start", {
      serverId: "s1", databaseOid: 5, request, jobId: "j1", confirmed: true, confirmedProduction: false, onEvent: { ch: onEvent },
    });
    expect(keys(0)).toEqual(["confirmed", "confirmedProduction", "databaseOid", "jobId", "onEvent", "request", "serverId"]);
  });
  it("csvExportStart", async () => {
    const request = { r: 2 } as never;
    const onEvent = vi.fn();
    await csvCommands.csvExportStart("s1", 5, request, "j2", onEvent);
    expect(channel).toHaveBeenCalledWith(onEvent);
    expect(call).toHaveBeenCalledWith("csv_export_start", { serverId: "s1", databaseOid: 5, request, jobId: "j2", onEvent: { ch: onEvent } });
    expect(keys(0)).toEqual(["databaseOid", "jobId", "onEvent", "request", "serverId"]);
  });
  it("csvCancel", async () => {
    await csvCommands.csvCancel("j3");
    expect(call).toHaveBeenCalledWith("csv_cancel", { jobId: "j3" });
    expect(keys(0)).toEqual(["jobId"]);
  });
});
