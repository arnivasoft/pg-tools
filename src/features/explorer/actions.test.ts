import { describe, expect, it, vi } from "vitest";
import { t } from "../../app/strings";
import type { NodeKind } from "../../ipc/bindings/NodeKind";
import type { TreeNode } from "../../ipc/bindings/TreeNode";
import { IpcError } from "../../ipc/errors";
import { actionsFor, disabledReason, executeAction, groupOf, qualifiedParts, type ActionDeps, type ActionId } from "./actions";
import { MENU_LABELS } from "./menu-labels";
import { ROOT, emptyTree, type TreeState } from "./tree-model";

const flags = { connected: false, partitioned: false, system: false, primaryKey: false, notNull: false, fromExtension: false, locked: false };

function sampleTree(): TreeState {
  const s = emptyTree();
  const add = (id: string, parent: string, kind: NodeKind, label: string, extra: Partial<TreeNode> = {}) => {
    s.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null, ...extra });
    s.parent.set(id, parent);
    s.children.set(parent, [...(s.children.get(parent) ?? []), id]);
  };
  add("srv-up", ROOT, "server", "up", { serverId: "u1", hasChildren: true, flags: { ...flags, connected: true } });
  add("srv-down", ROOT, "server", "down", { serverId: "d1", hasChildren: true });
  add("db-app", "srv-up", "database", "app", { hasChildren: true });
  add("sch-app", "db-app", "schema", "app", { hasChildren: true });
  add("coll-tables", "sch-app", "tableCollection", "Tables", { hasChildren: true });
  add("tbl-orders", "coll-tables", "table", "orders", { hasChildren: true });
  add("coll-cols", "tbl-orders", "columnCollection", "Columns", { hasChildren: true });
  add("col-id", "coll-cols", "column", "id");
  add("coll-idx", "tbl-orders", "indexCollection", "Indexes", { hasChildren: true });
  add("idx-1", "coll-idx", "index", "orders_pkey");
  add("coll-con", "tbl-orders", "constraintCollection", "Constraints", { hasChildren: true });
  add("con-1", "coll-con", "constraint", "orders_pk");
  add("coll-trg", "tbl-orders", "triggerCollection", "Triggers", { hasChildren: true });
  add("trg-1", "coll-trg", "trigger", "trg_audit");
  add("coll-part", "tbl-orders", "partitionCollection", "Partitions", { hasChildren: true });
  add("tbl-partition", "coll-part", "table", "orders_2024", { hasChildren: true });
  add("col-part", "tbl-partition", "column", "id");
  add("coll-fn", "sch-app", "functionCollection", "Functions", { hasChildren: true });
  add("fn-fmt-int", "coll-fn", "function", "fmt(integer)");
  return s;
}

const node = (s: TreeState, id: string) => s.nodes.get(id)!;

function deps(state: TreeState) {
  return {
    state: () => state,
    controller: {
      refresh: vi.fn(async () => {}),
      ensureConnected: vi.fn(async () => true),
      expand: vi.fn(async () => {}),
      disconnect: vi.fn(),
      serverRemoved: vi.fn(async () => {}),
      sessionLost: vi.fn(() => false),
      nodeGone: vi.fn(() => false),
    },
    api: { quoteIdentifiers: vi.fn(), getDdl: vi.fn(), deleteServer: vi.fn() },
    copy: vi.fn(async () => {}),
    notify: vi.fn(),
    editServer: vi.fn(),
    confirmDelete: vi.fn(async () => true),
  };
}
const asDeps = (d: ReturnType<typeof deps>) => d as unknown as ActionDeps;

describe("qualifiedParts / actionsFor", () => {
  const s = sampleTree();
  it("qualifiedParts follows the schema ancestor", () => {
    expect(qualifiedParts(s, "tbl-orders")).toEqual({ parts: ["app", "orders"], suffix: "" });
    expect(qualifiedParts(s, "col-id")).toEqual({ parts: ["app", "orders", "id"], suffix: "" });
    expect(qualifiedParts(s, "fn-fmt-int")).toEqual({ parts: ["app", "fmt"], suffix: "(integer)" });
    expect(qualifiedParts(s, "db-app")).toEqual({ parts: ["app"], suffix: "" });
  });
  it("hides qualified name where the schema is not trustworthy", () => {
    expect(qualifiedParts(s, "tbl-partition")).toBeNull();
    expect(qualifiedParts(s, "col-part")).toBeNull();
    expect(qualifiedParts(s, "idx-1")?.parts).toEqual(["app", "orders_pkey"]);
    expect(qualifiedParts(s, "con-1")).toBeNull();
    expect(qualifiedParts(s, "trg-1")).toBeNull();
  });
  it("menu per node kind", () => {
    expect(actionsFor(s, node(s, "srv-down"))).toEqual(["openQueryTool", "connect", "editServer", "deleteServer", "copyName"]);
    expect(actionsFor(s, node(s, "srv-up"))).toEqual(["openQueryTool", "openDashboard", "refresh", "disconnect", "restore", "editServer", "deleteServer", "copyName"]);
    expect(actionsFor(s, node(s, "coll-tables"))).toEqual(["searchObjects", "createObject", "refresh", "copyName"]);
    expect(actionsFor(s, node(s, "tbl-orders"))).toEqual(["openQueryTool", "openData", "searchObjects", "editObject", "renameObject", "privilegesObject", "maintenance", "backup", "csvImport", "csvExport", "dropObject", "refresh", "copyName", "copyQualifiedName", "copyDdl"]);
    expect(actionsFor(s, node(s, "col-id"))).toEqual(["searchObjects", "editObject", "copyName", "copyQualifiedName", "copyDdl"]);
    expect(actionsFor(s, node(s, "con-1"))).toEqual(["searchObjects", "editObject", "copyName", "copyDdl"]);
  });
  it("Dashboard: bağlı sunucuda ve veritabanında var, bağlı olmayan sunucuda ve diğer düğümlerde yok", () => {
    expect(actionsFor(s, node(s, "srv-up"))).toContain("openDashboard");
    expect(actionsFor(s, node(s, "db-app"))).toEqual([
      "openQueryTool", "openDashboard", "searchObjects", "editObject", "renameObject", "privilegesObject", "defaultPrivilegesObject", "maintenance", "backup", "restore", "schemaDiff", "dropObject",
      "refresh", "copyName", "copyQualifiedName", "copyDdl",
    ]);
    expect(actionsFor(s, node(s, "srv-down"))).not.toContain("openDashboard");
    for (const id of ["sch-app", "tbl-orders", "coll-tables", "col-id"]) expect(actionsFor(s, node(s, id))).not.toContain("openDashboard");
    // Query Tool ile aynı menü grubunda (ayırıcısız).
    expect(groupOf("openDashboard")).toBe(groupOf("openQueryTool"));
  });
});

