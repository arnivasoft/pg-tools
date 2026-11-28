// Subscription formunun metinleri (Plan 40b Task 5; tembel parça). Yalnız SubscriptionForm içe aktarır (spec §16.1: tek
// içe aktarıcılı modül formun parçasına gömülür); strings-designer.ts'e eklenmez. Bağlantı dizgesinin gizli değer metinleri
// (seçimler, durum satırı, ipucu, gizlilik notu) `tdes.secret`'tadır (SecretField). PostgreSQL terimleri İngilizce kalır.
export const tsub = {
  sections: {
    general: "Genel",
    connection: "Bağlantı",
    publications: "Yayınlar",
    state: "Durum ve slot",
    create: "Oluşturma seçenekleri",
    options: "Seçenekler",
    refresh: "Yayınları yenile",
    notes: "Uyarılar ve notlar",
  },
  name: "Ad",
  rename: "Yeniden adlandır",
  namePlaceholder: "abonelik adı",
  /** Karar 16: formun üstündeki sabit bilgi notu. */
  info:
    "Abonelik oluşturmak süper kullanıcı (PG 16+: pg_create_subscription üyeliği) ister. CREATE SUBSCRIPTION (slot oluşturuluyorsa), REFRESH PUBLICATION ve failover ifadeleri transaction dışında çalışır; hata olursa önceki ifadeler geri alınmaz.",
  /** Karar 11: alter'da salt okunur maske alanı. */
  masked: "Mevcut bağlantı (maskeli)",
  /** Task 5 incelemesi (M3): maske alanı ana makine/kullanıcıyı gösterir; gizlilik notundaki "tamamı gizli" ile çelişmesin. */
  maskedHint: "Sunucu yalnız parolayı gizler; önizlemede dizgenin tamamı gizlidir.",
  maskedUnreadable: "Bağlantı dizgesi görüntülenemiyor (yetki gerekir); abonelik yine düzenlenebilir.",
  publications: {
    label: "Yayınlar (yayıncıdaki adlar)",
    placeholder: "yayın adı",
    add: "Yayın ekle",
    remove: (n: string) => `${n} yayınını çıkar`,
    empty: "Yayın yok.",
  },
  enabled: "Etkin (ENABLE)",
  noSlot: "Slot yok (slot_name = NONE)",
  slotName: "Slot adı (slot_name)",
  slotPlaceholder: "boş = abonelik adı",
  slotIssue: {
    pattern: "Slot adı yalnız küçük harf, rakam ve _ içerebilir.",
    tooLong: "Slot adı 63 baytı aşamaz.",
  },
  create: {
    legend: "Oluşturma seçenekleri",
    connect: "Oluştururken yayıncıya bağlan (connect)",
    createSlot: "Yayıncıda slot oluştur (create_slot)",
    copyData: "Mevcut veriyi kopyala (copy_data)",
    twoPhase: "two_phase (PG 15+)",
  },
  options: {
    synchronousCommit: "synchronous_commit",
    binary: "binary",
    streaming: "streaming",
    streamingHint: "PG 14+; parallel PG 16+; PG 18 varsayılanı parallel",
    disableOnError: "disable_on_error",
    origin: "origin",
    originHint: "any = tüm değişiklikler; none = yalnız yayıncıda yerel kökenli değişiklikler.",
    passwordRequired: "password_required",
    passwordRequiredHint:
      "PG 16+; süper kullanıcı olmayan sahipte parolasız dizge reddedilir (2F003). Parolasız dizgeye geçmek için önce bu ayarı kapatıp ayrı uygulayın.",
    runAsOwner: "run_as_owner",
    failover: "failover",
    failoverHint: "Slot ve devre dışı abonelik ister; transaction dışında çalışır.",
    twoPhaseAlter: "two_phase yalnız oluşturmada ayarlanır.",
  },
  /** Karar 4: etiketin yanındaki sabit sürüm ipuçları (arayüz sunucu sürümünü bilmez). */
  version: { pg14: "PG 14+", pg15: "PG 15+", pg16: "PG 16+", pg17: "PG 17+" },
  refresh: {
    label: "Yayınları yenile (REFRESH PUBLICATION)",
    copyData: "Yeni tabloların verisini kopyala (copy_data)",
    note:
      "Yıkıcı: yeni tablolar eşitlenir (copy_data açıksa veri kopyalanır), yayından çıkan tabloların çoğaltması durur. Transaction dışında çalışır; hata olursa önceki ifadeler geri alınmaz.",
  },
  warnings: {
    noPublications: "En az bir yayın gerekir.",
    disableFirst: "Bu değişiklik için aboneliği devre dışı bırakın.",
    failoverNoSlot: "Slotsuz abonelikte failover ayarlanamaz.",
    refreshNeedsEnabled: "REFRESH PUBLICATION etkin abonelik ister.",
    refreshTwoPhaseCopy: "two_phase açıkken copy_data ile yenileme yapılamaz; veri kopyalamayı kapatın.",
    refreshSuggested: "Yeni yayınların tabloları REFRESH PUBLICATION ile eşitlenene dek çoğaltılmaz.",
  },
  notes: {
    disabling: "Çoğaltma durur (Yıkıcı).",
    publicationsChanged: "Yayın listesi değişir; çıkarılan yayınların tabloları artık çoğaltılmaz (Yıkıcı).",
    slotLeft: "Eski replikasyon slotu yayıncıda kalır ve WAL biriktirir; gerekmiyorsa pg_drop_replication_slot ile elle silin.",
  },
} as const;
