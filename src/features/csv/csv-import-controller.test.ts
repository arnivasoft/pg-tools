vi.mock("solid-js", async () => await import("solid-js/dist/solid.js" as string));

import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { tc } from "../../app/strings-csv";
import type { CsvEvent } from "../../ipc/bindings/CsvEvent";
import type { CsvFormat } from "../../ipc/bindings/CsvFormat";
import type { CsvImportRequest } from "../../ipc/bindings/CsvImportRequest";
import type { CsvPlan } from "../../ipc/bindings/CsvPlan";
import type { CsvPreview } from "../../ipc/bindings/CsvPreview";
import type { CsvSummary } from "../../ipc/bindings/CsvSummary";
import type { CsvTarget } from "../../ipc/bindings/CsvTarget";
import type { DataColumn } from "../../ipc/bindings/DataColumn";
import type { DdlTarget } from "../../ipc/bindings/DdlTarget";
import type { ObjectRef } from "../../ipc/bindings/ObjectRef";
import type { ServerConfig } from "../../ipc/bindings/ServerConfig";
import { DEFAULT_FORM } from "./csv-format-model";
import { __resetCsvMemory, importMemory, memoryKey, rememberImport } from "./csv-memory";
import { EMPTY_CHECKS, issueSlot } from "./csv-gate-model";
import { liveTexts } from "./csv-live";
import { createImportController, INSPECT_DELAY_MS, PLAN_DELAY_MS, type CsvImportDeps } from "./csv-import-controller";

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
const planOk = (p: Partial<CsvPlan> = {}): CsvPlan =>
  ({ statements: ["COPY public.kisi (id, ad, yas) FROM STDIN WITH (FORMAT csv)"], risk: "safe", notes: [], errors: [], ...p });
const server = (): ServerConfig => ({
  id: "S1", name: "Ana", group: null, host: "h", port: 5432, maintenanceDb: "postgres", username: "u", savePassword: false,
  ssl: {} as ServerConfig["ssl"], color: null, label: null, readOnlyLock: false,
});

const summaryOk = (p: Partial<CsvSummary> = {}): CsvSummary => ({
  outcome: "success", records: 3, rows: 3, bytes: 100, elapsedMs: 1500, truncated: false, error: null, failedRecord: null, hint: null,
  notes: [], outputPath: null, ...p,
});
type OnEvent = (e: CsvEvent) => void;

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
    csvImportPlan: vi.fn(async (_s: string, _d: number, _r: CsvImportRequest): Promise<CsvPlan> => planOk()),
    csvImportStart: vi.fn(
      async (_s: string, _d: number, _r: CsvImportRequest, _j: string, _c: boolean, _cp: boolean, _on: OnEvent): Promise<CsvSummary> =>
        summaryOk(),
    ),
    csvCancel: vi.fn(async (_j: string) => null),
  };
  const order: string[] = [];
  const ddlTargetOf = vi.fn(async (_n: string) => { order.push("ddl"); return ddl(); });
  const connect = vi.fn(async (_s: string) => { order.push("connect"); return true; });
  api.csvTarget.mockImplementation(async () => { order.push("target"); return target(); });
  const pickFile = vi.fn<() => Promise<string | null>>(async () => "C:\\veri\\kisi.csv");
  const onClosed = vi.fn();
  const refreshInspector = vi.fn();
  let ids = 0;
  const deps: CsvImportDeps = {
    api: api as unknown as CsvImportDeps["api"],
    ddlTargetOf, connect, servers: () => [server()], pickFile, onClosed, refreshInspector,
    newId: () => `J${++ids}`, now: () => 0,
    setTimer: (fn, ms) => setTimeout(fn, ms),
    clearTimer: (h) => clearTimeout(h as ReturnType<typeof setTimeout>),
  };
  return { deps, api, ddlTargetOf, connect, pickFile, onClosed, refreshInspector, order };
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
    // Önizleme sürerken geçilmez (Task 4 kararı); yanıt gelince geçilir.
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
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

// ---- Task 3 düzeltmeleri ------------------------------------------------------------------------------------------