describe("executeAction", () => {
  it("action targets are re-read at execution time", async () => {
    const d = deps(emptyTree());
    await executeAction(asDeps(d), "copyName", "ghost");
    await executeAction(asDeps(d), "deleteServer", "ghost");
    expect(d.copy).not.toHaveBeenCalled();
    expect(d.api.deleteServer).not.toHaveBeenCalled();
    expect(d.notify).toHaveBeenCalledWith(t.menu.gone, "error");
  });

  it("copyQualifiedName quotes server-side and appends the signature", async () => {
    const d = deps(sampleTree());
    d.api.quoteIdentifiers.mockResolvedValue(["app", "fmt"]);
    await executeAction(asDeps(d), "copyQualifiedName", "fn-fmt-int");
    expect(d.api.quoteIdentifiers).toHaveBeenCalledWith("u1", ["app", "fmt"]);
    expect(d.copy).toHaveBeenCalledWith("app.fmt(integer)");
  });

  it("copyDdl reports an empty DDL instead of copying", async () => {
    const d = deps(sampleTree());
    d.api.getDdl.mockResolvedValue("");
    await executeAction(asDeps(d), "copyDdl", "tbl-orders");
    expect(d.copy).not.toHaveBeenCalled();
    expect(d.notify).toHaveBeenCalledWith(t.menu.noDdl, "info");
  });

  it("deleteServer does nothing when the confirmation is declined", async () => {
    const d = deps(sampleTree());
    d.confirmDelete.mockResolvedValue(false);
    await executeAction(asDeps(d), "deleteServer", "srv-up");
    expect(d.api.deleteServer).not.toHaveBeenCalled();
  });

  it("deleteServer removes the record, reloads the tree and toasts", async () => {
    const d = deps(sampleTree());
    d.api.deleteServer.mockResolvedValue(null);
    await executeAction(asDeps(d), "deleteServer", "srv-up");
    expect(d.api.deleteServer).toHaveBeenCalledWith("u1");
    expect(d.controller.serverRemoved).toHaveBeenCalledOnce();
    expect(d.notify).toHaveBeenCalledWith(t.menu.deleted("up"), "success");
  });

  it("deleteServer failure reports an error toast and reloads the server list", async () => {
    const d = deps(sampleTree());
    d.api.deleteServer.mockRejectedValue(new IpcError({ code: "config", message: "kayıt salt-okunur", detail: null, hint: null }));
    await executeAction(asDeps(d), "deleteServer", "srv-up");
    expect(d.notify).toHaveBeenCalledWith("kayıt salt-okunur", "error");
    expect(d.controller.serverRemoved).toHaveBeenCalledTimes(1);
  });

  it("backend not_found from a menu action marks the node gone", async () => {
    const d = deps(sampleTree());
    const gone = { code: "not_found", message: "yok", detail: null, hint: null };
    d.api.getDdl.mockRejectedValue(new IpcError(gone));
    await executeAction(asDeps(d), "copyDdl", "tbl-orders");
    expect(d.controller.nodeGone).toHaveBeenCalledWith("tbl-orders", expect.objectContaining({ code: "not_found" }));
    expect(d.notify).toHaveBeenCalledWith("yok", "error");
  });

  it("openQueryTool hands the node to the query tool", async () => {
    const d = { ...deps(sampleTree()), openQueryTool: vi.fn() };
    await executeAction(asDeps(d), "openQueryTool", "tbl-orders");
    expect(d.openQueryTool).toHaveBeenCalledWith("tbl-orders");
  });

  it("openDashboard hands the node to the dashboard opener", async () => {
    const d = { ...deps(sampleTree()), openDashboard: vi.fn(), openQueryTool: vi.fn() };
    await executeAction(asDeps(d), "openDashboard", "db-app");
    expect(d.openDashboard).toHaveBeenCalledWith("db-app");
    expect(d.openQueryTool).not.toHaveBeenCalled();
  });

  it("disconnect/delete ask about open transactions first and report closed sessions", async () => {
    const d = { ...deps(sampleTree()), beforeServerChange: vi.fn(async () => false), afterServerChange: vi.fn() };
    await executeAction(asDeps(d), "disconnect", "srv-up");
    await executeAction(asDeps(d), "deleteServer", "srv-up");
    expect(d.beforeServerChange).toHaveBeenCalledWith("u1", "up");
    expect(d.controller.disconnect).not.toHaveBeenCalled();
    expect(d.api.deleteServer).not.toHaveBeenCalled();
    expect(d.afterServerChange).not.toHaveBeenCalled();
    d.beforeServerChange.mockResolvedValue(true);
    d.api.deleteServer.mockResolvedValue(null);
    await executeAction(asDeps(d), "disconnect", "srv-up");
    expect(d.afterServerChange).toHaveBeenLastCalledWith("u1", false);
    await executeAction(asDeps(d), "deleteServer", "srv-up");
    expect(d.afterServerChange).toHaveBeenLastCalledWith("u1", true);
  });

  it("connect expands only after a successful connection", async () => {
    const d = deps(sampleTree());
    d.controller.ensureConnected.mockResolvedValue(false);
    await executeAction(asDeps(d), "connect", "srv-down");
    expect(d.controller.expand).not.toHaveBeenCalled();
  });
});

describe("deleteServer stale target", () => {
  it("re-reads the node after the confirmation dialog", async () => {
    const s = sampleTree();
    const d = deps(s);
    d.confirmDelete.mockImplementation(async () => {
      s.nodes.delete("srv-up");
      return true;
    });
    await executeAction(asDeps(d), "deleteServer", "srv-up");
    expect(d.api.deleteServer).not.toHaveBeenCalled();
    expect(d.notify).toHaveBeenCalledWith(t.menu.gone, "error");
  });
});

