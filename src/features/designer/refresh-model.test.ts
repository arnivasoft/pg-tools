import { describe, expect, it } from "vitest";
import { tdes } from "../../app/strings-designer";
import type { NodeKind } from "../../ipc/bindings/NodeKind";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { TreeNode } from "../../ipc/bindings/TreeNode";
import { ROOT, emptyTree, type TreeState } from "../explorer/tree-model";
import type { AppliedInfo } from "./designer-controller";
import { extraRefreshIds, titleAfterApply, type OpenContext } from "./refresh-model";

const flags = { connected: true, partitioned: false, system: false, primaryKey: false, notNull: false, fromExtension: false, locked: false };
const tbl = (p: Record<string, unknown> = {}): ObjectDef =>
  ({ kind: "table", schema: "public", name: "orders", owner: null, tablespace: null, persistence: "permanent", columns: [], constraints: [], partitionBy: null, fillfactor: null, comment: null, partitionText: null, isPartition: false, inherits: false, rowSecurity: { enabled: false, forced: false }, unsupported: [], ...p }) as ObjectDef;
const seq = (p: Record<string, unknown> = {}): ObjectDef => ({ kind: "sequence", schema: "public", name: "s", ...p }) as unknown as ObjectDef;
const info = (p: Partial<AppliedInfo> & Pick<AppliedInfo, "after">): AppliedInfo => ({
  tabId: "T", kind: p.after.kind, mode: "alter", before: null, object: { kind: p.after.kind, oid: 1 }, ...p,
});

/** db → Schemas → public/other → Tables/Sequences; tablo → Columns/Constraints/Indexes/Triggers. `loaded`: yüklü (children girdisi olan) düğümler. */
function tree(loaded: string[] = []): TreeState {
  const s = emptyTree();
  const add = (id: string, parent: string, kind: NodeKind, label: string) => {
    s.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null } as TreeNode);
    s.parent.set(id, parent);
    s.children.set(parent, [...(s.children.get(parent) ?? []), id]);
  };
  add("db", ROOT, "database", "app");
  add("sc", "db", "schemaCollection", "Schemas");
  add("pub", "sc", "schema", "public");
  add("oth", "sc", "schema", "other");
  add("pub-t", "pub", "tableCollection", "Tables");
  add("oth-t", "oth", "tableCollection", "Tables");
  add("oth-s", "oth", "sequenceCollection", "Sequences");
  add("tbl", "pub-t", "table", "orders");
  add("cols", "tbl", "columnCollection", "Columns");
  add("cons", "tbl", "constraintCollection", "Constraints");
  add("idx", "tbl", "indexCollection", "Indexes");
  add("trg", "tbl", "triggerCollection", "Triggers");
  for (const id of loaded) if (!s.children.has(id)) s.children.set(id, []);
  return s;
}
const CTX: OpenContext = { databaseNodeId: "db", tableNodeId: "tbl" };

