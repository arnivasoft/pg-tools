// Explorer sağ tık menüsünün etiketleri. Yalnız tembel ExplorerMenuPopup parçası içe aktarır (o parçaya gömülür):
// başka bir içe aktarıcı eklenirse Rolldown bu modülü ayrı bir parçaya böler ya da ana pakete geri çeker.
// Bildirim metinleri (gone, disconnected, deleted, copied, noDdl) ana paketteki `t.menu`'de kalır (actions.ts kullanır).
import type { ActionId } from "./actions";

/** Explorer sağ tık menüsü etiketleri (Plan 40b telafi B: ana paketin `t.menu`'sünden birebir taşındı). */
export const MENU_LABELS: Record<ActionId, string> = {
  refresh: "Yenile",
  connect: "Bağlan",
  disconnect: "Bağlantıyı kes",
  editServer: "Sunucuyu düzenle…",
  deleteServer: "Sunucuyu sil…",
  copyName: "Adı kopyala",
  copyQualifiedName: "Nitelikli adı kopyala",
  copyDdl: "DDL'i kopyala",
  openQueryTool: "Query Tool'da aç",
  openDashboard: "Dashboard'u aç",
  openData: "Verileri Görüntüle/Düzenle",
  createObject: "Oluştur…",
  editObject: "Düzenle…",
  renameObject: "Yeniden adlandır…",
  privilegesObject: "Yetkiler…",
  boundObject: "Bölüm sınırı…",
  detachObject: "Bölümü ayır…",
  defaultPrivilegesObject: "Varsayılan yetkiler…",
  maintenance: "Bakım…",
  backup: "Yedekle…",
  restore: "Geri yükle…",
  csvImport: "CSV'den içe aktar…",
  csvExport: "CSV'ye aktar…",
  schemaDiff: "Şema karşılaştır…",
  searchObjects: "Nesne ara…",
  dropObject: "Sil…",
};

/** Öğenin sağındaki kısayol metni (yalnız Query Tool'da aç). */
export const MENU_SHORTCUTS: Partial<Record<ActionId, string>> = { openQueryTool: "Ctrl+Alt+Q" };
