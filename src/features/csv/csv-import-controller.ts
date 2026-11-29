// CSV içe aktarma denetleyicisi (Plan 33b Karar 11; yedekleme denetleyicisi kalıbı: tek `state` sinyali, kuşak sayacı,
// enjekte zamanlayıcı). Bu dilim: açılış (hedef), dosya seçimi, biçim ayarı, gecikmeli önizleme, eşleme kurulumu,
// adım geçişleri ve kapatma. Plan, onay, başlatma ve iptal Task 4–5'te eklenir.
//
// Kurallar:
// - `gen`: aç/kapa kuşağı; eski kuşağın yanıtı durum yazmaz.
// - `inspectGen`: her önizleme isteği ve her biçim değişikliği artırır; yalnız son isteğin yanıtı kabul edilir.
// - Öneri (`suggested`) yalnız dosya seçimindeki ilk yanıtta uygulanır; biçim değişirse önizleme bir kez yeniden istenir.
// - Gizlilik (Karar 18): yol, hücre ve başlık metinleri yalnız durumda tutulur; `console.*`/depolama/bildirim yok.
import { createSignal, type Accessor } from "solid-js";
import { tc } from "../../app/strings-csv";
import type { CsvPreview } from "../../ipc/bindings/CsvPreview";
import type { CsvTarget } from "../../ipc/bindings/CsvTarget";
import type { DdlTarget } from "../../ipc/bindings/DdlTarget";
import type { ObjectRef } from "../../ipc/bindings/ObjectRef";
import { toPayload } from "../../ipc/errors";
import type { CsvApi } from "./csv-commands";
import type { CsvDialogDeps } from "./CsvDialogs";
import { applySuggestion, DEFAULT_FORM, toFormat, validateFormat, type FieldIssue, type FormatForm } from "./csv-format-model";
import { autoMapByName, mapByOrder, remembered } from "./csv-mapping-model";
import { importMemory, memoryKey } from "./csv-memory";

export const INSPECT_DELAY_MS = 200;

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
  /** Arka ucun `invalid_request` (ve Task 4'te `CsvPlan.errors`) alan hataları. */
  serverIssues: FieldIssue[];
  preview: CsvPreview | null;
  previewBusy: boolean;
  previewError: { message: string; hint: string | null } | null;
  mapping: (string | null)[];
  ambiguous: number[];
  closeAsk: boolean;
  closing: boolean;
  /** Önizlemede vurgulanacak `record` (Task 5: hatalı kayıt). */
  highlight: number | null;
}

function initial(nodeId: string): ImportState {
  return {
    nodeId, phase: "loading", step: 1, loadError: null, serverId: null, databaseOid: null, object: null, serverName: "",
    target: null, path: null, form: DEFAULT_FORM, formIssues: [], serverIssues: [], preview: null, previewBusy: false,
    previewError: null, mapping: [], ambiguous: [], closeAsk: false, closing: false, highlight: null,
  };
}

const sameHeader = (a: string[] | null, b: string[] | null) =>
  a === b || (a !== null && b !== null && a.length === b.length && a.every((x, i) => x === b[i]));
const sameForm = (a: FormatForm, b: FormatForm) =>
  (Object.keys(a) as (keyof FormatForm)[]).every((k) => a[k] === b[k]);

export function createImportController(deps: CsvImportDeps) {
  const { api } = deps;
  const [state, setState] = createSignal<ImportState | null>(null);
  let gen = 0;
  let inspectGen = 0;
  let inspectTimer: unknown = null;
  /** Açılışta hafızadan okunan "atla" kararları (başlık adları). */
  let skipped: ReadonlySet<string> = new Set();

  const patch = (p: Partial<ImportState>) => setState((s) => (s ? { ...s, ...p } : s));
  const isCurrent = (g: number) => g === gen && state() !== null;
  const ready = () => state()?.phase === "ready";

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

  // --- Önizleme ---
  /** Önizleme geldiğinde eşleme: alan sayısı ya da başlık değiştiyse yeniden kurulur (Karar 11). */
  const mappingFor = (s: ImportState, p: CsvPreview): Pick<ImportState, "mapping" | "ambiguous"> => {
    if (p.fieldCount === s.mapping.length && sameHeader(s.preview?.header ?? null, p.header)) {
      return { mapping: s.mapping, ambiguous: s.ambiguous };
    }
    const cols = s.target?.source.columns ?? [];
    const auto = p.header !== null ? autoMapByName(p.header, cols) : mapByOrder(p.fieldCount, cols);
    return { mapping: remembered(auto.mapping, p.header, skipped), ambiguous: auto.ambiguous };
  };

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
        patch({ previewBusy: false, serverIssues: [{ path: err.detail ?? "format", message: err.message }] });
      } else {
        patch({ previewBusy: false, previewError: { message: err.message, hint: err.hint } });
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
    stopInspect();
    patch({ path, preview: null, mapping: [], ambiguous: [], previewError: null, serverIssues: [], highlight: null });
    await inspect({ suggest: true, advance: true });
  };

  const setForm = (p: Partial<FormatForm>): void => {
    const s = state();
    if (!s || s.phase !== "ready") return;
    const form = { ...s.form, ...p };
    const formIssues = validateFormat(toFormat(form));
    stopInspect();
    const valid = formIssues.length === 0 && s.path !== null;
    patch({ form, formIssues, serverIssues: [], previewBusy: valid });
    if (!valid) return;
    const mine = inspectGen;
    inspectTimer = deps.setTimer(() => {
      inspectTimer = null;
      if (mine === inspectGen) void inspect({ suggest: false, advance: false });
    }, INSPECT_DELAY_MS);
  };

  // --- Adımlar ---
  const next = (): void => {
    const s = state();
    if (!s || s.phase !== "ready" || !s.preview) return;
    if (s.step === 1) patch({ step: 2 });
    else if (s.step === 2 && s.formIssues.length === 0 && s.preview.fieldCount > 0) patch({ step: 3 });
  };
  const back = (): void => {
    const s = state();
    if (!s || s.phase !== "ready" || s.step === 1) return;
    patch({ step: s.step === 3 ? 2 : 1 });
  };

  // --- Kapatma ---
  const close = () => {
    gen++;
    stopInspect();
    skipped = new Set();
    setState(null);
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
    // Task 5: iş iptali (`cancel()`) burada istenir; sonuç gelince kapanır.
    patch({ closeAsk: false, closing: true });
  };
  const dispose = (): void => {
    gen++;
    stopInspect();
    skipped = new Set();
    setState(null);
  };

  return { state: state as Accessor<ImportState | null>, open, pickFile, setForm, next, back, requestClose, answerClose, dispose };
}

export type ImportController = ReturnType<typeof createImportController>;
