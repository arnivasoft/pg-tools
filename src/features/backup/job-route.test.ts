import { describe, expect, it } from "vitest";
import { routeJob } from "./job-route";

describe("routeJob (Plan 33b)", () => {
  it("null → hepsi null", () => {
    expect(routeJob(null)).toEqual({ backup: null, restore: null, csv: null });
  });
  it("backup / restore → yalnız ilgili alan", () => {
    expect(routeJob({ mode: "backup", nodeId: "a" })).toEqual({ backup: "a", restore: null, csv: null });
    expect(routeJob({ mode: "restore", nodeId: "b" })).toEqual({ backup: null, restore: "b", csv: null });
  });
  it("csvImport / csvExport → yalnız csv (kip ve düğüm aynen)", () => {
    expect(routeJob({ mode: "csvImport", nodeId: "t1" })).toEqual({ backup: null, restore: null, csv: { mode: "csvImport", nodeId: "t1" } });
    expect(routeJob({ mode: "csvExport", nodeId: "t2" })).toEqual({ backup: null, restore: null, csv: { mode: "csvExport", nodeId: "t2" } });
  });
});
