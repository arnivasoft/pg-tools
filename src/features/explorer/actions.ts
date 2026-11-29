import { t } from "../../app/strings";
import type { ToastKind } from "../../app/toast-model";
import type { TreeNode } from "../../ipc/bindings/TreeNode";
import type { Api } from "../../ipc/commands";
import { toPayload } from "../../ipc/errors";
import type { ExplorerController } from "./controller";
import { ROOT, ancestorOfKind, isCollection, serverOf, type TreeState } from "./tree-model";
import { canOpenQueryTool } from "../query/open-kinds";
import { canOpenDashboard } from "../dashboard/open-kinds";
import { canOpenData } from "../data/open-kinds";
import { ACL_KINDS, BACKUP_KINDS, DEFAULT_ACL_KINDS, MAINTENANCE_KINDS, canCreateIn, canEditObject, isTableRowKind } from "../designer/ddl-kinds";

/** Kolon/kısıt düğümünün sahibi (koleksiyonlar atlanarak ilk ata) tablo mu (görünüm/MV kolonu ya da domain kısıtı değil). */
function ownedByTable(s: TreeState, id: string): boolean {
  let cur = s.parent.get(id);
  while (cur !== undefined && cur !== ROOT) {
    const kind = s.nodes.get(cur)?.kind;
    if (!kind) return false;
    // foreign table kolonu → foreign table diyaloğu, attnum odağı; Plan 40a.
    if (!isCollection(kind)) return kind === "table" || kind === "foreignTable";
    cur = s.parent.get(cur);
  }
  return false;
}

export type ActionId =
  | "refresh" | "connect" | "disconnect" | "editServer" | "deleteServer"
  | "copyName" | "copyQualifiedName" | "copyDdl" | "openQueryTool" | "openDashboard" | "openData"
  | "createObject" | "editObject" | "renameObject" | "privilegesObject" | "boundObject" | "detachObject" | "defaultPrivilegesObject" | "maintenance" | "backup" | "restore" | "csvImport" | "csvExport" | "schemaDiff" | "searchObjects" | "dropObject";

/** Tek örnekli araç diyaloğunun (tembel `BackupDialogs` parçası) kipi; CSV kipleri o parçada `CsvDialogs`'a yönlenir (Plan 33b). */
export type ToolDialogMode = "backup" | "restore" | "csvImport" | "csvExport";

/**
 * Nesne diyaloğu (designer) eylemleri: adı `Object` ile biten eylemler (ana paket bütçesi için liste yerine sonek);
 * kip, adın `Object` öncesidir (`createObject` → `create`, `privilegesObject` → `privileges`). Yeni bir eylem adı bu soneki kullanmamalıdır.
 */
export type DesignerOpenMode = "create" | "edit" | "rename" | "drop" | "privileges" | "bound" | "detach" | "defaultPrivileges";

