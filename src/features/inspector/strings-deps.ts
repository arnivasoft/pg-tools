// Bağımlılık sekmeleri metinleri (tembel parça). PostgreSQL terimleri İngilizce kalır.
import type { DepType } from "../../ipc/bindings/DepType";
import type { DepsMode } from "./deps-model";

export const td = {
  /** Tablo kabının erişilebilir adı (sekme etiketleriyle aynı; app/strings tembel parçaya alınmaz). */
  label: (m: DepsMode) => (m === "dependencies" ? "Bağımlılıklar" : "Bağımlı nesneler"),
  colType: "Tür",
  colName: "Ad",
  colDep: "Bağımlılık türü",
  colDepth: "Derinlik",
  loading: "Yükleniyor…",
  count: (n: number) => `${n.toLocaleString("tr-TR")} nesne`,
  hidden: (n: number) => `${n.toLocaleString("tr-TR")} iç bağımlılık gizli`,
  shownHidden: (n: number) => `${n.toLocaleString("tr-TR")} iç bağımlılık gösteriliyor`,
  show: "Göster",
  hide: "Gizle",
  cascade: "CASCADE etkisini göster",
  approx: "Yaklaşık liste. PostgreSQL'in kesin sonucu için DROP'u bir transaction içinde deneyip geri alın.",
  truncated: (n: number) => `Liste kırpıldı; ilk ${n.toLocaleString("tr-TR")} nesne gösteriliyor.`,
  empty: (m: DepsMode) => (m === "dependencies" ? "Bağımlılık yok." : "Bağımlı nesne yok."),
  notInTree: "Bu nesne ağaçta gösterilmez.",
  notFound: "Nesne ağaçta bulunamadı; listeyi yenileyin.",
  roleNote: "Rol üyelikleri bağımlılık değildir; Özellikler sekmesindedir.",
  dbDependents: "Veritabanı silinince içindeki tüm nesneler silinir.",
  otherDb: (db: string, n: number) => `${db} veritabanında ${n.toLocaleString("tr-TR")} nesne`,
  depType: {
    normal: "Normal",
    auto: "Otomatik",
    internal: "İç",
    internalAuto: "İç (otomatik)",
    extension: "Eklenti",
    autoExtension: "Otomatik (eklenti)",
    partitionPri: "Bölüm (birincil)",
    partitionSec: "Bölüm (ikincil)",
    owner: "Sahip",
    acl: "Yetki",
    policy: "Politika rolü",
    initAcl: "İlk yetki",
    tablespace: "Tablespace",
    other: "",
  } satisfies Record<DepType, string>,
};
