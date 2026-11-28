//! Diyalogların düzenlediği nesne tanımları (arayüzle JSON; camelCase, tür etiketi `kind`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// i64 sözleşmesi: JS `number` 2^53'ün üstünde kesinlik kaybeder (sequence sınırları bigint aralığındadır). Bu yüzden
/// SequenceDef'in sayısal alanları JSON'da ondalık DİZGE olarak gider; girişte dizge de tamsayı da kabul edilir.
mod i64_str {
    use serde::de::{self, Visitor};
    use serde::{Deserializer, Serializer};
    use std::fmt;

    struct V;

    impl Visitor<'_> for V {
        type Value = i64;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("ondalık tamsayı dizgesi ya da tamsayı")
        }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<i64, E> {
            Ok(v)
        }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<i64, E> {
            i64::try_from(v).map_err(|_| E::custom("tamsayı i64 aralığının dışında"))
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<i64, E> {
            v.parse::<i64>().map_err(|_| E::custom("geçersiz tamsayı dizgesi"))
        }
    }

    pub fn serialize<S: Serializer>(v: &i64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&v.to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
        d.deserialize_any(V)
    }

    /// `Option<i64>`: `null` -> `None`.
    pub mod opt {
        use serde::{Deserialize, Deserializer, Serializer};

        struct Wrap(i64);

        impl<'de> Deserialize<'de> for Wrap {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                super::deserialize(d).map(Wrap)
            }
        }

        pub fn serialize<S: Serializer>(v: &Option<i64>, s: S) -> Result<S::Ok, S::Error> {
            match v {
                Some(v) => s.serialize_str(&v.to_string()),
                None => s.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
            Ok(Option::<Wrap>::deserialize(d)?.map(|w| w.0))
        }
    }
}

/// Desteklenen nesne türleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ObjectKind {
    Schema,
    Sequence,
    Extension,
    Index,
    Table,
    View,
    MaterializedView,
    Database,
    Role,
    /// Trigger fonksiyonları dahil (dönüşü `trigger` olan Function).
    Function,
    /// PG 11+.
    Procedure,
    /// Tablo kapsamlı (bölüm tablosu dahil).
    Trigger,
    /// Enum / composite / range.
    Type,
    Domain,
    /// Tablo kapsamlı satır güvenliği (RLS) politikası.
    Policy,
    /// Sunucu kapsamlı (küme düzeyi).
    Tablespace,
    /// Bölümlenmiş tablonun bölümü; `ObjectRef.oid` bölüm tablosunun (çocuk) oid'i.
    Partition,
    /// Veritabanı kapsamlı; `ObjectRef.oid` = `pg_foreign_data_wrapper.oid`.
    ForeignDataWrapper,
    /// Veritabanı kapsamlı; `ObjectRef.oid` = `pg_foreign_server.oid`.
    ForeignServer,
    /// Veritabanı kapsamlı; `ObjectRef.oid` = `pg_user_mapping.oid` (`pg_user_mappings.umid`).
    UserMapping,
    /// Veritabanı kapsamlı; `ObjectRef.oid` = foreign table'ın `pg_class.oid`'i.
    ForeignTable,
    /// Veritabanı kapsamlı; `ObjectRef.oid` = `pg_publication.oid`.
    Publication,
    /// Veritabanı kapsamlı (`pg_subscription.subdbid` = bağlı veritabanı); `ObjectRef.oid` = `pg_subscription.oid`.
    Subscription,
}