describe("designer eylemleri (Oluştur/Düzenle/Yeniden adlandır/Sil)", () => {
  /** Designer türlerini de içeren ağaç (sampleTree'ye dokunmadan). */
  function ddlTree(): TreeState {
    const s = sampleTree();
    const add = (id: string, parent: string, kind: NodeKind, label: string, extra: Partial<TreeNode> = {}) => {
      s.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null, ...extra });
      s.parent.set(id, parent);
      s.children.set(parent, [...(s.children.get(parent) ?? []), id]);
    };
    add("coll-sch", "db-app", "schemaCollection", "Schemas", { hasChildren: true });
    add("coll-seq", "sch-app", "sequenceCollection", "Sequences", { hasChildren: true });
    add("seq-1", "coll-seq", "sequence", "orders_id_seq");
    add("coll-ext", "db-app", "extensionCollection", "Extensions", { hasChildren: true });
    add("ext-1", "coll-ext", "extension", "pgcrypto");
    add("coll-views", "sch-app", "viewCollection", "Views", { hasChildren: true });
    add("view-1", "coll-views", "view", "v_orders");
    add("coll-roles", "srv-up", "roleCollection", "Roles", { hasChildren: true });
    add("role-1", "coll-roles", "role", "app_user");
    add("coll-dbs", "srv-up", "databaseCollection", "Databases", { hasChildren: true });
    add("role-app", "coll-roles", "role", "app");
    add("role-sys", "coll-roles", "role", "pg_monitor", { flags: { ...flags, system: true } });
    add("coll-mvs", "sch-app", "materializedViewCollection", "Materialized Views", { hasChildren: true });
    add("mv-1", "coll-mvs", "materializedView", "m");
    add("coll-vcols", "view-1", "columnCollection", "Columns", { hasChildren: true });
    add("vcol-1", "coll-vcols", "column", "id");
    add("coll-proc", "sch-app", "procedureCollection", "Procedures", { hasChildren: true });
    add("proc-1", "coll-proc", "procedure", "p(integer)");
    add("coll-tfn", "sch-app", "triggerFunctionCollection", "Trigger Functions", { hasChildren: true });
    add("tfn-1", "coll-tfn", "triggerFunction", "audit()");
    add("coll-type", "sch-app", "typeCollection", "Types", { hasChildren: true });
    add("type-1", "coll-type", "type", "mood");
    add("coll-dom", "sch-app", "domainCollection", "Domains", { hasChildren: true });
    add("dom-1", "coll-dom", "domain", "email");
    return s;
  }
  const s = ddlTree();
  const DES: ActionId[] = ["createObject", "editObject", "renameObject", "dropObject"];

  it("koleksiyonlarda createObject (Query Tool grubunun hemen ardından)", () => {
    for (const id of ["coll-sch", "coll-seq", "coll-ext", "coll-idx"]) {
      expect(actionsFor(s, node(s, id))).toEqual(["searchObjects", "createObject", "refresh", "copyName"]);
    }
  });
  it("nesnelerde editObject/renameObject/dropObject, Query Tool eylemlerinden sonra", () => {
    expect(actionsFor(s, node(s, "sch-app"))).toEqual([
      "openQueryTool", "searchObjects", "editObject", "renameObject", "privilegesObject", "defaultPrivilegesObject", "maintenance", "backup", "schemaDiff", "dropObject",
      "refresh", "copyName", "copyQualifiedName", "copyDdl",
    ]);
    expect(actionsFor(s, node(s, "idx-1"))).toEqual(["searchObjects", "editObject", "renameObject", "maintenance", "dropObject", "copyName", "copyQualifiedName", "copyDdl"]);
    for (const id of ["seq-1", "ext-1"]) {
      const a = actionsFor(s, node(s, id));
      expect(a.filter((x) => DES.includes(x))).toEqual(["editObject", "renameObject", "dropObject"]);
    }
  });
  it("tablo: Tables koleksiyonunda createObject; tablo ve bölüm düğümünde edit/rename/drop", () => {
    expect(actionsFor(s, node(s, "coll-tables"))).toEqual(["searchObjects", "createObject", "refresh", "copyName"]);
    for (const id of ["tbl-orders", "tbl-partition"]) {
      expect(actionsFor(s, node(s, id)).filter((x) => DES.includes(x))).toEqual(["editObject", "renameObject", "dropObject"]);
    }
  });
  it("tablo kolonu/kısıtı (bölüm kolonu dahil): yalnızca editObject", () => {
    for (const id of ["col-id", "con-1", "col-part"]) {
      expect(actionsFor(s, node(s, id)).filter((x) => DES.includes(x))).toEqual(["editObject"]);
    }
  });
  it("görünüm kolonu ve koleksiyon düğümleri (Columns/Constraints/Partitions) designer eylemi almaz", () => {
    for (const id of ["vcol-1", "coll-cols", "coll-con"]) {
      expect(actionsFor(s, node(s, id)).filter((x) => DES.includes(x))).toEqual([]);
    }
  });
  it("view/MV/database/role koleksiyonlarında createObject", () => {
    for (const id of ["coll-dbs", "coll-roles", "coll-views", "coll-mvs"]) expect(actionsFor(s, node(s, id))).toContain("createObject");
  });
  it("view, MV, database ve kullanıcı rolü düğümünde edit/rename/drop", () => {
    for (const id of ["view-1", "mv-1", "db-app", "role-app"]) {
      expect(actionsFor(s, node(s, id)).filter((x) => DES.includes(x))).toEqual(["editObject", "renameObject", "dropObject"]);
    }
  });
  it("sistem rolü (pg_*) ve görünüm kolonu designer eylemi almaz", () => {
    for (const id of ["role-sys", "vcol-1"]) expect(actionsFor(s, node(s, id)).filter((x) => DES.includes(x))).toEqual([]);
  });
  it("kilitli sunucuda database dropObject gerekçeli kapalı", () => {
    const lockedTree = ddlTree();
    const srv = lockedTree.nodes.get("srv-up")!;
    lockedTree.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    expect(disabledReason("dropObject", { state: () => lockedTree } as unknown as ActionDeps, "db-app")).toBe(t.query.hint.locked);
  });
  it("Function/Procedure/Trigger Function/Type/Domain/Trigger koleksiyonlarında createObject", () => {
    for (const id of ["coll-fn", "coll-proc", "coll-tfn", "coll-type", "coll-dom", "coll-trg"]) {
      expect(actionsFor(s, node(s, id))).toEqual(["searchObjects", "createObject", "refresh", "copyName"]);
    }
  });
  it("function, procedure, triggerFunction, type, domain ve trigger düğümünde edit/rename/drop", () => {
    for (const id of ["fn-fmt-int", "proc-1", "tfn-1", "type-1", "dom-1", "trg-1"]) {
      expect(actionsFor(s, node(s, id)).filter((x) => DES.includes(x))).toEqual(["editObject", "renameObject", "dropObject"]);
    }
  });
  it("kilitli sunucuda yeni türlerin designer eylemleri gerekçeli kapalı", () => {
    const lockedTree = ddlTree();
    const srv = lockedTree.nodes.get("srv-up")!;
    lockedTree.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    const viaTree = { state: () => lockedTree } as unknown as ActionDeps;
    for (const id of ["fn-fmt-int", "proc-1", "tfn-1", "type-1", "dom-1", "trg-1"]) {
      for (const a of ["editObject", "renameObject", "dropObject"] as ActionId[]) expect(disabledReason(a, viaTree, id)).toBe(t.query.hint.locked);
    }
    for (const id of ["coll-fn", "coll-proc", "coll-tfn", "coll-type", "coll-dom", "coll-trg"]) {
      expect(disabledReason("createObject", viaTree, id)).toBe(t.query.hint.locked);
    }
  });
  it("diğer düğümlerde designer eylemi yok", () => {
    for (const id of [
      "srv-up", "srv-down", "coll-cols", "coll-con",
    ]) {
      expect(actionsFor(s, node(s, id)).filter((x) => DES.includes(x))).toEqual([]);
    }
  });
  it("groupOf: designer eylemleri kendi grubunda (Query Tool ve yenile gruplarından ayrı)", () => {
    for (const a of DES) {
      expect(groupOf(a)).toBe(groupOf("createObject"));
      expect(groupOf(a)).not.toBe(groupOf("openQueryTool"));
      expect(groupOf(a)).not.toBe(groupOf("refresh"));
      expect(groupOf(a)).not.toBe(groupOf("copyName"));
    }
  });
  it("disabledReason: kilitli sunucuda designer eylemleri gerekçeli kapalı, diğerleri ve kilitsiz sunucu serbest", () => {
    const locked = { serverLocked: vi.fn(() => true) } as unknown as ActionDeps;
    const open = { serverLocked: vi.fn(() => false) } as unknown as ActionDeps;
    // Bağımlılık verilmezse ağaçtaki sunucu düğümünün kilidi (flags.locked) esas alınır.
    const none = { state: () => s } as unknown as ActionDeps;
    const lockedTree = ddlTree();
    const srv = lockedTree.nodes.get("srv-up")!;
    lockedTree.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    const viaTree = { state: () => lockedTree } as unknown as ActionDeps;
    for (const a of DES) expect(disabledReason(a, viaTree, "seq-1")).toBe(t.query.hint.locked);
    expect(disabledReason("copyName", viaTree, "seq-1")).toBeNull();
    for (const a of DES) {
      expect(disabledReason(a, locked, "sch-app")).toBe(t.query.hint.locked);
      expect(disabledReason(a, open, "sch-app")).toBeNull();
      expect(disabledReason(a, none, "sch-app")).toBeNull();
    }
    expect(disabledReason("editObject", viaTree, "col-id")).toBe(t.query.hint.locked);
    expect(locked.serverLocked).toHaveBeenCalledWith("sch-app");
    for (const a of ["refresh", "copyName", "copyDdl", "openQueryTool", "disconnect"] as ActionId[]) {
      expect(disabledReason(a, locked, "sch-app")).toBeNull();
    }
  });
  it("Verileri Görüntüle/Düzenle: table/view/MV (bölüm dahil) düğümünde, Query Tool'un yanında, grup −1", () => {
    for (const id of ["tbl-orders", "tbl-partition", "view-1", "mv-1"]) {
      const a = actionsFor(s, node(s, id));
      expect(a).toContain("openData");
      expect(a.indexOf("openData")).toBe(a.indexOf("openQueryTool") + 1);
    }
    expect(groupOf("openData")).toBe(-1);
    expect(groupOf("openData")).toBe(groupOf("openQueryTool"));
    expect("openData".endsWith("Object")).toBe(false);
  });
  it("database, şema, kolon, kısıt ve koleksiyon düğümlerinde openData yok", () => {
    for (const id of ["srv-up", "db-app", "sch-app", "col-id", "vcol-1", "con-1", "coll-tables", "coll-cols", "coll-part", "coll-views", "seq-1", "fn-fmt-int"]) {
      expect(actionsFor(s, node(s, id))).not.toContain("openData");
    }
  });
  it("kilitli sunucuda openData kapalı değil (salt okunur açılır)", () => {
    const locked = { serverLocked: vi.fn(() => true) } as unknown as ActionDeps;
    const lockedTree = ddlTree();
    const srv = lockedTree.nodes.get("srv-up")!;
    lockedTree.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    expect(disabledReason("openData", locked, "tbl-orders")).toBeNull();
    expect(disabledReason("openData", { state: () => lockedTree } as unknown as ActionDeps, "tbl-orders")).toBeNull();
  });
  it("executeAction(openData) düğüm kimliğiyle deps.openData'yı çağırır (kilitli sunucuda da)", async () => {
    const d = { ...deps(s), openData: vi.fn(), openQueryTool: vi.fn(), openDesigner: vi.fn(), serverLocked: vi.fn(() => true) };
    await executeAction(d as unknown as ActionDeps, "openData", "view-1");
    expect(d.openData).toHaveBeenCalledWith("view-1");
    expect(d.openQueryTool).not.toHaveBeenCalled();
    expect(d.openDesigner).not.toHaveBeenCalled();
  });
  it("executeAction designer eylemlerini doğru kiple iletir", async () => {
    const d = { ...deps(s), openDesigner: vi.fn(), serverLocked: vi.fn(() => false) };
    await executeAction(d as unknown as ActionDeps, "createObject", "coll-seq");
    await executeAction(d as unknown as ActionDeps, "editObject", "seq-1");
    await executeAction(d as unknown as ActionDeps, "renameObject", "seq-1");
    await executeAction(d as unknown as ActionDeps, "dropObject", "seq-1");
    expect(d.openDesigner.mock.calls).toEqual([
      ["coll-seq", "create"], ["seq-1", "edit"], ["seq-1", "rename"], ["seq-1", "drop"],
    ]);
  });
  it("kilitli sunucuda executeAction openDesigner'ı çağırmaz (savunma)", async () => {
    const d = { ...deps(s), openDesigner: vi.fn(), serverLocked: vi.fn(() => true) };
    for (const a of DES) await executeAction(d as unknown as ActionDeps, a, a === "createObject" ? "coll-seq" : "seq-1");
    expect(d.openDesigner).not.toHaveBeenCalled();
  });
});