describe("refresh-model", () => {
  it("titleAfterApply: create → 'Düzenle: <ad>'; alter ad değişimi → yeni ad; şema değişimi → başlık (ad aynı); değişiklik yok → null", () => {
    expect(titleAfterApply(info({ mode: "create", before: null, after: tbl({ name: "x" }) }))).toBe(tdes.tab.edit("Table", "x"));
    expect(titleAfterApply(info({ before: tbl(), after: tbl({ name: "y" }) }))).toBe(tdes.tab.edit("Table", "y"));
    expect(titleAfterApply(info({ before: tbl(), after: tbl({ schema: "other" }) }))).toBe(tdes.tab.edit("Table", "orders"));
    expect(titleAfterApply(info({ before: tbl(), after: tbl({ comment: "c" }) }))).toBeNull();
    expect(titleAfterApply(info({ before: { kind: "schema", name: "a", owner: null, comment: null }, after: { kind: "schema", name: "a", owner: "x", comment: null } }))).toBeNull();
  });

  it("extraRefreshIds: tablo düğümünün yalnızca YÜKLÜ Columns/Constraints/Indexes koleksiyonları; triggers hariç", () => {
    const a = info({ before: tbl(), after: tbl({ comment: "c" }) });
    expect(extraRefreshIds(tree(["cons", "trg"]), CTX, a, null)).toEqual(["pub-t", "cons"]);
    expect(extraRefreshIds(tree(["cols", "cons", "idx", "trg"]), CTX, a, null)).toEqual(["pub-t", "cols", "cons", "idx"]);
    expect(extraRefreshIds(tree(), CTX, a, null)).toEqual(["pub-t"]);
  });

  it("extraRefreshIds: sequence/table şema taşımada yeni şemanın yüklü koleksiyonu; şema/koleksiyon yoksa ya da yüklü değilse eklenmez", () => {
    const move = info({ before: tbl(), after: tbl({ schema: "other" }) });
    expect(extraRefreshIds(tree(["oth-t"]), CTX, move, null)).toEqual(["pub-t", "oth-t"]);
    expect(extraRefreshIds(tree(), CTX, move, null)).toEqual(["pub-t"]);
    expect(extraRefreshIds(tree(["oth-t"]), CTX, info({ before: tbl(), after: tbl({ schema: "yok" }) }), null)).toEqual(["pub-t"]);
    const sm = info({ before: seq(), after: seq({ schema: "other" }) });
    expect(extraRefreshIds(tree(["oth-s", "oth-t"]), { databaseNodeId: "db", tableNodeId: null }, sm, null)).toEqual(["oth-s"]);
  });

  it("extraRefreshIds: kolon/kısıt düğümünden açılışta (birincil = tablo) üst Tables koleksiyonu ve eski/yeni şema yenilenir; yüklü değilse eklenmez", () => {
    const rename = info({ before: tbl(), after: tbl({ name: "orders2" }) });
    expect(extraRefreshIds(tree(["cols"]), CTX, rename, "tbl")).toEqual(["pub-t", "cols"]);
    const t = tree();
    t.children.delete("pub-t");
    expect(extraRefreshIds(t, CTX, rename, "tbl")).toEqual([]);
    expect(extraRefreshIds(tree(["oth-t"]), CTX, info({ before: tbl(), after: tbl({ schema: "other" }) }), "tbl")).toEqual(["pub-t", "oth-t"]);
  });

  it("extraRefreshIds: create'ten dönüşen sekme (tableNodeId yok): koleksiyondan etiketle tablo bulunur; Columns/Constraints/Indexes + Tables yenilenir", () => {
    const ctx: OpenContext = { databaseNodeId: "db", tableNodeId: null, collectionNodeId: "pub-t" };
    const t = tree(["cols", "idx"]);
    expect(extraRefreshIds(t, ctx, info({ before: tbl(), after: tbl({ comment: "c" }) }), null)).toEqual(["pub-t", "cols", "idx"]);
    // yeniden adlandırma: ağaçta hâlâ eski etiket
    expect(extraRefreshIds(t, ctx, info({ before: tbl(), after: tbl({ name: "yeni" }) }), "pub-t")).toEqual(["cols", "idx"]);
    // düğüm henüz ağaçta yok → tablo kuralı eklenmez; şema taşıma kuralı yine çalışır
    expect(extraRefreshIds(t, ctx, info({ before: tbl({ name: "baska" }), after: tbl({ name: "yok2" }) }), null)).toEqual([]);
    expect(extraRefreshIds(tree(["oth-t"]), ctx, info({ before: tbl(), after: tbl({ schema: "other" }) }), "pub-t")).toEqual(["oth-t"]);
  });

  it("extraRefreshIds: ctx null ya da tablo düğümü ağaçta yoksa yalnızca şema kuralı; sonuç tekrarsız ve primary hariç", () => {
    const move = info({ before: tbl(), after: tbl({ schema: "other" }) });
    const t = tree(["cols", "oth-t"]);
    expect(extraRefreshIds(t, null, move, null)).toEqual([]);
    expect(extraRefreshIds(t, { databaseNodeId: "db", tableNodeId: "yok" }, move, null)).toEqual(["oth-t"]);
    expect(extraRefreshIds(t, CTX, move, "oth-t")).toEqual(["pub-t", "cols"]);
    expect(extraRefreshIds(t, CTX, move, "pub-t")).toEqual(["cols", "oth-t"]);
  });

  const vw = (p: Record<string, unknown> = {}): ObjectDef => ({ kind: "view", schema: "public", name: "v", ...p }) as unknown as ObjectDef;
  const mv = (p: Record<string, unknown> = {}): ObjectDef => ({ kind: "materialized_view", schema: "public", name: "m", ...p }) as unknown as ObjectDef;
  const db = (p: Record<string, unknown> = {}): ObjectDef => ({ kind: "database", name: "app", ...p }) as unknown as ObjectDef;
  const role = (p: Record<string, unknown> = {}): ObjectDef => ({ kind: "role", name: "r", ...p }) as unknown as ObjectDef;
  /** `tree()` + other şemasında Views/Materialized Views koleksiyonları. */
  function viewTree(loaded: string[]): TreeState {
    const s = tree();
    const add = (id: string, kind: NodeKind, label: string) => {
      s.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null } as TreeNode);
      s.parent.set(id, "oth");
      s.children.set("oth", [...(s.children.get("oth") ?? []), id]);
    };
    add("oth-v", "viewCollection", "Views");
    add("oth-m", "materializedViewCollection", "Materialized Views");
    for (const id of loaded) if (!s.children.has(id)) s.children.set(id, []);
    return s;
  }

  it("titleAfterApply: View/MatView/Database/Role yeniden adlandırmada yeni ad; sunucu kapsamlıda veritabanı adı yok", () => {
    expect(titleAfterApply(info({ before: vw(), after: vw({ name: "v2" }) }))).toBe(tdes.tab.edit("View", "v2"));
    expect(titleAfterApply(info({ before: mv(), after: mv({ schema: "other" }) }))).toBe(tdes.tab.edit("Materialized View", "m"));
    expect(titleAfterApply(info({ before: db(), after: db({ name: "app2" }) }))).toBe("Düzenle: app2");
    expect(titleAfterApply(info({ before: role(), after: role({ name: "r2" }) }))).toBe("Düzenle: r2");
    expect(titleAfterApply(info({ before: db(), after: db({ comment: "c" }) }))).toBeNull();
    expect(titleAfterApply(info({ mode: "create", before: null, after: role({ name: "yeni" }) }))).toBe("Düzenle: yeni");
  });

  it("extraRefreshIds: View/MatView şema taşımada yeni şemanın YÜKLÜ viewCollection/materializedViewCollection çocuğu", () => {
    const ctx: OpenContext = { databaseNodeId: "db", tableNodeId: null };
    expect(extraRefreshIds(viewTree(["oth-v", "oth-m"]), ctx, info({ before: vw(), after: vw({ schema: "other" }) }), null)).toEqual(["oth-v"]);
    expect(extraRefreshIds(viewTree(["oth-v", "oth-m"]), ctx, info({ before: mv(), after: mv({ schema: "other" }) }), null)).toEqual(["oth-m"]);
    // yüklü değil → eklenmez; şema değişmedi → eklenmez
    expect(extraRefreshIds(viewTree([]), ctx, info({ before: vw(), after: vw({ schema: "other" }) }), null)).toEqual([]);
    expect(extraRefreshIds(viewTree(["oth-v"]), ctx, info({ before: vw(), after: vw({ name: "v2" }) }), null)).toEqual([]);
  });

  it("extraRefreshIds: Plan 18 şema kapsamlı türler şema taşımada kendi koleksiyonu; trigger fonksiyonu trigfuncs; trigger yok", () => {
    const ctx: OpenContext = { databaseNodeId: "db", tableNodeId: null };
    const s = viewTree([]);
    const add = (id: string, kind: NodeKind, label: string) => {
      s.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null } as TreeNode);
      s.parent.set(id, "oth");
      s.children.set("oth", [...(s.children.get("oth") ?? []), id]);
      s.children.set(id, []);
    };
    add("oth-fn", "functionCollection", "Functions");
    add("oth-proc", "procedureCollection", "Procedures");
    add("oth-tfn", "triggerFunctionCollection", "Trigger Functions");
    add("oth-typ", "typeCollection", "Types");
    add("oth-dom", "domainCollection", "Domains");
    const def = (kind: string, p: Record<string, unknown> = {}): ObjectDef => ({ kind, schema: "public", name: "x", ...p }) as unknown as ObjectDef;
    const move = (d: (p?: Record<string, unknown>) => ObjectDef) => extraRefreshIds(s, ctx, info({ before: d(), after: d({ schema: "other" }) }), null);
    expect(move((p) => def("function", { returns: { kind: "void" }, ...p }))).toEqual(["oth-fn"]);
    expect(move((p) => def("function", { returns: { kind: "trigger" }, ...p }))).toEqual(["oth-tfn"]);
    expect(move((p) => def("procedure", { returns: null, ...p }))).toEqual(["oth-proc"]);
    expect(move((p) => def("type", p))).toEqual(["oth-typ"]);
    expect(move((p) => def("domain", p))).toEqual(["oth-dom"]);
    expect(move((p) => def("trigger", { table: "t", ...p }))).toEqual([]);
  });

  it("extraRefreshIds: Database/Role için ek yenileme yok", () => {
    const ctx: OpenContext = { databaseNodeId: "db", tableNodeId: null };
    const t = viewTree(["oth-v", "oth-m", "oth-t", "oth-s"]);
    expect(extraRefreshIds(t, ctx, info({ before: db(), after: db({ name: "app2" }) }), null)).toEqual([]);
    expect(extraRefreshIds(t, ctx, info({ before: role(), after: role({ name: "r2" }) }), null)).toEqual([]);
    expect(extraRefreshIds(t, null, info({ mode: "create", before: null, after: db() }), null)).toEqual([]);
  });
});