impl ObjectKind {
    /// Sunucu kapsamlı (küme düzeyi) nesne: yükleme/uygulama bakım veritabanında; `database_oid` yok sayılır.
    pub fn server_scoped(self) -> bool {
        matches!(self, ObjectKind::Database | ObjectKind::Role | ObjectKind::Tablespace)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SchemaDef {
    pub name: String,
    pub owner: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SeqType {
    Smallint,
    Integer,
    Bigint,
}

/// `OWNED BY` hedefi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ColumnRef {
    pub schema: String,
    pub table: String,
    pub column: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SequenceDef {
    pub schema: String,
    pub name: String,
    pub owner: Option<String>,
    pub data_type: SeqType,
    #[serde(with = "i64_str")]
    #[ts(type = "string")]
    pub increment: i64,
    #[serde(default, with = "i64_str::opt")]
    #[ts(type = "string | null")]
    pub min_value: Option<i64>,
    #[serde(default, with = "i64_str::opt")]
    #[ts(type = "string | null")]
    pub max_value: Option<i64>,
    #[serde(with = "i64_str")]
    #[ts(type = "string")]
    pub start: i64,
    #[serde(with = "i64_str")]
    #[ts(type = "string")]
    pub cache: i64,
    pub cycle: bool,
    pub owned_by: Option<ColumnRef>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExtensionDef {
    pub name: String,
    pub schema: Option<String>,
    pub version: Option<String>,
    pub cascade: bool,
}

/// İndeks anahtarı: sütun adı ya da serbest ifade (kullanıcı SQL'i).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum IndexKey {
    Column { name: String },
    Expression { sql: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct IndexColumn {
    pub key: IndexKey,
    pub opclass: Option<String>,
    pub collation: Option<String>,
    pub descending: bool,
    pub nulls_first: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct IndexDef {
    pub schema: String,
    pub table: String,
    pub name: String,
    pub method: String,
    pub unique: bool,
    pub columns: Vec<IndexColumn>,
    pub include: Vec<String>,
    pub where_clause: Option<String>,
    pub tablespace: Option<String>,
    #[ts(type = "number | null")]
    pub fillfactor: Option<u32>,
    pub comment: Option<String>,
    /// Yalnızca yüklemede dolar: indeks bir kısıta (PK/UNIQUE/EXCLUDE) aitse kısıt adı. Üreticiler bu indeksi değiştirmez/silmez.
    pub constraint: Option<String>,
    /// Yalnızca yüklemede dolar (`pg_index.indisvalid`): başarısız CONCURRENTLY inşası geçersiz indeks bırakır. Üreticiler
    /// bunu okumaz/yazmaz; alter farkına girmez. Yeni tanımda varsayılan `true`.
    #[serde(default = "default_true")]
    pub valid: bool,
}

fn default_true() -> bool {
    true
}

/// Tablo kalıcılığı (`UNLOGGED`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Persistence {
    Permanent,
    Unlogged,
}

/// `GENERATED { ALWAYS | BY DEFAULT } AS IDENTITY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum IdentityKind {
    Always,
    ByDefault,
}

/// Üretilmiş kolon: `GENERATED ALWAYS AS (expr) { STORED | VIRTUAL }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GeneratedDef {
    /// Serbest SQL.
    pub expr: String,
    /// `false` = VIRTUAL (PG 18+).
    pub stored: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ColumnDef {
    /// Yalnızca yüklemede dolar (`pg_attribute.attnum`): fark eşlemesinin kararlı kimliği. Yeni kolonda `None`.
    #[ts(type = "number | null")]
    pub attnum: Option<i16>,
    pub name: String,
    /// Tip ifadesi metni (ör. `numeric(10,2)`); serbest SQL değil, `type_syntax` dilbilgisiyle doğrulanır.
    pub data_type: String,
    pub not_null: bool,
    /// Serbest SQL.
    pub default: Option<String>,
    pub identity: Option<IdentityKind>,
    pub generated: Option<GeneratedDef>,
    pub collation: Option<String>,
    pub comment: Option<String>,
    /// Yalnızca alter, kalıcı değil: tip değişiminde `USING <ifade>` (serbest SQL). Yüklemede `None`.
    #[serde(default)]
    pub using: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FkAction {
    NoAction,
    Restrict,
    Cascade,
    SetNull,
    SetDefault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FkMatch {
    Simple,
    Full,
}

/// Kısıt türü (`type` etiketi; alanlar camelCase).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
#[ts(export)]
pub enum ConstraintKind {
    PrimaryKey {
        columns: Vec<String>,
        include: Vec<String>,
    },
    Unique {
        columns: Vec<String>,
        include: Vec<String>,
        nulls_not_distinct: bool,
    },
    Check {
        /// Serbest SQL.
        expr: String,
        no_inherit: bool,
    },
    ForeignKey {
        columns: Vec<String>,
        ref_schema: String,
        ref_table: String,
        ref_columns: Vec<String>,
        match_type: FkMatch,
        on_update: FkAction,
        on_delete: FkAction,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConstraintDef {
    /// Yalnızca yüklemede dolar (`pg_constraint.oid`): fark eşlemesinin kararlı kimliği. Yeni kısıtta `None`.
    #[ts(type = "number | null")]
    pub oid: Option<u32>,
    /// `None` → adı sunucu verir.
    pub name: Option<String>,
    pub kind: ConstraintKind,
    /// PK/UNIQUE/FK.
    #[serde(default)]
    pub deferrable: bool,
    #[serde(default)]
    pub initially_deferred: bool,
    /// Yalnızca ADD sırasında anlamlı (`NOT VALID`); yüklemede `convalidated`'ın tersi.
    #[serde(default)]
    pub not_valid: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PartitionStrategy {
    Range,
    List,
    Hash,
}

/// Bölümleme anahtarı: kolon adı ya da serbest ifade.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum PartitionKey {
    Column { name: String },
    Expression { sql: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PartitionByDef {
    pub strategy: PartitionStrategy,
    pub keys: Vec<PartitionKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TableDef {
    pub schema: String,
    pub name: String,
    pub owner: Option<String>,
    pub tablespace: Option<String>,
    pub persistence: Persistence,
    pub columns: Vec<ColumnDef>,
    pub constraints: Vec<ConstraintDef>,
    /// Yalnızca oluşturma (`PARTITION BY`); alter'da değiştirilemez.
    pub partition_by: Option<PartitionByDef>,
    #[ts(type = "number | null")]
    pub fillfactor: Option<u32>,
    pub comment: Option<String>,
    /// Yalnızca yüklemede dolar: `pg_get_partkeydef` (salt okunur gösterim). İstemcinin kurduğu yeni tabloda yok.
    #[serde(default)]
    pub partition_text: Option<String>,
    /// Yalnızca yüklemede dolar: tablo bir bölümdür (kolon/kısıtlar ana tablodan yönetilir).
    #[serde(default)]
    pub is_partition: bool,
    /// Yalnızca yüklemede dolar: tablo kalıtımla bir üst tabloya bağlıdır.
    #[serde(default)]
    pub inherits: bool,
    /// Satır güvenliği bayrakları (`relrowsecurity`/`relforcerowsecurity`); eksikse kapalı (geri uyum).
    #[serde(default)]
    pub row_security: RowSecurity,
    /// Yalnızca yüklemede dolar: modellenmeyen ve alter'ın dokunmadığı kısıt/özelliklerin insan okunur listesi.
    #[serde(default)]
    pub unsupported: Vec<String>,
}

/// Tablo satır güvenliği bayrakları: `ENABLE`/`FORCE ROW LEVEL SECURITY`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RowSecurity {
    pub enabled: bool,
    pub forced: bool,
}

/// `WITH [LOCAL | CASCADED] CHECK OPTION`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CheckOption {
    Local,
    Cascaded,
}

/// Görünüm/MV kolonu: yalnızca yüklemede dolar (salt okunur gösterim; üretici okumaz).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ViewColumn {
    pub name: String,
    pub data_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ViewDef {
    pub schema: String,
    pub name: String,
    pub owner: Option<String>,
    /// Serbest SQL (SELECT/VALUES/WITH … sorgusu); `(…\n)` sarmalıyla yerleşir.
    pub query: String,
    pub check_option: Option<CheckOption>,
    pub security_barrier: bool,
    /// PG 15+.
    pub security_invoker: bool,
    pub comment: Option<String>,
    /// Yalnızca alter, kalıcı değil: sorgu değişince DROP + CREATE (Karar 1). Yüklemede `false`.
    #[serde(default)]
    pub recreate: bool,
    /// Yalnızca yükleme.
    #[serde(default)]
    pub columns: Vec<ViewColumn>,
    /// Yalnızca yükleme: yeniden kurmada kaybolacak modellenmeyen ekler ("TRIGGER t", "RULE r", "DEFAULT c", "COMMENT c").
    #[serde(default)]
    pub unsupported: Vec<String>,
}

/// `REFRESH MATERIALIZED VIEW [CONCURRENTLY]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MatViewRefresh {
    Normal,
    Concurrently,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MatViewDef {
    pub schema: String,
    pub name: String,
    pub owner: Option<String>,
    /// Serbest SQL.
    pub query: String,
    pub tablespace: Option<String>,
    #[ts(type = "number | null")]
    pub fillfactor: Option<u32>,
    /// Create: WITH [NO] DATA; yükleme: `relispopulated`; alter: değişimi REFRESH üretir.
    pub with_data: bool,
    pub comment: Option<String>,
    /// Yalnızca alter, kalıcı değil (Karar 10). Yüklemede `None`.
    #[serde(default)]
    pub refresh: Option<MatViewRefresh>,
    /// Yalnızca yükleme.
    #[serde(default)]
    pub columns: Vec<ViewColumn>,
    /// Yalnızca yükleme: "INDEX ad", "WITH (k=v)" (fillfactor dışı), "COMMENT c".
    #[serde(default)]
    pub unsupported: Vec<String>,
}

/// `LOCALE_PROVIDER` (PG 15+; `builtin` PG 17+).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LocaleProvider {
    Libc,
    Icu,
    Builtin,
}

/// `ALTER DATABASE|ROLE … SET name = value` girdisi (rol/veritabanından bağımsız ayar).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConfigSetting {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DatabaseDef {
    pub name: String,
    pub owner: Option<String>,
    // --- yalnızca create (alter'da değişirse alan hatası); yükleme: template None, diğerleri Some
    pub template: Option<String>,
    pub encoding: Option<String>,
    /// PG 15+.
    pub locale_provider: Option<LocaleProvider>,
    pub lc_collate: Option<String>,
    pub lc_ctype: Option<String>,
    /// `ICU_LOCALE` (icu, PG 15+) ya da `BUILTIN_LOCALE` (builtin, PG 17+); libc'de None olmalı.
    pub provider_locale: Option<String>,
    // --- düzenlenebilir
    pub tablespace: Option<String>,
    /// -1 = sınırsız.
    #[ts(type = "number")]
    pub connection_limit: i32,
    pub is_template: bool,
    pub allow_connections: bool,
    pub settings: Vec<ConfigSetting>,
    pub comment: Option<String>,
}

/// Parola niyeti; değer asla tanımda değildir (Karar 6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PasswordChange {
    #[default]
    Keep,
    Set,
    Clear,
}

/// Elle yazılmış girdi: serde'nin "unknown variant `…`" iletisi gelen değeri yankılardı; yanlış bağlanmış bir arayüz
/// parolayı bu alana koyarsa IPC hata metnine düşerdi (inceleme G-10). İleti sabittir.
impl<'de> Deserialize<'de> for PasswordChange {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = String::deserialize(d).map_err(|_| serde::de::Error::custom(PASSWORD_INTENT_MSG))?;
        match v.as_str() {
            "keep" => Ok(PasswordChange::Keep),
            "set" => Ok(PasswordChange::Set),
            "clear" => Ok(PasswordChange::Clear),
            _ => Err(serde::de::Error::custom(PASSWORD_INTENT_MSG)),
        }
    }
}

/// Geçersiz parola niyeti iletisi (değer içermez).
pub const PASSWORD_INTENT_MSG: &str = "Geçersiz parola niyeti: keep, set ya da clear bekleniyor.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RoleMembership {
    /// Üye olunan rol (önceden tanımlı `pg_*` roller dahil).
    pub role: String,
    pub admin: bool,
    /// Yalnızca yükleme, PG 16+ (salt okunur; üretici yazmaz).
    #[serde(default)]
    pub inherit_option: Option<bool>,
    #[serde(default)]
    pub set_option: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RoleDef {
    pub name: String,
    pub login: bool,
    pub superuser: bool,
    pub createdb: bool,
    pub createrole: bool,
    pub inherit: bool,
    pub replication: bool,
    pub bypassrls: bool,
    /// -1 = sınırsız.
    #[ts(type = "number")]
    pub connection_limit: i32,
    /// `infinity` ya da ISO zaman damgası; yükleme UTC biçimi `YYYY-MM-DDTHH:MM:SS[.ffffff]Z`.
    pub valid_until: Option<String>,
    /// Yalnızca yazılır; yükleme her zaman `keep`.
    #[serde(default)]
    pub password: PasswordChange,
    pub member_of: Vec<RoleMembership>,
    pub settings: Vec<ConfigSetting>,
    pub comment: Option<String>,
    /// Yalnızca yükleme: "IN DATABASE d: k=v", "MEMBER r (birden çok grantor)", "MEMBER r (grantor g)" (PG 16+;
    /// önyükleme süper kullanıcısından başkasının verdiği üyelik, salt okunur).
    #[serde(default)]
    pub unsupported: Vec<String>,
}

/// Fonksiyon/procedure argüman modu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ArgMode {
    In,
    Out,
    Inout,
    Variadic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FunctionArg {
    pub mode: ArgMode,
    /// `None` = adsız argüman.
    pub name: Option<String>,
    /// Tip ifadesi (`type_syntax` dilbilgisi); `SETOF` ya da `TABLE` içermez.
    pub type_name: String,
    /// Serbest SQL (`DEFAULT` ifadesi).
    pub default: Option<String>,
}

/// `RETURNS TABLE (…)` kolonu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReturnColumn {
    pub name: String,
    pub type_name: String,
}

/// Fonksiyon dönüşü (`kind` etiketi; alanlar camelCase). Procedure'de `FunctionDef.returns = None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
#[ts(export)]
pub enum FunctionReturn {
    /// `RETURNS [SETOF] tip`.
    Type { type_name: String, setof: bool },
    /// `RETURNS TABLE (ad tip, …)`.
    Table { columns: Vec<ReturnColumn> },
    /// `RETURNS trigger` (trigger fonksiyonu).
    Trigger,
    /// `RETURNS void`.
    Void,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Volatility {
    Volatile,
    Stable,
    Immutable,
}

/// `PARALLEL UNSAFE | RESTRICTED | SAFE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Parallel {
    Unsafe,
    Restricted,
    Safe,
}

/// Function ve Procedure tanımı (`ObjectDef::Function` / `ObjectDef::Procedure` ayrı varyantlardır).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FunctionDef {
    pub schema: String,
    pub name: String,
    pub owner: Option<String>,
    pub comment: Option<String>,
    pub language: String,
    pub args: Vec<FunctionArg>,
    /// Procedure'de `None`.
    pub returns: Option<FunctionReturn>,
    /// Gövde: arka uçta üretilen dolar tırnağıyla sarılır; içeriği taranmaz.
    pub body: String,
    pub volatility: Volatility,
    pub strict: bool,
    pub security_definer: bool,
    pub leakproof: bool,
    pub parallel: Parallel,
    /// Sayısal metin (> 0).
    pub cost: Option<String>,
    /// Sayısal metin (> 0); yalnız set dönen fonksiyonda.
    pub rows: Option<String>,
    /// `SET name = value` listesi.
    pub settings: Vec<ConfigSetting>,
    /// Yalnızca alter, kalıcı değil: `OR REPLACE`'in yapamadığı değişiklikte DROP + CREATE (Karar 2). Yüklemede `false`.
    #[serde(default)]
    pub recreate: bool,
    /// Yükleyici: desteklenmeyen (C/internal dil, `BEGIN ATOMIC`, aggregate/pencere, eklenti, sistem) → `false` (Karar 4).
    pub editable: bool,
    /// Salt okunurluk gerekçeleri (insan okunur).
    pub unsupported: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TriggerTiming {
    Before,
    After,
    InsteadOf,
}

/// `FOR EACH ROW | STATEMENT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TriggerLevel {
    Row,
    Statement,
}

/// `pg_trigger.tgenabled`: O = origin, R = replica, A = always, D = disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TriggerEnabled {
    Origin,
    Replica,
    Always,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TriggerEvents {
    pub insert: bool,
    pub update: bool,
    /// `UPDATE OF kolonlar` (boş = tüm kolonlar).
    pub update_columns: Vec<String>,
    pub delete: bool,
    pub truncate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TriggerDef {
    pub schema: String,
    /// Bağlamdan gelir; alter'da değiştirilemez.
    pub table: String,
    pub name: String,
    pub timing: TriggerTiming,
    pub events: TriggerEvents,
    pub level: TriggerLevel,
    /// Serbest SQL (`WHEN (…)` koşulu).
    pub when: Option<String>,
    /// Trigger fonksiyonu (dönüşü `trigger`).
    pub function_schema: String,
    pub function_name: String,
    /// Sabit argümanlar (her biri `quote_literal`).
    pub args: Vec<String>,
    /// `REFERENCING OLD TABLE AS …` (yalnız AFTER).
    pub old_table: Option<String>,
    /// `REFERENCING NEW TABLE AS …` (yalnız AFTER).
    pub new_table: Option<String>,
    /// `CREATE CONSTRAINT TRIGGER`.
    pub constraint: bool,
    pub deferrable: bool,
    pub initially_deferred: bool,
    pub enabled: TriggerEnabled,
    pub comment: Option<String>,
    /// Yükleyici: iç (`tgisinternal`) ve klonlanmış (`tgparentid`, PG 13+) trigger → `false`.
    pub editable: bool,
    pub unsupported: Vec<String>,
}

/// Enum etiketi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EnumValue {
    pub label: String,
    /// Yüklü etiket (yeniden adlandırma eşlemesi); yeni değerde `None`.
    pub original: Option<String>,
}

/// Composite öznitelik.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompositeAttr {
    pub name: String,
    pub type_name: String,
    pub collation: Option<String>,
    /// Yüklü öznitelik adı (yeniden adlandırma eşlemesi); yeni öznitelikte `None`.
    pub original: Option<String>,
}

/// Tip gövdesi (`variant` etiketi; `kind` `ObjectDef`'indir).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "variant", rename_all = "snake_case", rename_all_fields = "camelCase")]
#[ts(export)]
pub enum TypeBody {
    Enum {
        values: Vec<EnumValue>,
    },
    Composite {
        attributes: Vec<CompositeAttr>,
    },
    /// Yalnızca create (Karar 8).
    Range {
        subtype: String,
        subtype_opclass: Option<String>,
        collation: Option<String>,
        canonical: Option<String>,
        subtype_diff: Option<String>,
        /// PG 14+.
        multirange_type_name: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TypeDef {
    pub schema: String,
    pub name: String,
    pub owner: Option<String>,
    pub comment: Option<String>,
    pub body: TypeBody,
    /// Yükleyici: base type, multirange, eklenti, sistem → `false`.
    pub editable: bool,
    pub unsupported: Vec<String>,
}

/// Domain `CHECK` kısıtı.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DomainCheck {
    /// `None` → adı sunucu verir.
    pub name: Option<String>,
    /// Serbest SQL.
    pub expression: String,
    /// Yalnız yeni kısıtta anlamlı (`NOT VALID`).
    pub not_valid: bool,
    /// Yükleme: `convalidated`.
    pub validated: bool,
    /// Yüklü kısıt adı (eşleme); yeni kısıtta `None`.
    pub original: Option<String>,
    /// Yalnızca alter, kalıcı değil: yüklü doğrulanmamış kısıtta `VALIDATE CONSTRAINT`.
    #[serde(default)]
    pub validate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DomainDef {
    pub schema: String,
    pub name: String,
    pub owner: Option<String>,
    pub comment: Option<String>,
    /// Yalnızca create.
    pub base_type: String,
    /// Yalnızca create.
    pub collation: Option<String>,
    /// Serbest SQL.
    pub default: Option<String>,
    pub not_null: bool,
    pub constraints: Vec<DomainCheck>,
    /// Yükleyici: eklenti, sistem → `false`.
    pub editable: bool,
    pub unsupported: Vec<String>,
}

/// Politika komutu (`FOR …`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PolicyCommand {
    All,
    Select,
    Insert,
    Update,
    Delete,
}

/// Satır güvenliği politikası (tablo kapsamlı).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PolicyDef {
    pub schema: String,
    /// Bağlamdan gelir; alter'da değişimi alan hatasıdır.
    pub table: String,
    pub name: String,
    pub command: PolicyCommand,
    /// `false` = `AS RESTRICTIVE`.
    pub permissive: bool,
    /// Boş liste = `PUBLIC`; yükleyici ada göre sıralı yazar.
    pub roles: Vec<String>,
    /// Serbest SQL.
    pub using: Option<String>,
    /// Serbest SQL.
    pub with_check: Option<String>,
    pub comment: Option<String>,
    /// Yükleyici: salt okunur gerekçesi varsa `false`.
    pub editable: bool,
    pub unsupported: Vec<String>,
    /// Yalnızca yükleme/varsayılan: tablonun güncel RLS durumu (üretici yalnız uyarı için okur).
    #[serde(default)]
    pub table_rls: Option<RowSecurity>,
}

/// Tablespace seçenekleri; her değer sayısal METİN (kanonik biçimde ifadeye yazılır).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TablespaceOptions {
    pub seq_page_cost: Option<String>,
    pub random_page_cost: Option<String>,
    pub effective_io_concurrency: Option<String>,
    /// PG 13+.
    pub maintenance_io_concurrency: Option<String>,
}

/// Tablespace (sunucu kapsamlı).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TablespaceDef {
    pub name: String,
    pub owner: Option<String>,
    /// Yalnızca create; alter'da değişimi alan hatasıdır.
    pub location: String,
    pub options: TablespaceOptions,
    pub comment: Option<String>,
    /// Yükleyici: sistem tablespace'i → `false`.
    pub editable: bool,
    pub unsupported: Vec<String>,
}

