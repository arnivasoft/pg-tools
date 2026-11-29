// Bağımlılık satırından ağaçta gösterme (tembel parça). Kaynak: src/features/search/search-reveal.ts (birebir kopya; birleştirme backlog'da).
// Ortak modül iki tembel parçaya ortak bir parça doğurur ve ana paketin __vite__mapDeps dizisine girdi ekler (Plan 42 Karar 7). Eşlik: deps-reveal.test.ts.
import type { ExplorerController } from "../explorer/controller";
import type { TreeState } from "../explorer/tree-model";

export type RevealController = Pick<ExplorerController, "setFilter" | "expand" | "reload" | "select">;

// tree-model ROOT ("") — değer içe aktarımı ana pakete dışa aktarım ekler; eşitlik deps-reveal.test.ts'te sabitlenir.
const ROOT = "";

/**
 * Nesne arama sonucuna gider (Plan 32): süzgeci temizler, sunucunun ağaçtaki atalarını ve sunucuyu açar, arka uçtan
 * gelen zinciri (`path`, sunucunun çocuğundan hedefin ebeveynine) sırayla açar ve hedefi seçer. Yüklü ama eskimiş bir
 * liste bir kez yeniden okunur. `false`: sunucu bağlanamadı ya da bir adım ağaçta yok.
 */
export async function revealNode(ctl: RevealController, state: () => TreeState, serverId: string, path: string[], id: string): Promise<boolean> {
  ctl.setFilter("");
  const server = [...state().nodes.values()].find((n) => n.kind === "server" && n.serverId === serverId);
  if (!server) return false;
  const above: string[] = [];
  for (let cur = state().parent.get(server.id); cur !== undefined && cur !== ROOT; cur = state().parent.get(cur)) above.unshift(cur);
  for (const a of above) await ctl.expand(a);
  await ctl.expand(server.id);
  if (!state().expanded.has(server.id)) return false;
  let prev = server.id;
  for (const step of [...path, id]) {
    if (!state().nodes.has(step) && state().children.has(prev)) await ctl.reload(prev);
    if (!state().nodes.has(step)) return false;
    if (step !== id) await ctl.expand(step);
    prev = step;
  }
  ctl.select(id);
  return true;
}

/** Düğümün (kendisi dâhil) yukarı doğru ilk sunucu atasının `serverId`'si; yoksa `null` (düğüm bu arada düşmüş olabilir). */
export function serverIdOf(state: TreeState, id: string): string | null {
  for (let cur: string | undefined = id; cur !== undefined && cur !== ROOT; cur = state.parent.get(cur)) {
    const n = state.nodes.get(cur);
    if (n && n.kind === "server") return n.serverId;
  }
  return null;
}