describe("yetki eylemleri (Yetkiler… / Varsayılan yetkiler…)", () => {
  function aclTree(): TreeState {
    const s = sampleTree();
    const add = (id: string, parent: string, kind: NodeKind, label: string, extra: Partial<TreeNode> = {}) => {
      s.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null, ...extra });
      s.parent.set(id, parent);
      s.children.set(parent, [...(s.children.get(parent) ?? []), id]);
    };
    add("coll-seq", "sch-app", "sequenceCollection", "Sequences", { hasChildren: true });
    add("seq-1", "coll-seq", "sequence", "s");
    add("coll-views", "sch-app", "viewCollection", "Views", { hasChildren: true });
    add("view-1", "coll-views", "view", "v");
    add("coll-vcols", "view-1", "columnCollection", "Columns", { hasChildren: true });
    add("vcol-1", "coll-vcols", "column", "id");
    add("coll-mvs", "sch-app", "materializedViewCollection", "MVs", { hasChildren: true });
    add("mv-1", "coll-mvs", "materializedView", "m");
    add("coll-proc", "sch-app", "procedureCollection", "Procedures", { hasChildren: true });
    add("proc-1", "coll-proc", "procedure", "p(integer)");
    add("coll-tfn", "sch-app", "triggerFunctionCollection", "TFs", { hasChildren: true });
    add("tfn-1", "coll-tfn", "triggerFunction", "audit()");
    add("coll-type", "sch-app", "typeCollection", "Types", { hasChildren: true });
    add("type-1", "coll-type", "type", "mood");
    add("coll-dom", "sch-app", "domainCollection", "Domains", { hasChildren: true });
    add("dom-1", "coll-dom", "domain", "email");
    add("coll-ext", "db-app", "extensionCollection", "Extensions", { hasChildren: true });
    add("ext-1", "coll-ext", "extension", "pgcrypto");
    add("coll-roles", "srv-up", "roleCollection", "Roles", { hasChildren: true });
    add("role-1", "coll-roles", "role", "app_user");
    add("coll-ts", "srv-up", "tablespaceCollection", "Tablespaces", { hasChildren: true });
    add("ts-1", "coll-ts", "tablespace", "pg_default");
    add("coll-pol", "tbl-orders", "policyCollection", "Policies", { hasChildren: true });
    add("pol-1", "coll-pol", "policy", "p1");
    add("sch-sys", "db-app", "schema", "pg_catalog", { flags: { ...flags, system: true } });
    return s;
  }
  const s = aclTree();
  const ACL: ActionId[] = ["privilegesObject", "defaultPrivilegesObject"];
  const DES: ActionId[] = ["editObject", "renameObject", "privilegesObject", "defaultPrivilegesObject", "dropObject"];
  const des = (id: string) => actionsFor(s, node(s, id)).filter((x) => DES.includes(x));

  it("ACL düğümlerinde Yetkiler…, sıra edit/rename/privileges/drop", () => {
    for (const id of ["tbl-orders", "tbl-partition", "view-1", "mv-1", "seq-1", "fn-fmt-int", "proc-1", "tfn-1", "type-1", "dom-1"]) {
      expect(des(id)).toEqual(["editObject", "renameObject", "privilegesObject", "dropObject"]);
    }
  });
  it("veritabanı ve şemada (sistem şeması dahil) ek olarak Varsayılan yetkiler…", () => {
    for (const id of ["db-app", "sch-app", "sch-sys"]) {
      expect(des(id)).toEqual(["editObject", "renameObject", "privilegesObject", "defaultPrivilegesObject", "dropObject"]);
    }
    expect(actionsFor(s, node(s, "sch-app"))).toEqual([
      "openQueryTool", "searchObjects", "editObject", "renameObject", "privilegesObject", "defaultPrivilegesObject", "maintenance", "backup", "schemaDiff", "dropObject",
      "refresh", "copyName", "copyQualifiedName", "copyDdl",
    ]);
  });
  it("indeks, trigger, eklenti, rol, kısıt, kolon (odak hedefleri), politika ve koleksiyonlarda yok", () => {
    for (const id of [
      "idx-1", "trg-1", "ext-1", "role-1", "con-1", "col-id", "col-part", "vcol-1", "pol-1", "srv-up", "srv-down",
      "coll-tables", "coll-cols", "coll-con", "coll-part", "coll-fn", "coll-seq", "coll-roles", "coll-type",
    ]) {
      const a = actionsFor(s, node(s, id));
      for (const x of ACL) expect(a, `${id}: ${x}`).not.toContain(x);
    }
  });
  it("Plan 35: policy ve tablespace koleksiyonlarında createObject", () => {
    // Nesne arama yalnız veritabanı altında; tablespace koleksiyonu sunucu altındadır.
    expect(actionsFor(s, node(s, "coll-pol"))).toEqual(["searchObjects", "createObject", "refresh", "copyName"]);
    expect(actionsFor(s, node(s, "coll-ts"))).toEqual(["createObject", "refresh", "copyName"]);
  });
  it("Plan 35: policy düğümünde edit/rename/drop; Yetkiler ve Varsayılan yetkiler yok", () => {
    expect(des("pol-1")).toEqual(["editObject", "renameObject", "dropObject"]);
  });
  it("Plan 35: tablespace düğümünde edit/rename/Yetkiler/drop; Varsayılan yetkiler, bakım ve yedek yok", () => {
    expect(des("ts-1")).toEqual(["editObject", "renameObject", "privilegesObject", "dropObject"]);
    const a = actionsFor(s, node(s, "ts-1"));
    for (const x of ["defaultPrivilegesObject", "maintenance", "backup"] as ActionId[]) expect(a).not.toContain(x);
  });
  it("Plan 35: kilitli sunucuda policy/tablespace designer eylemleri kapalı", () => {
    const lockedTree = aclTree();
    const srv = lockedTree.nodes.get("srv-up")!;
    lockedTree.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    const viaTree = { state: () => lockedTree } as unknown as ActionDeps;
    for (const id of ["pol-1", "ts-1"]) {
      for (const a of ["editObject", "renameObject", "dropObject"] as ActionId[]) expect(disabledReason(a, viaTree, id)).toBe(t.query.hint.locked);
    }
    expect(disabledReason("privilegesObject", viaTree, "ts-1")).toBe(t.query.hint.locked);
    for (const id of ["coll-pol", "coll-ts"]) expect(disabledReason("createObject", viaTree, id)).toBe(t.query.hint.locked);
  });
  it("grup 3 (designer grubu)", () => {
    for (const a of ACL) expect(groupOf(a)).toBe(groupOf("editObject"));
  });
  it("disabledReason: kilitli sunucuda gerekçe dolu, kilitsizde boş", () => {
    const lockedTree = aclTree();
    const srv = lockedTree.nodes.get("srv-up")!;
    lockedTree.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    const viaTree = { state: () => lockedTree } as unknown as ActionDeps;
    for (const a of ACL) {
      expect(disabledReason(a, viaTree, "db-app")).toBe(t.query.hint.locked);
      expect(disabledReason(a, { serverLocked: () => true } as unknown as ActionDeps, "sch-app")).toBe(t.query.hint.locked);
      expect(disabledReason(a, { state: () => s } as unknown as ActionDeps, "sch-app")).toBeNull();
    }
    expect(disabledReason("privilegesObject", viaTree, "tbl-orders")).toBe(t.query.hint.locked);
  });
  it("executeAction kipleri privileges / defaultPrivileges; kilitliyse çağırmaz", async () => {
    const d = { ...deps(s), openDesigner: vi.fn(), serverLocked: vi.fn(() => false) };
    await executeAction(d as unknown as ActionDeps, "privilegesObject", "tbl-orders");
    await executeAction(d as unknown as ActionDeps, "defaultPrivilegesObject", "sch-app");
    expect(d.openDesigner.mock.calls).toEqual([["tbl-orders", "privileges"], ["sch-app", "defaultPrivileges"]]);
    const l = { ...deps(s), openDesigner: vi.fn(), serverLocked: vi.fn(() => true) };
    for (const a of ACL) await executeAction(l as unknown as ActionDeps, a, "db-app");
    expect(l.openDesigner).not.toHaveBeenCalled();
  });
  it("Bakım…: beş türde var; sıra privileges/defaultPrivileges'ten sonra, drop'tan önce", () => {
    for (const id of ["tbl-orders", "tbl-partition", "mv-1", "idx-1", "sch-app", "db-app"]) {
      expect(actionsFor(s, node(s, id)), id).toContain("maintenance");
    }
    const all = (id: string) => actionsFor(s, node(s, id));
    expect(all("sch-app").filter((x) => [...DES, "maintenance"].includes(x))).toEqual([
      "editObject", "renameObject", "privilegesObject", "defaultPrivilegesObject", "maintenance", "dropObject",
    ]);
    expect(all("tbl-orders").filter((x) => [...DES, "maintenance"].includes(x))).toEqual([
      "editObject", "renameObject", "privilegesObject", "maintenance", "dropObject",
    ]);
    expect(all("idx-1").filter((x) => [...DES, "maintenance"].includes(x))).toEqual(["editObject", "renameObject", "maintenance", "dropObject"]);
  });
  it("Bakım…: koleksiyon, kolon, kısıt, view, sequence, function, role, trigger vb. türlerde yok", () => {
    for (const id of [
      "coll-tables", "coll-cols", "coll-con", "coll-idx", "coll-part", "col-id", "col-part", "vcol-1", "con-1", "view-1", "seq-1",
      "fn-fmt-int", "proc-1", "tfn-1", "type-1", "dom-1", "ext-1", "role-1", "trg-1", "pol-1", "ts-1", "srv-up", "srv-down",
    ]) {
      expect(actionsFor(s, node(s, id)), id).not.toContain("maintenance");
    }
  });
  it("Bakım…: grup 3; adı Object ile bitmez; kilitli sunucuda gerekçe, kilitsizde boş", () => {
    expect("maintenance".endsWith("Object")).toBe(false);
    expect(groupOf("maintenance")).toBe(groupOf("editObject"));
    const lockedTree = aclTree();
    const srv = lockedTree.nodes.get("srv-up")!;
    lockedTree.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    expect(disabledReason("maintenance", { state: () => lockedTree } as unknown as ActionDeps, "tbl-orders")).toBe(t.query.hint.locked);
    expect(disabledReason("maintenance", { serverLocked: () => true } as unknown as ActionDeps, "sch-app")).toBe(t.query.hint.locked);
    expect(disabledReason("maintenance", { state: () => s } as unknown as ActionDeps, "sch-app")).toBeNull();
    // Diğer (Object olmayan) eylemler kilitle kapanmaz.
    expect(disabledReason("copyName", { serverLocked: () => true } as unknown as ActionDeps, "sch-app")).toBeNull();
  });
  it("executeAction maintenance openMaintenance(id) çağırır; kilitliyse çağırmaz", async () => {
    const d = { ...deps(s), openMaintenance: vi.fn(), serverLocked: vi.fn(() => false) };
    await executeAction(d as unknown as ActionDeps, "maintenance", "tbl-orders");
    expect(d.openMaintenance.mock.calls).toEqual([["tbl-orders"]]);
    const l = { ...deps(s), openMaintenance: vi.fn(), serverLocked: vi.fn(() => true) };
    await executeAction(l as unknown as ActionDeps, "maintenance", "tbl-orders");
    expect(l.openMaintenance).not.toHaveBeenCalled();
  });
  it("Bakım… menü metni menu-labels.ts'te", () => {
    expect(MENU_LABELS.maintenance).toBe("Bakım…");
  });
  it("menü metinleri menu-labels.ts'te", () => {
    expect(MENU_LABELS.privilegesObject).toBe("Yetkiler…");
    expect(MENU_LABELS.defaultPrivilegesObject).toBe("Varsayılan yetkiler…");
  });
});

