vi.mock("solid-js", async () => await import("solid-js/dist/solid.js" as string));

import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { tc } from "../../app/strings-csv";
import type { CsvEvent } from "../../ipc/bindings/CsvEvent";
import type { CsvExportRequest } from "../../ipc/bindings/CsvExportRequest";
import type { CsvSummary } from "../../ipc/bindings/CsvSummary";
import type { CsvTarget } from "../../ipc/bindings/CsvTarget";
import type { DataColumn } from "../../ipc/bindings/DataColumn";
import type { DdlTarget } from "../../ipc/bindings/DdlTarget";
import type { ObjectRef } from "../../ipc/bindings/ObjectRef";
import type { ServerConfig } from "../../ipc/bindings/ServerConfig";
import { createExportController, type CsvExportDeps } from "./csv-export-controller";
import { defaultFileName } from "./csv-file-name";
import { DEFAULT_FORM } from "./csv-format-model";
import { liveTexts } from "./csv-live";
import { __resetCsvMemory, exportMemory, memoryKey, rememberExport } from "./csv-memory";

// ---- Sahte veriler ----------------------------------------------------------------------------------------------

const TABLE: ObjectRef = { kind: "table", oid: 42 };
const ddl = (p: Partial<DdlTarget> = {}): DdlTarget =>
  ({ serverId: "S1", databaseOid: 5, object: TABLE, create: null, focus: null, refreshNodeId: null, ...p });
const col = (name: string, attnum: number, p: Partial<DataColumn> = {}): DataColumn => ({
  attnum, name, typeOid: 23, typeDisplay: "integer", notNull: false, hasDefault: false, identity: "none",
  generated: false, insertable: true, updatable: true, ...p,
});
const COLS = [col("id", 1), col("ad", 2, { typeDisplay: "text" }), col("toplam", 3, { generated: true, insertable: false })];
const target = (cols: DataColumn[] = COLS, p: { locked?: boolean; fingerprint?: string } = {}): CsvTarget => ({
  source: {
    object: TABLE, schema: "public", name: "kisi", relkind: "table", columns: cols, key: null, canSelect: true, canInsert: true,
    canUpdate: true, canDelete: true, locked: p.locked ?? false, editable: true, readOnlyReason: null, fingerprint: p.fingerprint ?? "f1",
  } as CsvTarget["source"],
  production: false, rlsActive: false, canTruncate: true,
});
const err = (code: string, message = "hata", p: { detail?: string | null; hint?: string | null } = {}) =>
  ({ code, message, detail: p.detail ?? null, hint: p.hint ?? null });
const server = (): ServerConfig => ({
  id: "S1", name: "Ana", group: null, host: "h", port: 5432, maintenanceDb: "postgres", username: "u", savePassword: false,
  ssl: {} as ServerConfig["ssl"], color: null, label: null, readOnlyLock: false,
});
const summaryOk = (p: Partial<CsvSummary> = {}): CsvSummary => ({
  outcome: "success", records: 3, rows: 3, bytes: 100, elapsedMs: 1500, truncated: false, error: null, failedRecord: null, hint: null,
  notes: [], outputPath: "C:\\cikti\\kisi.csv", ...p,
});
type OnEvent = (e: CsvEvent) => void;

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

const NOW = new Date(2026, 10, 29, 9, 7).getTime();

