// CSV dışa aktarma denetleyicisi (Plan 33b Karar 16; içe aktarma denetleyicisi kalıbı: tek `state` sinyali, kuşak sayacı,
// enjekte zamanlayıcı). Açılış (hedef; kilit kapısı yok), biçim + BOM, kolon seçimi, kaydet diyaloğu, başlatma, ilerleme,
// iptal, sonuç ("Klasörü göster") ve kapatma.
//
// Kurallar:
// - `gen`: aç/kapa kuşağı; eski kuşağın yanıtı (kaydet diyaloğu dahil) durum yazmaz.
// - BOM: form değeri (`bom`) korunur; istekte ve doğrulamada `bom ∧ encoding === "UTF8"` kullanılır (BOM denetimi başka
//   kodlamada kapalı ve işaretsiz gösterilir; UTF8'e dönünce eski değer geri gelir).
// - Başlatma (spec §13.1, §13.2 B12): her çağrı ve her `not_connected` yeniden denemesi yeni `jobId`; olaylardan yalnız
//   `phase`/`progress` okunur, sonuç dönüş değeridir. İptal `started`'ı beklemez (§13.4).
// - `plan_changed`: hedef ve kolon listesi yeniden okunur; seçimler adla korunur, yeni kolonlar seçili gelir. Okuma
//   sürerken `targetBusy` (düğme kapalı, gerekçe `tc.preparing`); okuma başarısızsa yalnız hata gösterilir.
// - `picking`: kaydet diyaloğu açıkken ikinci "Dışa aktar" yok sayılır ve düğme kapalıdır (çift tık tek diyalog).
// - Kapatma sorusundan sonra yalnız `cancelled` sonucu diyaloğu kapatır; geç iptal (success), failed ve unknown gösterilir.
// - Gizlilik (Karar 18): yol ve PG iletileri yalnız durumda tutulur; tek bildirim "Klasörü göster" hatasının arka uç iletisi.
import { createSignal, type Accessor } from "solid-js";
import { tc } from "../../app/strings-csv";
import type { CsvEvent } from "../../ipc/bindings/CsvEvent";
import type { CsvExportRequest } from "../../ipc/bindings/CsvExportRequest";
import type { CsvSummary } from "../../ipc/bindings/CsvSummary";
import type { CsvTarget } from "../../ipc/bindings/CsvTarget";
import type { DdlTarget } from "../../ipc/bindings/DdlTarget";
import type { ObjectRef } from "../../ipc/bindings/ObjectRef";
import { toPayload } from "../../ipc/errors";
import type { CsvApi } from "./csv-commands";
import type { CsvDialogDeps } from "./CsvDialogs";
import { defaultFileName } from "./csv-file-name";
import { DEFAULT_FORM, toFormat, validateExport, type FieldIssue, type FormatForm } from "./csv-format-model";
import type { ImportJob } from "./csv-import-controller";
import { exportMemory, memoryKey, rememberExport } from "./csv-memory";

/** Geçen süre sayacının adımı (Karar 15; içe aktarmayla aynı). */
const TICK_MS = 1000;

export interface CsvExportDeps {
  api: Pick<CsvApi, "csvTarget" | "csvExportStart" | "csvCancel">;
  ddlTargetOf: CsvDialogDeps["ddlTargetOf"];
  connect: CsvDialogDeps["connect"];
  servers: CsvDialogDeps["servers"];
  /** CsvDialogs, `deps.dialog.save`'den kurar (`defaultPath` + CSV süzgeci). */
  pickSave: (defaultName: string) => Promise<string | null>;
  reveal: CsvDialogDeps["reveal"];
  notify: CsvDialogDeps["notify"];
  newId: () => string;
  now: () => number;
  setTimer: (fn: () => void, ms: number) => unknown;
  clearTimer: (h: unknown) => void;
  onClosed: () => void;
}

export type ExportPhase = "loading" | "loadError" | "ready" | "running" | "done";
export interface ExportColumn { name: string; typeDisplay: string; checked: boolean }
export type ExportJob = ImportJob;

export interface ExportState {
  nodeId: string;
  phase: ExportPhase;
  loadError: string | null;
  serverId: string | null;
  databaseOid: number | null;
  object: ObjectRef | null;
  serverName: string;
  target: CsvTarget | null;
  form: FormatForm;
  /** Kullanıcının BOM seçimi (kodlamadan bağımsız saklanır). */
  bom: boolean;
  /** attnum sırası; üretilmiş kolonlar dahil. */
  columns: ExportColumn[];
  formIssues: FieldIssue[];
  /** Arka ucun `invalid_request` alan hataları (`format.*`, `columns`, `columns[i]`, `path`). */
  serverIssues: FieldIssue[];
  notice: "table" | null;
  closeAsk: boolean;
  closing: boolean;
  /** Kaydet diyaloğu açık (M1c). */
  picking: boolean;
  /** `plan_changed` sonrası hedef yeniden okunuyor (M1a). */
  targetBusy: boolean;
  job: ExportJob | null;
  elapsedMs: number;
  cancelRequested: boolean;
  summary: CsvSummary | null;
  /** Başlatma komut hatası (`ErrorPayload.message` + varsa `hint`). */
  startError: string | null;
}

