// `features/data/data-apply-model.ts` içindeki `visibleControls` (ve isControl/escapeUnit/piece) birebir kopyası.
// Neden kopya: CsvDialogs parçası features/data/* içe aktarırsa Rolldown ana paketi böler (Plan 33b Karar 5/7);
// birleştirme backlog'da (spec §11). csv-visible.test.ts iki gerçeklemeyi eşlik testiyle bağlar.

function isControl(c: number): boolean {
  return (
    (c >= 0x202a && c <= 0x202e) || (c >= 0x2060 && c <= 0x206f) || (c >= 0x200b && c <= 0x200f) ||
    c === 0x2028 || c === 0x2029 || c === 0x061c || c === 0xfeff ||
    c === 0x00ad || c === 0x034f || c === 0x180e ||
    (c <= 0x1f && c !== 0x09 && c !== 0x0a && c !== 0x0d) || (c >= 0x7f && c <= 0x9f) ||
    (c >= 0xd800 && c <= 0xdfff)
  );
}

function escapeUnit(c: number): string {
  return `⟦U+${c.toString(16).toUpperCase().padStart(4, "0")}⟧`;
}

function piece(ch: string): string {
  if (ch.length === 1) {
    const c = ch.charCodeAt(0);
    if (isControl(c)) return escapeUnit(c);
    return ch;
  }
  return ch;
}

export function visibleControls(text: string): string {
  let out = "";
  for (const ch of text) out += piece(ch);
  return out;
}
