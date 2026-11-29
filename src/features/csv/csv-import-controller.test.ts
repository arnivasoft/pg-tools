vi.mock("solid-js", async () => await import("solid-js/dist/solid.js" as string));

import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { tc } from "../../app/strings-csv";
import type { CsvFormat } from "../../ipc/bindings/CsvFormat";
import type { CsvPreview } from "../../ipc/bindings/CsvPreview";
import type { CsvTarget } from "../../ipc/bindings/CsvTarget";
import type { DataColumn } from "../../ipc/bindings/DataColumn";
import type { DdlTarget } from "../../ipc/bindings/DdlTarget";
import type { ObjectRef } from "../../ipc/bindings/ObjectRef";
import type { ServerConfig } from "../../ipc/bindings/ServerConfig";
import { DEFAULT_FORM } from "./csv-format-model";
import { __resetCsvMemory, memoryKey, rememberImport } from "./csv-memory";
import { createImportController, INSPECT_DELAY_MS, type CsvImportDeps } from "./csv-import-controller";

// ---- Sahte veriler ----------------------------------------------------------------------------------------------

const TABLE: ObjectRef = { kind: "table", oid: 42 };
const ddl = (p: Partial<DdlTarget> = {}): DdlTarget =>
  ({ serverId: "S1", databaseOid: 5, object: TABLE, create: null, focus: null, refreshNodeId: null, ...p });
const col = (name: string, p: Partial<DataColumn> = {}): DataColumn => ({
  attnum: 1, name, typeOid: 23, typeDisplay: "integer", notNull: false, hasDefault: false, identity: "none",
  generated: false, insertable: true, updatable: true, ...p,
});
const target = (cols: DataColumn[] = [col("id"), col("ad"), col("yas")]): CsvTarget => ({
  source: {
    object: TABLE, schema: "public", name: "kisi", relkind: "table", columns: cols, key: null, canSelect: true, canInsert: true,
    canUpdate: true, canDelete: true, locked: false, editable: true, readOnlyReason: null, fingerprint: "f1",
  } as CsvTarget["source"],
  production: false, rlsActive: false, canTruncate: true,
});
const preview = (p: Partial<CsvPreview> = {}): CsvPreview => ({
  fileSize: 100, fileStamp: { size: 100, modifiedMs: 1 }, suggested: { encoding: "UTF8", delimiter: "," }, bom: false,
  fieldCount: 3, header: ["id", "ad", "yas"],
  rows: [{ record: 1, line: 2, cells: [] }], shapeErrors: [], invalidBytes: false, truncated: false, emptyLinesSkipped: 0, ...p,
});
const err = (code: string, message = "hata", p: { detail?: string | null; hint?: string | null } = {}) =>
  ({ code, message, detail: p.detail ?? null, hint: p.hint ?? null });
const server = (): ServerConfig => ({
  id: "S1", name: "Ana", group: null, host: "h", port: 5432, maintenanceDb: "postgres", username: "u", savePassword: false,
  ssl: {} as ServerConfig["ssl"], color: null, label: null, readOnlyLock: false,
});

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

function setup() {
  const api = {
    csvInspect: vi.fn(async (_p: string, _f: CsvFormat): Promise<CsvPreview> => preview()),
    csvTarget: vi.fn(async (_s: string, _d: number, _o: ObjectRef): Promise<CsvTarget> => target()),
    csvImportPlan: vi.fn(async () => { throw new Error("Task 4"); }),
    csvImportStart: vi.fn(async () => { throw new Error("Task 5"); }),
    csvCancel: vi.fn(async () => null),
  };
  const order: string[] = [];
  const ddlTargetOf = vi.fn(async (_n: string) => { order.push("ddl"); return ddl(); });
  const connect = vi.fn(async (_s: string) => { order.push("connect"); return true; });
  api.csvTarget.mockImplementation(async () => { order.push("target"); return target(); });
  const pickFile = vi.fn<() => Promise<string | null>>(async () => "C:\\veri\\kisi.csv");
  const onClosed = vi.fn();
  const deps: CsvImportDeps = {
    api: api as unknown as CsvImportDeps["api"],
    ddlTargetOf, connect, servers: () => [server()], pickFile, onClosed,
    newId: () => "J1", now: () => 0,
    setTimer: (fn, ms) => setTimeout(fn, ms),
    clearTimer: (h) => clearTimeout(h as ReturnType<typeof setTimeout>),
  };
  return { deps, api, ddlTargetOf, connect, pickFile, onClosed, order };
}

