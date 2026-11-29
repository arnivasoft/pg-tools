import { describe, expect, it } from "vitest";
import { tc } from "../../app/strings-csv";
import type { CsvPreview } from "../../ipc/bindings/CsvPreview";
import type { CsvSummary } from "../../ipc/bindings/CsvSummary";
import { exportResultView, importResultView } from "./csv-result-model";

const summary = (p: Partial<CsvSummary> = {}): CsvSummary => ({
  outcome: "success", records: 12, rows: 12, bytes: 300, elapsedMs: 1500, truncated: false, error: null, failedRecord: null,
  hint: null, notes: [], outputPath: null, ...p,
});
const preview = (p: Partial<CsvPreview> = {}): CsvPreview => ({
  fileSize: 100, fileStamp: { size: 100, modifiedMs: 1 }, suggested: { encoding: "UTF8", delimiter: "," }, bom: false,
  fieldCount: 2, header: ["id", "ad"], rows: [{ record: 1, line: 2, cells: [] }, { record: 4, line: 7, cells: [] }],
  shapeErrors: [], invalidBytes: false, truncated: false, emptyLinesSkipped: 0, ...p,
});
const pgError = (p: Partial<NonNullable<CsvSummary["error"]>> = {}) =>
  ({ sqlstate: "22P02", message: "invalid input syntax for type integer: \"x\"", detail: null, hint: null, ...p });
const failedRecord = (p: Partial<NonNullable<CsvSummary["failedRecord"]>> = {}) =>
  ({ record: 4, line: 7, raw: "a,b", rawTruncated: false, column: "id", ...p });

describe("importResultView — success", () => {
  it("başlık rows ve süre; ton success", () => {
    const v = importResultView(summary(), null);
    expect(v.tone).toBe("success");
    expect(v.title).toBe("12 satır içe aktarıldı (1,5 sn)");
    expect(v.lines).toEqual([]);
    expect(v.failed).toBeNull();
  });

  it("sayı tr-TR biçimli, dışa aktarmayla aynı (M5)", () => {
    expect(importResultView(summary({ rows: 1234567 }), null).title).toBe("1.234.567 satır içe aktarıldı (1,5 sn)");
  });

  it("rows null → records", () => {
    expect(importResultView(summary({ rows: null, records: 7 }), null).title).toBe("7 satır içe aktarıldı (1,5 sn)");
  });

  it("truncated satırı, notlar aynen, önizlemeden boş satır notu", () => {
    const v = importResultView(
      summary({ truncated: true, notes: ["Gönderilen 12 kayıttan 10'i eklendi; tetikleyiciler satır atlamış olabilir."] }),
      preview({ emptyLinesSkipped: 3 }),
    );
    expect(v.lines).toEqual([
      tc.result.truncated,
      "Gönderilen 12 kayıttan 10'i eklendi; tetikleyiciler satır atlamış olabilir.",
      "3 boş satır atlandı.",
    ]);
  });

  it("emptyLinesSkipped 0 → not yok", () => {
    expect(importResultView(summary(), preview()).lines).toEqual([]);
  });
});

describe("importResultView — failed", () => {
  it("PG iletisi değiştirilmeden başlık; hatalı kayıt konumu, ham metin, önizlemede", () => {
    const v = importResultView(summary({ outcome: "failed", rows: null, error: pgError(), failedRecord: failedRecord() }), preview());
    expect(v.tone).toBe("error");
    expect(v.title).toBe("invalid input syntax for type integer: \"x\"");
    expect(v.failed).toEqual({ location: "Kayıt 4, satır 7, kolon id", raw: "a,b", rawTruncated: false, inPreview: true });
  });

  it("ham metin visibleControls'tan geçer", () => {
    const v = importResultView(summary({ outcome: "failed", error: pgError(), failedRecord: failedRecord({ raw: "a\u202Eb" }) }), null);
    expect(v.failed?.raw).toBe("a⟦U+202E⟧b");
    expect(v.failed?.inPreview).toBe(false);
  });

  it("kayıt önizlemede yoksa inPreview false", () => {
    const v = importResultView(summary({ outcome: "failed", error: pgError(), failedRecord: failedRecord({ record: 99 }) }), preview());
    expect(v.failed?.inPreview).toBe(false);
  });

  it("column null → kolon parçası yok", () => {
    const v = importResultView(summary({ outcome: "failed", error: pgError(), failedRecord: failedRecord({ column: null }) }), null);
    expect(v.failed?.location).toBe("Kayıt 4, satır 7");
  });

  it("raw boş → null (yeniden tarama iptali); metin dizgesi var", () => {
    const v = importResultView(summary({ outcome: "failed", error: pgError(), failedRecord: failedRecord({ raw: "", column: null }) }), null);
    expect(v.failed?.raw).toBeNull();
    expect(tc.result.rawEmpty).toBe("Hatalı kaydın metni alınamadı.");
  });

  it("rawTruncated taşınır", () => {
    const v = importResultView(summary({ outcome: "failed", error: pgError(), failedRecord: failedRecord({ rawTruncated: true }) }), null);
    expect(v.failed?.rawTruncated).toBe(true);
  });

  it("failedRecord null → failed null", () => {
    expect(importResultView(summary({ outcome: "failed", error: pgError() }), null).failed).toBeNull();
  });

  it("detail, hint ve summary.hint satırları; boşlar atlanır; aynı ipucu bir kez", () => {
    const a = importResultView(
      summary({ outcome: "failed", error: pgError({ detail: "Ayrıntı", hint: "PG ipucu" }), hint: "Sayı kolonuna metin geldi." }),
      null,
    );
    expect(a.lines).toEqual(["Ayrıntı", "PG ipucu", "Sayı kolonuna metin geldi."]);
    const b = importResultView(summary({ outcome: "failed", error: pgError({ detail: "", hint: "aynı" }), hint: "aynı" }), null);
    expect(b.lines).toEqual(["aynı"]);
    const c = importResultView(summary({ outcome: "failed", error: pgError(), hint: "" }), null);
    expect(c.lines).toEqual([]);
  });
});