describe("refresh-model: partition tablesNodeId", () => {
  const pdef = (): ObjectDef => ({ kind: "partition", schema: "public", name: "p1" }) as unknown as ObjectDef;
  const pinfo = (mode: "create" | "alter") => info({ mode, before: mode === "alter" ? pdef() : null, after: pdef() });
  const ctx = (tablesNodeId: string | null): OpenContext => ({ databaseNodeId: "db", tableNodeId: null, tablesNodeId });

  it("yüklüyse eklenir; yüklü değilse eklenmez; primary ile aynıysa eklenmez", () => {
    for (const mode of ["create", "alter"] as const) {
      expect(extraRefreshIds(tree(["oth-t"]), ctx("oth-t"), pinfo(mode), null)).toEqual(["oth-t"]);
      expect(extraRefreshIds(tree(), ctx("oth-t"), pinfo(mode), null)).toEqual([]);
      expect(extraRefreshIds(tree(["oth-t"]), ctx("oth-t"), pinfo(mode), "oth-t")).toEqual([]);
    }
    expect(extraRefreshIds(tree(["oth-t"]), ctx(null), pinfo("alter"), null)).toEqual([]);
  });

  it("başka türde tablesNodeId eklenmez", () => {
    expect(extraRefreshIds(tree(["oth-t"]), { ...CTX, tablesNodeId: "oth-t" }, info({ before: seq(), after: seq({ comment: "c" }) }), null)).toEqual([]);
  });
});

