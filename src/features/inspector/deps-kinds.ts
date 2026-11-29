import type { NodeKind } from "../../ipc/bindings/NodeKind";
/** Bağımlılık sekmeleri: sunucu, sunucu grubu ve koleksiyon düğümleri dışında her düğüm (spec §2.1). */
export const hasDeps = (k: NodeKind): boolean => k !== "server" && k !== "serverGroup" && !k.endsWith("Collection");
/** Seçili sekme bu düğümde yoksa "properties" gösterilir; seçim silinmez, desteklenen düğüme dönünce sekme geri gelir. */
export const shownTab = (tab: string, k: NodeKind): string => (tab.startsWith("dep") && !hasDeps(k) ? "properties" : tab);
