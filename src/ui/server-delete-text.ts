// Sunucu silme onayı metinleri (Plan 40a ana paket telafisi): yalnız tembel `ConfirmDialogView` içe aktarır, bu yüzden
// metinler o parçaya gömülür ve ana pakete girmez. Bilerek bağımlılıksızdır.
export const serverDeleteText = {
  title: "Sunucu silinsin mi?",
  message: (name: string) => `‘${name}’ kaydı ve kayıtlı parolası silinir. PostgreSQL sunucusundaki hiçbir şey etkilenmez.`,
  confirm: "Sil",
} as const;