/// Arayüz ile arka uç arasındaki nesne tanımı (`kind` etiketi nesne türüdür).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum ObjectDef {
    Schema(SchemaDef),
    Sequence(SequenceDef),
    Extension(ExtensionDef),
    Index(IndexDef),
    Table(TableDef),
    View(ViewDef),
    MaterializedView(MatViewDef),
    Database(DatabaseDef),
    Role(RoleDef),
    Function(FunctionDef),
    Procedure(FunctionDef),
    Trigger(TriggerDef),
    Type(TypeDef),
    Domain(DomainDef),
    Policy(PolicyDef),
    Tablespace(TablespaceDef),
    Partition(PartitionDef),
    ForeignDataWrapper(ForeignDataWrapperDef),
    ForeignServer(ForeignServerDef),
    UserMapping(UserMappingDef),
    ForeignTable(ForeignTableDef),
    Publication(PublicationDef),
    Subscription(SubscriptionDef),
}

impl ObjectDef {
    pub fn kind(&self) -> ObjectKind {
        match self {
            ObjectDef::Schema(_) => ObjectKind::Schema,
            ObjectDef::Sequence(_) => ObjectKind::Sequence,
            ObjectDef::Extension(_) => ObjectKind::Extension,
            ObjectDef::Index(_) => ObjectKind::Index,
            ObjectDef::Table(_) => ObjectKind::Table,
            ObjectDef::View(_) => ObjectKind::View,
            ObjectDef::MaterializedView(_) => ObjectKind::MaterializedView,
            ObjectDef::Database(_) => ObjectKind::Database,
            ObjectDef::Role(_) => ObjectKind::Role,
            ObjectDef::Function(_) => ObjectKind::Function,
            ObjectDef::Procedure(_) => ObjectKind::Procedure,
            ObjectDef::Trigger(_) => ObjectKind::Trigger,
            ObjectDef::Type(_) => ObjectKind::Type,
            ObjectDef::Domain(_) => ObjectKind::Domain,
            ObjectDef::Policy(_) => ObjectKind::Policy,
            ObjectDef::Tablespace(_) => ObjectKind::Tablespace,
            ObjectDef::Partition(_) => ObjectKind::Partition,
            ObjectDef::ForeignDataWrapper(_) => ObjectKind::ForeignDataWrapper,
            ObjectDef::ForeignServer(_) => ObjectKind::ForeignServer,
            ObjectDef::UserMapping(_) => ObjectKind::UserMapping,
            ObjectDef::ForeignTable(_) => ObjectKind::ForeignTable,
            ObjectDef::Publication(_) => ObjectKind::Publication,
            ObjectDef::Subscription(_) => ObjectKind::Subscription,
        }
    }

    /// Nesnenin kendi adı (şema/tablo niteleyicisi olmadan). User mapping'in adı yoktur: rol adı ya da `PUBLIC`.
    pub fn name(&self) -> &str {
        match self {
            ObjectDef::Schema(d) => &d.name,
            ObjectDef::Sequence(d) => &d.name,
            ObjectDef::Extension(d) => &d.name,
            ObjectDef::Index(d) => &d.name,
            ObjectDef::Table(d) => &d.name,
            ObjectDef::View(d) => &d.name,
            ObjectDef::MaterializedView(d) => &d.name,
            ObjectDef::Database(d) => &d.name,
            ObjectDef::Role(d) => &d.name,
            ObjectDef::Function(d) | ObjectDef::Procedure(d) => &d.name,
            ObjectDef::Trigger(d) => &d.name,
            ObjectDef::Type(d) => &d.name,
            ObjectDef::Domain(d) => &d.name,
            ObjectDef::Policy(d) => &d.name,
            ObjectDef::Tablespace(d) => &d.name,
            ObjectDef::Partition(d) => &d.name,
            ObjectDef::ForeignDataWrapper(d) => &d.name,
            ObjectDef::ForeignServer(d) => &d.name,
            ObjectDef::UserMapping(d) => d.role.as_deref().unwrap_or("PUBLIC"),
            ObjectDef::ForeignTable(d) => &d.name,
            ObjectDef::Publication(d) => &d.name,
            ObjectDef::Subscription(d) => &d.name,
        }
    }
}

/// Bölüm oluşturma modu: yeni tablo (`PARTITION OF`) ya da var olan tabloyu bağlama (`ATTACH PARTITION`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PartitionMode {
    Create,
    Attach,
}

/// Range sınırının bir kolon değeri: serbest SQL ya da `MINVALUE`/`MAXVALUE`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum BoundValue {
    Value { sql: String },
    Minvalue,
    Maxvalue,
}

/// Bölüm sınırı (`pg_get_expr(relpartbound)` karşılığı).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum PartitionBound {
    Range { from: Vec<BoundValue>, to: Vec<BoundValue> },
    /// Öğeler serbest SQL (sabit ifade; `NULL` serbest).
    List { values: Vec<String> },
    Hash {
        #[ts(type = "number")]
        modulus: u32,
        #[ts(type = "number")]
        remainder: u32,
    },
    Default,
}

/// Bölüm (veritabanı kapsamlı; `ObjectRef.oid` = çocuk tablonun oid'i). `strategy`/`key_count`/`detach_pending` üst
/// tablodan gelir ve salt okunurdur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PartitionDef {
    pub parent_schema: String,
    pub parent_table: String,
    pub strategy: PartitionStrategy,
    #[ts(type = "number")]
    pub key_count: u32,
    /// Yalnızca oluşturmada anlamlı; yükleyici `create` yazar.
    pub mode: PartitionMode,
    /// `create`: yeni tablo; `attach`: var olan tablo.
    pub schema: String,
    pub name: String,
    pub bound: PartitionBound,
    /// Yalnızca oluşturma + `create` modu (alt bölümleme).
    pub partition_by: Option<PartitionByDef>,
    pub tablespace: Option<String>,
    pub owner: Option<String>,
    pub comment: Option<String>,
    /// PG 14+ `pg_inherits.inhdetachpending` (yarım kalmış ayırma); salt okunur.
    #[serde(default)]
    pub detach_pending: bool,
    pub editable: bool,
    pub unsupported: Vec<String>,
}

/// Genel seçenek (`OPTIONS (ad 'değer', …)`); FDW, server, user mapping, foreign table ve foreign kolonlarda ortak.
/// Fark ada göre hesaplanır; `original` yalnız arayüz satır kimliğidir (yükleyici `Some(ad)`, yeni satır `None`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GenericOption {
    pub name: String,
    pub value: String,
    pub original: Option<String>,
}

/// Fonksiyon başvurusu (FDW `HANDLER`/`VALIDATOR`): ad ve şema ayrı; birleşik metin ayrıştırılmaz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProcRef {
    pub schema: String,
    pub name: String,
}

