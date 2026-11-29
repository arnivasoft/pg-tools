// CSV içe aktarma denetleyicisi (Plan 33b Karar 11; yedekleme denetleyicisi kalıbı: tek `state` sinyali, kuşak sayacı,
// enjekte zamanlayıcı). Bu dilim: açılış (hedef), dosya seçimi, biçim ayarı, gecikmeli önizleme, eşleme kurulumu,
// adım geçişleri, 3. adımın eşleme/seçenek/plan/onay durumu, başlatma, ilerleme, iptal, sonuç ve kapatma.
//
// Kurallar:
// - `gen`: aç/kapa kuşağı; eski kuşağın yanıtı durum yazmaz.
// - `inspectGen`: her önizleme isteği ve her biçim değişikliği artırır; yalnız son isteğin yanıtı kabul edilir.
// - `planGen`: her plan zamanlaması artırır; yalnız son plan yanıtı kabul edilir.
// - Öneri (`suggested`) yalnız dosya seçimindeki ilk yanıtta uygulanır; biçim değişirse önizleme bir kez yeniden istenir.
// - Onaylar (`checks`) her `gateKey` değişiminde `EMPTY_CHECKS`'e döner (`patch` içinde, her yazımda denetlenir).
// - `plan_changed`: kullanıcının tetiklediği her plan için en çok bir otomatik hedef yenilemesi (`autoReloaded`); ikincisi
//   `planError` yazar. Yenileme beklerken plan kuşağı değiştiyse (kullanıcı değişikliği) eşleme yeniden kurulmaz.
// - Başlatma (spec §13.1, §13.2 B12): her çağrı ve her `not_connected` yeniden denemesi yeni `jobId`; olaylardan yalnız
//   `phase`/`progress` okunur, sonuç dönüş değeridir (`finished` olayı yok sayılır). İptal `started`'ı beklemez (§13.4).
// - Gizlilik (Karar 18): yol, hücre ve başlık metinleri yalnız durumda tutulur; `console.*`/depolama/bildirim yok.
import { createSignal, type Accessor } from "solid-js";
import { tc } from "../../app/strings-csv";
import type { CsvImportRequest } from "../../ipc/bindings/CsvImportRequest";
import type { CsvPlan } from "../../ipc/bindings/CsvPlan";
import type { CsvEvent } from "../../ipc/bindings/CsvEvent";
import type { CsvPhase } from "../../ipc/bindings/CsvPhase";
import type { CsvPreview } from "../../ipc/bindings/CsvPreview";
import type { CsvSummary } from "../../ipc/bindings/CsvSummary";
import type { CsvTarget } from "../../ipc/bindings/CsvTarget";
import type { DdlTarget } from "../../ipc/bindings/DdlTarget";
import type { ObjectRef } from "../../ipc/bindings/ObjectRef";
import { toPayload } from "../../ipc/errors";
import type { CsvApi } from "./csv-commands";
import type { CsvDialogDeps } from "./CsvDialogs";
import { applySuggestion, DEFAULT_FORM, toFormat, validateFormat, type FieldIssue, type FormatForm } from "./csv-format-model";
import { canStart, EMPTY_CHECKS, gateKey, gateReason, issueSlot, startFlags, type GateChecks, type GateInput } from "./csv-gate-model";
import { autoMapByName, duplicates, insertBlocked, mapByOrder, remembered } from "./csv-mapping-model";
import { importMemory, memoryKey, rememberImport } from "./csv-memory";

export const INSPECT_DELAY_MS = 200;
export const PLAN_DELAY_MS = 150;
/** Geçen süre sayacının adımı (Karar 15). */
export const TICK_MS = 1000;
/** İstemci sınırı (spec §13.2 `lockTimeoutMs` en çok 600000 ms). */
export const LOCK_TIMEOUT_MAX_SEC = 600;