export interface ActionDeps {
  state: () => TreeState;
  controller: Pick<ExplorerController, "refresh" | "ensureConnected" | "expand" | "disconnect" | "serverRemoved" | "sessionLost" | "nodeGone">;
  api: Pick<Api, "quoteIdentifiers" | "getDdl" | "deleteServer">;
  copy(text: string): Promise<void>;
  notify(text: string, kind: ToastKind): void;
  editServer(serverId: string): void;
  confirmDelete(name: string): Promise<boolean>;
  /** "Query Tool'da aç" (sunucu/veritabanı/şema/tablo/görünüm). */
  openQueryTool?(id: string): void;
  /** "Dashboard'u aç" (bağlı sunucu / veritabanı). */
  openDashboard?(id: string): void;
  /** "Verileri Görüntüle/Düzenle" (table/view/MV; kilitli sunucuda da açılır — salt okunur). */
  openData?(id: string): void;
  /** Nesne diyaloğunu aç (Schema/Sequence/Extension/Index; `drop` sekme açmaz, silme diyaloğu). */
  openDesigner?(id: string, mode: DesignerOpenMode): void;
  /** "Bakım…" diyaloğu (Plan 25; tembel). */
  openMaintenance?(id: string): void;
  /** "Yedekle…" / "Geri yükle…" / "CSV'den içe aktar…" / "CSV'ye aktar…" diyaloğu (Plan 27, 33b; tembel, tek örnek). */
  openBackup?(id: string, mode: ToolDialogMode): void;
  /** "Şema karşılaştır…" (Plan 30; tembel sekme, kilitli sunucuda da açılır — salt okunur). */
  openSchemaDiff?(id: string): void;
  /** "Nesne ara…" (Plan 32; tembel diyalog, kilitli sunucuda da açılır — salt okunur). */
  openSearch?(id: string): void;
  /** Düğümün sunucusu salt okunur kilitli mi (designer eylemleri kapalı)? Verilmezse ağaçtaki sunucu düğümünün kilidi. */
  serverLocked?(nodeId: string): boolean;
  /** Sunucunun sorgu oturumlarını kapatacak işlemden (silme, bağlantı kesme) önce: açık transaction'lar için sorar. */
  beforeServerChange?(serverId: string, name: string): Promise<boolean>;
  /** İşlemden sonra: o sunucunun sorgu sekmeleri oturumsuz kalır (`gone`: kayıt silindi). */
  afterServerChange?(serverId: string, gone: boolean): void;
}

const SCHEMA_QUALIFIED = ["table", "view", "materializedView", "sequence", "type", "domain", "index", "foreignTable"];
const FUNCTION_LIKE = ["function", "procedure", "triggerFunction"];
// Plan 38: user mapping için nitelikli ad yok.
const SELF_ONLY = ["schema", "database", "role", "tablespace", "extension", "foreignDataWrapper", "foreignServer", "publication", "subscription"];

/** Ata zincirinde `partitionCollection` var mı? (Partition başka şemada olabilir; şema atasına güvenilmez.) */
function underPartitions(s: TreeState, id: string): boolean {
  let cur = s.parent.get(id);
  while (cur !== undefined && cur !== ROOT) {
    if (s.nodes.get(cur)?.kind === "partitionCollection") return true;
    cur = s.parent.get(cur);
  }
  return false;
}

export function qualifiedParts(s: TreeState, id: string): { parts: string[]; suffix: string } | null {
  const node = s.nodes.get(id);
  if (!node) return null;
  const kind = node.kind;
  if (SELF_ONLY.includes(kind)) return { parts: [node.label], suffix: "" };
  const parent = s.parent.get(id) ?? null;
  const schema = ancestorOfKind(s, parent, ["schema"]);
  if (!schema) return null;
  if (SCHEMA_QUALIFIED.includes(kind)) {
    if (underPartitions(s, id)) return null;
    return { parts: [schema.label, node.label], suffix: "" };
  }
  if (FUNCTION_LIKE.includes(kind)) {
    const open = node.label.indexOf("(");
    if (open < 0) return { parts: [schema.label, node.label], suffix: "" };
    return { parts: [schema.label, node.label.slice(0, open)], suffix: node.label.slice(open) };
  }
  if (kind === "column") {
    const rel = ancestorOfKind(s, parent, ["table", "view", "materializedView"]);
    if (!rel || underPartitions(s, id)) return null;
    return { parts: [schema.label, rel.label, node.label], suffix: "" };
  }
  return null;
}

