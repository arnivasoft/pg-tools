// Biçimlendiriciler (saf; Plan 33b Karar 17).

const dec = (x: number) => x.toFixed(1).replace(".", ",");
/** Bir ondalığa yuvarlanmış değer; eşikler yuvarlamadan sonra karşılaştırılır ("1024,0 kB" yerine "1,0 MB"). */
const round1 = (x: number) => Math.round(x * 10) / 10;

/** 1024 tabanlı; bir ondalık, ondalık virgülü. */
export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["kB", "MB", "GB"];
  let v = n / 1024;
  let i = 0;
  while (round1(v) >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${dec(v)} ${units[i]}`;
}

export function formatElapsed(ms: number): string {
  if (round1(ms / 1000) < 10) return `${dec(ms / 1000)} sn`;
  const s = Math.round(ms / 1000);
  if (s < 60) return `${s} sn`;
  return `${Math.floor(s / 60)} dk ${String(s % 60).padStart(2, "0")} sn`;
}

/** `\` ve `/` ayırıcılı son parça. */
export function baseName(path: string): string {
  const i = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return i < 0 ? path : path.slice(i + 1);
}