let dispose: (() => void) | null = null;
function make(s: ReturnType<typeof setup>) {
  return createRoot((d) => {
    dispose = d;
    return createImportController(s.deps);
  });
}
beforeEach(() => {
  vi.useFakeTimers();
  __resetCsvMemory();
});
afterEach(() => {
  dispose?.();
  dispose = null;
  vi.useRealTimers();
});
const flush = () => vi.advanceTimersByTimeAsync(0);

async function ready(s = setup()) {
  const c = make(s);
  await c.open("tbl");
  return { s, c };
}
async function picked(s = setup()) {
  const r = await ready(s);
  await r.c.pickFile();
  await flush();
  s.api.csvInspect.mockClear();
  return r;
}

// ---- open ---------------------------------------------------------------------------------------------------------

describe("open", () => {
  it("ddlTargetOf → connect → csvTarget sırası ve bağımsız değişkenler; sunucu adı", async () => {
    const { s, c } = await ready();
    expect(s.order).toEqual(["ddl", "connect", "target"]);
    expect(s.ddlTargetOf).toHaveBeenCalledWith("tbl");
    expect(s.connect).toHaveBeenCalledWith("S1");
    expect(s.api.csvTarget).toHaveBeenCalledWith("S1", 5, TABLE);
    const st = c.state()!;
    expect(st.phase).toBe("ready");
    expect(st.step).toBe(1);
    expect(st.serverName).toBe("Ana");
    expect(st.target?.source.name).toBe("kisi");
    expect(st.form).toEqual(DEFAULT_FORM);
  });

  it("tablo dışı nesne → loadError", async () => {
    const s = setup();
    s.ddlTargetOf.mockResolvedValue(ddl({ object: { kind: "view", oid: 9 } }));
    const { c } = await ready(s);
    expect(c.state()?.phase).toBe("loadError");
    expect(c.state()?.loadError).toBe(tc.errors.onlyTable);
    expect(s.connect).not.toHaveBeenCalled();
  });

  it("connect false → loadError", async () => {
    const s = setup();
    s.connect.mockResolvedValue(false);
    const { c } = await ready(s);
    expect(c.state()?.phase).toBe("loadError");
    expect(c.state()?.loadError).toBe(tc.errors.notConnected);
    expect(s.api.csvTarget).not.toHaveBeenCalled();
  });

  it("csvTarget not_connected → bir kez connect + yeniden deneme", async () => {
    const s = setup();
    s.api.csvTarget.mockRejectedValueOnce(err("not_connected"));
    const { c } = await ready(s);
    expect(s.connect).toHaveBeenCalledTimes(2);
    expect(s.api.csvTarget).toHaveBeenCalledTimes(2);
    expect(c.state()?.phase).toBe("ready");
  });

  it("ikinci not_connected → loadError", async () => {
    const s = setup();
    s.api.csvTarget.mockRejectedValue(err("not_connected", "bağlı değil"));
    const { c } = await ready(s);
    expect(s.connect).toHaveBeenCalledTimes(2);
    expect(s.api.csvTarget).toHaveBeenCalledTimes(2);
    expect(c.state()?.phase).toBe("loadError");
    expect(c.state()?.loadError).toBe("bağlı değil");
  });

  it("hatırlanan biçim DEFAULT_FORM yerine kullanılır", async () => {
    const form = { ...DEFAULT_FORM, delimiter: ";" as const, encoding: "WIN1254" as const };
    rememberImport(memoryKey("S1", 5, 42), { form, skipped: new Set() });
    const { c } = await ready();
    expect(c.state()?.form).toEqual(form);
  });
});

// ---- pickFile -----------------------------------------------------------------------------------------------------