describe("Yedekle… / Geri yükle… (Plan 27)", () => {
  const s = (() => {
    const tree = sampleTree();
    const add = (id: string, parent: string, kind: NodeKind, label: string, extra: Partial<TreeNode> = {}) => {
      tree.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null, ...extra });
      tree.parent.set(id, parent);
      tree.children.set(parent, [...(tree.children.get(parent) ?? []), id]);
    };
    add("coll-seq", "sch-app", "sequenceCollection", "Sequences", { hasChildren: true });
    add("seq-1", "coll-seq", "sequence", "s");
    add("coll-views", "sch-app", "viewCollection", "Views", { hasChildren: true });
    add("view-1", "coll-views", "view", "v");
    add("coll-mvs", "sch-app", "materializedViewCollection", "MVs", { hasChildren: true });
    add("mv-1", "coll-mvs", "materializedView", "m");
    add("coll-proc", "sch-app", "procedureCollection", "Procedures", { hasChildren: true });
    add("proc-1", "coll-proc", "procedure", "p(integer)");
    add("coll-roles", "srv-up", "roleCollection", "Roles", { hasChildren: true });
    add("role-1", "coll-roles", "role", "app_user");
    add("sch-sys", "db-app", "schema", "pg_catalog", { flags: { ...flags, system: true } });
    return tree;
  })();
  const all = (id: string) => actionsFor(s, node(s, id));

  it("backup beş türde var", () => {
    for (const id of ["db-app", "sch-app", "tbl-orders", "mv-1", "seq-1"]) expect(all(id), id).toContain("backup");
  });
  it("backup koleksiyon, index, view, function, role, column, sistem şeması ve bölüm tablosunda yok", () => {
    for (const id of ["coll-tables", "coll-cols", "coll-part", "coll-fn", "idx-1", "view-1", "fn-fmt-int", "proc-1", "role-1", "col-id", "sch-sys", "tbl-partition", "srv-up", "srv-down"]) {
      expect(all(id), id).not.toContain("backup");
    }
  });
  it("restore veritabanında ve bağlı sunucuda var; bağlı olmayan sunucuda ve şemada yok", () => {
    expect(all("db-app")).toContain("restore");
    expect(all("srv-up")).toContain("restore");
    expect(all("srv-down")).not.toContain("restore");
    expect(all("sch-app")).not.toContain("restore");
    expect(all("tbl-orders")).not.toContain("restore");
  });
  it("sıra: maintenance, backup, restore, dropObject; bağlı sunucuda disconnect, restore, editServer", () => {
    expect(all("db-app").filter((x) => ["maintenance", "backup", "restore", "dropObject"].includes(x))).toEqual(["maintenance", "backup", "restore", "dropObject"]);
    expect(all("sch-app").filter((x) => ["maintenance", "backup", "restore", "dropObject"].includes(x))).toEqual(["maintenance", "backup", "dropObject"]);
    expect(all("srv-up")).toEqual(["openQueryTool", "openDashboard", "refresh", "disconnect", "restore", "editServer", "deleteServer", "copyName"]);
  });
  it("grup 3; adları Object ile bitmez", () => {
    expect(groupOf("backup")).toBe(3);
    expect(groupOf("restore")).toBe(3);
    expect("backup".endsWith("Object") || "restore".endsWith("Object")).toBe(false);
  });
  it("kilitli sunucuda restore kapalı (gerekçeli), backup açık", () => {
    const locked = sampleTree();
    const srv = locked.nodes.get("srv-up")!;
    locked.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    const d = { state: () => locked } as unknown as ActionDeps;
    expect(disabledReason("restore", d, "db-app")).toBe(t.query.hint.locked);
    expect(disabledReason("backup", d, "db-app")).toBeNull();
    expect(disabledReason("restore", { state: () => s } as unknown as ActionDeps, "db-app")).toBeNull();
    expect(disabledReason("restore", { serverLocked: () => true } as unknown as ActionDeps, "srv-up")).toBe(t.query.hint.locked);
  });
  it("executeAction openBackup(id, kip) çağırır; kilitte restore çağrılmaz", async () => {
    const d = { ...deps(s), openBackup: vi.fn(), serverLocked: vi.fn(() => false) };
    await executeAction(d as unknown as ActionDeps, "backup", "tbl-orders");
    await executeAction(d as unknown as ActionDeps, "restore", "db-app");
    expect(d.openBackup.mock.calls).toEqual([["tbl-orders", "backup"], ["db-app", "restore"]]);
    const l = { ...deps(s), openBackup: vi.fn(), serverLocked: vi.fn(() => true) };
    await executeAction(l as unknown as ActionDeps, "restore", "db-app");
    expect(l.openBackup).not.toHaveBeenCalled();
    await executeAction(l as unknown as ActionDeps, "backup", "db-app");
    expect(l.openBackup.mock.calls).toEqual([["db-app", "backup"]]);
  });
  it("menü metinleri menu-labels.ts'te", () => {
    expect(MENU_LABELS.backup).toBe("Yedekle…");
    expect(MENU_LABELS.restore).toBe("Geri yükle…");
  });
});

