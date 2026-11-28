// Publication formunun metinleri (Plan 40b Task 4; tembel parça). Yalnız PublicationForm içe aktarır (spec §16.1: tek
// içe aktarıcılı modül formun parçasına gömülür); strings-designer.ts'e eklenmez. PostgreSQL terimleri İngilizce kalır.
export const tpub = {
  sections: {
    general: "Genel",
    tables: "Tablolar",
    schemas: "Şemalar (TABLES IN SCHEMA)",
    publish: "Yayınlanan işlemler",
    partitions: "Bölümler ve üretilmiş kolonlar",
    notes: "Notlar",
  },
  name: "Ad",
  rename: "Yeniden adlandır",
  namePlaceholder: "yayın adı",
  /** Karar 5: create onay kutusu. */
  allTables: "Tüm tablolar (FOR ALL TABLES)",
  /** Karar 5: alter ipucu (§15.2 iletisiyle aynı anlam). */
  allTablesHint: "Tüm tablolar seçimi oluşturulduktan sonra değiştirilemez; yeniden oluşturun.",
  /** Karar 5: alter salt okunur metni. */
  allTablesAlter: (on: boolean) => (on ? "FOR ALL TABLES" : "Seçili tablolar ve şemalar"),
  allTablesAlterLabel: "Kapsam",
  /** Karar 5: create'te işaretliyken Tablolar/Şemalar yerine. */
  allTablesNote: "FOR ALL TABLES seçiliyken tablo ve şema listesi kullanılmaz.",
  /** Yüklü `allTables = true` yayında Tablolar/Şemalar yerine. */
  allTablesLoaded: "Bu yayın tüm tabloları kapsar.",
  superuser: "FOR ALL TABLES ve TABLES IN SCHEMA yayınları süper kullanıcı ister.",
  tables: {
    label: "Tablolar",
    empty: "Tablo yok.",
    schema: "Şema",
    table: "Tablo",
    pickSchema: "Şema seçin",
    pickTable: "Tablo seçin",
    add: "Tablo ekle",
    lookupFailed: "Tablo listesi alınamadı.",
    columnsLookupFailed: "Kolon listesi alınamadı; yalnız seçili kolonlar gösteriliyor.",
    columns: "Kolon listesi (PG 15+)",
    columnsHint: "Kapalı = tüm kolonlar yayınlanır.",
    where: "Satır süzgeci WHERE (PG 15+)",
    rebuilt: "Kolon listesi ya da süzgeci değişen tablo aynı transaction içinde yayından çıkarılıp yeniden eklenir.",
    removed: "Çıkarılacak tablolar",
    restore: (n: string) => `${n} tablosunu geri al`,
    remove: (n: string) => `${n} tablosunu çıkar`,
  },
  schemas: {
    label: "Şemalar (TABLES IN SCHEMA, PG 15+)",
    add: "Şema ekle",
    pick: "Şema seçin",
    remove: (n: string) => `${n} şemasını çıkar`,
    empty: "Şema yok.",
    hint: "Şemadaki tüm tablolar (sonradan eklenenler dahil) yayınlanır.",
  },
  publish: {
    legend: "İşlemler (publish)",
    insert: "INSERT",
    update: "UPDATE",
    delete: "DELETE",
    truncate: "TRUNCATE",
    truncateHint: "PG 11+",
  },
  viaRoot: "Bölümleri kök tablo adıyla yayınla (publish_via_partition_root)",
  viaRootHint: "PG 13+",
  generated: {
    label: "Üretilmiş kolonlar (publish_generated_columns, PG 18+)",
    hint: "PG 18+ sunucuda varsayılan none ile aynıdır; daha eski sunucuda değer seçmek alan hatasıdır.",
    default: "Varsayılan",
    none: "none",
    stored: "stored",
  },
  warnings: {
    columnsWithSchemas: "TABLES IN SCHEMA ile kolon listesi birlikte kullanılamaz.",
    emptyColumnList: "En az bir kolon seçin.",
  },
  notes: {
    tablesRemoved: "Çıkarılan tabloların değişiklikleri artık yayınlanmaz (Yıkıcı).",
    schemasRemoved: "Çıkarılan şemaların tabloları artık yayınlanmaz (Yıkıcı).",
    publishNarrowed: "Kapatılan işlemler artık yayınlanmaz (Yıkıcı).",
    tableRebuilt: "Kolon listesi ya da süzgeci değişen tablo aynı transaction içinde yayından çıkarılıp yeniden eklenir.",
    viaRootChanged: "Bölüm değişiklikleri kök tablo adıyla ya da bölüm adıyla yayınlanır; abonedeki tablo eşlemesi etkilenir.",
  },
} as const;