describe("pickFile", () => {
  it("null → değişiklik yok", async () => {
    const s = setup();
    s.pickFile.mockResolvedValue(null);
    const { c } = await ready(s);
    const before = c.state();
    await c.pickFile();
    await flush();
    expect(c.state()).toBe(before);
    expect(s.api.csvInspect).not.toHaveBeenCalled();
  });

  it("yol → csvInspect hemen; öneri aynıysa tek çağrı; başarıda step 2", async () => {
    const { s, c } = await ready();
    await c.pickFile();
    await flush();
    expect(s.api.csvInspect).toHaveBeenCalledTimes(1);
    expect(s.api.csvInspect).toHaveBeenCalledWith("C:\\veri\\kisi.csv", {
      delimiter: ",", quote: "\"", escape: "\"", header: true, nullString: "", encoding: "UTF8",
    });
    const st = c.state()!;
    expect(st.path).toBe("C:\\veri\\kisi.csv");
    expect(st.step).toBe(2);
    expect(st.preview?.fieldCount).toBe(3);
  });

  it("öneri farklı → biçime uygulanır ve yeni biçimle bir kez daha (toplam 2)", async () => {
    const s = setup();
    s.api.csvInspect.mockResolvedValue(preview({ suggested: { encoding: "WIN1254", delimiter: ";" } }));
    const { c } = await ready(s);
    await c.pickFile();
    await flush();
    expect(s.api.csvInspect).toHaveBeenCalledTimes(2);
    expect(s.api.csvInspect.mock.calls[1][1]).toMatchObject({ delimiter: ";", encoding: "WIN1254" });
    expect(c.state()?.form.delimiter).toBe(";");
    expect(c.state()?.form.encoding).toBe("WIN1254");
    expect(c.state()?.step).toBe(2);
  });

  it("sonraki biçim değişikliğinde öneri uygulanmaz", async () => {
    const s = setup();
    const { c } = await picked(s);
    s.api.csvInspect.mockResolvedValue(preview({ suggested: { encoding: "LATIN5", delimiter: "|" } }));
    c.setForm({ nullString: "NA" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(s.api.csvInspect).toHaveBeenCalledTimes(1);
    expect(c.state()?.form.delimiter).toBe(",");
    expect(c.state()?.form.encoding).toBe("UTF8");
  });

  it("invalid_source → previewError { message, hint }, step 1", async () => {
    const s = setup();
    s.api.csvInspect.mockRejectedValue(err("invalid_source", "Dosya okunamadı.", { hint: "Dosya başka bir uygulamada açık olabilir." }));
    const { c } = await ready(s);
    await c.pickFile();
    await flush();
    const st = c.state()!;
    expect(st.previewError).toEqual({ message: "Dosya okunamadı.", hint: "Dosya başka bir uygulamada açık olabilir." });
    expect(st.step).toBe(1);
    expect(st.preview).toBeNull();
    expect(st.previewBusy).toBe(false);
  });
});

// ---- setForm ------------------------------------------------------------------------------------------------------

describe("setForm", () => {
  it("200 ms gecikme", async () => {
    const { s, c } = await picked();
    c.setForm({ nullString: "NA" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS - 1);
    expect(s.api.csvInspect).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(s.api.csvInspect).toHaveBeenCalledTimes(1);
    expect(s.api.csvInspect.mock.calls[0][1]).toMatchObject({ nullString: "NA" });
  });

  it("art arda iki değişiklik tek çağrı", async () => {
    const { s, c } = await picked();
    c.setForm({ nullString: "NA" });
    await vi.advanceTimersByTimeAsync(100);
    c.setForm({ delimiter: ";" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(s.api.csvInspect).toHaveBeenCalledTimes(1);
    expect(s.api.csvInspect.mock.calls[0][1]).toMatchObject({ nullString: "NA", delimiter: ";" });
  });

  it("geçersiz biçimde çağrı yok, formIssues dolu", async () => {
    const { s, c } = await picked();
    c.setForm({ quote: "" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS * 2);
    expect(s.api.csvInspect).not.toHaveBeenCalled();
    // Kaçış "tırnakla aynı" olduğundan o da boş kalır: iki alan hatası.
    expect(c.state()?.formIssues).toEqual([
      { path: "format.quote", message: tc.errors.QUOTE_MSG },
      { path: "format.escape", message: tc.errors.ESCAPE_MSG },
    ]);
    expect(c.state()?.preview).not.toBeNull();
  });

  it("eski nesil yanıtı yok sayılır", async () => {
    const { s, c } = await picked();
    const first = deferred<CsvPreview>();
    const second = deferred<CsvPreview>();
    s.api.csvInspect.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    c.setForm({ nullString: "A" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    c.setForm({ nullString: "B" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(s.api.csvInspect).toHaveBeenCalledTimes(2);
    second.resolve(preview({ fieldCount: 2, header: ["x", "y"] }));
    await flush();
    first.resolve(preview({ fieldCount: 4, header: ["a", "b", "c", "d"] }));
    await flush();
    expect(c.state()?.preview?.fieldCount).toBe(2);
    expect(c.state()?.previewBusy).toBe(false);
  });

  it("invalid_request detail format.quote → serverIssues", async () => {
    const { s, c } = await picked();
    s.api.csvInspect.mockRejectedValueOnce(err("invalid_request", "Tırnak hatası", { detail: "format.quote" }));
    c.setForm({ nullString: "NA" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(c.state()?.serverIssues).toEqual([{ path: "format.quote", message: "Tırnak hatası" }]);
    expect(c.state()?.previewBusy).toBe(false);
  });
});

// ---- Eşleme kurulumu ---------------------------------------------------------------------------------------------

describe("eşleme kurulumu", () => {
  it("başlıklı önizleme → autoMapByName", async () => {
    const s = setup();
    s.api.csvInspect.mockResolvedValue(preview({ header: ["ad", "bilinmez", "ID"] }));
    const { c } = await picked(s);
    expect(c.state()?.mapping).toEqual(["ad", null, "id"]);
    expect(c.state()?.ambiguous).toEqual([]);
  });

  it("başlıksız → mapByOrder", async () => {
    const s = setup();
    s.api.csvInspect.mockResolvedValue(preview({ header: null, fieldCount: 2 }));
    const { c } = await picked(s);
    expect(c.state()?.mapping).toEqual(["id", "ad"]);
  });

  it("hatırlanan atla kararı uygulanır", async () => {
    rememberImport(memoryKey("S1", 5, 42), { form: DEFAULT_FORM, skipped: new Set(["ad"]) });
    const { c } = await picked();
    expect(c.state()?.mapping).toEqual(["id", null, "yas"]);
  });

  it("fieldCount değişmezse kullanıcı eşlemesi korunur, değişince yeniden kurulur", async () => {
    const { s, c } = await picked();
    // setMapping Task 4'te gelir; korunma, eşleme dizisinin aynı nesne kalmasıyla (yeniden kurulmamasıyla) sınanır.
    const kept = c.state()!.mapping;
    c.setForm({ nullString: "NA" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(s.api.csvInspect).toHaveBeenCalledTimes(1);
    expect(c.state()?.mapping).toBe(kept);
    s.api.csvInspect.mockResolvedValue(preview({ fieldCount: 2, header: ["id", "ad"] }));
    c.setForm({ nullString: "N" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(c.state()?.mapping).toEqual(["id", "ad"]);
  });
});

// ---- Adım geçişleri ve kapatma ------------------------------------------------------------------------------------

describe("next/back", () => {
  it("1→2 önizleme olmadan olmaz", async () => {
    const { c } = await ready();
    c.next();
    expect(c.state()?.step).toBe(1);
  });

  it("2→3 koşulları; back 3→2→1", async () => {
    const { c } = await picked();
    expect(c.state()?.step).toBe(2);
    c.back();
    expect(c.state()?.step).toBe(1);
    c.next();
    expect(c.state()?.step).toBe(2);
    c.setForm({ quote: "" });
    c.next();
    expect(c.state()?.step).toBe(2);
    c.setForm({ quote: "'" });
    c.next();
    expect(c.state()?.step).toBe(3);
    c.back();
    expect(c.state()?.step).toBe(2);
  });

  it("fieldCount 0 → 3. adıma geçilmez", async () => {
    const s = setup();
    s.api.csvInspect.mockResolvedValue(preview({ fieldCount: 0, header: null, rows: [] }));
    const { c } = await picked(s);
    expect(c.state()?.step).toBe(2);
    c.next();
    expect(c.state()?.step).toBe(2);
  });
});

describe("requestClose", () => {
  it("çalışmayan işte onClosed ve state null", async () => {
    const { s, c } = await picked();
    c.requestClose();
    expect(s.onClosed).toHaveBeenCalledTimes(1);
    expect(c.state()).toBeNull();
  });

  it("kapatıldıktan sonra bekleyen önizleme yanıtı durum yazmaz", async () => {
    const { s, c } = await picked();
    c.setForm({ nullString: "NA" });
    c.requestClose();
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(s.api.csvInspect).not.toHaveBeenCalled();
    expect(c.state()).toBeNull();
  });

  it("answerClose(false) soruyu kapatır", async () => {
    const { c } = await picked();
    c.answerClose(false);
    expect(c.state()?.closeAsk).toBe(false);
  });
});
