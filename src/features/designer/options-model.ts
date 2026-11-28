// Genel seçenek (`OPTIONS (ad 'değer', …)`) düzenleyicisinin saf modeli (Plan 40a; tembel parça): satır işlemleri,
// kaldırılanlar/geri al ve engellemeyen istemci uyarıları. Fark arka uçta ada göre (küme olarak) hesaplanır; `original`
// yalnız satır kimliğidir (yüklü satırda yüklenen ad, yeni satırda null). Asıl doğrulama arka uç alan hatasıdır (spec §14);
// burada SQL üretilmez, değerler olduğu gibi gönderilir. Metin içermez (metinler OptionsEditor'da `tfdw.options`).
import type { GenericOption } from "../../ipc/bindings/GenericOption";

/** Gizli anahtar iletisinin kapsamı (Karar 10): Server/User Mapping parola alanına yönlendirir; diğerleri yasaklar. */
export type OptionScope = "withSecretField" | "noSecret";

/** Değer için UTF-8 bayt üst sınırı (arka uç kuralının aynası). */
const OPTION_VALUE_MAX_BYTES = 8192;

const inRange = (list: readonly unknown[], i: number) => Number.isInteger(i) && i >= 0 && i < list.length;

export function addOption(list: readonly GenericOption[]): GenericOption[] {
  return [...list, { name: "", value: "", original: null }];
}

/**
 * Ad/değer yaması; `original` (satır kimliği) korunur. İndeks dışı no-op. Sonuç adı gizli anahtarsa
 * (`isSecretOptionName`) değer boşaltılır: gizli değer taslağa, önizleme/uygulama isteğine hiç girmez (parola alanı
 * ayrı yoldur). Yüklü listede gizli adlı satır gelmez (arka uç süzer), değer yalnız bu yoldan yazılır.
 */
export function updateOption(
  list: readonly GenericOption[],
  i: number,
  patch: Partial<Pick<GenericOption, "name" | "value">>,
): GenericOption[] {
  if (!inRange(list, i)) return list as GenericOption[];
  return list.map((o, k) => {
    if (k !== i) return o;
    const next = { ...o, ...patch, original: o.original };
    return isSecretOptionName(next.name) ? { ...next, value: "" } : next;
  });
}

export function removeOption(list: readonly GenericOption[], i: number): GenericOption[] {
  if (!inRange(list, i)) return list as GenericOption[];
  return list.filter((_, k) => k !== i);
}

/** Yüklü listede olup taslakta `original` kimliği kalmayan satırlar (özgün sırayla). Adı değişen yüklü satır sayılmaz. */
export function removedOptions(original: readonly GenericOption[] | null, list: readonly GenericOption[]): GenericOption[] {
  if (!original) return [];
  const kept = new Set(list.flatMap((o) => (o.original === null ? [] : [o.original])));
  return original.filter((o) => !kept.has(o.original ?? o.name));
}

/** Yüklü satırı (özgün ad/değerle) sona geri ekler; zaten varsa (aynı kimlikte satır) ya da yüklü listede yoksa no-op. */
export function restoreOption(
  list: readonly GenericOption[],
  original: readonly GenericOption[],
  originalName: string,
): GenericOption[] {
  const o = original.find((x) => (x.original ?? x.name) === originalName);
  if (!o || list.some((x) => x.original === originalName)) return list as GenericOption[];
  return [...list, { name: o.name, value: o.value, original: originalName }];
}

/** Yüklü satırın adı değişti mi (`original !== null && name !== original`); değişirse seçenek DROP + ADD olur. */
export function isRenamedOption(o: GenericOption): boolean {
  return o.original !== null && o.name !== o.original;
}

const SECRET_NAME = /password[^\p{L}\p{N}_]*$/iu;

/** Arka uç kuralının aynası: `lower(name)` `password` + yalnız harf/rakam/_ olmayan son karakterler ile biter. */
export function isSecretOptionName(name: string): boolean {
  return SECRET_NAME.test(name);
}

/**
 * Değer girdisinin türü: gizli anahtar adlı satırın (`password`, `*password`) değeri hiçbir zaman açık metin gösterilmez
 * (`password`); uyarı yine parola alanına yönlendirir. Diğer satırlar düz metin.
 */
export function optionValueInputType(name: string): "password" | "text" {
  return isSecretOptionName(name) ? "password" : "text";
}

export type OptionWarning = "emptyName" | "hasEquals" | "duplicate" | "secretKey" | "nul" | "valueTooLong";

/**
 * Satır başına engellemeyen uyarılar (ad için en çok bir, değer için en çok bir). Ad sırası arka uçla aynı: boş → `=` →
 * gizli anahtar → yinelenen (birebir, büyük/küçük harf duyarlı; ilk satır değil sonrakiler). `scope` gizli anahtar
 * iletisinin metnini seçer (uyarı türü aynıdır); imzada tutarlılık için alınır.
 */
export function optionWarnings(
  list: readonly GenericOption[],
  scope: OptionScope,
): Array<{ name: OptionWarning | null; value: OptionWarning | null }> {
  void scope;
  const seen = new Set<string>();
  const enc = new TextEncoder();
  return list.map((o) => {
    let name: OptionWarning | null = null;
    if (o.name.trim() === "") name = "emptyName";
    else if (o.name.includes("=")) name = "hasEquals";
    else if (isSecretOptionName(o.name)) name = "secretKey";
    else if (seen.has(o.name)) name = "duplicate";
    seen.add(o.name);
    let value: OptionWarning | null = null;
    if (o.value.includes("\u0000")) value = "nul";
    else if (enc.encode(o.value).length > OPTION_VALUE_MAX_BYTES) value = "valueTooLong";
    return { name, value };
  });
}
