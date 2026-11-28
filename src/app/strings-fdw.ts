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
  fdw: {
    sections: { general: "Genel", functions: "HANDLER / VALIDATOR", options: "Seçenekler (OPTIONS)" },
    /** Karar 11: create/alter üstünde bilgi notu (42501 ipucu arka uçtan da gelir). */
    superuserNote: "FDW oluşturmak ve değiştirmek süper kullanıcı yetkisi ister.",
    name: "Ad",
    rename: "Yeniden adlandır",
    namePlaceholder: "fdw_adi",
    handler: "HANDLER",
    validator: "VALIDATOR",
    none: "(yok)",
    handlerHint: "HANDLER yoksa FDW yalnız seçenek doğrulaması için kullanılır; foreign table sorgulanamaz.",
    validatorHint: "pg_catalog.postgresql_fdw_validator yerleşik doğrulayıcıdır.",
    lookupFailed: "Fonksiyon listesi alınamadı; yalnız mevcut değer seçilebilir.",
    /** spec §14.3 not metinleri (ikisi de Yıkıcı). */
    notes: {
      handlerChanged: "Bu FDW'yi kullanan foreign table'ların davranışı değişir (Yıkıcı).",
      validatorChanged: "Mevcut seçenekler yeni doğrulayıcıyla yeniden denetlenmez; geçersiz kalabilir (Yıkıcı).",
    },
  },
  server: {
    sections: { general: "Genel", options: "Seçenekler (OPTIONS)", password: "Parola" },
    fdw: "Foreign Data Wrapper",
    name: "Ad",
    rename: "Yeniden adlandır",
    namePlaceholder: "server_adi",
    serverType: "Tür (TYPE)",
    serverTypePlaceholder: "(yok)",
    /** Karar 12: alter'da salt okunur; boşsa —. */
    serverTypeEmpty: "—",
    serverTypeAlterHint: "Tür değiştirilemez; yeniden oluşturun.",
    version: "Sürüm (VERSION)",
    versionPlaceholder: "(yok)",
    versionHint: "Boş bırakılırsa sürüm kaldırılır (VERSION NULL).",
    /** Karar 12: postgres_fdw ipucu. */
    passwordHint: "postgres_fdw server'ında parola user mapping'de tutulur; server'da password geçersiz seçenektir (HV00D).",
  },
  userMapping: {
    sections: { general: "Genel", options: "Seçenekler (OPTIONS)", password: "Parola" },
    server: "Server",
    role: "Rol",
    /** Karar 13: select'in ilk seçeneği (taslakta `role: null`); alter'da salt okunur metin "PUBLIC". */
    publicChoice: "PUBLIC (tüm roller)",
    publicLabel: "PUBLIC",
    roleAlterHint: "Eşlemenin rolü değiştirilemez; yeniden oluşturun.",
    roleLookupFailed: "Rol listesi alınamadı; yalnız PUBLIC ve mevcut değer seçilebilir.",
    optionsHint: "postgres_fdw için tipik seçenekler: user, password (parola alanından)",
    /** Karar 13 / spec §14.1: seçenekleri okunamayan eşleme için ek not. */
    optionsUnreadable:
      "Seçenekleri görmek için server sahibi ya da eşlemenin kendi kullanıcısı olmalısınız; bu eşleme buradan silinemez de.",
  },
  table: {},
} as const;