/// Foreign data wrapper (veritabanı kapsamlı). Eklentiye ait FDW (ör. `postgres_fdw`) salt okunurdur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ForeignDataWrapperDef {
    pub name: String,
    pub owner: Option<String>,
    /// `None` → `HANDLER` yan tümcesi yok.
    pub handler: Option<ProcRef>,
    /// `None` → `VALIDATOR` yan tümcesi yok.
    pub validator: Option<ProcRef>,
    pub options: Vec<GenericOption>,
    pub comment: Option<String>,
    pub editable: bool,
    pub unsupported: Vec<String>,
}

/// Foreign server; bir FDW altında oluşturulur (`CreateContext.parentOid` = FDW oid'i).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ForeignServerDef {
    pub name: String,
    /// Bağlamdan gelir; alter'da değişimi alan hatasıdır.
    pub fdw: String,
    /// Yalnızca create (`TYPE`); alter'da değişimi alan hatasıdır.
    pub server_type: Option<String>,
    pub version: Option<String>,
    pub owner: Option<String>,
    /// `password` dışındaki seçenekler (gizli anahtarlar genel listede yazılamaz).
    pub options: Vec<GenericOption>,
    /// Gizli `password` seçeneğinin niyeti; değer asla tanımda değildir. Yükleme her zaman `keep`.
    #[serde(default)]
    pub password: PasswordChange,
    /// Salt okunur (yalnız yükleyici doldurur): `password` seçeneği tanımlı mı.
    #[serde(default)]
    pub password_set: bool,
    pub comment: Option<String>,
    pub editable: bool,
    pub unsupported: Vec<String>,
}

/// User mapping; bir server altında oluşturulur (`CreateContext.parentOid` = server oid'i). Ad, sahip ve yorum yoktur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UserMappingDef {
    /// Bağlamdan gelir; alter'da değişimi alan hatasıdır.
    pub server: String,
    /// `None` = `PUBLIC`; alter'da değişimi alan hatasıdır.
    pub role: Option<String>,
    pub options: Vec<GenericOption>,
    /// Gizli `password` seçeneğinin niyeti; değer asla tanımda değildir. Yükleme her zaman `keep`.
    #[serde(default)]
    pub password: PasswordChange,
    /// Salt okunur (yalnız yükleyici doldurur): `password` seçeneği tanımlı mı.
    #[serde(default)]
    pub password_set: bool,
    pub editable: bool,
    pub unsupported: Vec<String>,
}

/// Foreign table kolonu. `original` = yüklü kolon adı (yeni kolonda `None`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ForeignColumnDef {
    /// Salt okunur; yalnızca yüklemede dolar (`pg_attribute.attnum`), yeni kolonda `None`. Ağaçtaki kolon düğümünün
    /// odağı (`DdlFocus::Column { id: attnum }`) bununla eşlenir (Plan 40). Üretici yok sayar; fark ölçütüne girmez.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub attnum: Option<i16>,
    pub name: String,
    pub type_name: String,
    pub not_null: bool,
    /// Serbest SQL ifadesi.
    pub default: Option<String>,
    pub collation: Option<String>,
    pub options: Vec<GenericOption>,
    pub original: Option<String>,
}

/// Foreign table (şema kapsamlı; `ObjectRef.oid` = `pg_class.oid`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ForeignTableDef {
    pub schema: String,
    pub name: String,
    pub owner: Option<String>,
    /// Alter'da değişimi alan hatasıdır.
    pub server: String,
    pub columns: Vec<ForeignColumnDef>,
    pub options: Vec<GenericOption>,
    pub comment: Option<String>,
    pub editable: bool,
    pub unsupported: Vec<String>,
}

/// Yayındaki tablo öğesi (`TABLE ONLY <şema.ad>[ (kolonlar)][ WHERE (süzgeç)]`). Kolon listesi ve süzgeç PG 15+.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PublicationTable {
    pub schema: String,
    pub name: String,
    /// `None` = tüm kolonlar; karşılaştırmada küme (yükleyici `attnum` sırası).
    pub columns: Option<Vec<String>>,
    /// Satır süzgeci (serbest SQL; yükleyici `pg_get_expr(prqual, prrelid)`). TS'de `where`.
    #[serde(rename = "where")]
    pub row_filter: Option<String>,
}

/// Yayınlanan işlemler (`publish = '…'`); `truncate` PG 11+.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PublishOps {
    pub insert: bool,
    pub update: bool,
    pub delete: bool,
    pub truncate: bool,
}

/// `publish_generated_columns` (PG 18+): `none` (varsayılan) ya da `stored`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PublishGeneratedColumns {
    #[serde(rename = "none")]
    Excluded,
    Stored,
}

/// Publication (veritabanı kapsamlı; `ObjectRef.oid` = `pg_publication.oid`). Tablolar `(schema, name)` anahtarlı,
/// şemalar ada göre küme olarak karşılaştırılır.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PublicationDef {
    pub name: String,
    pub owner: Option<String>,
    /// `FOR ALL TABLES`; oluşturulduktan sonra değiştirilemez.
    pub all_tables: bool,
    pub tables: Vec<PublicationTable>,
    /// `TABLES IN SCHEMA` (PG 15+).
    pub schemas: Vec<String>,
    pub publish: PublishOps,
    /// `publish_via_partition_root` (PG 13+).
    pub via_partition_root: bool,
    /// PG 18+; altında `None`. PG 18+'da `None` ≡ `Some(Excluded)`.
    pub publish_generated_columns: Option<PublishGeneratedColumns>,
    pub comment: Option<String>,
    pub editable: bool,
    pub unsupported: Vec<String>,
}

/// Abonelik `synchronous_commit` değeri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SubSyncCommit {
    Off,
    Local,
    RemoteWrite,
    RemoteApply,
    On,
}

/// Abonelik `streaming` değeri (PG 14+; `parallel` PG 16+).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SubStreaming {
    Off,
    On,
    Parallel,
}

/// Abonelik `origin` değeri (PG 16+): `any` ya da `none` (yalnız yerel kökenli değişiklikler).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SubOrigin {
    Any,
    #[serde(rename = "none")]
    LocalOnly,
}

/// Düzenlemede `ALTER SUBSCRIPTION … REFRESH PUBLICATION` niyeti (yükleyici `None` yazar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RefreshPublication {
    pub copy_data: bool,
}

/// Subscription (veritabanı kapsamlı; `ObjectRef.oid` = `pg_subscription.oid`). Bağlantı dizgesinin tamamı gizlidir:
/// tanımda yalnız niyet (`connection`) ve salt okunur maske durumu bulunur; değer `ApplyOptions.password` ile gelir.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SubscriptionDef {
    pub name: String,
    pub owner: Option<String>,
    /// Bağlantı dizgesi niyeti; değer asla tanımda değildir. Yükleme her zaman `keep`.
    #[serde(default)]
    pub connection: PasswordChange,
    /// Salt okunur (yalnız yükleyici doldurur): maskelenmiş bağlantı dizgesi; `None` = okunamadı.
    #[serde(default)]
    pub connection_masked: Option<String>,
    /// Salt okunur (yalnız yükleyici doldurur): dizgede parola var mı; `None` = bilinmiyor.
    #[serde(default)]
    pub password_set: Option<bool>,
    /// Karşılaştırmada küme (yükleyici dizi sırası).
    pub publications: Vec<String>,
    pub enabled: bool,
    /// `None` = abonelik adı (create) ya da slot yok (`no_slot`); yükleyici gerçek adı yazar.
    pub slot_name: Option<String>,
    /// `slot_name = NONE`.
    pub no_slot: bool,
    /// Yalnız create (katalogda saklanmaz; yükleyici `true` yazar, alter yok sayar).
    pub create_slot: bool,
    /// Yalnız create (bkz. `create_slot`).
    pub copy_data: bool,
    /// Yalnız create (bkz. `create_slot`).
    pub connect: bool,
    pub synchronous_commit: SubSyncCommit,
    /// PG 14+.
    pub binary: bool,
    /// PG 14+ (`parallel` PG 16+; PG 18 varsayılanı `parallel`).
    pub streaming: SubStreaming,
    /// PG 15+; yalnız create.
    pub two_phase: bool,
    /// PG 15+.
    pub disable_on_error: bool,
    /// PG 16+.
    pub origin: SubOrigin,
    /// PG 16+.
    pub password_required: bool,
    /// PG 16+.
    pub run_as_owner: bool,
    /// PG 17+.
    pub failover: bool,
    pub comment: Option<String>,
    pub editable: bool,
    pub unsupported: Vec<String>,
    /// Eylem niyeti (yalnız düzenleme); `None` iken JSON'a yazılmaz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub refresh_publication: Option<RefreshPublication>,
}