export function actionsFor(s: TreeState, node: TreeNode): ActionId[] {
  const q: ActionId[] = canOpenQueryTool(node.kind) ? ["openQueryTool"] : [];
  if (canOpenData(node.kind)) q.push("openData");
  if (canOpenDashboard(node)) q.push("openDashboard");
  // Plan 32: veritabanında ve altındaki her düğümde (koleksiyonlar dahil); grup 3'ün başı.
  if (ancestorOfKind(s, node.id, ["database"])) q.push("searchObjects");
  if (node.kind === "serverGroup") return ["refresh", "copyName"];
  if (node.kind === "server") {
    return node.flags.connected
      ? [...q, "refresh", "disconnect", "restore", "editServer", "deleteServer", "copyName"]
      : [...q, "connect", "editServer", "deleteServer", "copyName"];
  }
  if (isCollection(node.kind)) return canCreateIn(node.kind) ? [...q, "createObject", "refresh", "copyName"] : [...q, "refresh", "copyName"];
  const out: ActionId[] = [...q];
  // Önceden tanımlı pg_* rolleri arka uçta da reddedilir; menü göstermez.
  if (canEditObject(node.kind) && !(node.kind === "role" && node.flags.system)) {
    // Plan 22: yetkiler düzenlemenin yanında (spec §8 türleri; salt okunur kararını arka uç verir).
    out.push("editObject");
    // User mapping'in adı yok.
    if (node.kind !== "userMapping") out.push("renameObject");
    if (ACL_KINDS.includes(node.kind)) out.push("privilegesObject");
    // Plan 37: partitionCollection atası olan tablo = bölüm/alt bölüm (doğrudan üst denetimiyle eşdeğer; bayt için underPartitions); sınır ve ayırma.
    if (node.kind === "table" && underPartitions(s, node.id)) out.push("boundObject", "detachObject");
    if (DEFAULT_ACL_KINDS.includes(node.kind)) out.push("defaultPrivilegesObject");
    // Plan 25: bakım (VACUUM/ANALYZE/REINDEX/CLUSTER) düzenleme grubunda, silmeden önce.
    if (MAINTENANCE_KINDS.has(node.kind)) out.push("maintenance");
    // Plan 27: yedekleme bakımın ardından; bölüm (partition) altında şema atadan okunamadığı için yok. Sistem nesnesi yok.
    if (BACKUP_KINDS.has(node.kind) && !node.flags.system && !underPartitions(s, node.id)) out.push("backup");
    // Plan 33b: CSV içe/dışa aktarma yedeklemenin ardından; COPY bölüme doğrudan yapılabildiği için bölümde de var.
    if (node.kind === "table" && !node.flags.system) out.push("csvImport", "csvExport");
    if (node.kind === "database") out.push("restore");
    // Plan 30: şema karşılaştırma (veritabanı ve sistem olmayan şema), silmeden önce.
    if (node.kind === "database" || (node.kind === "schema" && !node.flags.system)) out.push("schemaDiff");
    out.push("dropObject");
  }
  else if (isTableRowKind(node.kind) && ownedByTable(s, node.id)) out.push("editObject");
  if (node.hasChildren) out.push("refresh");
  out.push("copyName");
  if (qualifiedParts(s, node.id) !== null) out.push("copyQualifiedName");
  out.push("copyDdl");
  return out;
}

/** Menüde ayırıcı yerleşimi için eylem grubu. */
export function groupOf(a: ActionId): number {
  if (a === "openQueryTool" || a === "openDashboard" || a === "openData") return -1;
  if (a.endsWith("Object") || a === "maintenance" || a === "backup" || a === "restore" || a === "csvImport" || a === "csvExport" || a === "schemaDiff" || a === "searchObjects") return 3;
  if (a === "refresh" || a === "connect" || a === "disconnect") return 0;
  if (a === "editServer" || a === "deleteServer") return 1;
  return 2;
}

/** Eylem görünür ama kapalıysa gerekçesi (menüde `title`); designer eylemleri kilitli sunucuda kapalıdır. */
export function disabledReason(a: ActionId, deps: Pick<ActionDeps, "serverLocked" | "state">, nodeId: string): string | null {
  // `backup` ve `csvExport` kilitte açıktır (salt okunur); `restore` ve `csvImport` kapanır.
  const locked = (a.endsWith("Object") || a === "maintenance" || a === "restore" || a === "csvImport") && (deps.serverLocked?.(nodeId) ?? serverOf(deps.state(), nodeId)?.flags.locked);
  return locked ? t.query.hint.locked : null;
}

