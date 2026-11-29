// `features/query/export.ts` içindeki `sanitizeFileBase`/`defaultFileName` birebir kopyası (aynı MAX_BASE, RESERVED, pad).
// Neden kopya: CsvDialogs parçası features/query/* içe aktarırsa Rolldown ana paketi böler (Plan 33b Karar 5/7);
// birleştirme backlog'da (spec §11). `texp.defaultName` yerine strings-csv'deki aynı metin. Eşlik testi iki modülü bağlar.
import { tc } from "../../app/strings-csv";

const pad = (n: number) => String(n).padStart(2, "0");

const RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\..*)?$/i;
const MAX_BASE = 100;

/** Windows dosya adı için güvenli temel ad: yasak karakterler, ayrılmış adlar, sondaki nokta/boşluk, uzunluk. */
export function sanitizeFileBase(raw: string): string {
  let base = raw.replace(/[\x5c/:*?"<>|\u0000-\u001f]/g, "_");
  base = Array.from(base).slice(0, MAX_BASE).join("").replace(/[. ]+$/, "").trim();
  if (base === "") base = tc.defaultName;
  return RESERVED.test(base) ? `_${base}` : base;
}

/** `<tablo>-<YYYYMMDD-HHmm>.csv`; yerel saat. */
export function defaultFileName(relation: string | null, now: Date): string {
  const base = sanitizeFileBase(relation?.trim() || tc.defaultName);
  const stamp = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(now.getHours())}${pad(now.getMinutes())}`;
  return `${base}-${stamp}.csv`;
}