/// Alan düzeyi doğrulama hatası; `path` arayüzdeki alanı gösterir (ör. `columns[1].key`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FieldError {
    pub path: String,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn seq() -> SequenceDef {
        SequenceDef {
            schema: "public".into(),
            name: "s".into(),
            owner: None,
            data_type: SeqType::Bigint,
            increment: 1,
            min_value: None,
            max_value: Some(100),
            start: 1,
            cache: 1,
            cycle: false,
            owned_by: Some(ColumnRef { schema: "public".into(), table: "t".into(), column: "id".into() }),
            comment: None,
        }
    }

    #[test]
    fn object_def_is_tagged_with_kind_and_camel_case() {
        let v = serde_json::to_value(ObjectDef::Sequence(seq())).unwrap();
        assert_eq!(v["kind"], "sequence");
        assert_eq!(v["dataType"], "bigint");
        assert_eq!(v["maxValue"], "100");
        assert_eq!(v["increment"], "1");
        assert!(v["minValue"].is_null());
        assert_eq!(v["ownedBy"]["column"], "id");
        let back: ObjectDef = serde_json::from_value(v).unwrap();
        assert_eq!(back, ObjectDef::Sequence(seq()));
    }

    #[test]
    fn sequence_numbers_are_strings_and_accept_integers() {
        let mut s = seq();
        s.min_value = Some(i64::MIN);
        s.max_value = Some(i64::MAX);
        s.start = 9_007_199_254_740_993; // 2^53 + 1: JS number'a sığmaz
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!((v["minValue"].clone(), v["maxValue"].clone(), v["start"].clone()), (json!("-9223372036854775808"), json!("9223372036854775807"), json!("9007199254740993")));
        assert_eq!(serde_json::from_value::<SequenceDef>(v).unwrap(), s);
        // Giriş: tamsayı ve dizge birlikte; eksik/`null` seçenekler `None`.
        let mut v = serde_json::to_value(seq()).unwrap();
        v["increment"] = json!(5);
        v["start"] = json!("7");
        v["minValue"] = json!(null);
        v.as_object_mut().unwrap().remove("maxValue");
        let d: SequenceDef = serde_json::from_value(v.clone()).unwrap();
        assert_eq!((d.increment, d.start, d.min_value, d.max_value), (5, 7, None, None));
        for bad in [json!("abc"), json!(1.5), json!(true), json!("9223372036854775808"), json!(18446744073709551615u64)] {
            v["increment"] = bad.clone();
            assert!(serde_json::from_value::<SequenceDef>(v.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn index_key_round_trips_tagged() {
        let cols = vec![
            IndexColumn { key: IndexKey::Column { name: "a".into() }, opclass: None, collation: None, descending: false, nulls_first: None },
            IndexColumn {
                key: IndexKey::Expression { sql: "lower(b)".into() },
                opclass: Some("text_pattern_ops".into()),
                collation: None,
                descending: true,
                nulls_first: Some(true),
            },
        ];
        let v = serde_json::to_value(&cols).unwrap();
        assert_eq!(v[0]["key"], json!({"kind": "column", "name": "a"}));
        assert_eq!(v[1]["key"], json!({"kind": "expression", "sql": "lower(b)"}));
        assert_eq!(v[1]["nullsFirst"], true);
        let back: Vec<IndexColumn> = serde_json::from_value(v).unwrap();
        assert_eq!(back, cols);
    }

    #[test]
    fn index_def_round_trips_and_exposes_helpers() {
        let d = ObjectDef::Index(IndexDef {
            schema: "public".into(),
            table: "t".into(),
            name: "t_a_idx".into(),
            method: "btree".into(),
            unique: true,
            columns: vec![],
            include: vec!["c".into()],
            where_clause: Some("a > 0".into()),
            tablespace: None,
            fillfactor: Some(70),
            comment: None,
            constraint: None,
            valid: true,
        });
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(v["kind"], "index");
        assert_eq!(v["whereClause"], "a > 0");
        assert_eq!(serde_json::from_value::<ObjectDef>(v).unwrap(), d);
        assert_eq!((d.kind(), d.name()), (ObjectKind::Index, "t_a_idx"));
    }

    #[test]
    fn kind_and_name_for_every_variant() {
        let s = ObjectDef::Schema(SchemaDef { name: "x".into(), owner: None, comment: None });
        assert_eq!((s.kind(), s.name()), (ObjectKind::Schema, "x"));
        let e = ObjectDef::Extension(ExtensionDef { name: "hstore".into(), schema: None, version: None, cascade: false });
        assert_eq!((e.kind(), e.name()), (ObjectKind::Extension, "hstore"));
        assert_eq!(ObjectDef::Sequence(seq()).kind(), ObjectKind::Sequence);
        assert_eq!(serde_json::to_value(ObjectKind::Extension).unwrap(), "extension");
    }

    #[test]
    fn unknown_kind_is_rejected() {
        assert!(serde_json::from_value::<ObjectDef>(json!({"kind": "view", "name": "x"})).is_err());
        // Tanınan tür ama zorunlu alanları eksik.
        assert!(serde_json::from_value::<ObjectDef>(json!({"kind": "table", "name": "x"})).is_err());
    }

    fn table_json() -> serde_json::Value {
        json!({
            "kind": "table", "schema": "public", "name": "t", "owner": null, "tablespace": null, "persistence": "unlogged",
            "columns": [
                {"attnum": 1, "name": "id", "dataType": "bigint", "notNull": true, "default": null, "identity": "by_default",
                 "generated": null, "collation": null, "comment": null, "using": null},
                {"attnum": null, "name": "full", "dataType": "text", "notNull": false, "default": null, "identity": null,
                 "generated": {"expr": "a || b", "stored": true}, "collation": "C", "comment": "c", "using": "x::text"}
            ],
            "constraints": [
                {"oid": 16400, "name": "t_pkey", "kind": {"type": "primary_key", "columns": ["id"], "include": []},
                 "deferrable": false, "initiallyDeferred": false, "notValid": false},
                {"oid": null, "name": null, "kind": {"type": "unique", "columns": ["a"], "include": ["b"], "nullsNotDistinct": true},
                 "deferrable": true, "initiallyDeferred": true, "notValid": false},
                {"oid": null, "name": "ck", "kind": {"type": "check", "expr": "a > 0", "noInherit": true},
                 "deferrable": false, "initiallyDeferred": false, "notValid": true},
                {"oid": null, "name": "fk", "kind": {"type": "foreign_key", "columns": ["r"], "refSchema": "public", "refTable": "u",
                 "refColumns": ["id"], "matchType": "full", "onUpdate": "no_action", "onDelete": "set_null"},
                 "deferrable": false, "initiallyDeferred": false, "notValid": false}
            ],
            "partitionBy": {"strategy": "range", "keys": [{"kind": "column", "name": "id"}, {"kind": "expression", "sql": "lower(x)"}]},
            "fillfactor": 70, "comment": null,
            "partitionText": "RANGE (id)", "isPartition": false, "inherits": true,
            "rowSecurity": {"enabled": true, "forced": false}, "unsupported": ["EXCLUDE ex"]
        })
    }

    #[test]
    fn table_row_security_defaults_off_when_missing() {
        let mut v = table_json();
        v.as_object_mut().unwrap().remove("rowSecurity");
        let ObjectDef::Table(t) = serde_json::from_value(v).unwrap() else { panic!() };
        assert_eq!(t.row_security, RowSecurity { enabled: false, forced: false });
        assert_eq!(RowSecurity::default(), t.row_security);
    }

    #[test]
    fn policy_and_tablespace_round_trip_camel_case() {
        let policy = json!({
            "kind": "policy", "schema": "public", "table": "t", "name": "p", "command": "update", "permissive": false,
            "roles": ["a", "b"], "using": "x > 0", "withCheck": "x < 9", "comment": "c", "editable": true,
            "unsupported": [], "tableRls": {"enabled": true, "forced": true}
        });
        let ObjectDef::Policy(p) = serde_json::from_value(policy.clone()).unwrap() else { panic!() };
        assert_eq!((p.command, p.permissive, p.with_check.as_deref()), (PolicyCommand::Update, false, Some("x < 9")));
        assert_eq!(p.table_rls, Some(RowSecurity { enabled: true, forced: true }));
        let d = ObjectDef::Policy(p);
        assert_eq!((d.kind(), d.name()), (ObjectKind::Policy, "p"));
        assert_eq!(serde_json::to_value(&d).unwrap(), policy);
        // `tableRls` eksikse `None`.
        let mut no_rls = policy.clone();
        no_rls.as_object_mut().unwrap().remove("tableRls");
        let ObjectDef::Policy(p) = serde_json::from_value(no_rls).unwrap() else { panic!() };
        assert_eq!(p.table_rls, None);
        for (c, j) in [
            (PolicyCommand::All, "all"),
            (PolicyCommand::Select, "select"),
            (PolicyCommand::Insert, "insert"),
            (PolicyCommand::Update, "update"),
            (PolicyCommand::Delete, "delete"),
        ] {
            assert_eq!(serde_json::to_value(c).unwrap(), j);
        }
        let ts = json!({
            "kind": "tablespace", "name": "ts", "owner": null, "location": "/data/ts",
            "options": {"seqPageCost": "1.5", "randomPageCost": null, "effectiveIoConcurrency": "2", "maintenanceIoConcurrency": null},
            "comment": null, "editable": true, "unsupported": []
        });
        let d: ObjectDef = serde_json::from_value(ts.clone()).unwrap();
        assert_eq!((d.kind(), d.name()), (ObjectKind::Tablespace, "ts"));
        assert_eq!(serde_json::to_value(&d).unwrap(), ts);
        assert_eq!(TablespaceOptions::default().seq_page_cost, None);
        assert_eq!(serde_json::to_value(ObjectKind::Policy).unwrap(), "policy");
        assert_eq!(serde_json::to_value(ObjectKind::Tablespace).unwrap(), "tablespace");
    }

    fn partition_json() -> serde_json::Value {
        json!({
            "kind": "partition", "parentSchema": "public", "parentTable": "m", "strategy": "range", "keyCount": 2,
            "mode": "create", "schema": "public", "name": "m_1",
            "bound": {"kind": "range", "from": [{"kind": "value", "sql": "1"}, {"kind": "minvalue"}],
                      "to": [{"kind": "value", "sql": "10"}, {"kind": "maxvalue"}]},
            "partitionBy": null, "tablespace": null, "owner": null, "comment": null,
            "detachPending": false, "editable": true, "unsupported": []
        })
    }

    #[test]
    fn partition_def_round_trips_camel_case() {
        let v = partition_json();
        let d: ObjectDef = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(serde_json::to_value(&d).unwrap(), v);
        let ObjectDef::Partition(p) = &d else { panic!() };
        assert_eq!((d.kind(), d.name()), (ObjectKind::Partition, "m_1"));
        assert_eq!((p.key_count, p.mode, p.strategy), (2, PartitionMode::Create, PartitionStrategy::Range));
        assert_eq!(serde_json::to_value(ObjectKind::Partition).unwrap(), "partition");
        assert_eq!(serde_json::to_value(PartitionMode::Attach).unwrap(), "attach");
        // `detachPending` eksikse `false`.
        let mut v = partition_json();
        v.as_object_mut().unwrap().remove("detachPending");
        let ObjectDef::Partition(p) = serde_json::from_value(v).unwrap() else { panic!() };
        assert!(!p.detach_pending);
        // `editable`/`unsupported` varsayılansızdır (R5).
        for k in ["editable", "unsupported"] {
            let mut v = partition_json();
            v.as_object_mut().unwrap().remove(k);
            assert!(serde_json::from_value::<ObjectDef>(v).is_err(), "{k}");
        }
    }

    #[test]
    fn partition_bound_variants_json() {
        let cases = [
            json!({"kind": "range", "from": [{"kind": "value", "sql": "1"}, {"kind": "minvalue"}], "to": [{"kind": "value", "sql": "2"}, {"kind": "maxvalue"}]}),
            json!({"kind": "list", "values": ["'a'", "NULL"]}),
            json!({"kind": "hash", "modulus": 4, "remainder": 1}),
            json!({"kind": "default"}),
        ];
        for v in cases {
            let b: PartitionBound = serde_json::from_value(v.clone()).unwrap();
            assert_eq!(serde_json::to_value(&b).unwrap(), v);
        }
        let b: PartitionBound = serde_json::from_value(json!({"kind": "hash", "modulus": 4, "remainder": 1})).unwrap();
        assert_eq!(b, PartitionBound::Hash { modulus: 4, remainder: 1 });
    }

    #[test]
    fn table_def_round_trips_tagged_camel_case() {
        let v = table_json();
        let d: ObjectDef = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(serde_json::to_value(&d).unwrap(), v);
        let ObjectDef::Table(t) = &d else { panic!() };
        assert_eq!((d.kind(), d.name()), (ObjectKind::Table, "t"));
        assert_eq!(t.persistence, Persistence::Unlogged);
        assert_eq!(t.columns[0].identity, Some(IdentityKind::ByDefault));
        assert_eq!((t.columns[0].attnum, t.columns[1].attnum), (Some(1), None));
        assert_eq!(t.columns[1].generated, Some(GeneratedDef { expr: "a || b".into(), stored: true }));
        assert!(matches!(
            &t.constraints[3].kind,
            ConstraintKind::ForeignKey { match_type: FkMatch::Full, on_update: FkAction::NoAction, on_delete: FkAction::SetNull, .. }
        ));
        assert!(matches!(&t.constraints[1].kind, ConstraintKind::Unique { nulls_not_distinct: true, .. }));
        assert_eq!(t.partition_by.as_ref().unwrap().strategy, PartitionStrategy::Range);
        assert_eq!(serde_json::to_value(ObjectKind::Table).unwrap(), "table");
        for (a, j) in [
            (FkAction::Restrict, "restrict"),
            (FkAction::Cascade, "cascade"),
            (FkAction::SetDefault, "set_default"),
        ] {
            assert_eq!(serde_json::to_value(a).unwrap(), j);
        }
        assert_eq!(serde_json::to_value(IdentityKind::Always).unwrap(), "always");
        assert_eq!(serde_json::to_value(PartitionStrategy::Hash).unwrap(), "hash");
        assert_eq!(serde_json::to_value(FkMatch::Simple).unwrap(), "simple");
        assert_eq!(serde_json::to_value(Persistence::Permanent).unwrap(), "permanent");
    }

    #[test]
    fn table_load_only_fields_default_when_absent() {
        // İstemcinin kurduğu yeni tablo: yükleme alanları, `using` ve kısıt bayrakları yok.
        let mut v = table_json();
        let o = v.as_object_mut().unwrap();
        for k in ["partitionText", "isPartition", "inherits", "unsupported"] {
            o.remove(k);
        }
        for c in v["columns"].as_array_mut().unwrap() {
            for k in ["using", "attnum"] {
                c.as_object_mut().unwrap().remove(k);
            }
        }
        for c in v["constraints"].as_array_mut().unwrap() {
            for k in ["deferrable", "initiallyDeferred", "notValid", "oid"] {
                c.as_object_mut().unwrap().remove(k);
            }
        }
        let ObjectDef::Table(t) = serde_json::from_value::<ObjectDef>(v).unwrap() else { panic!() };
        assert_eq!((t.partition_text, t.is_partition, t.inherits, t.unsupported.len()), (None, false, false, 0));
        assert!(t.columns.iter().all(|c| c.using.is_none() && c.attnum.is_none()));
        assert!(t.constraints.iter().all(|c| !c.deferrable && !c.initially_deferred && !c.not_valid && c.oid.is_none()));
    }

    #[test]
    fn table_rejects_invalid_enums_and_tags() {
        let bad = |path: &[&str], val: serde_json::Value| {
            let mut v = table_json();
            let mut cur = &mut v;
            for p in &path[..path.len() - 1] {
                cur = match p.parse::<usize>() {
                    Ok(i) => &mut cur[i],
                    Err(_) => &mut cur[*p],
                };
            }
            cur[path[path.len() - 1]] = val;
            assert!(serde_json::from_value::<ObjectDef>(v).is_err(), "{path:?}");
        };
        bad(&["persistence"], json!("temporary"));
        bad(&["persistence"], json!("Unlogged"));
        bad(&["columns", "0", "identity"], json!("byDefault"));
        bad(&["columns", "0", "attnum"], json!(40000));
        bad(&["columns", "0", "attnum"], json!("1"));
        bad(&["constraints", "0", "kind", "type"], json!("exclude"));
        bad(&["constraints", "0", "kind", "type"], json!("primaryKey"));
        bad(&["constraints", "0", "oid"], json!(-1));
        bad(&["constraints", "3", "kind", "onDelete"], json!("setNull"));
        bad(&["constraints", "3", "kind", "matchType"], json!("partial"));
        bad(&["partitionBy", "strategy"], json!("RANGE"));
        bad(&["partitionBy", "keys", "0", "kind"], json!("columns"));
        bad(&["fillfactor"], json!(-5));
        // Kısıt alanları camelCase olmalı: snake_case alan adı zorunlu alanı eksik bırakır.
        let mut v = table_json();
        let k = v["constraints"][1]["kind"].as_object_mut().unwrap();
        let x = k.remove("nullsNotDistinct").unwrap();
        k.insert("nulls_not_distinct".into(), x);
        assert!(serde_json::from_value::<ObjectDef>(v).is_err());
    }

    fn view_json() -> serde_json::Value {
        json!({
            "kind": "view", "schema": "public", "name": "v", "owner": "o", "query": "SELECT 1 AS a",
            "checkOption": "cascaded", "securityBarrier": true, "securityInvoker": false, "comment": "c",
            "recreate": true, "columns": [{"name": "a", "dataType": "integer"}], "unsupported": ["RULE r"]
        })
    }

    fn matview_json() -> serde_json::Value {
        json!({
            "kind": "materialized_view", "schema": "s", "name": "mv", "owner": null, "query": "SELECT 1",
            "tablespace": "pg_default", "fillfactor": 80, "withData": false, "comment": null,
            "refresh": "concurrently", "columns": [{"name": "x", "dataType": "text"}], "unsupported": ["INDEX i"]
        })
    }

    fn database_json() -> serde_json::Value {
        json!({
            "kind": "database", "name": "d", "owner": "o", "template": "template0", "encoding": "UTF8",
            "localeProvider": "icu", "lcCollate": "C", "lcCtype": "C", "providerLocale": "und",
            "tablespace": "pg_default", "connectionLimit": -1, "isTemplate": false, "allowConnections": true,
            "settings": [{"name": "work_mem", "value": "8MB"}], "comment": null
        })
    }

    fn role_json() -> serde_json::Value {
        json!({
            "kind": "role", "name": "r", "login": true, "superuser": false, "createdb": true, "createrole": false,
            "inherit": true, "replication": false, "bypassrls": false, "connectionLimit": -1,
            "validUntil": "infinity", "password": "set",
            "memberOf": [{"role": "pg_read_all_data", "admin": true, "inheritOption": true, "setOption": false}],
            "settings": [{"name": "search_path", "value": "a, b"}], "comment": "c", "unsupported": ["IN DATABASE d: k=v"]
        })
    }

    #[test]
    fn new_kinds_round_trip_tagged_camel_case() {
        for (v, kind, name) in [
            (view_json(), ObjectKind::View, "v"),
            (matview_json(), ObjectKind::MaterializedView, "mv"),
            (database_json(), ObjectKind::Database, "d"),
            (role_json(), ObjectKind::Role, "r"),
        ] {
            let d: ObjectDef = serde_json::from_value(v.clone()).unwrap();
            assert_eq!(serde_json::to_value(&d).unwrap(), v);
            assert_eq!((d.kind(), d.name()), (kind, name));
        }
        let ObjectDef::View(v) = serde_json::from_value(view_json()).unwrap() else { panic!() };
        assert_eq!((v.check_option, v.recreate), (Some(CheckOption::Cascaded), true));
        let ObjectDef::MaterializedView(m) = serde_json::from_value(matview_json()).unwrap() else { panic!() };
        assert_eq!((m.refresh, m.fillfactor, m.with_data), (Some(MatViewRefresh::Concurrently), Some(80), false));
        let ObjectDef::Database(d) = serde_json::from_value(database_json()).unwrap() else { panic!() };
        assert_eq!((d.locale_provider, d.connection_limit), (Some(LocaleProvider::Icu), -1));
        let ObjectDef::Role(r) = serde_json::from_value(role_json()).unwrap() else { panic!() };
        assert_eq!((r.password, r.connection_limit, r.member_of[0].set_option), (PasswordChange::Set, -1, Some(false)));
        for (k, j) in [
            (ObjectKind::View, "view"),
            (ObjectKind::MaterializedView, "materialized_view"),
            (ObjectKind::Database, "database"),
            (ObjectKind::Role, "role"),
        ] {
            assert_eq!(serde_json::to_value(k).unwrap(), j);
        }
        assert_eq!(serde_json::to_value(CheckOption::Local).unwrap(), "local");
        assert_eq!(serde_json::to_value(MatViewRefresh::Normal).unwrap(), "normal");
        assert_eq!(serde_json::to_value(LocaleProvider::Builtin).unwrap(), "builtin");
        assert_eq!(serde_json::to_value(LocaleProvider::Libc).unwrap(), "libc");
        assert_eq!(serde_json::to_value(PasswordChange::Clear).unwrap(), "clear");
        assert_eq!(serde_json::to_value(PasswordChange::Keep).unwrap(), "keep");
    }

    #[test]
    fn new_kinds_load_and_alter_only_fields_default_when_absent() {
        let strip = |mut v: serde_json::Value, keys: &[&str]| {
            for k in keys {
                v.as_object_mut().unwrap().remove(*k);
            }
            v
        };
        let ObjectDef::View(v) = serde_json::from_value(strip(view_json(), &["recreate", "columns", "unsupported"])).unwrap() else {
            panic!()
        };
        assert_eq!((v.recreate, v.columns.len(), v.unsupported.len()), (false, 0, 0));
        let ObjectDef::MaterializedView(m) =
            serde_json::from_value(strip(matview_json(), &["refresh", "columns", "unsupported"])).unwrap()
        else {
            panic!()
        };
        assert_eq!((m.refresh, m.columns.len(), m.unsupported.len()), (None, 0, 0));
        let mut rj = strip(role_json(), &["password", "unsupported"]);
        for k in ["inheritOption", "setOption"] {
            rj["memberOf"][0].as_object_mut().unwrap().remove(k);
        }
        let ObjectDef::Role(r) = serde_json::from_value(rj).unwrap() else { panic!() };
        assert_eq!((r.password, r.unsupported.len()), (PasswordChange::Keep, 0));
        assert_eq!((r.member_of[0].inherit_option, r.member_of[0].set_option), (None, None));
        assert_eq!(serde_json::to_value(PasswordChange::default()).unwrap(), "keep");
    }

    #[test]
    fn new_kinds_reject_invalid_enums() {
        let bad = |mut v: serde_json::Value, key: &str, val: serde_json::Value| {
            v[key] = val;
            assert!(serde_json::from_value::<ObjectDef>(v).is_err(), "{key}");
        };
        bad(role_json(), "password", json!("Set"));
        bad(role_json(), "password", json!("p@ss"));
        bad(view_json(), "checkOption", json!("LOCAL"));
        bad(database_json(), "localeProvider", json!("ICU"));
        bad(matview_json(), "refresh", json!("Concurrently"));
        bad(database_json(), "connectionLimit", json!("-1"));
        bad(role_json(), "connectionLimit", json!(1.5));
    }

    fn function_json() -> serde_json::Value {
        json!({
            "kind": "function", "schema": "public", "name": "f", "owner": "o", "comment": null, "language": "plpgsql",
            "args": [
                {"mode": "in", "name": "a", "typeName": "integer", "default": "1"},
                {"mode": "variadic", "name": null, "typeName": "text[]", "default": null}
            ],
            "returns": {"kind": "type", "typeName": "integer", "setof": true},
            "body": "BEGIN RETURN a; END", "volatility": "stable", "strict": true, "securityDefiner": false,
            "leakproof": false, "parallel": "restricted", "cost": "100", "rows": "1000",
            "settings": [{"name": "search_path", "value": "public"}], "recreate": true, "editable": true, "unsupported": []
        })
    }

    fn procedure_json() -> serde_json::Value {
        json!({
            "kind": "procedure", "schema": "s", "name": "p", "owner": null, "comment": "c", "language": "sql",
            "args": [{"mode": "inout", "name": "x", "typeName": "bigint", "default": null}],
            "returns": null, "body": "SELECT 1", "volatility": "volatile", "strict": false, "securityDefiner": true,
            "leakproof": false, "parallel": "unsafe", "cost": null, "rows": null, "settings": [], "recreate": false,
            "editable": false, "unsupported": ["BEGIN ATOMIC"]
        })
    }

    fn trigger_json() -> serde_json::Value {
        json!({
            "kind": "trigger", "schema": "public", "table": "t", "name": "trg", "timing": "instead_of",
            "events": {"insert": true, "update": true, "updateColumns": ["a", "b"], "delete": false, "truncate": false},
            "level": "row", "when": "NEW.a > 0", "functionSchema": "public", "functionName": "tf", "args": ["x", "y"],
            "oldTable": null, "newTable": "nt", "constraint": true, "deferrable": true, "initiallyDeferred": false,
            "enabled": "replica", "comment": null, "editable": true, "unsupported": []
        })
    }

    fn type_json(body: serde_json::Value) -> serde_json::Value {
        json!({"kind": "type", "schema": "public", "name": "ty", "owner": "o", "comment": null, "body": body, "editable": true, "unsupported": []})
    }

    fn domain_json() -> serde_json::Value {
        json!({
            "kind": "domain", "schema": "public", "name": "d", "owner": null, "comment": "c", "baseType": "text",
            "collation": "C", "default": "'x'", "notNull": true,
            "constraints": [{"name": "d_check", "expression": "VALUE <> ''", "notValid": false, "validated": true, "original": "d_check", "validate": false}],
            "editable": true, "unsupported": []
        })
    }

    #[test]
    fn routine_trigger_type_domain_round_trip_tagged_camel_case() {
        let enum_body = json!({"variant": "enum", "values": [{"label": "a", "original": "a"}, {"label": "b", "original": null}]});
        let composite_body = json!({"variant": "composite", "attributes": [
            {"name": "x", "typeName": "integer", "collation": null, "original": "x"},
            {"name": "y", "typeName": "text", "collation": "C", "original": null}
        ]});
        let range_body = json!({"variant": "range", "subtype": "integer", "subtypeOpclass": null, "collation": null,
            "canonical": null, "subtypeDiff": "int4range_subdiff", "multirangeTypeName": "ty_multi"});
        for (v, kind, name) in [
            (function_json(), ObjectKind::Function, "f"),
            (procedure_json(), ObjectKind::Procedure, "p"),
            (trigger_json(), ObjectKind::Trigger, "trg"),
            (type_json(enum_body), ObjectKind::Type, "ty"),
            (type_json(composite_body), ObjectKind::Type, "ty"),
            (type_json(range_body), ObjectKind::Type, "ty"),
            (domain_json(), ObjectKind::Domain, "d"),
        ] {
            let d: ObjectDef = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e}: {v}"));
            assert_eq!(serde_json::to_value(&d).unwrap(), v);
            assert_eq!((d.kind(), d.name()), (kind, name));
        }
        // Function ve Procedure aynı tanım tipini paylaşır ama ayrı varyantlardır.
        let ObjectDef::Function(f) = serde_json::from_value(function_json()).unwrap() else { panic!() };
        assert_eq!(f.returns, Some(FunctionReturn::Type { type_name: "integer".into(), setof: true }));
        assert_eq!((f.args[1].mode, f.volatility, f.parallel), (ArgMode::Variadic, Volatility::Stable, Parallel::Restricted));
        let ObjectDef::Procedure(p) = serde_json::from_value(procedure_json()).unwrap() else { panic!() };
        assert_eq!((p.returns, p.editable, p.args[0].mode), (None, false, ArgMode::Inout));
        let ObjectDef::Trigger(t) = serde_json::from_value(trigger_json()).unwrap() else { panic!() };
        assert_eq!((t.timing, t.level, t.enabled), (TriggerTiming::InsteadOf, TriggerLevel::Row, TriggerEnabled::Replica));
        assert_eq!(t.events.update_columns, ["a", "b"]);
        // Dönüş biçimleri: dört `kind` etiketi.
        for (r, j) in [
            (FunctionReturn::Type { type_name: "text".into(), setof: false }, json!({"kind": "type", "typeName": "text", "setof": false})),
            (
                FunctionReturn::Table { columns: vec![ReturnColumn { name: "a".into(), type_name: "int".into() }] },
                json!({"kind": "table", "columns": [{"name": "a", "typeName": "int"}]}),
            ),
            (FunctionReturn::Trigger, json!({"kind": "trigger"})),
            (FunctionReturn::Void, json!({"kind": "void"})),
        ] {
            assert_eq!(serde_json::to_value(&r).unwrap(), j);
            assert_eq!(serde_json::from_value::<FunctionReturn>(j).unwrap(), r);
        }
        for (k, j) in [
            (ObjectKind::Function, "function"),
            (ObjectKind::Procedure, "procedure"),
            (ObjectKind::Trigger, "trigger"),
            (ObjectKind::Type, "type"),
            (ObjectKind::Domain, "domain"),
        ] {
            assert_eq!(serde_json::to_value(k).unwrap(), j);
            assert!(!k.server_scoped(), "{k:?}");
        }
        for (m, j) in [(ArgMode::In, "in"), (ArgMode::Out, "out"), (ArgMode::Inout, "inout"), (ArgMode::Variadic, "variadic")] {
            assert_eq!(serde_json::to_value(m).unwrap(), j);
        }
        assert_eq!(serde_json::to_value(Volatility::Immutable).unwrap(), "immutable");
        assert_eq!(serde_json::to_value(Parallel::Safe).unwrap(), "safe");
        assert_eq!(serde_json::to_value(TriggerTiming::Before).unwrap(), "before");
        assert_eq!(serde_json::to_value(TriggerLevel::Statement).unwrap(), "statement");
        assert_eq!(serde_json::to_value(TriggerEnabled::Origin).unwrap(), "origin");
        assert_eq!(serde_json::to_value(TriggerEnabled::Always).unwrap(), "always");
        assert_eq!(serde_json::to_value(TriggerEnabled::Disabled).unwrap(), "disabled");
    }

    #[test]
    fn routine_and_domain_alter_only_fields_default_when_absent() {
        let mut v = function_json();
        v.as_object_mut().unwrap().remove("recreate");
        let ObjectDef::Function(f) = serde_json::from_value(v).unwrap() else { panic!() };
        assert!(!f.recreate);
        let mut v = domain_json();
        v["constraints"][0].as_object_mut().unwrap().remove("validate");
        let ObjectDef::Domain(d) = serde_json::from_value(v).unwrap() else { panic!() };
        assert!(!d.constraints[0].validate);
        assert_eq!(d.constraints[0].original.as_deref(), Some("d_check"));
    }

    #[test]
    fn routine_trigger_type_domain_reject_invalid_tags() {
        let bad = |mut v: serde_json::Value, path: &[&str], val: serde_json::Value| {
            let mut cur = &mut v;
            for p in &path[..path.len() - 1] {
                cur = match p.parse::<usize>() {
                    Ok(i) => &mut cur[i],
                    Err(_) => &mut cur[*p],
                };
            }
            cur[path[path.len() - 1]] = val;
            assert!(serde_json::from_value::<ObjectDef>(v).is_err(), "{path:?}");
        };
        bad(function_json(), &["returns", "kind"], json!("setof"));
        bad(function_json(), &["returns", "kind"], json!("Type"));
        bad(function_json(), &["args", "0", "mode"], json!("IN"));
        bad(function_json(), &["volatility"], json!("STABLE"));
        bad(function_json(), &["parallel"], json!("parallel_safe"));
        bad(trigger_json(), &["timing"], json!("insteadOf"));
        bad(trigger_json(), &["level"], json!("each_row"));
        bad(trigger_json(), &["enabled"], json!("enabled"));
        bad(type_json(json!({"variant": "base"})), &["name"], json!("x"));
        bad(type_json(json!({"variant": "enum", "values": []})), &["body", "variant"], json!("Enum"));
        // Tip gövdesi `variant` etiketi taşır (`kind` ObjectDef'indir).
        assert!(serde_json::from_value::<ObjectDef>(type_json(json!({"kind": "enum", "values": []}))).is_err());
    }

    #[test]
    fn only_database_role_and_tablespace_are_server_scoped() {
        for (k, scoped) in [
            (ObjectKind::Schema, false),
            (ObjectKind::Sequence, false),
            (ObjectKind::Extension, false),
            (ObjectKind::Index, false),
            (ObjectKind::Table, false),
            (ObjectKind::View, false),
            (ObjectKind::MaterializedView, false),
            (ObjectKind::Database, true),
            (ObjectKind::Role, true),
            (ObjectKind::Function, false),
            (ObjectKind::Procedure, false),
            (ObjectKind::Trigger, false),
            (ObjectKind::Type, false),
            (ObjectKind::Domain, false),
            (ObjectKind::Policy, false),
            (ObjectKind::Tablespace, true),
            (ObjectKind::Partition, false),
            (ObjectKind::ForeignDataWrapper, false),
            (ObjectKind::ForeignServer, false),
            (ObjectKind::UserMapping, false),
            (ObjectKind::ForeignTable, false),
            (ObjectKind::Publication, false),
            (ObjectKind::Subscription, false),
        ] {
            assert_eq!(k.server_scoped(), scoped, "{k:?}");
        }
    }

    fn fdw_json() -> serde_json::Value {
        json!({
            "kind": "foreign_data_wrapper", "name": "w", "owner": "o",
            "handler": {"schema": "public", "name": "h"}, "validator": null,
            "options": [{"name": "a", "value": "1", "original": "a"}, {"name": "b", "value": "x y", "original": null}],
            "comment": null, "editable": true, "unsupported": []
        })
    }

    fn server_json() -> serde_json::Value {
        json!({
            "kind": "foreign_server", "name": "s", "fdw": "w", "serverType": "pg", "version": "16", "owner": null,
            "options": [{"name": "host", "value": "h", "original": "host"}],
            "password": "set", "passwordSet": true, "comment": "c", "editable": true, "unsupported": []
        })
    }

    fn mapping_json() -> serde_json::Value {
        json!({
            "kind": "user_mapping", "server": "s", "role": null,
            "options": [{"name": "user", "value": "u", "original": "user"}],
            "password": "clear", "passwordSet": true, "editable": true, "unsupported": []
        })
    }

    fn foreign_table_json() -> serde_json::Value {
        json!({
            "kind": "foreign_table", "schema": "public", "name": "ft", "owner": null, "server": "s",
            "columns": [
                {"attnum": 1, "name": "a", "typeName": "integer", "notNull": true, "default": "1", "collation": null,
                 "options": [{"name": "column_name", "value": "aa", "original": "column_name"}], "original": "a"},
                {"attnum": null, "name": "b", "typeName": "text", "notNull": false, "default": null, "collation": "C", "options": [], "original": null}
            ],
            "options": [{"name": "table_name", "value": "t", "original": null}],
            "comment": null, "editable": false, "unsupported": ["CHECK c"]
        })
    }

    #[test]
    fn fdw_family_defs_round_trip_camel_case() {
        for (v, kind, name) in [
            (fdw_json(), ObjectKind::ForeignDataWrapper, "w"),
            (server_json(), ObjectKind::ForeignServer, "s"),
            (mapping_json(), ObjectKind::UserMapping, "PUBLIC"),
            (foreign_table_json(), ObjectKind::ForeignTable, "ft"),
        ] {
            let d: ObjectDef = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e}: {v}"));
            assert_eq!(serde_json::to_value(&d).unwrap(), v);
            assert_eq!((d.kind(), d.name()), (kind, name));
        }
        let ObjectDef::ForeignDataWrapper(w) = serde_json::from_value(fdw_json()).unwrap() else { panic!() };
        assert_eq!(w.handler, Some(ProcRef { schema: "public".into(), name: "h".into() }));
        assert_eq!(w.options[0], GenericOption { name: "a".into(), value: "1".into(), original: Some("a".into()) });
        let ObjectDef::ForeignServer(s) = serde_json::from_value(server_json()).unwrap() else { panic!() };
        assert_eq!((s.server_type.as_deref(), s.password, s.password_set), (Some("pg"), PasswordChange::Set, true));
        let ObjectDef::ForeignTable(t) = serde_json::from_value(foreign_table_json()).unwrap() else { panic!() };
        assert_eq!((t.columns[0].type_name.as_str(), t.columns[1].original.as_deref()), ("integer", None));
        assert_eq!((t.columns[0].attnum, t.columns[1].attnum), (Some(1), None));
        // `attnum` eksikse `None` (`#[serde(default)]`; yeni kolon).
        let mut v = foreign_table_json();
        v["columns"][0].as_object_mut().unwrap().remove("attnum");
        let ObjectDef::ForeignTable(t) = serde_json::from_value(v).unwrap() else { panic!() };
        assert_eq!(t.columns[0].attnum, None);
        // Rollü mapping: ad rol adıdır.
        let mut v = mapping_json();
        v["role"] = json!("alice");
        let d: ObjectDef = serde_json::from_value(v).unwrap();
        assert_eq!(d.name(), "alice");
        for (k, j) in [
            (ObjectKind::ForeignDataWrapper, "foreign_data_wrapper"),
            (ObjectKind::ForeignServer, "foreign_server"),
            (ObjectKind::UserMapping, "user_mapping"),
            (ObjectKind::ForeignTable, "foreign_table"),
        ] {
            assert_eq!(serde_json::to_value(k).unwrap(), j);
            assert_eq!(serde_json::from_value::<ObjectKind>(json!(j)).unwrap(), k);
        }
    }

    #[test]
    fn fdw_family_password_defaults_and_fixed_intent_error() {
        // `password`/`passwordSet` eksikse `keep`/`false`.
        for v in [server_json(), mapping_json()] {
            let mut v = v;
            for k in ["password", "passwordSet"] {
                v.as_object_mut().unwrap().remove(k);
            }
            match serde_json::from_value::<ObjectDef>(v).unwrap() {
                ObjectDef::ForeignServer(s) => assert_eq!((s.password, s.password_set), (PasswordChange::Keep, false)),
                ObjectDef::UserMapping(m) => assert_eq!((m.password, m.password_set), (PasswordChange::Keep, false)),
                d => panic!("{d:?}"),
            }
        }
        // Parola alanına değer konursa ileti sabittir; değer yankılanmaz.
        for v in [server_json(), mapping_json()] {
            let mut v = v;
            v["password"] = json!("p@ss");
            let e = serde_json::from_value::<ObjectDef>(v).unwrap_err().to_string();
            assert!(e.contains(PASSWORD_INTENT_MSG), "{e}");
            assert!(!e.contains("p@ss"), "{e}");
        }
    }

    #[test]
    fn fdw_family_editable_and_unsupported_have_no_default() {
        for v in [fdw_json(), server_json(), mapping_json(), foreign_table_json()] {
            for k in ["editable", "unsupported"] {
                let mut v = v.clone();
                v.as_object_mut().unwrap().remove(k);
                assert!(serde_json::from_value::<ObjectDef>(v.clone()).is_err(), "{k}: {v}");
            }
        }
    }

    fn publication_json() -> serde_json::Value {
        json!({
            "kind": "publication", "name": "p", "owner": "o", "allTables": false,
            "tables": [
                {"schema": "public", "name": "t", "columns": ["a", "b"], "where": "(a > 0)"},
                {"schema": "s", "name": "u", "columns": null, "where": null}
            ],
            "schemas": ["x"],
            "publish": {"insert": true, "update": true, "delete": false, "truncate": true},
            "viaPartitionRoot": true, "publishGeneratedColumns": "stored",
            "comment": null, "editable": true, "unsupported": []
        })
    }

    fn subscription_json() -> serde_json::Value {
        json!({
            "kind": "subscription", "name": "sb", "owner": null, "connection": "set",
            "connectionMasked": "host=h password=********", "passwordSet": true,
            "publications": ["p1", "p2"], "enabled": false, "slotName": "sl", "noSlot": false,
            "createSlot": false, "copyData": true, "connect": true,
            "synchronousCommit": "remote_apply", "binary": true, "streaming": "parallel",
            "twoPhase": false, "disableOnError": true, "origin": "none",
            "passwordRequired": true, "runAsOwner": false, "failover": true,
            "comment": "c", "editable": true, "unsupported": [],
            "refreshPublication": {"copyData": false}
        })
    }

    #[test]
    fn pub_sub_defs_round_trip_camel_case() {
        for (v, kind, name) in [
            (publication_json(), ObjectKind::Publication, "p"),
            (subscription_json(), ObjectKind::Subscription, "sb"),
        ] {
            let d: ObjectDef = serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e}: {v}"));
            assert_eq!(serde_json::to_value(&d).unwrap(), v);
            assert_eq!((d.kind(), d.name()), (kind, name));
        }
        let ObjectDef::Publication(p) = serde_json::from_value(publication_json()).unwrap() else { panic!() };
        assert_eq!(
            p.tables[0],
            PublicationTable {
                schema: "public".into(),
                name: "t".into(),
                columns: Some(vec!["a".into(), "b".into()]),
                row_filter: Some("(a > 0)".into()),
            }
        );
        assert_eq!(p.publish, PublishOps { insert: true, update: true, delete: false, truncate: true });
        assert_eq!((p.via_partition_root, p.publish_generated_columns), (true, Some(PublishGeneratedColumns::Stored)));
        assert_eq!(serde_json::to_value(PublishGeneratedColumns::Excluded).unwrap(), "none");
        let ObjectDef::Subscription(s) = serde_json::from_value(subscription_json()).unwrap() else { panic!() };
        assert_eq!((s.connection, s.connection_masked.as_deref(), s.password_set), (PasswordChange::Set, Some("host=h password=********"), Some(true)));
        assert_eq!((s.slot_name.as_deref(), s.no_slot, s.create_slot), (Some("sl"), false, false));
        assert_eq!((s.synchronous_commit, s.streaming, s.origin), (SubSyncCommit::RemoteApply, SubStreaming::Parallel, SubOrigin::LocalOnly));
        assert_eq!(s.refresh_publication, Some(RefreshPublication { copy_data: false }));
        for (v, j) in [
            (SubSyncCommit::Off, "off"),
            (SubSyncCommit::Local, "local"),
            (SubSyncCommit::RemoteWrite, "remote_write"),
            (SubSyncCommit::RemoteApply, "remote_apply"),
            (SubSyncCommit::On, "on"),
        ] {
            assert_eq!(serde_json::to_value(v).unwrap(), j);
        }
        for (v, j) in [(SubStreaming::Off, "off"), (SubStreaming::On, "on"), (SubStreaming::Parallel, "parallel")] {
            assert_eq!(serde_json::to_value(v).unwrap(), j);
        }
        assert_eq!(serde_json::to_value(SubOrigin::Any).unwrap(), "any");
        for (k, j) in [(ObjectKind::Publication, "publication"), (ObjectKind::Subscription, "subscription")] {
            assert_eq!(serde_json::to_value(k).unwrap(), j);
            assert_eq!(serde_json::from_value::<ObjectKind>(json!(j)).unwrap(), k);
        }
    }

    #[test]
    fn subscription_connection_defaults_refresh_skip_and_fixed_intent_error() {
        // `connection`/`connectionMasked`/`passwordSet`/`refreshPublication` eksikse `keep`/`None`/`None`/`None`.
        let mut v = subscription_json();
        for k in ["connection", "connectionMasked", "passwordSet", "refreshPublication"] {
            v.as_object_mut().unwrap().remove(k);
        }
        let ObjectDef::Subscription(s) = serde_json::from_value(v).unwrap() else { panic!() };
        assert_eq!((s.connection, s.connection_masked.clone(), s.password_set, s.refresh_publication), (PasswordChange::Keep, None, None, None));
        // `refreshPublication` `None` iken JSON'a yazılmaz; diğer salt okunur alanlar `null` yazılır.
        let out = serde_json::to_value(ObjectDef::Subscription(s)).unwrap();
        assert!(out.get("refreshPublication").is_none(), "{out}");
        assert_eq!((out["connectionMasked"].clone(), out["passwordSet"].clone(), out["connection"].clone()), (json!(null), json!(null), json!("keep")));
        // Bağlantı alanına dizge konursa ileti sabittir; değer yankılanmaz.
        let mut v = subscription_json();
        v["connection"] = json!("host=x password=y");
        let e = serde_json::from_value::<ObjectDef>(v).unwrap_err().to_string();
        assert!(e.contains(PASSWORD_INTENT_MSG), "{e}");
        assert!(!e.contains("password=y") && !e.contains("host=x"), "{e}");
    }

    #[test]
    fn pub_sub_editable_and_unsupported_have_no_default() {
        for v in [publication_json(), subscription_json()] {
            for k in ["editable", "unsupported"] {
                let mut v = v.clone();
                v.as_object_mut().unwrap().remove(k);
                assert!(serde_json::from_value::<ObjectDef>(v.clone()).is_err(), "{k}: {v}");
            }
        }
    }
}