describe("CSV'den içe aktar… / CSV'ye aktar… (Plan 33b)", () => {
  const s = (() => {
    const tree = sampleTree();
    const add = (id: string, parent: string, kind: NodeKind, label: string, extra: Partial<TreeNode> = {}) => {
      tree.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null, ...extra });
      tree.parent.set(id, parent);
      tree.children.set(parent, [...(tree.children.get(parent) ?? []), id]);
    };
    add("coll-views", "sch-app", "viewCollection", "Views", { hasChildren: true });
    add("view-1", "coll-views", "view", "v");
    add("coll-mvs", "sch-app", "materializedViewCollection", "MVs", { hasChildren: true });
    add("mv-1", "coll-mvs", "materializedView", "m");
    add("coll-ft", "sch-app", "foreignTableCollection", "Foreign Tables", { hasChildren: true });
    add("ft-1", "coll-ft", "foreignTable", "remote_orders");
    add("sch-sys", "db-app", "schema", "pg_catalog", { flags: { ...flags, system: true }, hasChildren: true });
    add("coll-sys-tables", "sch-sys", "tableCollection", "Tables", { hasChildren: true });
    add("tbl-sys", "coll-sys-tables", "table", "pg_class", { flags: { ...flags, system: true } });
    return tree;
  })();
  const all = (id: string) => actionsFor(s, node(s, id));
  const CSV: ActionId[] = ["csvImport", "csvExport"];

  it("tabloda backup'ın hemen ardından csvImport, csvExport", () => {
    const a = all("tbl-orders");
    const i = a.indexOf("backup");
    expect(a.slice(i, i + 3)).toEqual(["backup", "csvImport", "csvExport"]);
  });
  it("bölüm (partition) tablosunda ikisi var, backup yok", () => {
    const a = all("tbl-partition");
    expect(a.filter((x) => CSV.includes(x))).toEqual(CSV);
    expect(a).not.toContain("backup");
  });
  it("sistem tablosu, view, MV, foreign table ve tablo dışı düğümlerde yok", () => {
    for (const id of ["tbl-sys", "view-1", "mv-1", "ft-1", "db-app", "sch-app", "coll-tables", "col-id", "srv-up"]) {
      for (const x of CSV) expect(all(id), `${id} ${x}`).not.toContain(x);
    }
  });
  it("grup 3", () => {
    expect(groupOf("csvImport")).toBe(3);
    expect(groupOf("csvExport")).toBe(3);
  });
  it("kilitli sunucuda csvImport kapalı (gerekçeli), csvExport açık", () => {
    const locked = sampleTree();
    const srv = locked.nodes.get("srv-up")!;
    locked.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    const d = { state: () => locked } as unknown as ActionDeps;
    expect(disabledReason("csvImport", d, "tbl-orders")).toBe(t.query.hint.locked);
    expect(disabledReason("csvExport", d, "tbl-orders")).toBeNull();
    expect(disabledReason("csvImport", { state: () => s } as unknown as ActionDeps, "tbl-orders")).toBeNull();
  });
  it("executeAction openBackup(id, kip) çağırır; kilitte csvImport çağrılmaz, csvExport çağrılır", async () => {
    const d = { ...deps(s), openBackup: vi.fn(), serverLocked: vi.fn(() => false) };
    await executeAction(d as unknown as ActionDeps, "csvImport", "tbl-orders");
    await executeAction(d as unknown as ActionDeps, "csvExport", "tbl-orders");
    expect(d.openBackup.mock.calls).toEqual([["tbl-orders", "csvImport"], ["tbl-orders", "csvExport"]]);
    const l = { ...deps(s), openBackup: vi.fn(), serverLocked: vi.fn(() => true) };
    await executeAction(l as unknown as ActionDeps, "csvImport", "tbl-orders");
    expect(l.openBackup).not.toHaveBeenCalled();
    await executeAction(l as unknown as ActionDeps, "csvExport", "tbl-orders");
    expect(l.openBackup.mock.calls).toEqual([["tbl-orders", "csvExport"]]);
  });
});

describe("schemaDiff (Plan 30)", () => {
  const s = (() => {
    const tree = sampleTree();
    const add = (id: string, parent: string, kind: NodeKind, label: string, extra: Partial<TreeNode> = {}) => {
      tree.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null, ...extra });
      tree.parent.set(id, parent);
      tree.children.set(parent, [...(tree.children.get(parent) ?? []), id]);
    };
    add("sch-sys", "db-app", "schema", "pg_catalog", { flags: { ...flags, system: true } });
    return tree;
  })();
  const all = (id: string) => actionsFor(s, node(s, id));

  it("şema ve veritabanı düğümünde var", () => {
    expect(all("db-app")).toContain("schemaDiff");
    expect(all("sch-app")).toContain("schemaDiff");
  });
  it("sistem şemasında, tabloda, sunucuda ve koleksiyonda yok", () => {
    for (const id of ["sch-sys", "tbl-orders", "srv-up", "srv-down", "coll-tables"]) expect(all(id), id).not.toContain("schemaDiff");
  });
  it("sıra: backup, restore, schemaDiff, dropObject (veritabanı); backup, schemaDiff, dropObject (şema)", () => {
    const pick = (id: string) => all(id).filter((x) => ["backup", "restore", "schemaDiff", "dropObject"].includes(x));
    expect(pick("db-app")).toEqual(["backup", "restore", "schemaDiff", "dropObject"]);
    expect(pick("sch-app")).toEqual(["backup", "schemaDiff", "dropObject"]);
  });
  it("grup 3; kilitli sunucuda açık", () => {
    expect(groupOf("schemaDiff")).toBe(3);
    const locked = sampleTree();
    const srv = locked.nodes.get("srv-up")!;
    locked.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    expect(disabledReason("schemaDiff", { state: () => locked } as unknown as ActionDeps, "db-app")).toBeNull();
    expect(disabledReason("schemaDiff", { serverLocked: () => true } as unknown as ActionDeps, "db-app")).toBeNull();
  });
  it("executeAction openSchemaDiff(id) çağırır", async () => {
    const d = { ...deps(s), openSchemaDiff: vi.fn() };
    await executeAction(d as unknown as ActionDeps, "schemaDiff", "sch-app");
    expect(d.openSchemaDiff.mock.calls).toEqual([["sch-app"]]);
  });
  it("menü metni menu-labels.ts'te", () => {
    expect(MENU_LABELS.schemaDiff).toBe("Şema karşılaştır…");
  });
});