function setup() {
  const api = {
    csvTarget: vi.fn(async (_s: string, _d: number, _o: ObjectRef): Promise<CsvTarget> => target()),
    csvExportStart: vi.fn(
      async (_s: string, _d: number, _r: CsvExportRequest, _j: string, _on: OnEvent): Promise<CsvSummary> => summaryOk(),
    ),
    csvCancel: vi.fn(async (_j: string) => null),
  };
  const ddlTargetOf = vi.fn(async (_n: string) => ddl());
  const connect = vi.fn(async (_s: string) => true);
  const pickSave = vi.fn<(name: string) => Promise<string | null>>(async () => "C:\\cikti\\kisi.csv");
  const reveal = vi.fn<(path: string) => Promise<unknown>>(async () => null);
  const notify = vi.fn();
  const onClosed = vi.fn();
  let ids = 0;
  const deps: CsvExportDeps = {
    api: api as unknown as CsvExportDeps["api"],
    ddlTargetOf, connect, servers: () => [server()], pickSave, reveal, notify, onClosed,
    newId: () => `J${++ids}`, now: () => NOW,
    setTimer: (fn, ms) => setTimeout(fn, ms),
    clearTimer: (h) => clearTimeout(h as ReturnType<typeof setTimeout>),
  };
  return { deps, api, ddlTargetOf, connect, pickSave, reveal, notify, onClosed };
}

