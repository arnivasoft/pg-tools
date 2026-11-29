import { describe, expect, it } from "vitest";
import { t } from "../../app/strings";
import type { ActionId } from "./actions";
import { MENU_LABELS, MENU_SHORTCUTS } from "./menu-labels";

// Plan 40b telafi B: menü etiketleri ana paketin `t.menu`'sünden tembel ExplorerMenuPopup parçasına birebir taşındı.
const ALL: ActionId[] = [
  "refresh", "connect", "disconnect", "editServer", "deleteServer",
  "copyName", "copyQualifiedName", "copyDdl", "openQueryTool", "openDashboard", "openData",
  "createObject", "editObject", "renameObject", "privilegesObject", "boundObject", "detachObject", "defaultPrivilegesObject",
  "maintenance", "backup", "restore", "csvImport", "csvExport", "schemaDiff", "searchObjects", "dropObject",
];

describe("menu-labels (Plan 40b telafi B)", () => {
  it("her eylemin boş olmayan etiketi var", () => {
    expect(Object.keys(MENU_LABELS).sort()).toEqual([...ALL].sort());
    for (const a of ALL) expect(MENU_LABELS[a].length, a).toBeGreaterThan(0);
  });
  it("etiketler eski t.menu metinleriyle birebir", () => {
    expect(MENU_LABELS.refresh).toBe("Yenile");
    expect(MENU_LABELS.openQueryTool).toBe("Query Tool'da aç");
    expect(MENU_LABELS.createObject).toBe("Oluştur…");
    expect(MENU_LABELS.editObject).toBe("Düzenle…");
    expect(MENU_LABELS.renameObject).toBe("Yeniden adlandır…");
    expect(MENU_LABELS.privilegesObject).toBe("Yetkiler…");
    expect(MENU_LABELS.defaultPrivilegesObject).toBe("Varsayılan yetkiler…");
    expect(MENU_LABELS.maintenance).toBe("Bakım…");
    expect(MENU_LABELS.backup).toBe("Yedekle…");
    expect(MENU_LABELS.restore).toBe("Geri yükle…");
    expect(MENU_LABELS.csvImport).toBe("CSV'den içe aktar…");
    expect(MENU_LABELS.csvExport).toBe("CSV'ye aktar…");
    expect(MENU_LABELS.schemaDiff).toBe("Şema karşılaştır…");
    expect(MENU_LABELS.searchObjects).toBe("Nesne ara…");
    expect(MENU_LABELS.boundObject).toBe("Bölüm sınırı…");
    expect(MENU_LABELS.detachObject).toBe("Bölümü ayır…");
    expect(MENU_LABELS.dropObject).toBe("Sil…");
  });
  it("kısayol metni yalnız Query Tool'da aç için", () => {
    expect(MENU_SHORTCUTS).toEqual({ openQueryTool: "Ctrl+Alt+Q" });
  });
  it("ana paket: t.menu etiketleri taşımaz, yalnız bildirim metinleri kalır", () => {
    for (const k of Object.keys(MENU_LABELS)) expect(k in t.menu, k).toBe(false);
    expect("openQueryToolShortcut" in t.menu).toBe(false);
    expect(Object.keys(t.menu).sort()).toEqual(["copied", "deleted", "disconnected", "gone", "noDdl"]);
  });
});
