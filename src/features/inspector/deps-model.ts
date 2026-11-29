// Bağımlılık sekmelerinin saf modeli (tembel parça): istek koşulları, seçim, metinler, oturumluk gizli satır tercihi.
import { createRoot, createSignal } from "solid-js";
import type { DepRow } from "../../ipc/bindings/DepRow";
import type { NodeKind } from "../../ipc/bindings/NodeKind";
import { kindLabel } from "./labels";
import { td } from "./strings-deps";

export type DepsMode = "dependencies" | "dependents";

/** Veritabanının bağımlıları istenmez: sabit not gösterilir (içindeki her şey silinir). */
export const requestNeeded = (mode: DepsMode, kind: NodeKind): boolean => !(mode === "dependents" && kind === "database");
/** CASCADE etkisi veritabanı, rol ve tablespace için hesaplanmaz (arka uç `invalid` ile reddeder). */
export const cascadeAllowed = (kind: NodeKind): boolean => kind !== "database" && kind !== "role" && kind !== "tablespace";

/** CASCADE kutusu işaretlendiği düğüme bağlıdır: başka düğümde (aynı turda) kapalı sayılır; uygun olmayan türde hep kapalı. */
export const cascadeOn = (cascadeFor: string | null, id: string, kind: NodeKind): boolean =>
  cascadeFor === id && cascadeAllowed(kind);

const NAV_KEYS = new Set(["ArrowDown", "ArrowUp", "Home", "End"]);
/** Izgara tuşları. IME bileşiminde hiçbiri; Ctrl+C metin seçiliyken tarayıcıya kalır; diğer değiştiricilerle hiçbiri. */
export function keyAction(
  key: string,
  ctrl: boolean,
  alt: boolean,
  meta: boolean,
  shift: boolean,
  composing: boolean,
  hasSel: boolean,
  textSelected: boolean,
): "move" | "reveal" | "copy" | null {
  if (composing) return null;
  if (ctrl && !alt && !shift && !meta && key.toLowerCase() === "c") return hasSel && !textSelected ? "copy" : null;
  if (ctrl || alt || meta || shift) return null;
  if (key === "Enter") return hasSel ? "reveal" : null;
  return NAV_KEYS.has(key) ? "move" : null;
}

/** Yanıt yalnız aynı düğüm ve aynı `cascade` için geçerlidir; hızlı seçim değişiminde eski yanıt gösterilmez. */
export function current<T>(e: { id: string; cascade: boolean; value: T } | undefined, id: string, cascade: boolean): T | undefined {
  return e && e.id === id && e.cascade === cascade ? e.value : undefined;
}

export const visibleRows = (rows: DepRow[], showHidden: boolean): DepRow[] => (showHidden ? rows : rows.filter((r) => !r.hidden));
export const hiddenCount = (rows: DepRow[]): number => rows.reduce((n, r) => n + (r.hidden ? 1 : 0), 0);

/** Ok/Home/End ile satır gezinmesi; sınırda kalır, boş listede -1, seçim yokken ↓ ilkine ↑ sonuncuya gider. */
export function moveSel(sel: number, n: number, key: string): number {
  if (n <= 0) return -1;
  switch (key) {
    case "ArrowDown":
      return Math.min(sel + 1, n - 1);
    case "ArrowUp":
      return sel < 0 ? n - 1 : Math.max(sel - 1, 0);
    case "Home":
      return 0;
    case "End":
      return n - 1;
    default:
      return sel;
  }
}

export const canReveal = (r: DepRow): boolean => r.hit !== null;
export const typeText = (r: DepRow): string => (r.otherDb !== null ? kindLabel("database") : r.hit ? kindLabel(r.hit.kind) : r.typeLabel);
export const nameText = (r: DepRow): string => (r.otherDb !== null ? td.otherDb(r.otherDb, r.count ?? 0) : r.identity);
export const depText = (r: DepRow): string => (r.otherDb !== null ? "" : r.deptype === "other" ? r.code : td.depType[r.deptype]);

export function notes(mode: DepsMode, kind: NodeKind): string[] {
  if (mode === "dependencies" && kind === "role") return [td.roleNote];
  if (mode === "dependents" && kind === "database") return [td.dbDependents];
  return [];
}

const [showDeps, setShowDeps] = createRoot(() => createSignal(false));
const [showDependents, setShowDependents] = createRoot(() => createSignal(false));
/** İç bağımlılıkları göster/gizle: sekme türü başına oturum boyunca hatırlanır (depolama yok). */
export const hiddenPref = {
  get: (mode: DepsMode): boolean => (mode === "dependencies" ? showDeps() : showDependents()),
  set: (mode: DepsMode, v: boolean): void => {
    (mode === "dependencies" ? setShowDeps : setShowDependents)(v);
  },
};