describe("searchObjects (Plan 32)", () => {
  const s = (() => {
    const tree = sampleTree();
    const add = (id: string, parent: string, kind: NodeKind, label: string, extra: Partial<TreeNode> = {}) => {
      tree.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null, ...extra });
      tree.parent.set(id, parent);
      tree.children.set(parent, [...(tree.children.get(parent) ?? []), id]);
    };
    add("grp", ROOT, "serverGroup", "Grup", { hasChildren: true });
    add("coll-roles", "srv-up", "roleCollection", "Roles", { hasChildren: true });
    add("role-1", "coll-roles", "role", "app_user");
    add("coll-ts", "srv-up", "tablespaceCollection", "Tablespaces", { hasChildren: true });
    add("ts-1", "coll-ts", "tablespace", "pg_default");
    return tree;
  })();
  const all = (id: string) => actionsFor(s, node(s, id));

  it("veritabanında ve altındaki her düğümde (koleksiyonlar dahil) var", () => {
    for (const id of ["db-app", "sch-app", "coll-tables", "tbl-orders", "coll-cols", "col-id", "idx-1", "tbl-partition", "col-part", "fn-fmt-int"]) {
      expect(all(id), id).toContain("searchObjects");
    }
  });
  it("sunucuda, grupta, roller/tablespace koleksiyonunda ve altında yok", () => {
    for (const id of ["srv-up", "srv-down", "grp", "coll-roles", "role-1", "coll-ts", "ts-1"]) expect(all(id), id).not.toContain("searchObjects");
  });
  it("grup 3; kilitli sunucuda açık", () => {
    expect(groupOf("searchObjects")).toBe(3);
    const locked = sampleTree();
    const srv = locked.nodes.get("srv-up")!;
    locked.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    expect(disabledReason("searchObjects", { state: () => locked } as unknown as ActionDeps, "db-app")).toBeNull();
    expect(disabledReason("searchObjects", { serverLocked: () => true } as unknown as ActionDeps, "col-id")).toBeNull();
  });
  it("executeAction openSearch(id) çağırır", async () => {
    const d = { ...deps(s), openSearch: vi.fn() };
    await executeAction(d as unknown as ActionDeps, "searchObjects", "col-id");
    expect(d.openSearch.mock.calls).toEqual([["col-id"]]);
  });
  it("menü metni menu-labels.ts'te", () => {
    expect(MENU_LABELS.searchObjects).toBe("Nesne ara…");
  });
});

describe("Plan 37: bölüm menüsü", () => {
  const s = (() => {
    const tree = sampleTree();
    const add = (id: string, parent: string, kind: NodeKind, label: string, extra: Partial<TreeNode> = {}) => {
      tree.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null, ...extra });
      tree.parent.set(id, parent);
      tree.children.set(parent, [...(tree.children.get(parent) ?? []), id]);
    };
    add("coll-subpart", "tbl-partition", "partitionCollection", "Partitions", { hasChildren: true });
    add("tbl-sub", "coll-subpart", "table", "orders_2024_q1");
    return tree;
  })();
  const all = (id: string) => actionsFor(s, node(s, id));
  const PART: ActionId[] = ["editObject", "renameObject", "privilegesObject", "boundObject", "detachObject", "maintenance", "dropObject"];

  it("partitionCollection'da Oluştur… var", () => {
    expect(all("coll-part")).toContain("createObject");
  });
  it("bölüm tablosunda sınır ve ayırma, privileges'ten sonra maintenance'tan önce; alt bölümde de var", () => {
    for (const id of ["tbl-partition", "tbl-sub"]) expect(all(id).filter((x) => PART.includes(x)), id).toEqual(PART);
  });
  it("şema altındaki tabloda ve bölüm tablosunun kolonunda yok", () => {
    for (const id of ["tbl-orders", "col-part", "col-id"]) {
      expect(all(id), id).not.toContain("boundObject");
      expect(all(id), id).not.toContain("detachObject");
    }
  });
  it("kilitli sunucuda kapalı; grup 3", () => {
    const locked = sampleTree();
    const srv = locked.nodes.get("srv-up")!;
    locked.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    const viaTree = { state: () => locked } as unknown as ActionDeps;
    for (const a of ["boundObject", "detachObject"] as ActionId[]) {
      expect(disabledReason(a, viaTree, "tbl-partition")).toBe(t.query.hint.locked);
      expect(disabledReason(a, { state: () => s } as unknown as ActionDeps, "tbl-partition")).toBeNull();
      expect(groupOf(a)).toBe(3);
    }
  });
  it("executeAction kipleri bound / detach", async () => {
    const d = { ...deps(s), openDesigner: vi.fn(), serverLocked: vi.fn(() => false) };
    await executeAction(d as unknown as ActionDeps, "boundObject", "tbl-partition");
    await executeAction(d as unknown as ActionDeps, "detachObject", "tbl-partition");
    expect(d.openDesigner.mock.calls).toEqual([["tbl-partition", "bound"], ["tbl-partition", "detach"]]);
  });
  it("menü metinleri menu-labels.ts'te", () => {
    expect(MENU_LABELS.boundObject).toBe("Bölüm sınırı…");
    expect(MENU_LABELS.detachObject).toBe("Bölümü ayır…");
  });
});

describe("Plan 38: FDW/replikasyon düğümleri", () => {
  function fdwTree(): TreeState {
    const s = sampleTree();
    const add = (id: string, parent: string, kind: NodeKind, label: string, extra: Partial<TreeNode> = {}) => {
      s.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null, ...extra });
      s.parent.set(id, parent);
      s.children.set(parent, [...(s.children.get(parent) ?? []), id]);
    };
    add("coll-fdw", "db-app", "foreignDataWrapperCollection", "Foreign Data Wrappers", { hasChildren: true });
    add("fdw-1", "coll-fdw", "foreignDataWrapper", "postgres_fdw", { hasChildren: true });
    add("coll-fsrv", "fdw-1", "foreignServerCollection", "Foreign Servers", { hasChildren: true });
    add("fsrv-1", "coll-fsrv", "foreignServer", "remote", { hasChildren: true });
    add("coll-um", "fsrv-1", "userMappingCollection", "User Mappings", { hasChildren: true });
    add("um-1", "coll-um", "userMapping", "app");
    add("coll-ft", "sch-app", "foreignTableCollection", "Foreign Tables", { hasChildren: true });
    add("ft-1", "coll-ft", "foreignTable", "remote_orders", { hasChildren: true });
    add("coll-ftcols", "ft-1", "columnCollection", "Columns", { hasChildren: true });
    add("ftcol-1", "coll-ftcols", "column", "id");
    add("coll-pub", "db-app", "publicationCollection", "Publications", { hasChildren: true });
    add("pub-1", "coll-pub", "publication", "pub_all");
    add("coll-sub", "db-app", "subscriptionCollection", "Subscriptions", { hasChildren: true });
    add("sub-1", "coll-sub", "subscription", "sub_main");
    return s;
  }
  const s = fdwTree();
  const DES: ActionId[] = ["createObject", "editObject", "renameObject", "dropObject", "privilegesObject", "defaultPrivilegesObject", "boundObject", "detachObject"];

  it("foreign table: şema nitelikli ad", () => {
    expect(qualifiedParts(s, "ft-1")).toEqual({ parts: ["app", "remote_orders"], suffix: "" });
    // Plan 40a: designer eylemleri eklendi (yetki/bakım/yedek yok).
    expect(actionsFor(s, node(s, "ft-1"))).toEqual([
      "searchObjects", "editObject", "renameObject", "dropObject", "refresh", "copyName", "copyQualifiedName", "copyDdl",
    ]);
  });
  it("FDW/server/publication/subscription: yalnız ad; user mapping'de nitelikli ad yok", () => {
    for (const [id, label] of [["fdw-1", "postgres_fdw"], ["fsrv-1", "remote"], ["pub-1", "pub_all"], ["sub-1", "sub_main"]]) {
      expect(qualifiedParts(s, id)).toEqual({ parts: [label], suffix: "" });
      expect(actionsFor(s, node(s, id))).toContain("copyQualifiedName");
    }
    expect(qualifiedParts(s, "um-1")).toBeNull();
    // Plan 40a: user mapping'de Düzenle/Sil var, yeniden adlandırma yok.
    expect(actionsFor(s, node(s, "um-1"))).toEqual(["searchObjects", "editObject", "dropObject", "copyName", "copyDdl"]);
  });
  it("foreign table Columns koleksiyonunda designer eylemi yok", () => {
    expect(actionsFor(s, node(s, "coll-ftcols")).filter((x) => DES.includes(x))).toEqual([]);
  });
  it("Plan 40b: publication/subscription koleksiyonunda createObject", () => {
    for (const id of ["coll-pub", "coll-sub"]) {
      expect(actionsFor(s, node(s, id)), id).toEqual(["searchObjects", "createObject", "refresh", "copyName"]);
    }
  });
  it("Plan 40b: publication/subscription düğümünde edit/rename/drop; yetki, bakım, yedek ve sınır yok", () => {
    const NONE: ActionId[] = ["privilegesObject", "defaultPrivilegesObject", "maintenance", "backup", "boundObject", "detachObject"];
    for (const id of ["pub-1", "sub-1"]) {
      const all = actionsFor(s, node(s, id));
      for (const a of ["editObject", "renameObject", "dropObject", "copyQualifiedName"] as ActionId[]) expect(all, `${id} ${a}`).toContain(a);
      for (const a of NONE) expect(all, `${id} ${a}`).not.toContain(a);
    }
    expect(qualifiedParts(s, "pub-1")).toEqual({ parts: ["pub_all"], suffix: "" });
  });
  it("foreign table kolonu: Plan 40a'dan beri yalnız editObject (foreign table diyaloğu)", () => {
    expect(actionsFor(s, node(s, "ftcol-1"))).toEqual(["searchObjects", "editObject", "copyName", "copyDdl"]);
  });
});