describe("importResultView — cancelled / unknown", () => {
  it("cancelled → bilgi", () => {
    const v = importResultView(summary({ outcome: "cancelled", rows: null, records: 0 }), preview({ emptyLinesSkipped: 2 }));
    expect(v).toEqual({ tone: "info", title: "İptal edildi; tablo değişmedi.", lines: [], failed: null });
  });

  it("unknown → ileti + açıklama, hata", () => {
    const v = importResultView(
      summary({ outcome: "unknown", rows: null, error: { sqlstate: null, message: tc.result.unknown, detail: null, hint: null } }),
      null,
    );
    expect(v.tone).toBe("error");
    expect(v.title).toBe("Sonuç bilinmiyor; tabloyu denetleyin.");
    expect(v.lines).toEqual([tc.result.unknownHint]);
    expect(v.failed).toBeNull();
  });

  it("unknown, error null → sabit ileti", () => {
    expect(importResultView(summary({ outcome: "unknown", rows: null }), null).title).toBe(tc.result.unknown);
  });
});

describe("exportResultView", () => {
  it("success ve cancelled", () => {
    const ok = exportResultView(summary({ rows: 3, bytes: 1536, elapsedMs: 400, outputPath: "C:\\a.csv" }));
    expect(ok.tone).toBe("success");
    expect(ok.title).toBe("3 satır, 1,5 kB yazıldı (0,4 sn)");
    expect(exportResultView(summary({ outcome: "cancelled" }))).toEqual({ tone: "info", title: tc.export.cancelled, lines: [], failed: null });
    expect(tc.export.cancelled).toBe("İptal edildi; dosya yazılmadı.");
  });

  it("success başlığı: sayı tr-TR, boyut ve süre", () => {
    const v = exportResultView(summary({ rows: 1234, records: 1234, bytes: 2 * 1024 * 1024, elapsedMs: 185_000, outputPath: "C:\\a.csv" }));
    expect(v.title).toBe("1.234 satır, 2,0 MB yazıldı (3 dk 05 sn)");
  });

  it("NOTE_LATE_CANCEL → 'İptal geç kaldı; dosya yazıldı.'; diğer notlar aynen", () => {
    expect(tc.export.lateCancelNote).toBe("İptal geç kaldı; veri kaydedildi.");
    const v = exportResultView(summary({ notes: ["Başka not.", "İptal geç kaldı; veri kaydedildi."] }));
    expect(v.lines).toEqual(["Başka not.", "İptal geç kaldı; dosya yazıldı."]);
    expect(v.tone).toBe("success");
  });

  it("failed: EXPORT_TARGET_BUSY_MSG aynen + summary.hint", () => {
    const busy = "Hedef dosya başka bir uygulamada açık; kapatıp yeniden deneyin.";
    const v = exportResultView(summary({
      outcome: "failed", rows: null, outputPath: null, error: { sqlstate: null, message: busy, detail: null, hint: null },
      hint: "İpucu.",
    }));
    expect(v).toEqual({ tone: "error", title: busy, lines: ["İpucu."], failed: null });
  });

  it("failed: PG detail/hint ve summary.hint (yinelenen bir kez); error null → sabit metin", () => {
    const v = exportResultView(summary({
      outcome: "failed", rows: null, error: pgError({ message: "permission denied", detail: "D", hint: "H" }), hint: "H",
    }));
    expect(v.title).toBe("permission denied");
    expect(v.lines).toEqual(["D", "H"]);
    expect(exportResultView(summary({ outcome: "failed", rows: null })).title).toBe(tc.export.failed);
  });

  it("unknown → hata tonu", () => {
    const v = exportResultView(summary({ outcome: "unknown", rows: null }));
    expect(v.tone).toBe("error");
    expect(v.title).toBe(tc.export.failed);
  });
});