function initial(nodeId: string): ExportState {
  return {
    nodeId, phase: "loading", loadError: null, serverId: null, databaseOid: null, object: null, serverName: "", target: null,
    form: DEFAULT_FORM, bom: true, columns: [], formIssues: [], serverIssues: [], notice: null, closeAsk: false, closing: false,
    picking: false, targetBusy: false, job: null, elapsedMs: 0, cancelRequested: false, summary: null, startError: null,
  };
}

/** İstekteki BOM: yalnız UTF8'de (Karar 16). */
export const effectiveBom = (s: Pick<ExportState, "bom" | "form">) => s.bom && s.form.encoding === "UTF8";
const issuesOf = (form: FormatForm, bom: boolean) => validateExport(toFormat(form), bom && form.encoding === "UTF8");

/** Hedef kolonları; önceki seçimler adla korunur, yeni kolonlar seçili. */
function columnsOf(t: CsvTarget, prev: ExportColumn[]): ExportColumn[] {
  return t.source.columns.map((c) => ({
    name: c.name,
    typeDisplay: c.typeDisplay,
    checked: prev.find((p) => p.name === c.name)?.checked ?? true,
  }));
}

/** İstekteki `columns`: hepsi seçiliyse `null`, değilse seçili adlar attnum sırasıyla. */
export function requestColumns(cols: ExportColumn[]): string[] | null {
  return cols.every((c) => c.checked) ? null : cols.filter((c) => c.checked).map((c) => c.name);
}