describe("refresh-model: foreign table (Plan 40a Karar 18)", () => {
  const ft = (p: Record<string, unknown> = {}): ObjectDef =>
    ({ kind: "foreign_table", schema: "public", name: "remote_orders", owner: null, server: "srv", columns: [], options: [], comment: null, editable: true, unsupported: [], ...p }) as ObjectDef;
  /** `tree()` + public/other altında Foreign Tables; foreign table → Columns → kolon. */
  function ftTree(loaded: string[] = []): TreeState {
    const s = tree();
    const add = (id: string, parent: string, kind: NodeKind, label: string) => {
      s.nodes.set(id, { id, kind, label, detail: null, hasChildren: false, serverId: null, flags, color: null, tag: null } as TreeNode);
      s.parent.set(id, parent);
      s.children.set(parent, [...(s.children.get(parent) ?? []), id]);
    };
    add("pub-ft", "pub", "foreignTableCollection", "Foreign Tables");
    add("oth-ft", "oth", "foreignTableCollection", "Foreign Tables");
    add("ftbl", "pub-ft", "foreignTable", "remote_orders");
    add("ft-cols", "ftbl", "columnCollection", "Columns");
    add("ft-col2", "ft-cols", "column", "amount");
    // `ftbl` çocukları ve `ft-cols` çocukları add() ile yüklü sayılır; testler yüklü olmayanı ayrıca siler.
    for (const id of loaded) if (!s.children.has(id)) s.children.set(id, []);
    return s;
  }
  const FCTX: OpenContext = { databaseNodeId: "db", tableNodeId: "ftbl" };

  it("alter (kolon düğümünden açılmış ctx.tableNodeId): yüklü columnCollection + üst Foreign Tables koleksiyonu", () => {
    const a = info({ before: ft(), after: ft({ comment: "c" }) });
    expect(extraRefreshIds(ftTree(), FCTX, a, "ftbl")).toEqual(["pub-ft", "ft-cols"]);
  });

  it("columnCollection yüklü değilse eklenmez", () => {
    const t = ftTree();
    t.children.delete("ft-cols");
    expect(extraRefreshIds(t, FCTX, info({ before: ft(), after: ft({ comment: "c" }) }), "ftbl")).toEqual(["pub-ft"]);
  });

  it("şema değişiminde yeni şemanın yüklü foreignTableCollection'ı; yüklü değilse eklenmez", () => {
    const move = info({ before: ft(), after: ft({ schema: "other" }) });
    expect(extraRefreshIds(ftTree(["oth-ft"]), FCTX, move, "ftbl")).toEqual(["pub-ft", "ft-cols", "oth-ft"]);
    expect(extraRefreshIds(ftTree(), FCTX, move, "ftbl")).toEqual(["pub-ft", "ft-cols"]);
  });

  it("create'ten dönüşte etiketle bulunan foreignTable düğümünün kolonları; aynı etiketli tablo düğümü seçilmez", () => {
    const ctx: OpenContext = { databaseNodeId: "db", tableNodeId: null, collectionNodeId: "pub-ft" };
    const created = info({ mode: "create", before: null, after: ft() });
    expect(extraRefreshIds(ftTree(), ctx, created, "pub-ft")).toEqual(["ft-cols"]);
    // Tables koleksiyonundaki "orders" tablosu foreign table olarak eşlenmez.
    const tctx: OpenContext = { databaseNodeId: "db", tableNodeId: null, collectionNodeId: "pub-t" };
    expect(extraRefreshIds(ftTree(["cols"]), tctx, info({ mode: "create", before: null, after: ft({ name: "orders" }) }), "pub-t")).toEqual([]);
  });

  it("tablo davranışı aynı (gerileme): foreign table eklenmesi tablo sonuçlarını değiştirmez", () => {
    const a = info({ before: tbl(), after: tbl({ comment: "c" }) });
    expect(extraRefreshIds(ftTree(["cols", "cons", "idx", "trg"]), CTX, a, null)).toEqual(["pub-t", "cols", "cons", "idx"]);
    expect(extraRefreshIds(ftTree(["oth-t"]), CTX, info({ before: tbl(), after: tbl({ schema: "other" }) }), null)).toEqual(["pub-t", "oth-t"]);
  });

  it("titleAfterApply: foreign table yeniden adlandırma → yeni ad", () => {
    expect(titleAfterApply(info({ before: ft(), after: ft({ name: "r2" }) }))).toBe(tdes.tab.edit("Foreign Table", "r2"));
  });
});