export interface CsvImportDeps {
  api: Pick<CsvApi, "csvInspect" | "csvTarget" | "csvImportPlan" | "csvImportStart" | "csvCancel">;
  ddlTargetOf: CsvDialogDeps["ddlTargetOf"];
  connect: CsvDialogDeps["connect"];
  servers: CsvDialogDeps["servers"];
  /** CsvDialogs, `deps.dialog.open`'dan kurar (Karar 11 süzgeçleri). */
  pickFile: () => Promise<string | null>;
  refreshInspector?: () => void;
  newId: () => string;
  now: () => number;
  setTimer: (fn: () => void, ms: number) => unknown;
  clearTimer: (h: unknown) => void;
  onClosed: () => void;
}

export type ImportPhase = "loading" | "loadError" | "ready" | "running" | "done";
export type ImportStep = 1 | 2 | 3;

export interface ImportJob {
  jobId: string;
  phase: CsvPhase | null;
  bytes: number;
  totalBytes: number | null;
  records: number;
  startedAt: number;
}

export interface ImportState {
  nodeId: string;
  phase: ImportPhase;
  step: ImportStep;
  loadError: string | null;
  serverId: string | null;
  databaseOid: number | null;
  object: ObjectRef | null;
  serverName: string;
  target: CsvTarget | null;
  path: string | null;
  form: FormatForm;
  formIssues: FieldIssue[];
  /** Arka ucun `invalid_request` ve `CsvPlan.errors` alan hataları. */
  serverIssues: FieldIssue[];
  preview: CsvPreview | null;
  previewBusy: boolean;
  previewError: { message: string; hint: string | null } | null;
  mapping: (string | null)[];
  ambiguous: number[];
  truncate: boolean;
  lockTimeoutMs: number;
  /** Girişteki saniye (geçersiz olabilir; `lockTimeoutIssue` doluyken `lockTimeoutMs` son geçerli değerdir). */
  lockTimeoutSec: number;
  lockTimeoutIssue: string | null;
  plan: CsvPlan | null;
  planBusy: boolean;
  planError: { message: string; hint: string | null } | null;
  checks: GateChecks;
  /** `checks`'in bağlı olduğu `gateKey`. */
  checksKey: string;
  notice: "file" | "table" | null;
  closeAsk: boolean;
  closing: boolean;
  /** Önizlemede vurgulanacak `record` (hatalı kayıt önizlemedeyse). */
  highlight: number | null;
  job: ImportJob | null;
  /** `job.startedAt`'tan beri geçen süre; `TICK_MS`'de bir yenilenir. */
  elapsedMs: number;
  cancelRequested: boolean;
  summary: CsvSummary | null;
  /** Başlatma komut hatası (`ErrorPayload.message` + varsa `hint`). */
  startError: string | null;
}

const keyOf = (s: ImportState) =>
  gateKey(toFormat(s.form), s.mapping, s.truncate, s.lockTimeoutMs, s.plan, s.path, s.preview?.fileStamp ?? null);

function initial(nodeId: string): ImportState {
  const s: ImportState = {
    nodeId, phase: "loading", step: 1, loadError: null, serverId: null, databaseOid: null, object: null, serverName: "",
    target: null, path: null, form: DEFAULT_FORM, formIssues: [], serverIssues: [], preview: null, previewBusy: false,
    previewError: null, mapping: [], ambiguous: [], truncate: false, lockTimeoutMs: 5000, lockTimeoutSec: 5, lockTimeoutIssue: null,
    plan: null, planBusy: false, planError: null, checks: EMPTY_CHECKS, checksKey: "", notice: null, closeAsk: false, closing: false,
    highlight: null, job: null, elapsedMs: 0, cancelRequested: false, summary: null, startError: null,
  };
  return { ...s, checksKey: keyOf(s) };
}

/** 3. adım onay kapısının girdisi (Karar 10). */
export function gateInputOf(s: ImportState): GateInput {
  return {
    plan: s.plan,
    planBusy: s.planBusy,
    truncate: s.truncate,
    production: s.target?.production ?? false,
    serverName: s.serverName,
    locked: s.target?.source.locked ?? false,
    noInsert: s.target ? insertBlocked(s.target.source) : false,
    formIssues: s.formIssues.length + (s.lockTimeoutIssue !== null ? 1 : 0),
    mappingIssues: duplicates(s.mapping).size,
  };
}

