import { describe, expect, it } from "vitest";
import { tc } from "../../app/strings-csv";
import { liveTexts, stageText } from "./csv-live";
import type { ResultView } from "./csv-result-model";

const base = { phase: "", closeAsk: false, closing: false, result: null, startError: null, loadError: null };
const view = (p: Partial<ResultView>): ResultView => ({ tone: "success", title: "t", lines: [], failed: null, ...p });

describe("liveTexts", () => {
  it("boş girdide ikisi de boş", () => {
    expect(liveTexts(base)).toEqual({ status: "", alert: "" });
  });

  it("aşama metni status'ta", () => {
    expect(liveTexts({ ...base, phase: "Yükleniyor" })).toEqual({ status: "Yükleniyor", alert: "" });
  });

  it("başarı ve iptal sonucu status'ta", () => {
    expect(liveTexts({ ...base, phase: "x", result: view({ title: "12 satır içe aktarıldı (1,5 sn)" }) }))
      .toEqual({ status: "12 satır içe aktarıldı (1,5 sn)", alert: "" });
    expect(liveTexts({ ...base, result: view({ tone: "info", title: tc.result.cancelled }) }))
      .toEqual({ status: tc.result.cancelled, alert: "" });
  });

  it("hata sonucu, başlatma ve yükleme hatası alert'te", () => {
    expect(liveTexts({ ...base, result: view({ tone: "error", title: "PG hatası" }) })).toEqual({ status: "", alert: "PG hatası" });
    expect(liveTexts({ ...base, startError: "Kilitli." })).toEqual({ status: "", alert: "Kilitli." });
    expect(liveTexts({ ...base, loadError: "Yüklenemedi." })).toEqual({ status: "", alert: "Yüklenemedi." });
  });

  it("kapatma sorusu alert'te; iptal sürerken status'ta iptal metni", () => {
    expect(liveTexts({ ...base, phase: "Yükleniyor", closeAsk: true })).toEqual({ status: "Yükleniyor", alert: tc.progress.closeAsk });
    expect(liveTexts({ ...base, closeAsk: true, mode: "export" }).alert).toBe(tc.progress.closeAskExport);
    expect(liveTexts({ ...base, phase: "Yükleniyor", closing: true })).toEqual({ status: tc.progress.cancelling, alert: "" });
  });

  it("İptal et'e basılınca (kapatmadan) status'ta iptal metni; sonuç gelince sonuç", () => {
    expect(liveTexts({ ...base, phase: "Yükleniyor", cancelRequested: true })).toEqual({ status: tc.progress.cancelling, alert: "" });
    expect(liveTexts({ ...base, phase: "Yazılıyor", cancelRequested: true, mode: "export" }).status).toBe(tc.progress.cancelling);
    expect(liveTexts({ ...base, cancelRequested: true, result: view({ tone: "info", title: tc.result.cancelled }) }).status)
      .toBe(tc.result.cancelled);
  });
});

describe("stageText", () => {
  it("aşamalar", () => {
    expect(stageText("import", null)).toBe("Başlatılıyor");
    expect(stageText("import", "truncate")).toBe("Boşaltılıyor");
    expect(stageText("import", "copy")).toBe("Yükleniyor");
    expect(stageText("export", "copy")).toBe("Yazılıyor");
    expect(stageText("import", "commit")).toBe("Kaydediliyor");
  });
});