describe("önizleme hata temizliği", () => {
  it("invalid_request previewError'u temizler", async () => {
    const { s, c } = await picked();
    s.api.csvInspect.mockRejectedValueOnce(err("invalid_source", "Dosya okunamadı."));
    c.setForm({ nullString: "A" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(c.state()?.previewError).not.toBeNull();
    s.api.csvInspect.mockRejectedValueOnce(err("invalid_request", "Dosya yolu mutlak olmalı.", { detail: "path" }));
    c.setForm({ nullString: "B" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(c.state()?.previewError).toBeNull();
    expect(c.state()?.serverIssues).toEqual([{ path: "path", message: "Dosya yolu mutlak olmalı." }]);
  });

  it("invalid_source eski biçim/yol serverIssues'ını temizler", async () => {
    const { s, c } = await picked();
    s.api.csvInspect.mockRejectedValueOnce(err("invalid_request", "Tırnak hatası", { detail: "format.quote" }));
    c.setForm({ nullString: "A" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(c.state()?.serverIssues).toHaveLength(1);
    s.api.csvInspect.mockRejectedValueOnce(err("invalid_source", "Dosya okunamadı.", { hint: "ipucu" }));
    // Biçim değişikliği serverIssues'ı zaten temizler; yeniden deneme yolu (pickFile değil) için doğrudan sınanır.
    c.setForm({ nullString: "B" });
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(c.state()?.serverIssues).toEqual([]);
    expect(c.state()?.previewError).toEqual({ message: "Dosya okunamadı.", hint: "ipucu" });
  });
});

// ---- 3. adım: plan, eşleme, seçenekler, onay ----------------------------------------------------------------------

async function atStep3(s = setup()) {
  const r = await picked(s);
  r.c.next();
  await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
  s.api.csvImportPlan.mockClear();
  return r;
}
const lastPlanRequest = (s: ReturnType<typeof setup>) => s.api.csvImportPlan.mock.calls.at(-1)?.[2];

describe("2→3 geçişi", () => {
  it("önizleme sürerken ya da önizleme hatasında 3. adıma geçilmez", async () => {
    const { s, c } = await picked();
    c.setForm({ nullString: "NA" });
    expect(c.state()?.previewBusy).toBe(true);
    c.next();
    expect(c.state()?.step).toBe(2);
    s.api.csvInspect.mockRejectedValueOnce(err("invalid_source", "Dosya okunamadı."));
    await vi.advanceTimersByTimeAsync(INSPECT_DELAY_MS);
    expect(c.state()?.previewError).not.toBeNull();
    c.next();
    expect(c.state()?.step).toBe(2);
    expect(s.api.csvImportPlan).not.toHaveBeenCalled();
  });
});

describe("plan", () => {
  it("3. adıma girişte 150 ms sonra; istek gövdesi birebir", async () => {
    const { s, c } = await picked();
    c.next();
    expect(c.state()?.step).toBe(3);
    expect(c.state()?.planBusy).toBe(true);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS - 1);
    expect(s.api.csvImportPlan).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(s.api.csvImportPlan).toHaveBeenCalledTimes(1);
    expect(s.api.csvImportPlan.mock.calls[0]).toEqual(["S1", 5, {
      path: "C:\\veri\\kisi.csv",
      fileStamp: { size: 100, modifiedMs: 1 },
      object: TABLE,
      fingerprint: "f1",
      format: { delimiter: ",", quote: "\"", escape: "\"", header: true, nullString: "", encoding: "UTF8" },
      mapping: ["id", "ad", "yas"],
      truncate: false,
      lockTimeoutMs: 5000,
    }]);
    expect(c.state()?.plan).toEqual(planOk());
    expect(c.state()?.planBusy).toBe(false);
  });

  it("eşleme, truncate ve kilit süresi değişince yeni plan; onaylar EMPTY_CHECKS", async () => {
    const { s, c } = await atStep3();
    c.setCheck("insert", true);
    expect(c.state()?.checks.insert).toBe(true);
    c.setMapping(1, null);
    expect(c.state()?.checks).toEqual(EMPTY_CHECKS);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(lastPlanRequest(s)?.mapping).toEqual(["id", null, "yas"]);

    c.setCheck("insert", true);
    c.setTruncate(true);
    expect(c.state()?.checks).toEqual(EMPTY_CHECKS);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(lastPlanRequest(s)?.truncate).toBe(true);

    c.setCheck("insert", true);
    c.setCheck("truncate", true);
    c.setLockTimeoutSec(30);
    expect(c.state()?.checks).toEqual(EMPTY_CHECKS);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(lastPlanRequest(s)?.lockTimeoutMs).toBe(30000);
    expect(s.api.csvImportPlan).toHaveBeenCalledTimes(3);
  });

  it("plan ifadeleri değişince onaylar sıfırlanır", async () => {
    const { s, c } = await atStep3();
    c.setCheck("insert", true);
    s.api.csvImportPlan.mockResolvedValueOnce(planOk({ statements: ["TRUNCATE public.kisi", "COPY …"], risk: "destructive" }));
    c.setTruncate(true);
    c.setCheck("insert", true);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(c.state()?.checks).toEqual(EMPTY_CHECKS);
  });

  it("eski nesil plan yanıtı yok sayılır", async () => {
    const { s, c } = await atStep3();
    const first = deferred<CsvPlan>();
    const second = deferred<CsvPlan>();
    s.api.csvImportPlan.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    c.setTruncate(true);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    c.setTruncate(false);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(s.api.csvImportPlan).toHaveBeenCalledTimes(2);
    second.resolve(planOk({ notes: ["ikinci"] }));
    await flush();
    first.resolve(planOk({ notes: ["birinci"] }));
    await flush();
    expect(c.state()?.plan?.notes).toEqual(["ikinci"]);
    expect(c.state()?.planBusy).toBe(false);
  });

  it("CsvPlan.errors mapping[1] → serverIssues", async () => {
    const s = setup();
    s.api.csvImportPlan.mockResolvedValue(planOk({ statements: [], errors: [{ path: "mapping[1]", message: "Kolon bulunamadı." }] }));
    const { c } = await atStep3(s);
    expect(c.state()?.serverIssues).toEqual([{ path: "mapping[1]", message: "Kolon bulunamadı." }]);
    // Seçicinin altında gösterilir (CsvImportDialog MappingSelect: issueSlot mappingAt).
    expect(issueSlot(c.state()!.serverIssues[0].path)).toEqual({ kind: "mappingAt", index: 1 });
    c.setCheck("insert", true);
    expect(c.gate().can).toBe(false);
    expect(c.gate().reason).toBe(tc.gate.reason.planErrors);
  });

  it("kolon düzeyi INSERT yetkisi (canInsert false, bir kolon insertable): plan istenir, noInsert yok (N1)", async () => {
    const s = setup();
    const t = target([col("id", { insertable: false }), col("ad"), col("yas", { insertable: false })]);
    t.source.canInsert = false;
    s.api.csvTarget.mockResolvedValue(t);
    const { c } = await atStep3(s);
    expect(c.gate().input.noInsert).toBe(false);
    c.setTruncate(true);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(s.api.csvImportPlan).toHaveBeenCalledTimes(1);
  });

  it("INSERT yetkisiz rol (csv_target: canInsert false, tüm kolonlar insertable false): plan istenmez, gerekçe noInsert (I1)", async () => {
    const s = setup();
    const t = target([col("id", { insertable: false }), col("ad", { insertable: false }), col("yas", { insertable: false })]);
    t.source.canInsert = false;
    s.api.csvTarget.mockResolvedValue(t);
    const { c } = await atStep3(s);
    expect(c.state()?.mapping).toEqual([null, null, null]);
    expect(s.api.csvImportPlan).not.toHaveBeenCalled();
    expect(c.state()?.plan).toBeNull();
    expect(c.state()?.planBusy).toBe(false);
    expect(c.gate().input.noInsert).toBe(true);
    c.setCheck("insert", true);
    expect(c.gate().can).toBe(false);
    expect(c.gate().reason).toBe(tc.gate.reason.noInsert);
    c.setTruncate(true);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(s.api.csvImportPlan).not.toHaveBeenCalled();
  });

  it("kısmi kolon yetkisi: yetkisiz kolon eşlenmez, başlatma kapısı açılabilir (I1)", async () => {
    const s = setup();
    s.api.csvTarget.mockResolvedValue(target([col("id"), col("ad", { insertable: false }), col("yas")]));
    const { c } = await atStep3(s);
    expect(c.state()?.mapping).toEqual(["id", null, "yas"]);
    expect(c.gate().input.noInsert).toBe(false);
    c.setCheck("insert", true);
    expect(c.gate().can).toBe(true);
  });

  it("plan_changed → notice table, hedef yeniden okunur, eşleme yeniden kurulur, plan yeniden istenir", async () => {
    const { s, c } = await atStep3();
    c.setMapping(0, null);
    s.api.csvImportPlan.mockRejectedValueOnce(err("plan_changed", "Tablo önizlemeden sonra değişti; lütfen yeniden önizleyin."));
    const t2 = target([col("id"), col("ad")]);
    t2.source.fingerprint = "f2";
    s.api.csvTarget.mockResolvedValue(t2);
    s.api.csvTarget.mockClear();
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(c.state()?.notice).toBe("table");
    expect(s.api.csvTarget).toHaveBeenCalledWith("S1", 5, TABLE);
    expect(c.state()?.target?.source.fingerprint).toBe("f2");
    expect(c.state()?.mapping).toEqual(["id", "ad", null]);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(s.api.csvImportPlan).toHaveBeenCalledTimes(2);
    expect(lastPlanRequest(s)).toMatchObject({ fingerprint: "f2", mapping: ["id", "ad", null] });
    expect(c.state()?.plan).toEqual(planOk());
    expect(c.state()?.notice).toBe("table");
    c.dismissNotice();
    expect(c.state()?.notice).toBeNull();
  });

  it("plan invalid_source → planError", async () => {
    const { s, c } = await atStep3();
    s.api.csvImportPlan.mockRejectedValueOnce(err("invalid_source", "Dosya okunamadı.", { hint: "açık" }));
    c.setTruncate(true);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(c.state()?.planError).toEqual({ message: "Dosya okunamadı.", hint: "açık" });
    expect(c.state()?.plan).toBeNull();
    expect(c.state()?.planBusy).toBe(false);
  });

  it("plan not_connected → bir kez connect + yeniden deneme", async () => {
    const { s, c } = await atStep3();
    s.connect.mockClear();
    s.api.csvImportPlan.mockRejectedValueOnce(err("not_connected"));
    c.setTruncate(true);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(s.connect).toHaveBeenCalledTimes(1);
    expect(s.api.csvImportPlan).toHaveBeenCalledTimes(2);
    expect(c.state()?.plan).toEqual(planOk());
  });

  it("geri dönünce bekleyen plan isteği gönderilmez", async () => {
    const { s, c } = await picked();
    c.next();
    c.back();
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS * 2);
    expect(s.api.csvImportPlan).not.toHaveBeenCalled();
    expect(c.state()?.planBusy).toBe(false);
  });
});

describe("kilit süresi", () => {
  it("0 → lockTimeoutMs 0", async () => {
    const { s, c } = await atStep3();
    c.setLockTimeoutSec(0);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(c.state()?.lockTimeoutMs).toBe(0);
    expect(lastPlanRequest(s)?.lockTimeoutMs).toBe(0);
  });

  it("601 ve ondalık → alan uyarısı, plan gönderilmez, başlatma kapalı; geçerli değer uyarıyı kaldırır", async () => {
    const { s, c } = await atStep3();
    for (const bad of [601, 1.5, -1, Number.NaN]) {
      c.setLockTimeoutSec(bad);
      expect(c.state()?.lockTimeoutIssue).toBe(tc.options.lockTimeoutRange);
      await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
      expect(s.api.csvImportPlan).not.toHaveBeenCalled();
      c.setCheck("insert", true);
      expect(c.gate().can).toBe(false);
      expect(c.gate().input.formIssues).toBe(1);
    }
    c.setLockTimeoutSec(600);
    expect(c.state()?.lockTimeoutIssue).toBeNull();
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(lastPlanRequest(s)?.lockTimeoutMs).toBe(600000);
  });
});

describe("eşleme düğmeleri", () => {
  it("setMapping belirsiz işaretini kaldırır", async () => {
    const s = setup();
    s.api.csvInspect.mockResolvedValue(preview({ header: ["id", "id", "yas"] }));
    const { c } = await atStep3(s);
    expect(c.state()?.ambiguous).toEqual([0, 1]);
    c.setMapping(0, "id");
    expect(c.state()?.mapping).toEqual(["id", null, "yas"]);
    expect(c.state()?.ambiguous).toEqual([1]);
  });

  it("remapByName başlıksızda etkisiz", async () => {
    const s = setup();
    s.api.csvInspect.mockResolvedValue(preview({ header: null }));
    const { c } = await atStep3(s);
    c.setMapping(0, null);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    s.api.csvImportPlan.mockClear();
    const before = c.state();
    c.remapByName();
    expect(c.state()).toBe(before);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(s.api.csvImportPlan).not.toHaveBeenCalled();
  });

  it("remapByName başlıkla otomatik eşlemeyi geri yükler", async () => {
    const { s, c } = await atStep3();
    c.setMapping(0, null);
    c.setMapping(2, "ad");
    c.remapByName();
    expect(c.state()?.mapping).toEqual(["id", "ad", "yas"]);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(lastPlanRequest(s)?.mapping).toEqual(["id", "ad", "yas"]);
  });

  it("mapByOrderNow mapByOrder sonucunu yazar", async () => {
    const s = setup();
    s.api.csvInspect.mockResolvedValue(preview({ header: ["yas", "x", "id"] }));
    const { c } = await atStep3(s);
    expect(c.state()?.mapping).toEqual(["yas", null, "id"]);
    c.mapByOrderNow();
    expect(c.state()?.mapping).toEqual(["id", "ad", "yas"]);
    expect(c.state()?.ambiguous).toEqual([]);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(lastPlanRequest(s)?.mapping).toEqual(["id", "ad", "yas"]);
  });

  it("yinelenen seçim duplicates'te ve gate kapalı", async () => {
    const { c } = await atStep3();
    c.setMapping(1, "id");
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    c.setCheck("insert", true);
    const g = c.gate();
    expect(g.input.mappingIssues).toBe(2);
    expect(g.can).toBe(false);
    expect(g.reason).toBe(tc.gate.reason.mapping);
  });
});

describe("gate", () => {
  it("onay kutusu işaretlenince başlatılabilir", async () => {
    const { c } = await atStep3();
    expect(c.gate().can).toBe(false);
    expect(c.gate().reason).toBe(tc.gate.reason.insert);
    c.setCheck("insert", true);
    expect(c.gate()).toMatchObject({ can: true, reason: null });
  });

  it("üretim + TRUNCATE: silme onayı ve sunucu adı istenir", async () => {
    const s = setup();
    s.api.csvTarget.mockResolvedValue({ ...target(), production: true });
    const { c } = await atStep3(s);
    c.setTruncate(true);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    c.setCheck("insert", true);
    expect(c.gate().reason).toBe(tc.gate.reason.truncate);
    c.setCheck("truncate", true);
    expect(c.gate().reason).toBe(tc.gate.reason.name);
    c.setTypedName("ana");
    expect(c.gate().can).toBe(false);
    c.setTypedName(" Ana ");
    expect(c.gate()).toMatchObject({ can: true, reason: null });
    expect(c.gate().input).toMatchObject({ production: true, truncate: true, serverName: "Ana" });
  });

  it("kilitli hedef: başlatma kapalı", async () => {
    const s = setup();
    const t = target();
    t.source.locked = true;
    s.api.csvTarget.mockResolvedValue(t);
    const { c } = await atStep3(s);
    c.setCheck("insert", true);
    expect(c.gate().can).toBe(false);
    expect(c.gate().reason).toBe(tc.gate.reason.locked);
  });

  it("3. adım dışında setCheck etkisiz", async () => {
    const { c } = await picked();
    c.setCheck("insert", true);
    expect(c.state()?.checks).toEqual(EMPTY_CHECKS);
  });
});

// ---- Task 4 inceleme düzeltmeleri ---------------------------------------------------------------------------------

describe("plan_changed yeniden yükleme sınırı", () => {
  it("art arda ikinci plan_changed hedefi yeniden okumaz, planError yazar", async () => {
    const { s, c } = await atStep3();
    const msg = "Tablo önizlemeden sonra değişti; lütfen yeniden önizleyin.";
    s.api.csvImportPlan.mockRejectedValueOnce(err("plan_changed", msg)).mockRejectedValueOnce(err("plan_changed", msg));
    s.api.csvTarget.mockClear();
    c.setTruncate(true);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(s.api.csvTarget).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(s.api.csvImportPlan).toHaveBeenCalledTimes(2);
    expect(s.api.csvTarget).toHaveBeenCalledTimes(1);
    expect(c.state()?.planError).toEqual({ message: msg, hint: null });
    expect(c.state()?.planBusy).toBe(false);
    // Kullanıcı değişikliği hakkı yeniler.
    s.api.csvImportPlan.mockRejectedValueOnce(err("plan_changed", msg));
    c.setTruncate(false);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(s.api.csvTarget).toHaveBeenCalledTimes(2);
  });

  it("hedef okunurken kullanıcı değişiklik yaparsa eşleme yeniden kurulmaz", async () => {
    const { s, c } = await atStep3();
    c.setMapping(0, null);
    s.api.csvImportPlan.mockRejectedValueOnce(err("plan_changed", "değişti"));
    const pending = deferred<CsvTarget>();
    s.api.csvTarget.mockReturnValueOnce(pending.promise);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(c.state()?.notice).toBe("table");
    c.setTruncate(true);
    const t2 = target([col("id"), col("ad")]);
    t2.source.fingerprint = "f2";
    pending.resolve(t2);
    await flush();
    expect(c.state()?.target?.source.fingerprint).toBe("f1");
    expect(c.state()?.mapping).toEqual([null, "ad", "yas"]);
  });
});

describe("setTypedName", () => {
  it("bildirimi siler", async () => {
    const { s, c } = await atStep3();
    s.api.csvImportPlan.mockRejectedValueOnce(err("plan_changed", "değişti"));
    c.setTruncate(true);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS * 2);
    expect(c.state()?.notice).toBe("table");
    c.setTypedName("A");
    expect(c.state()?.notice).toBeNull();
  });
});

// ---- Task 5: başlatma, ilerleme, iptal, sonuç ---------------------------------------------------------------------

async function startable(s = setup()) {
  const r = await atStep3(s);
  r.c.setCheck("insert", true);
  return r;
}
const startCall = (s: ReturnType<typeof setup>, i = 0) => s.api.csvImportStart.mock.calls[i];
const failedSummary = (record = 1): CsvSummary => summaryOk({
  outcome: "failed", rows: null, error: { sqlstate: "22P02", message: "invalid input", detail: null, hint: null },
  failedRecord: { record, line: 2, raw: "x,y,z", rawTruncated: false, column: "id" },
});

describe("start", () => {
  it("yalnız canStart iken", async () => {
    const { s, c } = await atStep3();
    await c.start();
    expect(s.api.csvImportStart).not.toHaveBeenCalled();
    expect(c.state()?.phase).toBe("ready");
  });

  it("bağımsız değişkenler: istek birebir, startFlags", async () => {
    const { s, c } = await startable();
    await c.start();
    const call = startCall(s);
    expect(call.slice(0, 6)).toEqual(["S1", 5, {
      path: "C:\\veri\\kisi.csv",
      fileStamp: { size: 100, modifiedMs: 1 },
      object: TABLE,
      fingerprint: "f1",
      format: { delimiter: ",", quote: "\"", escape: "\"", header: true, nullString: "", encoding: "UTF8" },
      mapping: ["id", "ad", "yas"],
      truncate: false,
      lockTimeoutMs: 5000,
    }, "J1", true, false]);
    expect(typeof call[6]).toBe("function");
    expect(c.state()?.phase).toBe("done");
    expect(c.state()?.summary).toEqual(summaryOk());
  });

  it("üretim + TRUNCATE: confirmedProduction ad eşleşince true", async () => {
    const s = setup();
    s.api.csvTarget.mockResolvedValue({ ...target(), production: true });
    const { c } = await atStep3(s);
    c.setTruncate(true);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    c.setCheck("insert", true);
    c.setCheck("truncate", true);
    c.setTypedName("Ana");
    await c.start();
    expect(startCall(s).slice(3, 6)).toEqual(["J1", true, true]);
    expect(startCall(s)[2].truncate).toBe(true);
  });

  it("iki ardışık başlatma farklı jobId", async () => {
    const { s, c } = await startable();
    s.api.csvImportStart.mockResolvedValueOnce(failedSummary());
    await c.start();
    expect(c.state()?.phase).toBe("done");
    c.backToSettings();
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    c.setCheck("insert", true);
    await c.start();
    expect(s.api.csvImportStart).toHaveBeenCalledTimes(2);
    expect(startCall(s, 0)[3]).toBe("J1");
    expect(startCall(s, 1)[3]).toBe("J2");
  });

  it("not_connected → connect + yeni jobId ile tek yeniden deneme", async () => {
    const { s, c } = await startable();
    s.connect.mockClear();
    s.api.csvImportStart.mockRejectedValueOnce(err("not_connected"));
    await c.start();
    expect(s.connect).toHaveBeenCalledTimes(1);
    expect(s.api.csvImportStart).toHaveBeenCalledTimes(2);
    expect(startCall(s, 1)[3]).not.toBe(startCall(s, 0)[3]);
    expect(c.state()?.phase).toBe("done");
  });

  it("ikinci not_connected → startError, ready", async () => {
    const { s, c } = await startable();
    s.api.csvImportStart.mockRejectedValue(err("not_connected", "bağlı değil"));
    await c.start();
    expect(s.api.csvImportStart).toHaveBeenCalledTimes(2);
    expect(c.state()?.phase).toBe("ready");
    expect(c.state()?.startError).toBe("bağlı değil");
  });

  it("olaylar phase/progress yazar; finished olayı durumu değiştirmez", async () => {
    const { s, c } = await startable();
    const run = deferred<CsvSummary>();
    let on: OnEvent = () => {};
    s.api.csvImportStart.mockImplementationOnce((_a, _b, _r, _j, _c, _p, ev) => { on = ev; return run.promise; });
    void c.start();
    await flush();
    expect(c.state()?.phase).toBe("running");
    expect(c.state()?.job).toMatchObject({ jobId: "J1", phase: null, bytes: 0, totalBytes: 100, records: 0 });
    on({ event: "started" });
    on({ event: "phase", phase: "copy" });
    expect(c.state()?.job?.phase).toBe("copy");
    on({ event: "progress", bytes: 50, totalBytes: 100, records: 2 });
    expect(c.state()?.job).toMatchObject({ bytes: 50, totalBytes: 100, records: 2 });
    on({ event: "finished", ...summaryOk({ outcome: "failed" }) });
    expect(c.state()?.phase).toBe("running");
    expect(c.state()?.summary).toBeNull();
    run.resolve(summaryOk());
    await flush();
    expect(c.state()?.phase).toBe("done");
    expect(c.state()?.summary?.outcome).toBe("success");
  });

  it("success → refreshInspector bir kez, biçim + atla kümesi hafızaya", async () => {
    const { s, c } = await atStep3();
    c.setMapping(1, null);
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    c.setCheck("insert", true);
    await c.start();
    expect(s.refreshInspector).toHaveBeenCalledTimes(1);
    const mem = importMemory(memoryKey("S1", 5, 42));
    expect(mem?.form).toEqual(c.state()?.form);
    expect([...(mem?.skipped ?? [])]).toEqual(["ad"]);
  });

  it("failed → hafıza yazılmaz, refreshInspector çağrılmaz", async () => {
    const { s, c } = await startable();
    s.api.csvImportStart.mockResolvedValueOnce(failedSummary());
    await c.start();
    expect(importMemory(memoryKey("S1", 5, 42))).toBeUndefined();
    expect(s.refreshInspector).not.toHaveBeenCalled();
  });

  it("unknown → refreshInspector bir kez (satırlar eklenmiş olabilir), hafıza yazılmaz (M6)", async () => {
    const { s, c } = await startable();
    s.api.csvImportStart.mockResolvedValueOnce(summaryOk({
      outcome: "unknown", rows: null, error: { sqlstate: null, message: "Sonuç bilinmiyor; tabloyu denetleyin.", detail: null, hint: null },
    }));
    await c.start();
    expect(c.state()?.phase).toBe("done");
    expect(s.refreshInspector).toHaveBeenCalledTimes(1);
    expect(importMemory(memoryKey("S1", 5, 42))).toBeUndefined();
  });

  it("file_changed → notice file, csvInspect hemen, ready, step korunur, onaylar sıfır (damga anahtarda)", async () => {
    const { s, c } = await startable();
    s.api.csvImportStart.mockRejectedValueOnce(err("file_changed", "Dosya önizlemeden sonra değişti; lütfen önizlemeyi yenileyin."));
    s.api.csvInspect.mockResolvedValue(preview({ fileStamp: { size: 120, modifiedMs: 2 }, fileSize: 120 }));
    await c.start();
    await flush();
    const st = c.state()!;
    expect(st.notice).toBe("file");
    expect(s.api.csvInspect).toHaveBeenCalledTimes(1);
    expect(st.phase).toBe("ready");
    expect(st.step).toBe(3);
    expect(st.preview?.fileStamp).toEqual({ size: 120, modifiedMs: 2 });
    expect(st.checks).toEqual(EMPTY_CHECKS);
    expect(st.job).toBeNull();
  });

  it("file_changed + başarısız yeniden önizleme → onaylar yine EMPTY_CHECKS", async () => {
    const { s, c } = await startable();
    expect(c.state()?.checks.insert).toBe(true);
    s.api.csvImportStart.mockRejectedValueOnce(err("file_changed", "Dosya önizlemeden sonra değişti; lütfen önizlemeyi yenileyin."));
    s.api.csvInspect.mockRejectedValueOnce(err("invalid_source", "Dosya okunamadı."));
    await c.start();
    await flush();
    const st = c.state()!;
    expect(st.notice).toBe("file");
    expect(st.previewError?.message).toBe("Dosya okunamadı.");
    expect(st.checks).toEqual(EMPTY_CHECKS);
    expect(c.gate().can).toBe(false);
  });

  it("plan_changed → notice table, hedef yenilenir", async () => {
    const { s, c } = await startable();
    s.api.csvImportStart.mockRejectedValueOnce(err("plan_changed", "değişti"));
    const t2 = target();
    t2.source.fingerprint = "f2";
    s.api.csvTarget.mockResolvedValue(t2);
    s.api.csvTarget.mockClear();
    await c.start();
    await flush();
    expect(s.api.csvTarget).toHaveBeenCalledTimes(1);
    expect(c.state()?.notice).toBe("table");
    expect(c.state()?.phase).toBe("ready");
    expect(c.state()?.target?.source.fingerprint).toBe("f2");
    await vi.advanceTimersByTimeAsync(PLAN_DELAY_MS);
    expect(lastPlanRequest(s)?.fingerprint).toBe("f2");
  });

  it("invalid_request detail mapping[2] → serverIssues", async () => {
    const { s, c } = await startable();
    s.api.csvImportStart.mockRejectedValueOnce(err("invalid_request", "Kolon bulunamadı.", { detail: "mapping[2]" }));
    await c.start();
    expect(c.state()?.serverIssues).toEqual([{ path: "mapping[2]", message: "Kolon bulunamadı." }]);
    expect(c.state()?.phase).toBe("ready");
  });

  it("locked → startError (+ ipucu), ready", async () => {
    const { s, c } = await startable();
    s.api.csvImportStart.mockRejectedValueOnce(err("locked", "Sunucu salt okunur kilitli; CSV içe aktarılamaz."));
    await c.start();
    expect(c.state()?.startError).toBe("Sunucu salt okunur kilitli; CSV içe aktarılamaz.");
    expect(c.state()?.phase).toBe("ready");
    c.setCheck("insert", true);
    s.api.csvImportStart.mockRejectedValueOnce(err("invalid_source", "Dosya okunamadı.", { hint: "Dosya başka bir uygulamada açık olabilir." }));
    await c.start();
    expect(c.state()?.startError).toBe("Dosya okunamadı. Dosya başka bir uygulamada açık olabilir.");
  });
});

async function running(s = setup()) {
  const r = await startable(s);
  const run = deferred<CsvSummary>();
  s.api.csvImportStart.mockImplementationOnce(() => run.promise);
  void r.c.start();
  await flush();
  return { ...r, run };
}

describe("cancel", () => {
  it("csvCancel(jobId) bir kez, cancelRequested", async () => {
    const { s, c, run } = await running();
    c.cancel();
    c.cancel();
    expect(s.api.csvCancel).toHaveBeenCalledTimes(1);
    expect(s.api.csvCancel).toHaveBeenCalledWith("J1");
    expect(c.state()?.cancelRequested).toBe(true);
    run.resolve(summaryOk({ outcome: "cancelled", rows: null, records: 0 }));
    await flush();
    expect(c.state()?.phase).toBe("done");
  });

  it("İptal et (kapatmadan) → status 'İptal ediliyor…' duyurulur", async () => {
    const { c } = await running();
    c.cancel();
    const st = c.state()!;
    expect(st.closing).toBe(false);
    const live = liveTexts({
      phase: "Yükleniyor", closeAsk: st.closeAsk, closing: st.closing, cancelRequested: st.cancelRequested,
      result: null, startError: null, loadError: null,
    });
    expect(live).toEqual({ status: tc.progress.cancelling, alert: "" });
  });

  it("erken iptal: dönüş beklenmeden cancel aynı jobId ile", async () => {
    const { s, c } = await startable();
    const run = deferred<CsvSummary>();
    s.api.csvImportStart.mockImplementationOnce(() => run.promise);
    void c.start();
    c.cancel();
    expect(s.api.csvCancel).toHaveBeenCalledTimes(1);
    await flush();
    expect(s.api.csvCancel.mock.calls[0][0]).toBe(startCall(s)[3]);
    run.resolve(summaryOk({ outcome: "cancelled", rows: null, records: 0, elapsedMs: 0 }));
    await flush();
    expect(c.state()?.summary?.outcome).toBe("cancelled");
  });

  it("csvCancel hatası yutulur", async () => {
    const { s, c } = await running();
    s.api.csvCancel.mockRejectedValueOnce(err("not_found"));
    c.cancel();
    await flush();
    expect(c.state()?.cancelRequested).toBe(true);
  });
});

describe("kapatma (çalışırken)", () => {
  it("requestClose → closeAsk; answerClose(false) kapatmaz", async () => {
    const { s, c } = await running();
    c.requestClose();
    expect(c.state()?.closeAsk).toBe(true);
    expect(s.onClosed).not.toHaveBeenCalled();
    c.answerClose(false);
    expect(c.state()?.closeAsk).toBe(false);
    expect(c.state()?.phase).toBe("running");
    expect(s.api.csvCancel).not.toHaveBeenCalled();
  });

  it("answerClose(true) → iptal + closing; dönüş gelince onClosed", async () => {
    const { s, c, run } = await running();
    c.requestClose();
    c.answerClose(true);
    expect(s.api.csvCancel).toHaveBeenCalledWith("J1");
    expect(c.state()?.closing).toBe(true);
    expect(c.state()?.closeAsk).toBe(false);
    expect(s.onClosed).not.toHaveBeenCalled();
    run.resolve(summaryOk({ outcome: "cancelled", rows: null }));
    await flush();
    expect(s.onClosed).toHaveBeenCalledTimes(1);
    expect(c.state()).toBeNull();
  });

  it("answerClose(true) sonrası geç iptal (success) → kapanmaz, sonuç ve not gösterilir, closing false (I2)", async () => {
    const { s, c, run } = await running();
    c.requestClose();
    c.answerClose(true);
    run.resolve(summaryOk({ notes: ["İptal geç kaldı; veri kaydedildi."] }));
    await flush();
    expect(s.onClosed).not.toHaveBeenCalled();
    const st = c.state()!;
    expect(st.phase).toBe("done");
    expect(st.closing).toBe(false);
    expect(st.summary?.outcome).toBe("success");
    expect(st.summary?.notes).toEqual(["İptal geç kaldı; veri kaydedildi."]);
    expect(s.refreshInspector).toHaveBeenCalledTimes(1);
    c.requestClose();
    expect(s.onClosed).toHaveBeenCalledTimes(1);
  });

  it.each(["failed", "unknown"] as const)("answerClose(true) sonrası %s → kapanmaz, sonuç görünür (I2)", async (outcome) => {
    const { s, c, run } = await running();
    c.answerClose(true);
    run.resolve(summaryOk({ outcome, rows: null, error: { sqlstate: null, message: "x", detail: null, hint: null } }));
    await flush();
    expect(s.onClosed).not.toHaveBeenCalled();
    expect(c.state()?.phase).toBe("done");
    expect(c.state()?.closing).toBe(false);
    expect(c.state()?.summary?.outcome).toBe(outcome);
  });

  it("closing iken komut hatası da kapatır", async () => {
    const { s, c, run } = await running();
    c.answerClose(true);
    run.reject(err("invalid_source", "Dosya okunamadı."));
    await flush();
    expect(s.onClosed).toHaveBeenCalledTimes(1);
    expect(c.state()).toBeNull();
  });

  it("dispose çalışan işi iptal eder", async () => {
    const { s, c, run } = await running();
    c.dispose();
    expect(s.api.csvCancel).toHaveBeenCalledWith("J1");
    expect(c.state()).toBeNull();
    run.resolve(summaryOk());
    await flush();
    expect(c.state()).toBeNull();
    expect(s.refreshInspector).not.toHaveBeenCalled();
  });
});

describe("backToSettings", () => {
  it("step 3, hatalı kayıt önizlemedeyse vurgu, onaylar sıfır", async () => {
    const { s, c } = await startable();
    s.api.csvImportStart.mockResolvedValueOnce(failedSummary(1));
    await c.start();
    c.backToSettings();
    const st = c.state()!;
    expect(st.phase).toBe("ready");
    expect(st.step).toBe(3);
    expect(st.highlight).toBe(1);
    expect(st.checks).toEqual(EMPTY_CHECKS);
    expect(st.summary).toBeNull();
    expect(st.path).toBe("C:\\veri\\kisi.csv");
    expect(st.mapping).toEqual(["id", "ad", "yas"]);
  });

  it("kayıt önizlemede değilse vurgu yok", async () => {
    const { s, c } = await startable();
    s.api.csvImportStart.mockResolvedValueOnce(failedSummary(99));
    await c.start();
    c.backToSettings();
    expect(c.state()?.highlight).toBeNull();
  });

  it("done dışında etkisiz", async () => {
    const { c } = await atStep3();
    const before = c.state();
    c.backToSettings();
    expect(c.state()).toBe(before);
  });
});

describe("geçen süre", () => {
  it("1 sn'de bir artar, iş bitince durur", async () => {
    const s = setup();
    s.deps.now = () => Date.now();
    const { c, run } = await running(s);
    expect(c.state()?.elapsedMs).toBe(0);
    await vi.advanceTimersByTimeAsync(999);
    expect(c.state()?.elapsedMs).toBe(0);
    await vi.advanceTimersByTimeAsync(1);
    expect(c.state()?.elapsedMs).toBe(1000);
    await vi.advanceTimersByTimeAsync(1000);
    expect(c.state()?.elapsedMs).toBe(2000);
    run.resolve(summaryOk());
    await flush();
    expect(vi.getTimerCount()).toBe(0);
    await vi.advanceTimersByTimeAsync(5000);
    expect(c.state()?.elapsedMs).toBe(2000);
  });
});
