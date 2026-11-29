export const t = {
  app: { chunkLoadFailed: "Pencere yüklenemedi." },
  /** Sunucu içe aktarma: ana paketteki giriş (Toolbar düğmesi, diyalog başlığı); diyalog metinleri `strings-import.ts`. */
  import: {
    button: "İçe aktar",
    title: "pgAdmin sunucularını içe aktar",
  },
  toolbar: {
    addServer: "Sunucu ekle",
    editServer: "Sunucuyu düzenle",
    newQuery: "Yeni sorgu",
    newQueryHint: "Seçili düğümün sunucusu/veritabanında yeni sorgu sekmesi",
    refresh: "Yenile (F5)",
    filter: "Filtre…  (Ctrl+F)",
    clearFilter: "Filtreyi temizle",
    showSystem: "Sistem nesnelerini göster (pg_catalog, information_schema, pg_* roller…)",
    theme: { system: "Tema: sistem", light: "Tema: açık", dark: "Tema: koyu" },
  },
  explorer: {
    ariaLabel: "Nesne gezgini",
    noMatch: "Eşleşme yok. Filtre yalnızca yüklenmiş düğümlerde arar.",
    empty: "Henüz sunucu yok. Başlamak için “Sunucu ekle”ye tıklayın.",
  },
  inspector: {
    properties: "Properties",
    ddl: "DDL",
    deps: "Bağımlılıklar",
    dependents: "Bağımlı nesneler",
    nothingSelected: "Ayrıntıları görmek için ağaçtan bir nesne seçin.",
    noProperties: "Bu düğüm için özellik yok.",
    noDdl: "Bu düğüm için DDL yok.",
    loading: "Yükleniyor…",
    copy: "Kopyala",
    copied: "Kopyalandı",
  },
  server: {
    labelSuggestions: ["Üretim", "Test", "Geliştirme"],
    lockedTitle: "Salt okunur kilit açık",
  },
  status: {
    ready: "Hazır",
    engine: "PostgreSQL",
    connected: "bağlı",
    notConnected: "bağlı değil",
  },
  menu: {
    // Plan 40b telafi B: menü etiketleri tembel ExplorerMenuPopup parçasında (`features/explorer/menu-labels.ts`).
    gone: "Bu öğe artık yok.",
    disconnected: "Bağlantı kesildi.",
    deleted: (name: string) => `‘${name}’ silindi.`,
    copied: "Kopyalandı.",
    noDdl: "Bu nesne için DDL yok.",
  },
  error: {
    badge: "Hata ayrıntısı",
  },
  toast: { dismiss: "Kapat" },
  query: {
    objectTab: "Nesne",
    tabs: {
      ariaLabel: "Sağ panel sekmeleri",
      closeNamed: (title: string) => `‘${title}’ sekmesini kapat (orta tık)`,
      txOpen: "açık transaction",
      txFailed: "hatalı transaction",
      loading: "Query Tool yükleniyor…",
    },
    ctx: {
      // Yalnız ContextBar'ın kullandığı metinler `tqt.ctx`te (tembel parça; Plan 28 telafisi).
      openTx: (elapsed: string) => `Açık transaction · ${elapsed}`,
      failedTx: "Transaction hatalı — yalnızca Rollback",
      locked: "Salt okunur kilit",
      noServer: "(sunucu yok)",
      serverGone: "Sunucu kaydı yok — salt okunur taslak",
      running: "Çalışıyor…",
    },
    results: {
      // Yalnız sorgu denetleyicisi (ana paket) kullanır; QueryTab metinleri `tqt.results`te (tembel parça).
      sessionLost: "Oturum kapandı (sunucu bağlantısı kesildi, kayıt değişti ya da sayfa yenilendi). Açık transaction varsa geri alındı.",
    },
    close: {
      closing: "Sorgu iptal edilip geri alınıyor (en çok ~10 sn)…",
      failed: (m: string) => `Sekme kapatılamadı: ${m}`,
    },
    bulk: {
      exitMessage: "Uygulama kapanıyor. Şu sekmelerde açık transaction var:",
      serverMessage: (name: string) => `‘${name}’ için yapılacak işlem sorgu oturumlarını kapatacak. Şu sekmelerde açık transaction var:`,
    },
    hint: {
      locked: "Bu sunucu salt okunur kilitli.",
    },
  },
} as const;