export function createExportController(deps: CsvExportDeps) {
  const { api } = deps;
  const [state, setState] = createSignal<ExportState | null>(null);
  let gen = 0;
  let tickTimer: unknown = null;

  const patch = (p: Partial<ExportState>) => setState((s) => (s ? { ...s, ...p } : s));
  const isCurrent = (g: number) => g === gen && state() !== null;
  const ready = () => state()?.phase === "ready";

  const connectSafe = async (serverId: string): Promise<boolean> => {
    try {
      return await deps.connect(serverId);
    } catch {
      return false;
    }
  };
  const stopTick = () => {
    if (tickTimer !== null) deps.clearTimer(tickTimer);
    tickTimer = null;
  };
  const startTick = () => {
    stopTick();
    tickTimer = deps.setTimer(() => {
      tickTimer = null;
      const s = state();
      if (!s || s.phase !== "running" || !s.job) return;
      patch({ elapsedMs: deps.now() - s.job.startedAt });
      startTick();
    }, TICK_MS);
  };

  // --- Açılış ---
  const loadTarget = async (serverId: string, databaseOid: number, object: ObjectRef, g: number): Promise<CsvTarget | string | null> => {
    for (let attempt = 0; ; attempt++) {
      try {
        return await api.csvTarget(serverId, databaseOid, object);
      } catch (e) {
        if (!isCurrent(g)) return null;
        const p = toPayload(e);
        if (p.code !== "not_connected" || attempt > 0) return p.message;
        const ok = await connectSafe(serverId);
        if (!isCurrent(g)) return null;
        if (!ok) return tc.errors.notConnected;
      }
    }
  };

  const open = async (nodeId: string): Promise<void> => {
    if (state()?.phase === "running") return;
    const g = ++gen;
    stopTick();
    setState(initial(nodeId));
    const fail = (text: string) => isCurrent(g) && patch({ phase: "loadError", loadError: text });
    let t: DdlTarget;
    try {
      t = await deps.ddlTargetOf(nodeId);
    } catch (e) {
      fail(toPayload(e).message);
      return;
    }
    if (!isCurrent(g)) return;
    const object = t.object;
    if (object?.kind !== "table" || t.databaseOid === null) {
      fail(tc.errors.onlyTable);
      return;
    }
    const serverId = t.serverId;
    const databaseOid = t.databaseOid;
    patch({ serverId, databaseOid, object, serverName: deps.servers().find((c) => c.id === serverId)?.name ?? "" });
    if (!(await connectSafe(serverId))) {
      fail(tc.errors.notConnected);
      return;
    }
    if (!isCurrent(g)) return;
    const target = await loadTarget(serverId, databaseOid, object, g);
    if (target === null || !isCurrent(g)) return;
    if (typeof target === "string") {
      fail(target);
      return;
    }
    const mem = exportMemory(memoryKey(serverId, databaseOid, object.oid));
    const form = mem?.form ?? DEFAULT_FORM;
    const bom = mem?.bom ?? true;
    patch({ phase: "ready", target, form, bom, columns: columnsOf(target, []), formIssues: issuesOf(form, bom) });
  };

  // --- Ayarlar ---
  /** Kullanıcı bir denetimi değiştirdi: sunucu alan hataları ve bildirim silinir. */
  const change = (p: Partial<ExportState>): void => {
    if (!ready()) return;
    patch({ ...p, serverIssues: [], notice: null });
  };
  const setForm = (p: Partial<FormatForm>): void => {
    const s = state();
    if (!s || !ready()) return;
    const form = { ...s.form, ...p };
    change({ form, formIssues: issuesOf(form, s.bom) });
  };
  const setBom = (v: boolean): void => {
    const s = state();
    if (!s || !ready()) return;
    change({ bom: v, formIssues: issuesOf(s.form, v) });
  };
  const toggleColumn = (name: string): void => {
    const s = state();
    if (!s || !ready()) return;
    change({ columns: s.columns.map((c) => (c.name === name ? { ...c, checked: !c.checked } : c)) });
  };
  const setAllColumns = (v: boolean): void => {
    const s = state();
    if (!s || !ready()) return;
    change({ columns: s.columns.map((c) => ({ ...c, checked: v })) });
  };
  const dismissNotice = (): void => {
    patch({ notice: null });
  };

  /** Başlatma kapısı; `reason` ilk eksik koşul. */
  const gate = (): { can: boolean; reason: string | null } => {
    const s = state();
    if (!s || s.phase !== "ready" || !s.target) return { can: false, reason: null };
    if (s.targetBusy) return { can: false, reason: tc.preparing };
    if (s.picking) return { can: false, reason: null };
    if (s.formIssues.length > 0) return { can: false, reason: tc.gate.reason.options };
    if (!s.columns.some((c) => c.checked)) return { can: false, reason: tc.export.atLeastOne };
    return { can: true, reason: null };
  };

  // --- Çalıştırma ---
  const onEvent = (g: number, jobId: string) => (e: CsvEvent): void => {
    const s = state();
    if (!isCurrent(g) || !s || s.phase !== "running" || s.job?.jobId !== jobId) return;
    if (e.event === "phase") patch({ job: { ...s.job, phase: e.phase } });
    else if (e.event === "progress") {
      patch({ job: { ...s.job, bytes: e.bytes, totalBytes: e.totalBytes ?? s.job.totalBytes, records: e.records } });
    }
    // `started` ve `finished` yok sayılır: sonuç komutun dönüş değeridir.
  };

  /** `plan_changed`: hedef ve kolon listesi yenilenir (seçimler adla korunur). */
  const reloadTarget = async (g: number): Promise<void> => {
    const s = state();
    if (!s || s.serverId === null || s.databaseOid === null || s.object === null) return;
    patch({ notice: "table", targetBusy: true });
    const t = await loadTarget(s.serverId, s.databaseOid, s.object, g);
    if (t === null || !isCurrent(g)) return;
    if (state()?.phase !== "ready") {
      patch({ targetBusy: false });
      return;
    }
    if (typeof t === "string") {
      // Yenileme başarısız: "kolon listesi yenilendi" bildirimi yanıltır; yalnız hata (M1b).
      patch({ targetBusy: false, startError: t, notice: null });
      return;
    }
    patch({ targetBusy: false, target: t, columns: columnsOf(t, state()!.columns) });
  };

  /** Komut hatası (`started` öncesi; spec §13.2 B12): iş yok sayılır, ayarlara dönülür. */
  const startFailed = async (g: number, code: string, message: string, hint: string | null, detail: string | null): Promise<void> => {
    patch({ phase: "ready", job: null, cancelRequested: false, closeAsk: false });
    if (state()?.closing) {
      close();
      return;
    }
    if (code === "plan_changed") {
      await reloadTarget(g);
      return;
    }
    if (code === "invalid_request") {
      patch({ serverIssues: [{ path: detail ?? "", message }] });
      return;
    }
    // `config` (EXPORT_TARGET_MSG) dahil: ileti aynen.
    patch({ startError: hint ? `${message} ${hint}` : message });
  };

  const start = async (): Promise<void> => {
    const s = state();
    if (!s || !gate().can || !s.target || s.serverId === null || s.databaseOid === null || s.object === null) return;
    const g = gen;
    patch({ picking: true, startError: null });
    let path: string | null;
    try {
      path = await deps.pickSave(defaultFileName(s.target.source.name, new Date(deps.now())));
    } catch (e) {
      if (isCurrent(g)) patch({ picking: false, startError: toPayload(e).message });
      return;
    }
    if (!isCurrent(g)) return;
    patch({ picking: false });
    if (path === null || !ready()) return;
    const cur = state()!;
    if (!cur.target) return;
    const request: CsvExportRequest = {
      path,
      object: cur.target.source.object,
      fingerprint: cur.target.source.fingerprint,
      columns: requestColumns(cur.columns),
      format: toFormat(cur.form),
      bom: effectiveBom(cur),
    };
    const serverId = s.serverId;
    const databaseOid = s.databaseOid;
    const memKey = memoryKey(serverId, databaseOid, s.object.oid);
    for (let attempt = 0; ; attempt++) {
      // Her başlatma ve her yeniden deneme yeni kimlik (spec §13.1); erken iptal bu kimliği kullanır.
      const jobId = deps.newId();
      patch({
        phase: "running", startError: null, summary: null, notice: null, serverIssues: [], elapsedMs: 0,
        job: { jobId, phase: null, bytes: 0, totalBytes: null, records: 0, startedAt: deps.now() },
      });
      startTick();
      let summary: CsvSummary;
      try {
        summary = await api.csvExportStart(serverId, databaseOid, request, jobId, onEvent(g, jobId));
      } catch (e) {
        if (!isCurrent(g)) return;
        stopTick();
        const err = toPayload(e);
        if (err.code === "not_connected" && attempt === 0 && !state()?.cancelRequested) {
          const ok = await connectSafe(serverId);
          if (!isCurrent(g)) return;
          if (ok && !state()?.cancelRequested) continue;
          await startFailed(g, err.code, ok ? err.message : tc.errors.notConnected, null, null);
          return;
        }
        await startFailed(g, err.code, err.message, err.hint, err.detail);
        return;
      }
      if (!isCurrent(g)) return;
      stopTick();
      const done = state()!;
      patch({ phase: "done", summary, closeAsk: false });
      if (summary.outcome === "success") rememberExport(memKey, { form: done.form, bom: done.bom });
      // Yalnız iptal tuttuysa kapanır; geç iptalde dosya yazılmıştır, sonuç gösterilir (I2).
      if (done.closing) {
        if (summary.outcome === "cancelled") close();
        else patch({ closing: false });
      }
      return;
    }
  };

  /** Erken iptal dahil (`started` beklenmez; §13.4). Hata yutulur (iş zaten bitmiş olabilir). */
  const cancel = (): void => {
    const s = state();
    if (!s || s.phase !== "running" || !s.job || s.cancelRequested) return;
    patch({ cancelRequested: true });
    const jobId = s.job.jobId;
    try {
      void Promise.resolve(api.csvCancel(jobId)).catch(() => {});
    } catch {
      // yutulur
    }
  };

  const canReveal = (): boolean => {
    const s = state();
    return s?.phase === "done" && s.summary?.outcome === "success" && !!s.summary.outputPath;
  };
  /** "Klasörü göster"; hata yalnız arka ucun iletisiyle bildirilir (yol içermez; Karar 18 istisnası). */
  const reveal = async (): Promise<void> => {
    const path = canReveal() ? state()!.summary!.outputPath! : null;
    if (path === null) return;
    try {
      await deps.reveal(path);
    } catch (e) {
      deps.notify(toPayload(e).message, "error");
    }
  };

  /** Sonuçtan ayarlara: biçim, BOM ve kolon seçimi korunur. */
  const backToSettings = (): void => {
    const s = state();
    if (!s || s.phase !== "done") return;
    patch({ phase: "ready", summary: null, job: null, cancelRequested: false, startError: null, elapsedMs: 0 });
  };

  // --- Kapatma ---
  const release = () => {
    gen++;
    stopTick();
    setState(null);
  };
  const close = () => {
    release();
    deps.onClosed();
  };
  const requestClose = (): void => {
    const s = state();
    if (!s) return;
    if (s.phase === "running") {
      if (!s.closing) patch({ closeAsk: true });
      return;
    }
    close();
  };
  const answerClose = (yes: boolean): void => {
    const s = state();
    if (!s) return;
    if (!yes) {
      patch({ closeAsk: false });
      return;
    }
    if (s.phase !== "running") {
      close();
      return;
    }
    cancel();
    patch({ closeAsk: false, closing: true });
  };
  /** Bileşen `onCleanup`: çalışan iş sessizce iptal edilir, durum bırakılır. */
  const dispose = (): void => {
    const s = state();
    if (s?.phase === "running" && s.job && !s.cancelRequested) cancel();
    release();
  };

  return {
    state: state as Accessor<ExportState | null>, open, setForm, setBom, toggleColumn, setAllColumns, dismissNotice, gate,
    start, cancel, canReveal, reveal, backToSettings, requestClose, answerClose, dispose,
  };
}

export type ExportController = ReturnType<typeof createExportController>;