describe("Plan 40a: FDW/Server/User Mapping/Foreign Table menü kancası", () => {
  function fdwTree(): TreeState {
    const s = sampleTree();
    const add = (id: string, parent: string, kind: NodeKind, label: string, extra: Partial<TreeNode> = {}) => {
      s.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null, ...extra });
      s.parent.set(id, parent);
      s.children.set(parent, [...(s.children.get(parent) ?? []), id]);
    };
    // Düğüm kimlikleri spec §13 biçiminde; db:1 bağlı sunucu srv-up altında.
    add("db:1", "srv-up", "database", "app", { hasChildren: true });
    add("db:1/sch:2", "db:1", "schema", "app", { hasChildren: true });
    add("db:1/fdws", "db:1", "foreignDataWrapperCollection", "Foreign Data Wrappers", { hasChildren: true });
    add("db:1/fdw:10", "db:1/fdws", "foreignDataWrapper", "postgres_fdw", { hasChildren: true });
    add("db:1/fdw:10/fservers", "db:1/fdw:10", "foreignServerCollection", "Foreign Servers", { hasChildren: true });
    add("db:1/fdw:10/fsrv:20", "db:1/fdw:10/fservers", "foreignServer", "remote", { hasChildren: true });
    add("db:1/fdw:10/fsrv:20/umaps", "db:1/fdw:10/fsrv:20", "userMappingCollection", "User Mappings", { hasChildren: true });
    add("db:1/fdw:10/fsrv:20/um:30", "db:1/fdw:10/fsrv:20/umaps", "userMapping", "app");
    add("db:1/sch:2/ftables", "db:1/sch:2", "foreignTableCollection", "Foreign Tables", { hasChildren: true });
    add("db:1/sch:2/ftbl:40", "db:1/sch:2/ftables", "foreignTable", "remote_orders", { hasChildren: true });
    add("db:1/sch:2/ftbl:40/columns", "db:1/sch:2/ftbl:40", "columnCollection", "Columns", { hasChildren: true });
    add("db:1/sch:2/ftbl:40/columns/col:1", "db:1/sch:2/ftbl:40/columns", "column", "id");
    add("db:1/sch:2/views", "db:1/sch:2", "viewCollection", "Views", { hasChildren: true });
    add("db:1/sch:2/view:50", "db:1/sch:2/views", "view", "v", { hasChildren: true });
    add("db:1/sch:2/view:50/columns", "db:1/sch:2/view:50", "columnCollection", "Columns", { hasChildren: true });
    add("db:1/sch:2/view:50/columns/col:1", "db:1/sch:2/view:50/columns", "column", "id");
    add("db:1/pubs", "db:1", "publicationCollection", "Publications", { hasChildren: true });
    add("db:1/pub:60", "db:1/pubs", "publication", "pub_all");
    add("db:1/subs", "db:1", "subscriptionCollection", "Subscriptions", { hasChildren: true });
    add("db:1/sub:70", "db:1/subs", "subscription", "sub_main");
    return s;
  }
  const s = fdwTree();
  const all = (id: string) => actionsFor(s, node(s, id));
  const DES: ActionId[] = ["createObject", "editObject", "renameObject", "dropObject", "privilegesObject", "defaultPrivilegesObject", "boundObject", "detachObject"];
  const NONE: ActionId[] = ["privilegesObject", "defaultPrivilegesObject", "maintenance", "backup", "boundObject"];
  const COLLS = ["db:1/fdws", "db:1/fdw:10/fservers", "db:1/fdw:10/fsrv:20/umaps", "db:1/sch:2/ftables"];
  const OBJS = ["db:1/fdw:10", "db:1/fdw:10/fsrv:20", "db:1/sch:2/ftbl:40"];
  const UM = "db:1/fdw:10/fsrv:20/um:30";
  const FTCOL = "db:1/sch:2/ftbl:40/columns/col:1";

  it("dört koleksiyonda createObject", () => {
    for (const id of COLLS) expect(all(id), id).toEqual(["searchObjects", "createObject", "refresh", "copyName"]);
  });
  it("FDW, foreign server ve foreign table: edit/rename/drop; yetki, varsayılan yetki, bakım, yedek ve sınır yok", () => {
    for (const id of OBJS) {
      expect(all(id).filter((x) => DES.includes(x)), id).toEqual(["editObject", "renameObject", "dropObject"]);
      for (const a of NONE) expect(all(id), `${id} ${a}`).not.toContain(a);
    }
  });
  it("user mapping: edit/drop var, renameObject yok", () => {
    expect(all(UM).filter((x) => DES.includes(x))).toEqual(["editObject", "dropObject"]);
    expect(all(UM)).not.toContain("renameObject");
    for (const a of NONE) expect(all(UM)).not.toContain(a);
  });
  it("foreign table kolonunda yalnız editObject; view kolonunda designer eylemi yok (gerileme)", () => {
    expect(all(FTCOL).filter((x) => DES.includes(x))).toEqual(["editObject"]);
    expect(all("db:1/sch:2/view:50/columns/col:1").filter((x) => DES.includes(x))).toEqual([]);
    expect(all("db:1/sch:2/ftbl:40/columns").filter((x) => DES.includes(x))).toEqual([]);
  });
  it("Plan 40b: publication/subscription koleksiyonunda createObject, düğümünde edit/rename/drop", () => {
    for (const id of ["db:1/pubs", "db:1/subs"]) expect(all(id).filter((x) => DES.includes(x)), id).toEqual(["createObject"]);
    for (const id of ["db:1/pub:60", "db:1/sub:70"]) {
      expect(all(id).filter((x) => DES.includes(x)), id).toEqual(["editObject", "renameObject", "dropObject"]);
    }
  });
  it("Plan 40b: kilitli sunucuda publication/subscription designer eylemleri gerekçeli kapalı", () => {
    const locked = fdwTree();
    const srv = locked.nodes.get("srv-up")!;
    locked.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    const viaTree = { state: () => locked } as unknown as ActionDeps;
    for (const id of ["db:1/pubs", "db:1/subs"]) expect(disabledReason("createObject", viaTree, id), id).toBe(t.query.hint.locked);
    for (const id of ["db:1/pub:60", "db:1/sub:70"]) {
      for (const a of ["editObject", "renameObject", "dropObject"] as ActionId[]) expect(disabledReason(a, viaTree, id), id).toBe(t.query.hint.locked);
    }
  });
  it("kilitli sunucuda dört türün designer eylemleri gerekçeli kapalı", () => {
    const locked = fdwTree();
    const srv = locked.nodes.get("srv-up")!;
    locked.nodes.set("srv-up", { ...srv, flags: { ...srv.flags, locked: true } });
    const viaTree = { state: () => locked } as unknown as ActionDeps;
    for (const id of COLLS) expect(disabledReason("createObject", viaTree, id), id).toBe(t.query.hint.locked);
    for (const id of OBJS) {
      for (const a of ["editObject", "renameObject", "dropObject"] as ActionId[]) expect(disabledReason(a, viaTree, id), id).toBe(t.query.hint.locked);
    }
    for (const a of ["editObject", "dropObject"] as ActionId[]) expect(disabledReason(a, viaTree, UM)).toBe(t.query.hint.locked);
    expect(disabledReason("editObject", viaTree, FTCOL)).toBe(t.query.hint.locked);
  });
});

describe("Plan 40a telafisi: sunucu silme onayı metinleri tembel görünümde", () => {
  it("t.menu onay metinlerini taşımaz (ana paket)", () => {
    expect("confirmTitle" in t.menu).toBe(false);
    expect("confirmMessage" in t.menu).toBe(false);
    expect("confirmLabel" in t.menu).toBe(false);
  });
});
