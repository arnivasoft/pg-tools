// Gizli değer modeli (saf; Solid içe aktarmaz — Plan 40a Karar 5–7): rol parolası, Server/User Mapping `password`
// seçeneği ve abonelik bağlantı dizgesi için tek karar noktası. Tüketiciler bu adresi içe aktarır.
// Uygulama `designer-model.ts`'in "Gizli değer" bölümündedir (paket bölme: ayrı modül yeni paylaşılan parça ve ana
// paketin `__vite__mapDeps` listesine yeni girdi demekti; ince dışa aktarma parça oluşturmaz).
export {
  SECRET_MAX_BYTES, secretChoices, secretKindOf, secretValueIssue, type SecretIssue, type SecretKind,
} from "./designer-model";
