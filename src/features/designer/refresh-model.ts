// Uygulama sonrası başlık ve ek ağaç yenileme kimlikleri (saf; designer-open parçasında).
// Düğüm kimlikleri ayrıştırılmaz: düğümler ağaç yapısı ve etiketleriyle bulunur.
import { tdes } from "../../app/strings-designer";
import type { NodeKind } from "../../ipc/bindings/NodeKind";
import type { ObjectKind } from "../../ipc/bindings/ObjectKind";
import type { TreeState } from "../explorer/tree-model";
import type { AppliedInfo } from "./designer-controller";
import { kindLabel } from "./designer-model";

export interface OpenContext {
  /** Sekmenin açıldığı ağaçtaki veritabanı düğümü (yoksa null). */
  databaseNodeId: string | null;
  /**
   * Table / Foreign Table alter: tablo düğümü (tablo ya da foreign table düğümünden ya da kolon/kısıt düğümünün tablo /
   * foreign table atasından — Plan 40a Karar 18); diğerleri null.
   */
  tableNodeId: string | null;
  /** Create sekmesi: oluşturulacak nesnenin koleksiyon düğümü (uygulama sonrası tablo düğümü etiketle bulunur); diğerleri null. */
  collectionNodeId?: string | null;
  /** Partition create/attach/alter: bağlanan/ayrılan tablonun şemasının tablolar koleksiyonu (`tablesRefreshNodeId`); yoksa null. */
  tablesNodeId?: string | null;
}

const schemaOf = (d: object | null): string | null => {
  const v = d === null ? undefined : (d as { schema?: unknown }).schema;
  return typeof v === "string" ? v : null;
};

/** Tanımın adı; adı olmayan tür (User Mapping, Plan 39a) → null. */
const nameOf = (d: object | null): string | null => {
  const v = d === null ? undefined : (d as { name?: unknown }).name;
  return typeof v === "string" ? v : null;
};

/** Başlık güncellemesi: create→alter ya da ad/şema değişiminde `tdes.tab.edit(kindLabel, after.name)`; aksi halde null. */
export function titleAfterApply(info: AppliedInfo): string | null {
  const name = nameOf(info.after);
  if (!name) return null;
  const title = tdes.tab.edit(kindLabel(info.kind), name);
  if (info.mode === "create" || !info.before) return title;
  return nameOf(info.before) !== name || schemaOf(info.before) !== schemaOf(info.after) ? title : null;
}

/**
 * Şema taşımada yeni şemanın altında yenilenecek koleksiyon (Database/Role sunucu kapsamlı, Trigger tablo kapsamlı: ek
 * yenileme yok). Dönüşü `trigger` olan Function "Trigger Functions" koleksiyonundadır (`moveCollection`).
 */
const SCHEMA_MOVE_COLLECTION: Partial<Record<ObjectKind, NodeKind>> = {
  table: "tableCollection",
  sequence: "sequenceCollection",
  view: "viewCollection",
  materialized_view: "materializedViewCollection",
  function: "functionCollection",
  procedure: "procedureCollection",
  type: "typeCollection",
  domain: "domainCollection",
  foreign_table: "foreignTableCollection",
};

function moveCollection(info: AppliedInfo): NodeKind | undefined {
  if (info.after.kind === "function" && info.after.returns?.kind === "trigger") return "triggerFunctionCollection";
  return SCHEMA_MOVE_COLLECTION[info.kind];
}

/**
 * `refreshNodeId` dışındaki yenilemeler (yalnızca yüklü — `tree.children.has(id)` — düğümler, tekrarsız, `primary` hariç):
 * (1) table: tablo düğümünün yüklü columnCollection/constraintCollection/indexCollection çocukları; foreign_table: yalnız
 *     columnCollection (indeks/kısıt koleksiyonu yoktur — Plan 40a Karar 18);
 * (2) sequence/table/view/materialized_view/function/procedure/type/domain/foreign_table şema değişimi: veritabanı düğümünün
 *     schemaCollection'ındaki `after.schema` etiketli şemanın `moveCollection(info)` çocuğu. Düğüm bulunamazsa hiçbir şey
 *     eklenmez.
 */
export function extraRefreshIds(tree: TreeState, ctx: OpenContext | null, info: AppliedInfo, primary: string | null): string[] {
  const out: string[] = [];
  const add = (id: string | undefined) => {
    if (id !== undefined && id !== primary && !out.includes(id) && tree.children.has(id)) out.push(id);
  };
  const kids = (id: string): string[] => tree.children.get(id) ?? [];
  const kindOf = (id: string): NodeKind | undefined => tree.nodes.get(id)?.kind;

  const foreign = info.kind === "foreign_table";
  if ((info.kind === "table" || foreign) && ctx) {
    const nodeKind: NodeKind = foreign ? "foreignTable" : "table";
    let tableId = ctx.tableNodeId && tree.nodes.has(ctx.tableNodeId) ? ctx.tableNodeId : null;
    if (tableId === null && ctx.collectionNodeId) {
      // Create'ten dönüşen sekme: tablo düğümü koleksiyon çocukları arasında etiketle bulunur (kimlik ayrıştırılmaz).
      const names = [nameOf(info.after) ?? undefined, nameOf(info.before) ?? undefined];
      tableId = kids(ctx.collectionNodeId).find((c) => kindOf(c) === nodeKind && names.includes(tree.nodes.get(c)?.label)) ?? null;
    }
    if (tableId !== null) {
      // Kolon/kısıt düğümünden açılan sekmenin birincil yenilemesi tablonun kendisidir: üst koleksiyon (Tables/Partitions/Foreign Tables) da yenilenir.
      add(tree.parent.get(tableId));
      const wanted: NodeKind[] = foreign ? ["columnCollection"] : ["columnCollection", "constraintCollection", "indexCollection"];
      for (const c of kids(tableId)) if (wanted.includes(kindOf(c) as NodeKind)) add(c);
    }
  }

  // Bölüm bağlama/sınır değişimi tablo koleksiyonunda da görünür: yüklüyse yenilenir (spec §11.4).
  if (info.kind === "partition" && ctx?.tablesNodeId) add(ctx.tablesNodeId);

  const target = moveCollection(info);
  if (target && info.mode === "alter" && info.before) {
    const to = schemaOf(info.after);
    if (to !== null && to !== schemaOf(info.before) && ctx?.databaseNodeId) {
      for (const sc of kids(ctx.databaseNodeId)) {
        if (kindOf(sc) !== "schemaCollection") continue;
        for (const sch of kids(sc)) {
          const n = tree.nodes.get(sch);
          if (n?.kind !== "schema" || n.label !== to) continue;
          for (const c of kids(sch)) if (kindOf(c) === target) add(c);
        }
      }
    }
  }
  return out;
}