describe("refresh-model: Publication / Subscription (Plan 40b Task 6; Karar 20)", () => {
  const pubDef = (p: Record<string, unknown> = {}): ObjectDef =>
    ({
      kind: "publication", name: "pub_main", owner: "alice", allTables: false, tables: [], schemas: [],
      publish: { insert: true, update: true, delete: true, truncate: true }, viaPartitionRoot: false, publishGeneratedColumns: null,
      comment: null, editable: true, unsupported: [], ...p,
    }) as unknown as ObjectDef;
  const subDef = (p: Record<string, unknown> = {}): ObjectDef =>
    ({
      kind: "subscription", name: "sub_main", owner: "alice", connection: "keep", connectionMasked: null, passwordSet: null,
      publications: ["p"], enabled: true, slotName: "sub_main", noSlot: false, createSlot: true, copyData: true, connect: true,
      synchronousCommit: "off", binary: false, streaming: "off", twoPhase: false, disableOnError: false, origin: "any",
      passwordRequired: true, runAsOwner: false, failover: false, comment: null, editable: true, unsupported: [], ...p,
    }) as unknown as ObjectDef;
  /** Tüm koleksiyonlar yüklü ağaç + yayın/abonelik koleksiyonları (yüklü). */
  function pubSubTree(): TreeState {
    const s = tree(["sc", "pub", "oth", "pub-t", "oth-t", "oth-s", "cols", "cons", "idx", "trg"]);
    for (const [id, kind, label] of [["pubs", "publicationCollection", "Publications"], ["subs", "subscriptionCollection", "Subscriptions"]] as const) {
      s.nodes.set(id, { id, kind, label, detail: null, hasChildren: true, serverId: null, flags, color: null, tag: null } as TreeNode);
      s.parent.set(id, "db");
      s.children.set("db", [...(s.children.get("db") ?? []), id]);
      s.children.set(id, []);
    }
    return s;
  }
  const ctxPub: OpenContext = { databaseNodeId: "db", tableNodeId: null, collectionNodeId: "pubs" };
  const ctxSub: OpenContext = { databaseNodeId: "db", tableNodeId: null, collectionNodeId: "subs" };

  it("extraRefreshIds: publication ve subscription alter/create'te [] (yüklü koleksiyonlar olsa bile)", () => {
    const t = pubSubTree();
    expect(extraRefreshIds(t, ctxPub, info({ before: pubDef(), after: pubDef({ name: "yeni" }) }), "pubs")).toEqual([]);
    expect(extraRefreshIds(t, ctxPub, info({ mode: "create", before: null, after: pubDef() }), "pubs")).toEqual([]);
    expect(extraRefreshIds(t, ctxSub, info({ before: subDef(), after: subDef({ enabled: false }) }), "subs")).toEqual([]);
    expect(extraRefreshIds(t, ctxSub, info({ mode: "create", before: null, after: subDef() }), "subs")).toEqual([]);
    // CTX tablo düğümüyle bile (savunma) ek yenileme yok
    expect(extraRefreshIds(t, CTX, info({ before: subDef(), after: subDef({ name: "s2" }) }), null)).toEqual([]);
  });

  it("titleAfterApply: publication ad değişimi → yeni ad; ad değişmeyince null; subscription create sonrası başlık", () => {
    expect(titleAfterApply(info({ before: pubDef(), after: pubDef({ name: "yeni" }) }))).toBe(tdes.tab.edit("Publication", "yeni"));
    expect(titleAfterApply(info({ before: pubDef(), after: pubDef({ comment: "c" }) }))).toBeNull();
    expect(titleAfterApply(info({ mode: "create", before: null, after: subDef({ name: "sub_new" }) }))).toBe(tdes.tab.edit("Subscription", "sub_new"));
    expect(titleAfterApply(info({ before: subDef(), after: subDef({ name: "sub_x" }) }))).toBe(tdes.tab.edit("Subscription", "sub_x"));
    expect(titleAfterApply(info({ before: subDef(), after: subDef({ enabled: false }) }))).toBeNull();
  });
});