export async function executeAction(deps: ActionDeps, action: ActionId, id: string): Promise<void> {
  const node = deps.state().nodes.get(id);
  if (!node) {
    deps.notify(t.menu.gone, "error");
    return;
  }
  const serverId = node.kind === "server" ? node.serverId : (serverOf(deps.state(), id)?.serverId ?? null);
  try {
    switch (action) {
      case "refresh":
        await deps.controller.refresh(id);
        return;
      case "connect":
        if (await deps.controller.ensureConnected(id)) await deps.controller.expand(id);
        return;
      case "openQueryTool":
        deps.openQueryTool?.(id);
        return;
      case "openDashboard":
        deps.openDashboard?.(id);
        return;
      case "openData":
        deps.openData?.(id);
        return;
      case "createObject":
      case "editObject":
      case "renameObject":
      case "privilegesObject":
      case "boundObject":
      case "detachObject":
      case "defaultPrivilegesObject":
      case "dropObject":
        // Savunma: menü kilitli sunucuda bu öğeleri gerekçesiyle zaten kapatır (açıcı da kaydı yeniden denetler).
        if (!disabledReason(action, deps, id)) deps.openDesigner?.(id, action.slice(0, -6) as DesignerOpenMode);
        return;
      case "maintenance":
        // Savunma: kilitli sunucuda menü zaten kapalıdır.
        if (!disabledReason(action, deps, id)) deps.openMaintenance?.(id);
        return;
      case "backup":
      case "restore":
      case "csvImport":
      case "csvExport":
        // Savunma: kilitli sunucuda menü restore'u ve csvImport'u zaten kapatır.
        if (!disabledReason(action, deps, id)) deps.openBackup?.(id, action);
        return;
      case "schemaDiff":
        deps.openSchemaDiff?.(id);
        return;
      case "searchObjects":
        deps.openSearch?.(id);
        return;
      case "disconnect":
        if (node.serverId && deps.beforeServerChange && !(await deps.beforeServerChange(node.serverId, node.label))) return;
        deps.controller.disconnect(id);
        if (node.serverId) deps.afterServerChange?.(node.serverId, false);
        deps.notify(t.menu.disconnected, "info");
        return;
      case "editServer":
        if (node.serverId) deps.editServer(node.serverId);
        return;
      case "deleteServer": {
        if (!node.serverId) return;
        if (!(await deps.confirmDelete(node.label))) return;
        if (deps.beforeServerChange && !(await deps.beforeServerChange(node.serverId, node.label))) return;
        // Diyalog açıkken düğüm kaybolmuş olabilir: yeniden oku.
        const still = deps.state().nodes.get(id);
        if (!still?.serverId) {
          deps.notify(t.menu.gone, "error");
          return;
        }
        await deps.api.deleteServer(still.serverId);
        deps.afterServerChange?.(still.serverId, true);
        await deps.controller.serverRemoved();
        deps.notify(t.menu.deleted(node.label), "success");
        return;
      }
      case "copyName":
        await deps.copy(node.label);
        deps.notify(t.menu.copied, "success");
        return;
      case "copyQualifiedName": {
        const q = qualifiedParts(deps.state(), id);
        if (!q || !serverId) return;
        const quoted = await deps.api.quoteIdentifiers(serverId, q.parts);
        await deps.copy(quoted.join(".") + q.suffix);
        deps.notify(t.menu.copied, "success");
        return;
      }
      case "copyDdl": {
        const ddl = await deps.api.getDdl(id);
        if (!ddl) {
          deps.notify(t.menu.noDdl, "info");
          return;
        }
        await deps.copy(ddl);
        deps.notify(t.menu.copied, "success");
        return;
      }
    }
  } catch (e) {
    const payload = toPayload(e);
    if (!deps.controller.sessionLost(id, payload)) deps.controller.nodeGone(id, payload);
    deps.notify(payload.message, "error");
    // Silme yarıda kalmış olabilir (ör. kayıt silindi ama parola silinemedi): ağaç gerçek kaydı göstersin.
    if (action === "deleteServer") await deps.controller.serverRemoved().catch(() => {});
  }
}
