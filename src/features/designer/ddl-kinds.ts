import type { NodeKind } from "../../ipc/bindings/NodeKind";

/**
 * Nesne diyaloğu (designer) menü eylemlerinin göründüğü düğüm türleri. Yalnızca menü görünürlüğü içindir: hedef yine
 * `ddl_target_of` ile alınır ve arka uç desteklemediği düğümü reddeder. Gezgin bunu statik içe aktarır; bu dosya bilerek
 * bağımlılıksızdır (designer parçasının geri kalanını ana pakete çekmez).
 */
export const DDL_OBJECT_KINDS: NodeKind[] = [
  "schema", "sequence", "extension", "index", "table", "view", "materializedView", "database", "role",
  "function", "procedure", "triggerFunction", "type", "domain", "trigger",
  // Plan 35: RLS politikası ve tablespace.
  "policy", "tablespace",
  // Plan 40a: FDW ailesi (yetki/bakım/yedek yok).
  "foreignDataWrapper", "foreignServer", "userMapping", "foreignTable",
  // Plan 40b: Publication / Subscription (yetki/bakım/yedek yok).
  "publication", "subscription",
];
/** …Collection: yukarıdaki her tür (ör. functionCollection, triggerFunctionCollection, triggerCollection). */
// Plan 37: bölüm oluştur/bağla (`partition` bir NodeKind değildir; düğüm türü tablodur).
export const DDL_CREATE_COLLECTIONS = [...DDL_OBJECT_KINDS.map((k) => `${k}Collection` as NodeKind), "partitionCollection" as NodeKind];

/** "Oluştur…" bu koleksiyonda gösterilir mi? */
export const canCreateIn = (kind: NodeKind) => DDL_CREATE_COLLECTIONS.includes(kind);
/** "Düzenle… / Yeniden adlandır… / Sil…" bu nesnede gösterilir mi? */
export const canEditObject = (kind: NodeKind) => DDL_OBJECT_KINDS.includes(kind);
/**
 * Tablo satırları: yalnızca "Düzenle…" (tablo diyaloğu ilgili kolona/kısıta odaklanır). Silme ve yeniden adlandırma
 * tablo diyaloğunun içinden yapılır (açıcı `focus` doluyken drop/rename'i ayrıca reddeder).
 */
export const DDL_ROW_KINDS: NodeKind[] = ["column", "constraint"];
export const isTableRowKind = (kind: NodeKind) => DDL_ROW_KINDS.includes(kind);
/**
 * Plan 22 (spec §8): "Yetkiler…" menüsünün göründüğü (ACL destekleyen) nesne düğümleri. Plan 35: tablespace de
 * (yalnız CREATE yetkisi; varsayılan yetki yok). Kolon/kısıt (tablo odak
 * hedefleri), indeks, trigger, eklenti ve rol yoktur. Salt okunur kararını (aggregate, sistem şeması…) arka uç verir.
 */
export const ACL_KINDS: NodeKind[] = [
  "table", "view", "materializedView", "sequence", "function", "procedure", "triggerFunction", "schema", "database", "type", "domain", "tablespace",
];
/** Plan 25: "Bakım…" (VACUUM/ANALYZE/REINDEX/CLUSTER) menüsünün göründüğü düğümler. */
export const MAINTENANCE_KINDS: ReadonlySet<NodeKind> = new Set<NodeKind>(["table", "materializedView", "index", "schema", "database"]);
/** Plan 27: "Yedekle…" (pg_dump kapsamı) menüsünün göründüğü düğümler; tablo kapsamı MV ve sequence'i de içerir. */
export const BACKUP_KINDS: ReadonlySet<NodeKind> = new Set<NodeKind>(["database", "schema", "table", "materializedView", "sequence"]);
/** "Varsayılan yetkiler…" yalnız veritabanı ve şema düğümlerinde. */
export const DEFAULT_ACL_KINDS: NodeKind[] = ["database", "schema"];
