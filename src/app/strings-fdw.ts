// FDW / Foreign Server / User Mapping / Foreign Table formlarının metinleri (Plan 40a; tembel parça). Yalnız bu formlar ve
// OptionsEditor içe aktarır; strings-designer.ts'e eklenmez. PostgreSQL terimleri İngilizce kalır.
export const tfdw = {
  options: {
    title: "Seçenekler (OPTIONS)",
    hint: "Değerler olduğu gibi gönderilir; geçerli seçenekler FDW'ye göre değişir.",
    empty: "Seçenek yok.",
    add: "Seçenek ekle",
    nameLabel: (i: number) => `Seçenek adı ${i}`,
    valueLabel: (n: string) => `${n} değeri`,
    rowName: (i: number) => `Seçenek ${i}`,
    remove: (n: string | number) => `${n} seçeneğini sil`,
    restore: (n: string) => `${n} seçeneğini geri al`,
    removed: "Kaldırılacaklar",
    renamed: "Ad değişince seçenek kaldırılıp yeniden eklenir.",
    warn: {
      emptyName: "Seçenek adı boş.",
      hasEquals: "Seçenek adı '=' içeremez.",
      duplicate: "Bu ad listede zaten var.",
      /** Karar 10: Server/User Mapping parola alanına yönlendirir; FDW/Foreign Table/kolon yasaklar. */
      secretKey: { withSecretField: "Parola için parola alanını kullanın.", noSecret: "Gizli seçenekler buradan düzenlenemez." },
      nul: "Değer NUL karakteri içeremez.",
      valueTooLong: "Değer 8192 baytı aşıyor.",
    },
  },
  fdw: {},
  server: {},
  userMapping: {},
  table: {},
} as const;
