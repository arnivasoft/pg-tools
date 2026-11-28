// Nesne diyaloğu (designer) metinleri. Yalnızca tembel designer parçası içe aktarır: ana pakette durmasın diye ayrı
// modüldedir (designer menü etiketleri tembel `menu-labels.ts`'te). PostgreSQL terimleri İngilizce kalır.
import type { PasswordChange } from "../ipc/bindings/PasswordChange";
import type { Risk } from "../ipc/bindings/Risk";
import type { SecretKind } from "../features/designer/secret-model";

export const tdes = {
  loading: "Yükleniyor…",
  /** Sekme başlıkları (`kind`: `kindLabel` çıktısı, ör. "Index"). */
  tab: {
    create: (kind: string, server: string, database?: string | null) =>
      `Oluştur: ${kind} · ${database ? `${server}/${database}` : server}`,
    edit: (_kind: string, name: string) => `Düzenle: ${name}`,
    /** Plan 22: yetki sekmeleri (`label`: düğüm etiketi). */
    privileges: (label: string) => `Yetkiler: ${label}`,
    defaultPrivileges: (label: string) => `Varsayılan yetkiler: ${label}`,
    dirty: "kaydedilmemiş değişiklikler",
  },
  /** Kirli sekmeyi kapatma / yeniden yükleme onayı (odak Vazgeç'te). */
  discard: {
    title: "Kaydedilmemiş değişiklikler",
    closeMessage: (title: string) => `"${title}" sekmesinde kaydedilmemiş değişiklikler var. Kaydedilmemiş değişiklikler atılsın mı?`,
    reloadMessage: "Tanım yeniden yüklenince formdaki kaydedilmemiş değişiklikler kaybolur. Kaydedilmemiş değişiklikler atılsın mı?",
    close: "Değişiklikleri at ve kapat",
    reload: "Değişiklikleri at ve yükle",
  },
  /** Üst çubuk ve şeritler. */
  view: {
    /** Plan 22: yetki sekmelerinin başlık rozeti (`kindLabel` yerine). */
    variant: { acl: "Yetkiler", default_acl: "Varsayılan yetkiler" },
    statusLabel: "Durum",
    status: {
      loading: "Yükleniyor",
      ready: "Hazır",
      error: "Yüklenemedi",
      disconnected: "Bağlantı kesildi",
      gone: "Nesne yok",
      done: "Tamamlandı",
    },
    mode: { create: "Yeni", alter: "Düzenle" },
    reload: "Yeniden yükle",
    retry: "Yeniden dene",
    reloadTitle: "Tanımı sunucudan yeniden yükle",
    loadError: "Tanım yüklenemedi",
    needsReload: "Nesnenin sunucudaki tanımı değişmiş olabilir; devam etmeden önce yeniden yükleyin.",
    disconnected: "Sunucu bağlantısı kesildi; sekme salt okunur. Sunucuyu yeniden bağlayıp Yeniden yükle'ye basın.",
    done: "Nesne oluşturuldu, ancak ağaçta bulunamadı. Sekmeyi kapatabilirsiniz.",
    readOnly: "Salt okunur",
    /** Plan 39a geçici koruması: yalnız Publication/Subscription için (formları Plan 40b'de gelir). */
    formMissing: "Bu tür için form henüz yok.",
  },
  preview: {
    title: "SQL önizleme",
    copy: "Kopyala",
    copyTitle: "SQL betiğini panoya kopyala",
    copied: "SQL panoya kopyalandı.",
    copyFailed: "SQL panoya kopyalanamadı.",
    pending: "Önizleme hazırlanıyor…",
    refreshing: "Yenileniyor…",
    incomplete: "Formu tamamlayın",
    incompleteNote: "Önizleme için formdaki eksik ya da hatalı alanları düzeltin.",
    noChanges: "Değişiklik yok",
    lastSent: "Gönderilen son betik (başarısız ifade işaretli)",
    statements: "İfadeler",
    statement: (i: number) => `${i + 1}. ifade`,
    failedBadge: "başarısız",
    nonTx: "transaction dışı",
    nonTxTitle: "Bu ifade transaction içinde çalışamaz; hata olursa önceki ifadeler geri alınmaz.",
    warnings: "Uyarılar",
    general: "Düzeltilmesi gerekenler",
    error: "Önizleme alınamadı",
  },
  risk: {
    safe: "Güvenli",
    destructive: "Yıkıcı",
    data_loss: "Veri kaybı olabilir",
  } satisfies Record<Risk, string>,
  bar: {
    risk: "Risk",
    lockTimeout: "lock_timeout",
    lockTimeoutTitle: "Kilit bekleme sınırı (aşılırsa ifade iptal edilir)",
    lockChoice: (ms: number) => (ms === 0 ? "sınırsız" : `${ms / 1000} sn`),
    confirm: "Etkisini anladım",
    typeName: (name: string) => `Onaylamak için sunucu adını yazın: ${name}`,
    typeNameLabel: "Sunucu adı",
    noServerName: "Sunucu adı bilinmiyor; bu değişiklik onaylanamaz.",
    apply: "Uygula",
    applying: "Uygulanıyor…",
    cancel: "İptal",
    cancelTitle: "Süren uygulamayı iptal et",
    openScript: "Query Tool'da aç",
    openScriptTitle: "Betiği yeni sorgu sekmesine koy (çalıştırmaz)",
    openScriptRedacted: "Parola içeren plan Query Tool'a aktarılamaz ya da kopyalanamaz.",
    close: "Kapat",
    lockedTitle: "Sunucu salt okunur kilitli",
    /** Uygula kapalıyken `title` gerekçesi (`ApplyGate.reason`). */
    blocked: {
      locked: "Sunucu salt okunur kilitli",
      disconnected: "Sunucu bağlantısı yok",
      loading: "Tanım yükleniyor",
      busy: "Uygulama sürüyor",
      pending: "Önizleme bekleniyor",
      stale: "Önizleme güncel değil",
      invalid: "Formdaki hataları düzeltin",
      empty: "Uygulanacak değişiklik yok",
      partial: "Nesne oluşturuldu; düzenleme olarak açın",
    },
    needsConfirm: "Uygulamak için etkisini anladığınızı onaylayın",
    needsName: "Uygulamak için onaylayıp sunucu adını yazın",
    position: (n: number) => `ifade metninde ${n}. karakter`,
  },
  apply: {
    applied: (n: number) => `Değişiklikler uygulandı (${n} ifade).`,
    /** `applied.warnings` dolu: toast özeti. */
    appliedWarnings: (n: number, w: number) => `Uygulandı, ${w} uyarı (${n} ifade).`,
    /** Uygulama sonrası uyarı şeridinin başlığı (arka ucun iletileri olduğu gibi listelenir). */
    warnings: "Uygulama sonrası uyarılar",
    committed: (n: number) => `Hata öncesi ${n} ifade kalıcı oldu; nesne kısmen değişmiş olabilir.`,
    failed: (index: number, text: string) => `${index + 1}. ifade başarısız: ${text}`,
    lockTimeout: "Kilit beklerken zaman aşımı (lock_timeout). Nesneyi kullanan oturumlar bitince yeniden deneyin.",
  },
  gate: {
    planChanged: "Nesne değişti; yeniden yükleyin.",
    /** Kısmen kalıcı `Failed` (create dışı ya da `created` yok): temel bayat. */
    partialChanged: "Nesne kısmen değişti; yeniden yükleyin.",
    /** Kısmi create (`failed.created`; `ApplyGate.reason === "partial"`). */
    partial: "Nesne oluşturuldu ancak sonraki ifadeler uygulanamadı; düzenleme olarak açın.",
    openAsAlter: "Düzenle olarak aç",
    openAsAlterTitle: "Oluşturulan nesneyi bu sekmede düzenleme olarak yükle",
    invalidDef: "Tanım geçersiz; önizleme yenilendi.",
    locked: "Sunucu salt okunur kilitli.",
    confirmationRequired: "Bu değişiklik onay gerektiriyor; önizlemeyi kontrol edip onaylayın.",
    /** Uygula kapalıyken gerekçe (`ApplyGate.reason === "password"`). */
    password: "Parolayı iki alana aynı girin.",
    /** Plan 40a: Server/User Mapping `password` seçeneği (`SecretKind = "optionPassword"`). */
    secretOption: "Parolayı girin.",
    /** Plan 40a (formu 40b): abonelik bağlantı dizgesi (`SecretKind = "connection"`). */
    secretConnection: "Bağlantı dizgesini girin.",
    /** `role_password_missing` reddi (arka uç parolayı almadı). */
    passwordMissing: "Parola gönderilmedi; parolayı yeniden girip uygulayın.",
    /** Plan 40b Karar 12: aynı ret, abonelik bağlantı dizgesi (`designerErrorText(p, "connection")`). */
    connectionMissing: "Bağlantı dizgesi gönderilmedi; dizgeyi yeniden girip uygulayın.",
  },
  /** Gezgin menüsünden açma (designer-open). */
  open: {
    none: "Bu düğüm için düzenleme yok.",
    rowInTable: "Kolon ve kısıtlar tablo diyaloğunun içinden silinir ya da yeniden adlandırılır.",
    locked: "Sunucu salt okunur kilitli; nesne değiştirilemez.",
  },
  /** Silme diyaloğu (sekme açmaz). */
  drop: {
    title: (kind: string, name: string) => `Sil: ${kind} ${name}`,
    loading: "Tanım yükleniyor…",
    pending: "Önizleme hazırlanıyor…",
    statements: "Çalıştırılacak ifadeler",
    warnings: "Uyarılar",
    previewError: "Önizleme alınamadı",
    cascade: "Bağımlı nesnelerle birlikte sil (CASCADE)",
    cascadeHint: "Bu nesneye bağlı tüm nesneler de silinir; veri kaybı olabilir.",
    force: "Bağlı oturumları sonlandır (WITH (FORCE), PG 13+)",
    forceHint: "Query Tool sekmeleri dahil tüm oturumlar kesilir.",
    /** Yalnızca Subscription (Plan 40b). */
    keepSlot: "Slotu bırakarak sil",
    keepSlotHint:
      "DISABLE ve slot_name = NONE ile slot bağı koparılıp silinir; uzak replikasyon slotu yayıncıda kalır (pg_drop_replication_slot ile elle silin). Tamamlanmamış tablo eşitleme slotları (pg_<oid>_sync_…) da kalabilir. Yayıncıya bağlanılamıyorsa bu seçenekle silin.",
    dependents: "Bağımlı nesneler var; CASCADE ile silin ya da bağımlıları kaldırın.",
    /** CASCADE sunulmayan türler (rol, veritabanı) için 2BP01. */
    dependentsNoCascade: "Bağımlı nesneler var; önce bağımlıları kaldırın (rol için REASSIGN OWNED / DROP OWNED).",
    dependentsDetail: "Bağımlı nesneler",
    stale: "Nesne değişti ya da artık yok; Gezgini yenileyin.",
    needsConfirm: "Silmek için 'Etkisini anladım'ı işaretleyin",
    needsName: "Silmek için sunucu adını yazın",
    submit: "Sil",
    submitting: "Siliniyor…",
    cancel: "Vazgeç",
    cancelApply: "İptal",
    close: "Kapat",
    reload: "Yeniden yükle",
    done: (name: string) => `${name} silindi.`,
    /** Bölümü ayır (Partition türü; silme diyaloğunun bölüm biçimi). */
    detach: {
      title: (name: string) => `Bölümü ayır: ${name}`,
      submit: "Ayır",
      submitting: "Ayrılıyor…",
      description: "Tablo silinmez; satırlar üst tablodan görünmez olur.",
      concurrently: "CONCURRENTLY ile ayır",
      concurrentlyHint: "PG 14+; üst tablo kısa kilitlenir, transaction dışında çalışır; DEFAULT bölüm varken kullanılamaz.",
      finalize: "Yarım kalmış ayırma tamamlanacak (FINALIZE).",
      needsConfirm: "Ayırmak için 'Etkisini anladım'ı işaretleyin",
      needsName: "Ayırmak için sunucu adını yazın",
      done: (name: string) => `‘${name}’ ayrıldı.`,
    },
  },
  status: {
    gone: "Nesne artık yok.",
    serverGone: "Sunucu kaydı silindi.",
    dropped: "Nesne silindi.",
  },
  /** Ortak form parçaları. */
  form: {
    owner: "Sahip (OWNER)",
    ownerHint: "Boş bırakılırsa bağlanan rol sahip olur.",
    ownerPlaceholder: "varsayılan",
    comment: "Yorum (COMMENT)",
    freeSql: "Bu alan SQL ifadesi olarak olduğu gibi çalıştırılır; yalnızca güvendiğiniz metni yazın.",
  },
  schema: {
    name: "Ad",
    rename: "Yeni ad (yeniden adlandırma)",
    renameHint: "Ad değişirse ALTER SCHEMA … RENAME çalışır. Sistem şemaları (pg_*, information_schema) yeniden adlandırılamaz.",
    namePlaceholder: "şema_adı",
  },
  extension: {
    name: "Eklenti adı",
    nameCreateHint: "Sunucuda kurulabilir eklentiler listeden seçilebilir; ad yazılarak da girilebilir.",
    namePlaceholder: "ör. pg_trgm",
    nameFixed: "Eklenti adı değiştirilemez (yeniden adlandırma desteklenmez).",
    schema: "Şema (SCHEMA)",
    schemaHint: "Boş bırakılırsa eklentinin varsayılan şeması kullanılır.",
    schemaAlterHint: "Boş bırakılırsa şema değişmez.",
    version: "Sürüm (VERSION)",
    versionCreateHint: "Boş bırakılırsa varsayılan sürüm kurulur.",
    versionAlterHint: "Mevcut sürümden farklı bir sürüm seçilirse güncelleme (UPDATE TO) çalışır.",
    versionNote: "Eklentinin güncelleme betiği çalışır.",
    cascade: "Bağımlı eklentileri de kur (CASCADE)",
  },
  sequence: {
    schema: "Şema",
    schemaCreateHint: "Sequence bu şemada oluşturulur.",
    schemaAlterHint: "Şema değişirse ALTER SEQUENCE … SET SCHEMA çalışır.",
    name: "Ad",
    rename: "Ad (değişirse yeniden adlandırılır)",
    namePlaceholder: "sequence_adı",
    dataType: "Veri türü (AS)",
    dataTypeChanged: "Tür değişince MINVALUE/MAXVALUE yeniden yazılır; mevcut değer yeni türün aralığında olmalı.",
    bounds: (type: string, lo: string, hi: string) => `${type} aralığı: ${lo} … ${hi}`,
    increment: "Artış (INCREMENT BY)",
    incrementHint: "Negatif artış azalan sequence oluşturur; yön değişince boş/varsayılan başlangıç ve sınırlar uyarlanır.",
    minValue: "Alt sınır (MINVALUE)",
    maxValue: "Üst sınır (MAXVALUE)",
    boundHint: "Boş bırakılırsa türün ve yönün varsayılanı kullanılır (NO MINVALUE / NO MAXVALUE).",
    start: "Başlangıç (START WITH)",
    startAlterNote: "Başlangıç değeri yalnızca kaydedilir; mevcut sayacı değiştirmez.",
    directionNote: "Artışın yönü değişti: sayaç sıfırlanır ve yeni başlangıç değerinden devam eder.",
    cache: "Önbellek (CACHE)",
    cycle: "Sınıra ulaşınca başa dön (CYCLE)",
    required: "Değer gerekli (tam sayı).",
    format: "Tam sayı olmalı (ör. 1, -1); en çok 64 bit.",
    fixNumbers: "Sayı alanlarını düzeltin",
    ownedBy: "Sahip kolon (OWNED BY)",
    ownedByNone: "Yok",
    ownedByColumn: "Bir tablo kolonu",
    ownedByHint: "Tablo ya da kolon silinince sequence de silinir.",
    ownedBySchema: "OWNED BY tablosunun şeması",
    ownedByTable: "OWNED BY tablosu",
    ownedByColumnName: "OWNED BY kolonu",
    ownedBySchemaMismatch: "OWNED BY tablosu sequence ile aynı şemada olmalı.",
  },
  index: {
    schema: "Şema",
    table: "Tablo",
    tableHint: "İndeksin tablosu değiştirilemez.",
    name: "Ad",
    rename: "Ad (değişirse yeniden adlandırılır)",
    namePlaceholder: "indeks_adı",
    method: "Yöntem (USING)",
    methodHint: "DESC ve NULLS FIRST/LAST yalnızca btree'de; gin/brin fillfactor desteklemez. Yöntem değişince bu seçimler korunur: geçersiz kalanları kaldırın.",
    unique: "Benzersiz (UNIQUE)",
    uniqueHint: "Yalnızca btree benzersiz indeksi destekler.",
    columns: "Anahtarlar",
    columnsHint: "Sıra önemlidir; satırları yukarı/aşağı taşıyabilirsiniz.",
    noColumns: "Henüz anahtar yok; en az bir anahtar ekleyin.",
    row: (i: number) => `${i + 1}. anahtar`,
    keyKind: "Anahtar türü",
    keyColumn: "Sütun",
    keyExpression: "İfade",
    columnName: "Sütun adı",
    expression: "İfade (SQL)",
    expressionPlaceholder: "ör. lower(email)",
    empty: "(boş)",
    opclass: "Operatör sınıfı",
    collation: "Collation",
    descending: "Azalan (DESC)",
    nullsOrder: "NULL sırası",
    nulls: { default: "Varsayılan", first: "NULLS FIRST", last: "NULLS LAST" },
    btreeOnly: "Yalnızca btree yönteminde",
    addColumn: "Anahtar ekle",
    removeColumn: (i: number, label: string) => `${i + 1}. anahtarı sil (${label})`,
    moveUp: (i: number, label: string) => `${i + 1}. anahtarı yukarı taşı (${label})`,
    moveDown: (i: number, label: string) => `${i + 1}. anahtarı aşağı taşı (${label})`,
    include: "Ek kolonlar (INCLUDE)",
    includeHint: "PG 11+ (gist 12+, spgist 14+); hash, gin ve brin desteklemez. Sunucu desteklemiyorsa hata burada görünür.",
    includeItem: (i: number) => `${i + 1}. ek kolon`,
    addInclude: "Ek kolon ekle",
    removeInclude: (i: number, name: string) => `${i + 1}. ek kolonu sil (${name})`,
    where: "Koşul (WHERE)",
    wherePlaceholder: "ör. deleted_at IS NULL",
    whereHint: "Boş bırakılırsa kısmi olmayan indeks.",
    tablespace: "Tablespace",
    tablespaceUnset: "Belirtilmemiş (veritabanı varsayılanı)",
    tablespaceDefault: "varsayılan (pg_default)",
    tablespaceHint: "Tablespace kaldırılamaz; varsayılana dönmek için pg_default'u seçin. Değişince indeks yeniden yazılır ve kilit alır.",
    fillfactor: "Doldurma oranı (fillfactor)",
    fillfactorHint: "10–100; boş = varsayılan. Değişiklik REINDEX sonrası etkili olur.",
    fillfactorDisabled: (method: string) => `${method} yöntemi fillfactor desteklemez.`,
    concurrently: "Tabloyu kilitlemeden oluştur (CONCURRENTLY)",
    concurrentlyNote: "Tabloyu kilitlemeden oluşturur; transaction dışında çalışır; hata olursa geçersiz indeks kalabilir.",
    structural: "İndeks yeniden oluşturulur (DROP + CREATE); işlem bitene kadar tablo okuma ve yazmaya kapanır.",
    constraint: (c: string) => `Bu indeks '${c}' kısıtına aittir; kısıtı tablo düzenleyicisinden değiştirin.`,
    invalid: "Geçersiz indeks (başarısız CONCURRENTLY inşası); silip yeniden oluşturun.",
  },
  /** Plan 19: `editable = false` nesnenin gerekçe şeridi (`ReadOnlyReasons`). */
  readOnly: {
    title: "Bu nesne buradan düzenlenemez",
    note: "Tanım salt okunur gösterilir; aşağıdaki özellikler bu diyalogda modellenmez.",
    reasons: "Salt okunurluk gerekçeleri",
  },
  /** Plan 19: düzenlenebilir gövde düzenleyicisi (`SqlBodyEditor`). */
  body: {
    keyboardHint: "Tab girinti ekler; düzenleyiciden çıkmak için önce Esc, ardından Tab'a basın.",
  },
  /** Plan 19: genel satır listesi (`RowList`); `name`: satırın görünen adı (boşsa sıra numarası). */
  rows: {
    rowName: (i: number, name: string) => (name.trim() ? `${i + 1}. satır (${name})` : `${i + 1}. satır`),
    add: "Ekle",
    remove: (row: string) => `${row} sil`,
    up: "Yukarı",
    down: "Aşağı",
    moveUp: (row: string) => `${row} yukarı taşı`,
    moveDown: (row: string) => `${row} aşağı taşı`,
    empty: "Satır yok.",
  },
  /**
   * Plan 40a: tek alanlı gizli değer (`SecretField`; Server/User Mapping parolası, 40b'de bağlantı dizgesi). Değer hiçbir
   * metne konmaz; iletiler yalnız sorun türünü söyler.
   */
  secret: {
    legend: { optionPassword: "Parola (password seçeneği)", connection: "Bağlantı dizgesi" },
    /**
     * Niyet etiketi. Plan 40b Karar 10: `kind === "connection"` → `keep` "Değiştirme", `set` create "Bağlantı dizgesi" /
     * alter "Yeni bağlantı dizgesi" (`clear` bağlantı dizgesinde hiç sunulmaz); `kind` yoksa parola metinleri.
     */
    choice: (c: PasswordChange, mode: "create" | "alter", kind?: "optionPassword" | "connection") =>
      kind === "connection" && c !== "clear"
        ? c === "keep" ? "Değiştirme" : mode === "create" ? "Bağlantı dizgesi" : "Yeni bağlantı dizgesi"
        : c === "keep" ? (mode === "create" ? "Parola yok" : "Değiştirme") : c === "set" ? (mode === "create" ? "Parola ayarla" : "Yeni parola") : "Parolayı kaldır",
    /** Değer alanının etiketi. */
    set: { optionPassword: "Parola", connection: "Bağlantı dizgesi (conninfo)" },
    clearNote: "Kaydedilen parola sunucudan kaldırılır.",
    privacy: {
      optionPassword:
        "Değer yalnız uygulamada gönderilir ve kaydedilmez; önizlemede ******** görünür. Sunucu günlüğüne düşebilir (log_statement, pg_stat_statements).",
      /** Plan 40b Karar 10. */
      connection:
        "Dizgenin tamamı gizlidir (ana makine ve kullanıcı adı dahil); yalnız uygulamada gönderilir ve kaydedilmez; önizlemede CONNECTION '********' görünür. Sunucu günlüğüne düşebilir (log_statement, pg_stat_statements).",
    },
    /** Plan 40b Karar 10: değer alanının altındaki ipucu (yalnız bağlantı dizgesi). */
    hint: {
      connection:
        "Tam libpq bağlantı dizgesi (host=… port=5432 dbname=… user=… password=…) ya da postgresql:// URI. Kısmi düzenleme yoktur; dizge her seferinde tamamen yeniden girilir.",
    },
    issue: { empty: "Değer boş olamaz.", nul: "Değer NUL karakteri içeremez.", tooLong: "Değer çok uzun." },
    state: { set: "Parola tanımlı", unset: "Parola tanımlı değil", unknown: "Bilinmiyor (okunamadı)" },
    /** Plan 40b Karar 10: abonelik alter durum satırı (`passwordSet`: dizgede `password` anahtarı var mı). */
    connectionState: { set: "Dizgede parola var", unset: "Dizgede parola yok", unknown: "Bilinmiyor (okunamadı)" },
  },
} as const;

/** Plan 40a Karar 9: `blocked: "password"` kapı metni gizli değer türüne göre (rol ya da bilinmiyor → mevcut metin). */
export function secretGateText(kind: SecretKind | null): string {
  return kind === "optionPassword" ? tdes.gate.secretOption : kind === "connection" ? tdes.gate.secretConnection : tdes.gate.password;
}