const sameHeader = (a: string[] | null, b: string[] | null) =>
  a === b || (a !== null && b !== null && a.length === b.length && a.every((x, i) => x === b[i]));
const sameForm = (a: FormatForm, b: FormatForm) =>
  (Object.keys(a) as (keyof FormatForm)[]).every((k) => a[k] === b[k]);
/** Önizleme isteğinin doğurduğu sunucu hataları (biçim alanları ve yol). */
const fromInspect = (i: FieldIssue) => i.path === "path" || i.path === "format" || issueSlot(i.path).kind === "format";

export function createImportController(deps: CsvImportDeps) {
  const { api } = deps;
  const [state, setState] = createSignal<ImportState | null>(null);
  let gen = 0;
  let inspectGen = 0;
  let inspectTimer: unknown = null;
  let planGen = 0;
  let planTimer: unknown = null;
  let tickTimer: unknown = null;
  /** Son kullanıcı değişikliğinden beri `plan_changed` için hedef bir kez otomatik yenilendi mi. */
  let autoReloaded = false;
  /** Açılışta hafızadan okunan "atla" kararları (başlık adları). */
  let skipped: ReadonlySet<string> = new Set();

  const patch = (p: Partial<ImportState>) =>
    setState((s) => {
      if (!s) return s;
      const n = { ...s, ...p };
      const key = keyOf(n);
      return key === n.checksKey ? n : { ...n, checks: EMPTY_CHECKS, checksKey: key };
    });
  const isCurrent = (g: number) => g === gen && state() !== null;
  const ready = () => state()?.phase === "ready";
  const atStep3 = () => {
    const s = state();
    return s !== null && s.phase === "ready" && s.step === 3;
  };

  const connectSafe = async (serverId: string): Promise<boolean> => {
    try {
      return await deps.connect(serverId);
    } catch {
      return false;
    }
  };
  const stopInspect = () => {
    inspectGen++;
    if (inspectTimer !== null) deps.clearTimer(inspectTimer);
    inspectTimer = null;
  };
  const stopPlan = () => {
    planGen++;
    if (planTimer !== null) deps.clearTimer(planTimer);
    planTimer = null;
  };
  const stopTick = () => {
    if (tickTimer !== null) deps.clearTimer(tickTimer);
    tickTimer = null;
  };
  /** Geçen süre: iş sürerken `TICK_MS`'de bir `now() - startedAt`. */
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
  /** Kullanıcı bir denetimi değiştirdi: `plan_changed` otomatik yenileme hakkı yenilenir. */
  const userChanged = () => {
    autoReloaded = false;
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
    stopInspect();
    stopPlan();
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
    const mem = importMemory(memoryKey(serverId, databaseOid, object.oid));
    skipped = mem?.skipped ?? new Set();
    const form = mem?.form ?? DEFAULT_FORM;
    patch({ phase: "ready", step: 1, target, form, formIssues: validateFormat(toFormat(form)) });
  };

  // --- Eşleme ---
  const autoMapping = (s: ImportState, p: CsvPreview): Pick<ImportState, "mapping" | "ambiguous"> => {
    const cols = s.target?.source.columns ?? [];
    const auto = p.header !== null ? autoMapByName(p.header, cols) : mapByOrder(p.fieldCount, cols);
    return { mapping: remembered(auto.mapping, p.header, skipped), ambiguous: auto.ambiguous };
  };
  /** Önizleme geldiğinde eşleme: alan sayısı ya da başlık değiştiyse yeniden kurulur (Karar 11). */
  const mappingFor = (s: ImportState, p: CsvPreview): Pick<ImportState, "mapping" | "ambiguous"> => {
    if (p.fieldCount === s.mapping.length && sameHeader(s.preview?.header ?? null, p.header)) {
      return { mapping: s.mapping, ambiguous: s.ambiguous };
    }
    return autoMapping(s, p);
  };

  // --- Plan ---
  const requestPlan = async (mine: number): Promise<void> => {
    const g = gen;
    const stale = () => !isCurrent(g) || mine !== planGen || !atStep3();
    for (let attempt = 0; ; attempt++) {
      const s = state();
      if (!s || stale() || !s.preview || !s.target || s.path === null || s.serverId === null || s.databaseOid === null) return;
      const request: CsvImportRequest = {
        path: s.path,
        fileStamp: s.preview.fileStamp,
        object: s.target.source.object,
        fingerprint: s.target.source.fingerprint,
        format: toFormat(s.form),
        mapping: s.mapping,
        truncate: s.truncate,
        lockTimeoutMs: s.lockTimeoutMs,
      };
      let plan: CsvPlan;
      try {
        plan = await api.csvImportPlan(s.serverId, s.databaseOid, request);
      } catch (e) {
        if (stale()) return;
        const err = toPayload(e);
        if (err.code === "not_connected" && attempt === 0) {
          const ok = await connectSafe(s.serverId);
          if (stale()) return;
          if (ok) continue;
          patch({ plan: null, planBusy: false, planError: { message: tc.errors.notConnected, hint: null } });
          return;
        }
        if (err.code === "plan_changed") {
          if (autoReloaded) {
            // Yenilenen hedefle de değişti: döngüye girmeden kullanıcıya bırakılır.
            patch({ plan: null, planBusy: false, planError: { message: err.message, hint: null } });
            return;
          }
          autoReloaded = true;
          await reloadTarget(g);
          return;
        }
        if (err.code === "invalid_request") {
          patch({ plan: null, planBusy: false, planError: null, serverIssues: [{ path: err.detail ?? "", message: err.message }] });
          return;
        }
        patch({ plan: null, planBusy: false, planError: { message: err.message, hint: err.hint } });
        return;
      }
      if (stale()) return;
      patch({ plan, planBusy: false, planError: null, serverIssues: plan.errors.map((x) => ({ path: x.path, message: x.message })) });
      return;
    }
  };

  /**
   * `plan_changed`: hedef yeniden okunur, eşleme yeniden kurulur, plan yeniden istenir (Karar 11). Okuma sürerken plan kuşağı
   * değiştiyse (kullanıcı değişikliği yeni plan zamanladı) eşleme yeniden kurulmaz ve plan yeniden zamanlanmaz.
   */
  const reloadTarget = async (g: number): Promise<void> => {
    const s = state();
    if (!s || s.serverId === null || s.databaseOid === null || s.object === null) return;
    patch({ notice: "table" });
    const pg = planGen;
    const t = await loadTarget(s.serverId, s.databaseOid, s.object, g);
    if (t === null || !isCurrent(g) || pg !== planGen || state()?.phase !== "ready") return;
    if (typeof t === "string") {
      patch({ plan: null, planBusy: false, planError: { message: t, hint: null } });
      return;
    }
    const cur = state()!;
    const rebuilt = cur.preview ? autoMapping({ ...cur, target: t }, cur.preview) : { mapping: cur.mapping, ambiguous: cur.ambiguous };
    patch({ target: t, ...rebuilt, plan: null, serverIssues: [] });
    schedulePlan();
  };

  /**
   * 3. adımda 150 ms gecikmeli plan; seçenek geçersizse ya da hedefte INSERT yetkisi yoksa (I1: arka uç yalnız yanıltıcı
   * "En az bir kolon eşlenmeli." verirdi; şerit ve kapı gerekçesi nedeni söyler) plan istenmez.
   */
  const schedulePlan = (): void => {
    stopPlan();
    const s = state();
    if (!s || !atStep3()) return;
    if (s.lockTimeoutIssue !== null || s.formIssues.length > 0 || !s.preview || (s.target !== null && insertBlocked(s.target.source))) {
      patch({ plan: null, planBusy: false, planError: null });
      return;
    }
    patch({ planBusy: true, planError: null });
    const mine = planGen;
    planTimer = deps.setTimer(() => {
      planTimer = null;
      if (mine === planGen) void requestPlan(mine);
    }, PLAN_DELAY_MS);
  };

  // --- Önizleme ---
  const inspect = async (opts: { suggest: boolean; advance: boolean }): Promise<void> => {
    const s = state();
    if (!s || s.phase !== "ready" || s.path === null) return;
    const mine = ++inspectGen;
    const g = gen;
    const stale = () => !isCurrent(g) || mine !== inspectGen;
    patch({ previewBusy: true });
    let p: CsvPreview;
    try {
      p = await api.csvInspect(s.path, toFormat(s.form));
    } catch (e) {
      if (stale()) return;
      const err = toPayload(e);
      if (err.code === "invalid_request") {
        patch({ previewBusy: false, previewError: null, serverIssues: [{ path: err.detail ?? "format", message: err.message }] });
      } else {
        patch({
          previewBusy: false,
          previewError: { message: err.message, hint: err.hint },
          serverIssues: state()!.serverIssues.filter((i) => !fromInspect(i)),
        });
      }
      return;
    }
    if (stale()) return;
    const cur = state()!;
    if (opts.suggest) {
      const form = applySuggestion(cur.form, p.suggested);
      const formIssues = validateFormat(toFormat(form));
      if (!sameForm(form, cur.form) && formIssues.length === 0) {
        patch({ form, formIssues });
        return inspect({ suggest: false, advance: opts.advance });
      }
    }
    patch({
      preview: p, previewBusy: false, previewError: null, serverIssues: [], ...mappingFor(cur, p),
      ...(opts.advance ? { step: 2 as const } : {}),
    });
    if (atStep3()) schedulePlan();
  };

  const pickFile = async (): Promise<void> => {
    if (!ready()) return;
    const g = gen;
    let path: string | null;
    try {
      path = await deps.pickFile();
    } catch {
      return;
    }
    if (path === null || !isCurrent(g) || !ready()) return;
    userChanged();
    stopInspect();
    stopPlan();
    patch({
      path, preview: null, mapping: [], ambiguous: [], previewError: null, serverIssues: [], highlight: null,
      plan: null, planBusy: false, planError: null, notice: null,
    });
    await inspect({ suggest: true, advance: true });
  };

  const setForm = (p: Partial<FormatForm>): void => {
    const s = state();
    if (!s || s.phase !== "ready") return;
    const form = { ...s.form, ...p };
    const formIssues = validateFormat(toFormat(form));
    userChanged();
    stopInspect();
    const valid = formIssues.length === 0 && s.path !== null;
    patch({ form, formIssues, serverIssues: [], previewBusy: valid, notice: null });
    if (!valid) {
      if (atStep3()) schedulePlan();
      return;
    }
    const mine = inspectGen;
    inspectTimer = deps.setTimer(() => {
      inspectTimer = null;
      if (mine === inspectGen) void inspect({ suggest: false, advance: false });
    }, INSPECT_DELAY_MS);
  };

  // --- 3. adım denetimleri ---
  /** Kullanıcı bir 3. adım denetimini değiştirdi: bildirim silinir, plan yeniden zamanlanır. */
  const changeStep3 = (p: Partial<ImportState>): void => {
    userChanged();
    patch({ ...p, notice: null });
    schedulePlan();
  };

  const setMapping = (i: number, name: string | null): void => {
    const s = state();
    if (!s || !atStep3() || i < 0 || i >= s.mapping.length) return;
    const mapping = s.mapping.slice();
    mapping[i] = name;
    changeStep3({ mapping, ambiguous: s.ambiguous.filter((x) => x !== i) });
  };
  const remapByName = (): void => {
    const s = state();
    if (!s || !atStep3() || !s.preview || s.preview.header === null) return;
    const auto = autoMapByName(s.preview.header, s.target?.source.columns ?? []);
    changeStep3({ mapping: auto.mapping, ambiguous: auto.ambiguous });
  };
  const mapByOrderNow = (): void => {
    const s = state();
    if (!s || !atStep3() || !s.preview) return;
    const auto = mapByOrder(s.preview.fieldCount, s.target?.source.columns ?? []);
    changeStep3({ mapping: auto.mapping, ambiguous: auto.ambiguous });
  };
  const setTruncate = (v: boolean): void => {
    if (!atStep3()) return;
    changeStep3({ truncate: v });
  };
  /** Tam sayı 0–600 sn; aksi alan uyarısı ve plan istenmez (istemci sınırı). */
  const setLockTimeoutSec = (n: number): void => {
    if (!atStep3()) return;
    const valid = Number.isInteger(n) && n >= 0 && n <= LOCK_TIMEOUT_MAX_SEC;
    changeStep3(
      valid
        ? { lockTimeoutSec: n, lockTimeoutMs: n * 1000, lockTimeoutIssue: null }
        : { lockTimeoutSec: n, lockTimeoutIssue: tc.options.lockTimeoutRange },
    );
  };
  const setCheck = (which: "insert" | "truncate", v: boolean): void => {
    const s = state();
    if (!s || !atStep3()) return;
    patch({ checks: { ...s.checks, [which]: v }, notice: null });
  };
  const setTypedName = (typed: string): void => {
    const s = state();
    if (!s || !atStep3()) return;
    patch({ checks: { ...s.checks, typedName: typed }, notice: null });
  };
  const dismissNotice = (): void => {
    patch({ notice: null });
  };

  const gate = (): { input: GateInput; can: boolean; reason: string | null } => {
    const s = state();
    const input: GateInput = s
      ? gateInputOf(s)
      : {
        plan: null, planBusy: false, truncate: false, production: false, serverName: "", locked: false, noInsert: false, formIssues: 0,
        mappingIssues: 0,
      };
    const checks = s?.checks ?? EMPTY_CHECKS;
    return { input, can: s !== null && atStep3() && canStart(input, checks), reason: gateReason(input, checks) };
  };

  // --- Adımlar ---
  const next = (): void => {
    const s = state();
    if (!s || s.phase !== "ready" || !s.preview) return;
    if (s.step === 1) patch({ step: 2 });
    else if (s.step === 2 && s.formIssues.length === 0 && s.preview.fieldCount > 0 && !s.previewBusy && !s.previewError) {
      userChanged();
      patch({ step: 3 });
      schedulePlan();
    }
  };
  const back = (): void => {
    const s = state();
    if (!s || s.phase !== "ready" || s.step === 1) return;
    if (s.step === 3) {
      stopPlan();
      patch({ step: 2, planBusy: false });
      return;
    }
    patch({ step: 1 });
  };

  // --- Çalıştırma ---
  /** Sonucu hafızaya yazar (Karar 13): biçim + eşlemede `null` olan başlık adları. */
  const remember = (s: ImportState): void => {
    if (s.serverId === null || s.databaseOid === null || s.object === null) return;
    const header = s.preview?.header ?? null;
    const skip = new Set<string>();
    if (header !== null) s.mapping.forEach((m, i) => m === null && i < header.length && skip.add(header[i]));
    rememberImport(memoryKey(s.serverId, s.databaseOid, s.object.oid), { form: s.form, skipped: skip });
    skipped = skip;
  };

  const onEvent = (g: number, jobId: string) => (e: CsvEvent): void => {
    const s = state();
    if (!isCurrent(g) || !s || s.phase !== "running" || s.job?.jobId !== jobId) return;
    if (e.event === "phase") patch({ job: { ...s.job, phase: e.phase } });
    else if (e.event === "progress") {
      patch({ job: { ...s.job, bytes: e.bytes, totalBytes: e.totalBytes ?? s.job.totalBytes, records: e.records } });
    }
    // `started` ve `finished` yok sayılır: sonuç komutun dönüş değeridir (Karar 11).
  };

  /** Komut hatası (`started` öncesi; spec §13.2 B12): iş yok sayılır, 3. adıma dönülür. */
  const startFailed = async (g: number, code: string, message: string, hint: string | null, detail: string | null): Promise<void> => {
    patch({ phase: "ready", job: null, cancelRequested: false, closeAsk: false });
    if (state()?.closing) {
      close();
      return;
    }
    if (code === "file_changed") {
      // Onaylar açıkça sıfırlanır: yeniden önizleme başarısız olursa damga (ve `gateKey`) değişmez.
      patch({ notice: "file", checks: EMPTY_CHECKS });
      await inspect({ suggest: false, advance: false });
      return;
    }
    if (code === "plan_changed") {
      stopPlan();
      autoReloaded = true;
      patch({ plan: null });
      await reloadTarget(g);
      return;
    }
    if (code === "invalid_request") {
      patch({ serverIssues: [{ path: detail ?? "", message }] });
      return;
    }
    patch({ startError: hint ? `${message} ${hint}` : message });
  };

  const start = async (): Promise<void> => {
    const s = state();
    if (!s || !gate().can || !s.preview || !s.target || s.path === null || s.serverId === null || s.databaseOid === null) return;
    const g = gen;
    const flags = startFlags(gateInputOf(s), s.checks);
    const request: CsvImportRequest = {
      path: s.path,
      fileStamp: s.preview.fileStamp,
      object: s.target.source.object,
      fingerprint: s.target.source.fingerprint,
      format: toFormat(s.form),
      mapping: s.mapping,
      truncate: s.truncate,
      lockTimeoutMs: s.lockTimeoutMs,
    };
    const serverId = s.serverId;
    const databaseOid = s.databaseOid;
    userChanged();
    stopInspect();
    stopPlan();
    for (let attempt = 0; ; attempt++) {
      // Her başlatma ve her yeniden deneme yeni kimlik (spec §13.1); erken iptal bu kimliği kullanır.
      const jobId = deps.newId();
      patch({
        phase: "running", planBusy: false, startError: null, summary: null, highlight: null, notice: null, elapsedMs: 0,
        job: { jobId, phase: null, bytes: 0, totalBytes: s.preview.fileSize, records: 0, startedAt: deps.now() },
      });
      startTick();
      let summary: CsvSummary;
      try {
        summary = await api.csvImportStart(serverId, databaseOid, request, jobId, flags.confirmed, flags.confirmedProduction, onEvent(g, jobId));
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
      const cur = state()!;
      const rec = summary.failedRecord?.record;
      const highlight = rec !== undefined && cur.preview?.rows.some((r) => r.record === rec) ? rec : null;
      patch({ phase: "done", summary, highlight, closeAsk: false });
      if (summary.outcome === "success") remember(cur);
      // `unknown`: COMMIT sırasında koptu; satırlar eklenmiş olabilir (M6).
      if (summary.outcome === "success" || summary.outcome === "unknown") deps.refreshInspector?.();
      // Kapatma sorusundan sonra yalnız iptal gerçekten tuttuysa kapanır; geç iptal (success), failed ve unknown sonucu
      // gösterilir ve kullanıcı açıkça kapatır (I2).
      if (cur.closing) {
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

  /** Sonuçtan 3. adıma: dosya, biçim, eşleme korunur; onaylar sıfırlanır; hatalı kayıt vurgusu kalır. */
  const backToSettings = (): void => {
    const s = state();
    if (!s || s.phase !== "done") return;
    userChanged();
    patch({
      phase: "ready", step: 3, summary: null, job: null, cancelRequested: false, startError: null, elapsedMs: 0,
      checks: EMPTY_CHECKS,
    });
    schedulePlan();
  };

  // --- Kapatma ---
  const release = () => {
    gen++;
    stopInspect();
    stopPlan();
    stopTick();
    autoReloaded = false;
    skipped = new Set();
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
    // İptal istenir; sonuç `cancelled` (ya da komut hatası) gelince kapanır; başka sonuçta diyalog sonucu gösterir (I2).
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
    state: state as Accessor<ImportState | null>, open, pickFile, setForm, next, back,
    setMapping, remapByName, mapByOrderNow, setTruncate, setLockTimeoutSec, setCheck, setTypedName, dismissNotice, gate,
    start, cancel, backToSettings, requestClose, answerClose, dispose,
  };
}

export type ImportController = ReturnType<typeof createImportController>;