let dispose: (() => void) | null = null;
function make(s: ReturnType<typeof setup>) {
  return createRoot((d) => {
    dispose = d;
    return createExportController(s.deps);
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
const startCall = (s: ReturnType<typeof setup>, i = 0) => s.api.csvExportStart.mock.calls[i];
const request = (s: ReturnType<typeof setup>, i = 0) => startCall(s, i)[2];

async function running(s = setup()) {
  const r = await ready(s);
  const run = deferred<CsvSummary>();
  s.api.csvExportStart.mockImplementationOnce(() => run.promise);
  void r.c.start();
  await flush();
  return { ...r, run };
}

// ---- open ---------------------------------------------------------------------------------------------------------

describe("open", () => {
  it("hedef akışı; kolonlar attnum sırasıyla hepsi seçili (üretilmiş dahil), form DEFAULT_FORM, bom true", async () => {
    const { s, c } = await ready();
    expect(s.ddlTargetOf).toHaveBeenCalledWith("tbl");
    expect(s.connect).toHaveBeenCalledWith("S1");
    expect(s.api.csvTarget).toHaveBeenCalledWith("S1", 5, TABLE);
    const st = c.state()!;
    expect(st.phase).toBe("ready");
    expect(st.serverName).toBe("Ana");
    expect(st.form).toEqual(DEFAULT_FORM);
    expect(st.bom).toBe(true);
    expect(st.columns).toEqual([
      { name: "id", typeDisplay: "integer", checked: true },
      { name: "ad", typeDisplay: "text", checked: true },
      { name: "toplam", typeDisplay: "integer", checked: true },
    ]);
    expect(c.gate().can).toBe(true);
  });

  it("kilitli sunucuda da açılır ve başlatılabilir", async () => {
    const s = setup();
    s.api.csvTarget.mockResolvedValue(target(COLS, { locked: true }));
    const { c } = await ready(s);
    expect(c.state()?.phase).toBe("ready");
    expect(c.gate().can).toBe(true);
    await c.start();
    expect(s.api.csvExportStart).toHaveBeenCalledTimes(1);
  });

  it("tablo dışı nesne → loadError", async () => {
    const s = setup();
    s.ddlTargetOf.mockResolvedValue(ddl({ object: { kind: "view", oid: 9 } }));
    const { c } = await ready(s);
    expect(c.state()?.phase).toBe("loadError");
    expect(c.state()?.loadError).toBe(tc.errors.onlyTable);
  });

  it("connect false → loadError", async () => {
    const s = setup();
    s.connect.mockResolvedValue(false);
    const { c } = await ready(s);
    expect(c.state()?.loadError).toBe(tc.errors.notConnected);
  });

  it("csvTarget not_connected → bir kez connect + yeniden deneme", async () => {
    const s = setup();
    s.api.csvTarget.mockRejectedValueOnce(err("not_connected"));
    const { c } = await ready(s);
    expect(s.connect).toHaveBeenCalledTimes(2);
    expect(c.state()?.phase).toBe("ready");
  });

  it("hatırlanan biçim ve bom kullanılır", async () => {
    const form = { ...DEFAULT_FORM, delimiter: ";" as const };
    rememberExport(memoryKey("S1", 5, 42), { form, bom: false });
    const { c } = await ready();
    expect(c.state()?.form).toEqual(form);
    expect(c.state()?.bom).toBe(false);
  });
});

// ---- kolonlar ------------------------------------------------------------------------------------------------------

describe("kolonlar", () => {
  it("hepsi seçili → istekte columns null", async () => {
    const { s, c } = await ready();
    await c.start();
    expect(request(s).columns).toBeNull();
  });

  it("biri kapalı → seçili adlar attnum sırasıyla", async () => {
    const { s, c } = await ready();
    c.toggleColumn("id");
    c.toggleColumn("toplam");
    c.toggleColumn("toplam");
    await c.start();
    expect(request(s).columns).toEqual(["ad", "toplam"]);
  });

  it("hiçbiri → başlatma kapalı, gerekçe 'En az bir kolon seçilmeli.'", async () => {
    const { s, c } = await ready();
    c.setAllColumns(false);
    expect(c.state()?.columns.every((x) => !x.checked)).toBe(true);
    expect(c.gate()).toEqual({ can: false, reason: "En az bir kolon seçilmeli." });
    await c.start();
    expect(s.pickSave).not.toHaveBeenCalled();
    expect(s.api.csvExportStart).not.toHaveBeenCalled();
    c.setAllColumns(true);
    expect(c.gate().can).toBe(true);
  });

  it("geçersiz biçim → başlatma kapalı", async () => {
    const { c } = await ready();
    c.setForm({ quote: "" });
    expect(c.state()?.formIssues.map((i) => i.path)).toEqual(["format.quote", "format.escape"]);
    expect(c.gate().can).toBe(false);
  });
});

// ---- BOM -----------------------------------------------------------------------------------------------------------

describe("BOM", () => {
  it("bom + LATIN5 → uyarı yok, istekte bom false; form bom korunur, UTF8'e dönünce true", async () => {
    const { s, c } = await ready();
    c.setForm({ encoding: "LATIN5" });
    expect(c.state()?.formIssues).toEqual([]);
    expect(c.state()?.bom).toBe(true);
    await c.start();
    expect(request(s).bom).toBe(false);
    expect(request(s).format.encoding).toBe("LATIN5");
    c.backToSettings();
    c.setForm({ encoding: "UTF8" });
    expect(c.state()?.bom).toBe(true);
    await c.start();
    expect(request(s, 1).bom).toBe(true);
  });

  it("setBom(false) → istekte false", async () => {
    const { s, c } = await ready();
    c.setBom(false);
    await c.start();
    expect(request(s).bom).toBe(false);
  });
});

// ---- start ---------------------------------------------------------------------------------------------------------

describe("start", () => {
  it("pickSave varsayılan adı defaultFileName(source.name, now) ve .csv; istek birebir", async () => {
    const { s, c } = await ready();
    await c.start();
    expect(s.pickSave).toHaveBeenCalledWith(defaultFileName("kisi", new Date(NOW)));
    expect(s.pickSave.mock.calls[0][0]).toBe("kisi-20261129-0907.csv");
    const call = startCall(s);
    expect(call.slice(0, 4)).toEqual(["S1", 5, {
      path: "C:\\cikti\\kisi.csv",
      object: TABLE,
      fingerprint: "f1",
      columns: null,
      format: { delimiter: ",", quote: "\"", escape: "\"", header: true, nullString: "", encoding: "UTF8" },
      bom: true,
    }, "J1"]);
    expect(typeof call[4]).toBe("function");
    expect(c.state()?.phase).toBe("done");
  });

  it("çift tık: kaydet diyaloğu bir kez açılır; seçim sürerken düğme kapalı (M1c)", async () => {
    const { s, c } = await ready();
    const save = deferred<string | null>();
    s.pickSave.mockImplementationOnce(() => save.promise);
    const first = c.start();
    const second = c.start();
    await flush();
    expect(s.pickSave).toHaveBeenCalledTimes(1);
    expect(c.state()?.picking).toBe(true);
    expect(c.gate().can).toBe(false);
    save.resolve("C:\\cikti\\kisi.csv");
    await first;
    await second;
    expect(s.api.csvExportStart).toHaveBeenCalledTimes(1);
    expect(c.state()?.picking).toBe(false);
  });

  it("kaydet diyaloğu iptal edilince picking temizlenir, düğme açılır (M1c)", async () => {
    const { s, c } = await ready();
    s.pickSave.mockResolvedValueOnce(null);
    await c.start();
    expect(c.state()?.picking).toBe(false);
    expect(c.gate().can).toBe(true);
  });

  it("pickSave hatası → startError = toPayload(e).message, ready (M1d)", async () => {
    const { s, c } = await ready();
    s.pickSave.mockRejectedValueOnce(err("internal", "Kaydet diyaloğu açılamadı."));
    await c.start();
    expect(s.api.csvExportStart).not.toHaveBeenCalled();
    expect(c.state()?.phase).toBe("ready");
    expect(c.state()?.picking).toBe(false);
    expect(c.state()?.startError).toBe("Kaydet diyaloğu açılamadı.");
  });

  it("plan_changed yenilemesi sürerken düğme kapalı, gerekçe 'Hazırlanıyor…' (M1a)", async () => {
    const { s, c } = await ready();
    s.api.csvExportStart.mockRejectedValueOnce(err("plan_changed", "değişti"));
    const reload = deferred<CsvTarget>();
    s.api.csvTarget.mockImplementationOnce(() => reload.promise);
    void c.start();
    await flush();
    expect(c.state()?.phase).toBe("ready");
    expect(c.state()?.targetBusy).toBe(true);
    expect(c.gate()).toEqual({ can: false, reason: tc.preparing });
    reload.resolve(target(COLS, { fingerprint: "f2" }));
    await flush();
    expect(c.state()?.targetBusy).toBe(false);
    expect(c.gate().can).toBe(true);
  });

  it("plan_changed yenilemesi başarısız → yalnız hata, bildirim yok (M1b)", async () => {
    const { s, c } = await ready();
    s.api.csvExportStart.mockRejectedValueOnce(err("plan_changed", "değişti"));
    s.api.csvTarget.mockRejectedValueOnce(err("not_found", "Tablo bulunamadı."));
    await c.start();
    await flush();
    const st = c.state()!;
    expect(st.startError).toBe("Tablo bulunamadı.");
    expect(st.notice).toBeNull();
    expect(st.targetBusy).toBe(false);
  });

  it("pickSave null → csvExportStart çağrılmaz, ready", async () => {
    const { s, c } = await ready();
    s.pickSave.mockResolvedValueOnce(null);
    await c.start();
    expect(s.api.csvExportStart).not.toHaveBeenCalled();
    expect(c.state()?.phase).toBe("ready");
  });

  it("her başlatmada yeni jobId", async () => {
    const { s, c } = await ready();
    await c.start();
    c.backToSettings();
    await c.start();
    expect(startCall(s, 0)[3]).toBe("J1");
    expect(startCall(s, 1)[3]).toBe("J2");
  });

  it("not_connected → connect + yeni jobId ile tek yeniden deneme", async () => {
    const { s, c } = await ready();
    s.connect.mockClear();
    s.api.csvExportStart.mockRejectedValueOnce(err("not_connected"));
    await c.start();
    expect(s.connect).toHaveBeenCalledTimes(1);
    expect(s.api.csvExportStart).toHaveBeenCalledTimes(2);
    expect(startCall(s, 1)[3]).not.toBe(startCall(s, 0)[3]);
    expect(s.pickSave).toHaveBeenCalledTimes(1);
    expect(c.state()?.phase).toBe("done");
  });

  it("config → startError ileti aynen, ready", async () => {
    const { s, c } = await ready();
    s.api.csvExportStart.mockRejectedValueOnce(err("config", "Dosya yazılamadı; başka bir uygulamada açık olabilir."));
    await c.start();
    expect(c.state()?.startError).toBe("Dosya yazılamadı; başka bir uygulamada açık olabilir.");
    expect(c.state()?.phase).toBe("ready");
    expect(c.state()?.job).toBeNull();
  });

  it("invalid_request detail columns[1] → serverIssues", async () => {
    const { s, c } = await ready();
    s.api.csvExportStart.mockRejectedValueOnce(err("invalid_request", "Kolon bulunamadı.", { detail: "columns[1]" }));
    await c.start();
    expect(c.state()?.serverIssues).toEqual([{ path: "columns[1]", message: "Kolon bulunamadı." }]);
    expect(c.state()?.phase).toBe("ready");
    c.toggleColumn("id");
    expect(c.state()?.serverIssues).toEqual([]);
  });

  it("plan_changed → notice table, hedef yenilenir, seçimler adla korunur, yeni kolon seçili", async () => {
    const { s, c } = await ready();
    c.toggleColumn("ad");
    s.api.csvExportStart.mockRejectedValueOnce(err("plan_changed", "değişti"));
    s.api.csvTarget.mockClear();
    s.api.csvTarget.mockResolvedValue(target([col("yeni", 1), col("ad", 2, { typeDisplay: "text" }), col("id", 3)], { fingerprint: "f2" }));
    await c.start();
    await flush();
    expect(s.api.csvTarget).toHaveBeenCalledTimes(1);
    const st = c.state()!;
    expect(st.notice).toBe("table");
    expect(st.phase).toBe("ready");
    expect(st.target?.source.fingerprint).toBe("f2");
    expect(st.columns).toEqual([
      { name: "yeni", typeDisplay: "integer", checked: true },
      { name: "ad", typeDisplay: "text", checked: false },
      { name: "id", typeDisplay: "integer", checked: true },
    ]);
    c.setForm({ delimiter: ";" });
    expect(c.state()?.notice).toBeNull();
    await c.start();
    expect(request(s, 1).fingerprint).toBe("f2");
    expect(request(s, 1).columns).toEqual(["yeni", "id"]);
  });

  it("olaylar phase/progress yazar; totalBytes null; finished yok sayılır", async () => {
    const { s, c } = await ready();
    const run = deferred<CsvSummary>();
    let on: OnEvent = () => {};
    s.api.csvExportStart.mockImplementationOnce((_a, _b, _r, _j, ev) => { on = ev; return run.promise; });
    void c.start();
    await flush();
    expect(c.state()?.phase).toBe("running");
    expect(c.state()?.job).toMatchObject({ jobId: "J1", phase: null, bytes: 0, totalBytes: null, records: 0 });
    on({ event: "phase", phase: "copy" });
    on({ event: "progress", bytes: 50, totalBytes: null, records: 2 });
    expect(c.state()?.job).toMatchObject({ phase: "copy", bytes: 50, totalBytes: null, records: 2 });
    on({ event: "finished", ...summaryOk({ outcome: "failed" }) });
    expect(c.state()?.phase).toBe("running");
    run.resolve(summaryOk());
    await flush();
    expect(c.state()?.summary?.outcome).toBe("success");
  });

  it("hafızaya form + bom yalnız success'te", async () => {
    const { s, c } = await ready();
    c.setForm({ delimiter: ";" });
    c.setBom(false);
    s.api.csvExportStart.mockResolvedValueOnce(summaryOk({ outcome: "failed", rows: null, outputPath: null }));
    await c.start();
    expect(exportMemory(memoryKey("S1", 5, 42))).toBeUndefined();
    c.backToSettings();
    s.api.csvExportStart.mockResolvedValueOnce(summaryOk({ outcome: "cancelled", rows: null, outputPath: null }));
    await c.start();
    expect(exportMemory(memoryKey("S1", 5, 42))).toBeUndefined();
    c.backToSettings();
    await c.start();
    expect(exportMemory(memoryKey("S1", 5, 42))).toEqual({ form: { ...DEFAULT_FORM, delimiter: ";" }, bom: false });
  });
});

// ---- sonuç ---------------------------------------------------------------------------------------------------------

describe("reveal", () => {
  it("success → reveal(outputPath)", async () => {
    const { s, c } = await ready();
    await c.start();
    expect(c.canReveal()).toBe(true);
    await c.reveal();
    expect(s.reveal).toHaveBeenCalledWith("C:\\cikti\\kisi.csv");
    expect(s.notify).not.toHaveBeenCalled();
  });

  it("reveal hatası → notify(message, error)", async () => {
    const { s, c } = await ready();
    await c.start();
    s.reveal.mockRejectedValueOnce(err("io", "Klasör açılamadı."));
    await c.reveal();
    expect(s.notify).toHaveBeenCalledWith("Klasör açılamadı.", "error");
  });

  it("success dışında reveal yok", async () => {
    const { s, c } = await ready();
    s.api.csvExportStart.mockResolvedValueOnce(summaryOk({ outcome: "failed", rows: null, outputPath: null }));
    await c.start();
    expect(c.canReveal()).toBe(false);
    await c.reveal();
    expect(s.reveal).not.toHaveBeenCalled();
  });
});

// ---- iptal ve kapatma ----------------------------------------------------------------------------------------------

describe("cancel", () => {
  it("csvCancel(jobId) bir kez, cancelRequested; status 'İptal ediliyor…'", async () => {
    const { s, c, run } = await running();
    c.cancel();
    c.cancel();
    expect(s.api.csvCancel).toHaveBeenCalledTimes(1);
    expect(s.api.csvCancel).toHaveBeenCalledWith("J1");
    const st = c.state()!;
    expect(st.cancelRequested).toBe(true);
    const live = liveTexts({
      phase: "Yazılıyor", closeAsk: st.closeAsk, closing: st.closing, cancelRequested: st.cancelRequested,
      result: null, startError: null, loadError: null, mode: "export",
    });
    expect(live.status).toBe(tc.progress.cancelling);
    run.resolve(summaryOk({ outcome: "cancelled", rows: null, records: 0, outputPath: null }));
    await flush();
    expect(c.state()?.phase).toBe("done");
  });

  it("erken iptal: dönüş beklenmeden aynı jobId ile", async () => {
    const { s, c } = await ready();
    const run = deferred<CsvSummary>();
    s.api.csvExportStart.mockImplementationOnce(() => run.promise);
    void c.start();
    await flush();
    c.cancel();
    expect(s.api.csvCancel.mock.calls[0][0]).toBe(startCall(s)[3]);
    run.resolve(summaryOk({ outcome: "cancelled", rows: null, records: 0, elapsedMs: 0, outputPath: null }));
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

describe("kapatma", () => {
  it("çalışmayan işte onClosed ve state null", async () => {
    const { s, c } = await ready();
    c.requestClose();
    expect(s.onClosed).toHaveBeenCalledTimes(1);
    expect(c.state()).toBeNull();
  });

  it("çalışırken requestClose → closeAsk (dışa aktarma metni); answerClose(false) kapatmaz", async () => {
    const { s, c } = await running();
    c.requestClose();
    const st = c.state()!;
    expect(st.closeAsk).toBe(true);
    expect(liveTexts({ phase: "", closeAsk: st.closeAsk, closing: false, result: null, startError: null, loadError: null, mode: "export" }).alert)
      .toBe("İş sürüyor; iptal edilsin mi? (Dosya yazılmaz)");
    c.answerClose(false);
    expect(c.state()?.closeAsk).toBe(false);
    expect(c.state()?.phase).toBe("running");
    expect(s.api.csvCancel).not.toHaveBeenCalled();
    expect(s.onClosed).not.toHaveBeenCalled();
  });

  it("answerClose(true) → iptal + closing; dönüş gelince onClosed", async () => {
    const { s, c, run } = await running();
    c.requestClose();
    c.answerClose(true);
    expect(s.api.csvCancel).toHaveBeenCalledWith("J1");
    expect(c.state()?.closing).toBe(true);
    expect(s.onClosed).not.toHaveBeenCalled();
    run.resolve(summaryOk({ outcome: "cancelled", rows: null, outputPath: null }));
    await flush();
    expect(s.onClosed).toHaveBeenCalledTimes(1);
    expect(c.state()).toBeNull();
  });

  it("answerClose(true) sonrası geç iptal (success) → kapanmaz, sonuç ve Klasörü göster kalır, closing false (I2)", async () => {
    const { s, c, run } = await running();
    c.requestClose();
    c.answerClose(true);
    run.resolve(summaryOk({ notes: [tc.export.lateCancelNote] }));
    await flush();
    expect(s.onClosed).not.toHaveBeenCalled();
    expect(c.state()?.phase).toBe("done");
    expect(c.state()?.closing).toBe(false);
    expect(c.canReveal()).toBe(true);
    c.requestClose();
    expect(s.onClosed).toHaveBeenCalledTimes(1);
  });

  it.each(["failed", "unknown"] as const)("answerClose(true) sonrası %s → kapanmaz, sonuç görünür (I2)", async (outcome) => {
    const { s, c, run } = await running();
    c.answerClose(true);
    run.resolve(summaryOk({ outcome, rows: null, outputPath: null, error: { sqlstate: null, message: "x", detail: null, hint: null } }));
    await flush();
    expect(s.onClosed).not.toHaveBeenCalled();
    expect(c.state()?.phase).toBe("done");
    expect(c.state()?.closing).toBe(false);
  });

  it("closing iken komut hatası da kapatır", async () => {
    const { s, c, run } = await running();
    c.answerClose(true);
    run.reject(err("config", "Dosya yazılamadı; başka bir uygulamada açık olabilir."));
    await flush();
    expect(s.onClosed).toHaveBeenCalledTimes(1);
    expect(c.state()).toBeNull();
  });

  it("dispose çalışan işi iptal eder; geç yanıt durum ve hafıza yazmaz", async () => {
    const { s, c, run } = await running();
    c.dispose();
    expect(s.api.csvCancel).toHaveBeenCalledWith("J1");
    expect(c.state()).toBeNull();
    run.resolve(summaryOk());
    await flush();
    expect(c.state()).toBeNull();
    expect(exportMemory(memoryKey("S1", 5, 42))).toBeUndefined();
  });

  it("kaydet diyaloğu açıkken kapatılırsa başlatılmaz", async () => {
    const { s, c } = await ready();
    const save = deferred<string | null>();
    s.pickSave.mockImplementationOnce(() => save.promise);
    void c.start();
    c.requestClose();
    save.resolve("C:\\cikti\\kisi.csv");
    await flush();
    expect(s.api.csvExportStart).not.toHaveBeenCalled();
  });
});

describe("geçen süre", () => {
  it("1 sn'de bir artar, iş bitince durur", async () => {
    const s = setup();
    let t = NOW;
    s.deps.now = () => t;
    const { c, run } = await running(s);
    t += 1000;
    await vi.advanceTimersByTimeAsync(1000);
    expect(c.state()?.elapsedMs).toBe(1000);
    run.resolve(summaryOk());
    await flush();
    expect(vi.getTimerCount()).toBe(0);
  });
});
