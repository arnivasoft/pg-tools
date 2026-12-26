# Test rehberi

## Birim testleri
    cargo test --workspace            # PGT_TEST_URLS yoksa entegrasyon testleri atlanır
    bun run test
    bun run typecheck

## Entegrasyon testleri (gerçek PostgreSQL)
`PGT_TEST_URLS` virgülle ayrılmış `postgres://kullanici:parola@host:port/postgres` adresleri içerir; hem
`pgt-catalog` hem `pgt-core` entegrasyon testleri listedeki her sunucuda ayrı ayrı çalışır.
Test kullanıcısı `CREATEDB` ve `CREATEROLE` yetkisine sahip olmalı (superuser yeterli); sunucuda
`postgresql-contrib` (pg_trgm) kurulu olmalı; kimlik doğrulama scram-sha-256.

    $env:PGT_TEST_URLS = "postgres://postgres:PAROLA@127.0.0.1:5432/postgres"
    cargo test --workspace --all-features

Testler `pgt_fixture`, `pgt_roundtrip`, `pgt_perf`, `pgt_noconn`, `pgt_private`, `pgt_ai_tools` adlı veritabanlarını (ve bakım veritabanında `ai_ex` şemasını)
ve `pgt_reader`, `pgt_app`, `pgt_limited`, `pgt_forever` rollerini oluşturur/yeniden kurar; üretim sunucusunda çalıştırmayın.

Fixture: `tests/fixtures/schema.sql` her sürümde, `schema_pg11.sql` (procedure, partitioned index, `INCLUDE`,
hash partition, partitioned tabloda satır trigger'ı) PG 11+ ve `schema_pg12.sql` (generated kolon) PG 12+
sunucularda uygulanır. Sürüme bağlı test adımları `fx.major().await >= N` ile korunur.

## Sürüm matrisi (Docker)
    ./scripts/test-matrix.ps1                       # PG 10, 11, 12, 13, 14, 15, 16, 17, 18 (9 sürüm)
    ./scripts/test-matrix.ps1 -Versions 16,18
    ./scripts/test-matrix.ps1 -KeepContainers       # hata ayıklama için kapsayıcıları bırakır
    ./scripts/test-matrix.ps1 -SkipPerf             # 5.000 tablolu performans testini atlar
    ./scripts/test-matrix.ps1 -PortBase 55600       # portları 55600–55608'e taşır (ayrılmış aralık çakışmasında)

Betik her sürüm için `postgres:NN` imajından `pgt-matrix-NN` kapsayıcısını `127.0.0.1:(PortBase+NN-10)` portunda
başlatır, her çalıştırmada rastgele üretilen (hiçbir yere yazılmayan) bir parolayla `PGT_TEST_URLS`'i ayarlar,
`cargo test --workspace --all-features` çalıştırır ve kapsayıcıları siler. Docker Desktop açık olmalıdır.
Varsayılan `-PortBase 55410` ile portlar 55410–55418'dir (sürüm başına bir port, çakışma yok). Windows bu
portları Hyper-V/WSL için ayırmışsa (`netsh interface ipv4 show excludedportrange protocol=tcp`), betik
kapsayıcıları başlatmadan önce bunu algılar, sorunlu portları listeler ve uygun görünen bir `-PortBase` önerir;
Windows ayarlarına dokunmaz. `powershell -File scripts/test-matrix.ps1 -Versions 13,15`
biçiminde dışarıdan çağrıldığında liste tek dize olarak gelir; betik virgüllerden böler.

`PGT_TEST_TS_ROOT` (isteğe bağlı): tablespace Docker testlerinin (`crates/pgt-ddl/tests/policy_roundtrip.rs`) kullandığı,
SUNUCUNUN gördüğü ve `postgres` kullanıcısına ait dizin (içinde boş `ts1`…`ts8` alt dizinleri; her test kendi
alt dizinini kullanır). Matris betiği her kapsayıcıda `/var/lib/postgresql/pgt_ts/ts1…ts8` dizinlerini oluşturup
`chown`'lar ve değişkeni yalnızca test komutu süresince `/var/lib/postgresql/pgt_ts` olarak ayarlar. Değişken
tanımlı değilse (örn. elle çalıştırma) tablespace testleri atlanır, başarısız sayılmaz (çıktıda not düşülür).

Matris kapsayıcıları `wal_level=logical`, `max_replication_slots=20` ve `max_wal_senders=20` ile başlar (Publication/Subscription slot varyantı testleri için, Plan 39b); abonelik testleri `SUB_LOCK` ile serileşir ve `cleanup_replication` ile temizlenir. Bu makinede matris, port tabanı 55600 olan bir betik kopyasıyla koşulur; `-PortBase` parametresi ayrı `fix/test-matrix-port-base` dalındadır.

Matris süresinin büyük kısmını tek başına performans testi (`five_thousand_tables_stay_within_budget`) oluşturur:
her sunucuda 5.000 tablo kurar (7 sürümlük matriste ~215 s, 9 sürümde daha uzun; geri kalan tüm testler toplamda ~45 s). Hızlı yineleme için
`-SkipPerf` bu testi `cargo test ... -- --skip five_thousand_tables_stay_within_budget` ile atlar; varsayılan
davranış (test çalışır) değişmez. Birleştirmeden önceki doğrulama `-SkipPerf` olmadan yapılmalıdır.

**PG 10–11 desteği bu matrisle gerçek oldu.** Matrisin ilk çalıştırmasında, `name` tipli katalog kolonlarına
uygulanan `ORDER BY ... COLLATE "C"` ifadelerinin PG 10–11'de hata verdiği görüldü (`collations are not supported
by type name`; `name` PG 12'den önce collatable değildir). Bu yalnızca Plan 2 sorgularını değil, Plan 1'in üretim
SQL'ini de etkiliyordu: `databases.sql`, `schemas.sql`, `tables.sql`, `acl_database.sql`, `acl_namespace.sql`,
`acl_relation.sql` — yani ağacın ilk düzeyleri (veritabanları, şemalar, tablolar) ve Database/Schema/Table
DDL'i PG 10–11 sunucularda hiç çalışmıyordu. Düzeltme (`X::text COLLATE "C"`) tüm sürümlerde aynı C sıralamasını
verir. Bu tarihten önceki "PG 10+ destekli" ifadeleri yalnızca PG 12+ için doğrulanmış sayılmalıdır.

Sürüme özel DDL snapshot'ları `tests/snapshots/*@pgNN.snap` olarak tutulur. Yeni bir snapshot gerektiğinde
`INSTA_UPDATE=new` ile üretilip PG 18 ile karşılaştırılarak gözden geçirilir. Kabul edilen farklar yalnızca
sunucunun kendi deparse çıktısından gelir: `POSITION(... IN ...)` / `"position"(...)`, `EXECUTE FUNCTION` /
`EXECUTE PROCEDURE` (PG < 12 deparse'ı), view gövdesinde tablo adıyla nitelenmiş kolonlar (PG < 16), `MAINTAIN`
yetkisi (PG 17+), pg_trgm sürümü (PG 10: 1.3, PG 11–12: 1.4, PG 13: 1.5, PG 14+: 1.6) ve PG 10'da olmayan nesneler
(partitioned index, `INCLUDE`). PG 11 snapshot'ları sürüm sınırını doğrular: generated kolon / `tgparentid`
öncesi yollar PG 10 ile, procedure / `INCLUDE` / hash partition / partitioned index yolları sonraki sürümlerle
aynı çıktıyı verir. PG 13 ve 15 snapshot'ları Plan 3'te eklendi: PG 13, PG 14'ten yalnızca `"position"(...)`
deparse'ı (2 snapshot) ve pg_trgm 1.5 ile; PG 15, PG 16'dan yalnızca matview gövdesindeki tablo adıyla nitelenmiş
kolonlarla ayrılır (PG 15 = PG 14 birebir). Sürüm kapılamasında (`.pgNN.sql` / `VersionedSql`) değişiklik gerekmedi.

Bir test her sunucuda döngüyle çalıştığı için ilk başarısız sunucuda durur; snapshot üretirken tüm sürümlerin
`.snap.new` dosyalarını tek seferde almak için `INSTA_FORCE_PASS=1` de verilebilir (yalnızca snapshot üretimi
sırasında; doğrulama çalıştırması bu değişken olmadan yapılmalıdır).

## Query Tool arka ucu (`pgt-query`)
Testler `crates/pgt-query/tests/` altındadır ve gerçek PostgreSQL ister (`PGT_TEST_URLS` yoksa atlanır; her test
listedeki her sunucuda ayrı çalışır). Birim testleri (`lex`, `split`, `classify`, `error_codes`) sunucusuz çalışır.

| Dosya | Kapsam |
|---|---|
| `exec.rs` | `Executor`: imleç/doğrudan yol, satır sınırı, `more()`, hata konumu, NOTICE, zaman aşımı |
| `session.rs` | `QueryManager`: oturum yaşam döngüsü, transaction durum makinesi, kilit/onay kapıları, iptal, boşta imleç |
| `complete.rs` | Katalog tamamlama sorguları, önbellek, 500 sonuç sınırı |
| `export.rs` | CSV dışa aktarma: akış, biçim, hata/iptal temizliği, manuel transaction korunması |
| `memory.rs` | Bellek sözleşmesi (1M satır): sayaçlar ve olay boyutları; yalnızca sayaç assert edilir, süre asla |

Docker'lı tek sunucuyla çalıştırma (kapsayıcıyı işiniz bitince silin; URL'yi/parolayı çıktıya yazmayın):

    docker run -d --name pgt-q -e POSTGRES_PASSWORD=PAROLA -e POSTGRES_INITDB_ARGS=--auth-host=scram-sha-256 `
      -e POSTGRES_HOST_AUTH_METHOD=scram-sha-256 -p 127.0.0.1:55496:5432 postgres:18
    $env:PGT_TEST_URLS = "postgres://postgres:PAROLA@127.0.0.1:55496/postgres"
    cargo test -p pgt-query                          # ya da --workspace --all-features
    docker rm -f -v pgt-q

Tüm sürümler için `scripts/test-matrix.ps1` (yukarıda) `pgt-query` testlerini de PG 10–18'de koşar.

`PGT_QUERY_BIG=1`: `memory.rs` içindeki ağır/bilgi amaçlı testleri açar — 1M satırlık CSV dışa aktarma
(`csv_export_streams_one_million_rows`: ilerleme monoton, tampon <= `EXPORT_CHUNK`) ve tamamlama/iptal gecikmesi
ölçümü (`measure_complete_and_cancel_latency`, `-- --nocapture` ile `MEASURE …` satırlarını yazar). Bu değişken yokken
`row_budget_holds_for_one_million_rows` (10.000 satır sınırı, 1.000'lik parçalar, `more()` x3, kapatınca
`idle in transaction` kalmaması) yine de çalışır. Süre assert edilmez; ölçümler `docs/performance.md`'dedir.

### Query Tool güvenlik ve durum sınırları
- **Salt okunur kilit bir güvenlik sınırı DEĞİLDİR.** Güçlü bir korumadır; kesin garanti için sunucuda **salt okunur
  bir veritabanı rolü kullanın.** Kilitli oturumda istemci şunları reddeder (`classify.rs` `changes_read_only`,
  testler `classify.rs` ve `session.rs`): `Write`/`Ddl` sınıfı ifadeler; `transaction_read_only` /
  `default_transaction_read_only` içeren `SET`/`RESET`/`DISCARD`/`set_config`;
  `BEGIN`/`START TRANSACTION`/`SET TRANSACTION`/`SET SESSION CHARACTERISTICS AS TRANSACTION ... READ WRITE` (yalnızca
  `READ WRITE` biçimi; `READ ONLY` serbest); `RESET ALL` ve `DISCARD ALL`; **her** `set_config` sözcüğü (hesaplanmış
  ad dahil, `DO` gövdesindeki dolar tırnaklı metin dahil); ve **her** `U&"…"` / `U&'…'` Unicode kaçışlı ad ya da dize
  (`SET U&"default_transaction_read_onl\0079" = off` metinsel taramayı atlatırdı). CSV dışa aktarma da aynı kapıdan
  geçer (`select set_config(...)` bir SELECT'tir). Yanlış pozitifler kabul edilir: dize/dolar tırnaklı metin
  içindeki `read write`, `reset all`, `discard all` ifadeleri de (ör. `select 'read write'`) reddedilir. Oturum varsayılanı `default_transaction_read_only=on`'dır, ama bu yalnızca bir **varsayılandır**
  (kullanıcı `SET`/`BEGIN READ WRITE` ile değiştirebilir; istemci bunları yakalar, sunucu yakalamaz).
  Hâlâ atlatabilecekler: `DO`/fonksiyon içinde `EXECUTE` ile ayar adını dize parçalarından kurmak
  (`'SET default_transaction_' || 'read_only = off'`: metinsel tarama parçalanmış adı görmez; bu yol
  `tests/session.rs` `lock_is_a_guard_not_a_security_boundary` ile **doğrulanmıştır**: ardından bir `DO` ile yazma
  başarılı olur); gövdesinde ayarı değiştiren veya yazan, `SELECT fonksiyon()` ile çağrılan fonksiyonlar
  (özellikle `SECURITY DEFINER`; sınıflandırıcı yalnızca çağrı ifadesini görür, `set_config` sözcüğü fonksiyonun
  içinde kalır); sınıflandırıcının tanımadığı yazan ifade biçimleri.
- **Onay kapısı arka uçta zorunludur**: tehlikeli ifadeler (`DROP`, `TRUNCATE`, `WHERE`'siz `UPDATE`/`DELETE` vb.)
  ve üretim etiketli sunucuda yazan ifadeler `confirmed = true` olmadan `qt_run` tarafından reddedilir
  (`confirmation_required`); arayüz yalnızca onay diyaloğunu gösterir, kuralı uygulamaz.
- **Transaction durum makinesi** istemci tarafında ifade türlerinden izlenir ve **`Tx` sınıfı her ifadeden ve her
  hatadan sonra** (ayrıca `qt_tx`, başarısız kapanış-COMMIT'i ve dışa aktarma hatasından sonra; başarılı `Select`/
  `Write`/`Ddl` ifadelerinden sonra değil) sunucuya `SELECT statement_timestamp() <> transaction_timestamp()`
  sondasıyla doğrulanır (sapma düzeltilir ve loglanır).
  Sınırları: fonksiyon/`DO` içinde dinamik `COMMIT`/`ROLLBACK` istemciye görünmez (sonda yine de düzeltir);
  sonda saatin ilerlemesine dayanır (transaction içinde ilk ifadede iki zaman damgası eşit olabilir, saat geri
  alınırsa yanlış sonuç mümkündür). `Failed` durumunda yalnızca `ROLLBACK`/`ROLLBACK TO` kabul edilir
  (`COMMIT` reddedilir).
- **İmleç ve `idle in transaction`**: autocommit kipinde ızgara imleci açıkken (daha fazla satır alınabilir) sunucuda
  transaction açık kalır (`idle in transaction`); imleç tükenince, yeni ifadede, `close`'ta ya da **5 dakika** boşta
  kalınca (`DEFAULT_CURSOR_IDLE`) kapatılır. Sunucuda `idle_in_transaction_session_timeout` 5 dakikadan kısaysa
  sunucu önce bağlantıyı keser. CSV dışa aktarma ayrı bir imleç kullanır (ızgara imlecini etkilemez).
- **Bellek sözleşmesi yalnızca satır sayısını sınırlar**: hücre/satır başına bayt sınırı yoktur. 1 GB'lık bir
  `bytea`/`text` hücresi bellekte tutulur ve olayla bütün olarak gönderilir; `memory.rs` yalnızca satır sayaçlarını
  doğrular. Plan 6 arayüzü gösterimi kırpmalı; hücre/parça başına bayt sınırı olası bir izleme işidir.

## pgbouncer ve `options` yedek yolu
Oturumun salt okunur/zaman aşımı/`search_path` ayarları normalde `options` başlangıç parametresiyle gönderilir.
pgbouncer gibi havuzlayıcılar bunu `unsupported startup parameter: options` (SQLSTATE 08P01) ile reddeder; bu durumda
bağlantı kurucu bir kez `options`'sız yeniden bağlanır ve aynı üç ayarı (`SESSION_SETS`) bağlantıdan hemen sonra `SET`
ile uygular (tek `batch_execute`; başarısız olursa bağlantı kapatılır). Başka hatalar (parola, ağ, TLS, eksik
veritabanı) yeniden denemeyi tetiklemez. Sınır: `SET` oturum düzeyindedir; **transaction pooling** modunda sunucu
bağlantısı işlemler arasında değişebilir ve ayarlar sonraki işlemlere taşınmayabilir. Salt okunurluk güvencesi için
session pooling (ya da doğrudan bağlantı) kullanın. `options`'ı reddetmek yerine sessizce yok sayan kurulumlar
(pgbouncer `ignore_startup_parameters = extra_float_digits,options`) için her bağlantıda sürüm sorgusu üç ayarı da
okur; biri eksikse aynı `SESSION_SETS` aynı istemcide uygulanır (ek gidiş-dönüş yalnızca o durumda). Yedek yol ve bu
denetim `connect_once(.., with_options=false)` testiyle (`session_settings_are_applied_without_options_parameter`) her
sürümde doğrulanır; `SET` hatasının bağlantı hatası olarak döndüğü `failing_session_set_is_a_connect_error`, tek yeniden
deneme ise sahte bir havuzlayıcıyla (`options_rejection_retries_once_without_options`, `other_startup_errors_do_not_retry`)
sınanır; gerçek pgbouncer gerekmez.

## TLS zincir testi (Docker)
    powershell -NoProfile -File scripts/tls-test.ps1              # postgres:16
    powershell -NoProfile -File scripts/tls-test.ps1 -Version 18
    powershell -NoProfile -File scripts/tls-test.ps1 -KeepContainer   # sunucu kapsayıcılarını bırakır

Betik bir yardımcı kapsayıcıda `openssl` ile bir test CA'sı, bu CA'dan iki sunucu sertifikası ve bağımsız ikinci bir
CA üretir; sertifikaları geçici bir dizine alır ve yalnızca `hostssl all all all scram-sha-256` kabul eden
(`ssl=on`, anahtar `postgres` sahipli ve `600`) iki PostgreSQL açar:

| kapsayıcı | port | sertifika SAN'ı |
|---|---|---|
| `pgt-tls-a` | `127.0.0.1:55480` | yalnızca `DNS:pgt-tls.test` (IP yok) |
| `pgt-tls-b` | `127.0.0.1:55481` | `DNS:pgt-tls.test`, `IP:127.0.0.1` |

Ardından `cargo test -p pgt-core --test tls` şu ortam değişkenleriyle çalışır: `PGT_TLS_URL` / `PGT_TLS_IP_URL`
(`host=127.0.0.1 port=… user=postgres`; parola içermez), `PGT_TLS_PASSWORD` (her çalıştırmada rastgele),
`PGT_TLS_CA`, `PGT_TLS_OTHER_CA`. Değişkenler yoksa testler atlanır. Kapsayıcılar ve geçici dizin (CA'lar ve özel
anahtarlar dahil) hata olsa da silinir; anahtarlar depoya hiç girmez. `-KeepContainer` ile yalnızca geçici dizin
silinir: sunucu kapsayıcıları kalır ve içlerinde sunucu özel anahtarları ile o çalıştırmanın parolası (kapsayıcı
ortamında `POSTGRES_PASSWORD`) durur; işiniz bitince `docker rm -f -v pgt-tls-a pgt-tls-b` ile silin. Bağlantı her
zaman `127.0.0.1` iledir:

| mod | sunucu | root_cert | beklenen |
|---|---|---|---|
| `disable` | A | – | hata, SQLSTATE 28000 (pg_hba yalnızca hostssl) |
| `prefer` | A | – | başarılı (TLS kurulur) |
| `require` | A | – | başarılı (sertifika doğrulanmaz) |
| `verify-ca` | A | doğru CA | başarılı (host adı uyuşmazlığı yok sayılır) |
| `verify-ca` | A | başka CA | hata, `kind = Tls` (`UnknownIssuer`) |
| `verify-ca` | A | yok (Windows deposu) | hata, `kind = Tls` (`UnknownIssuer`) |
| `verify-full` | A | doğru CA | hata, `kind = Tls` (127.0.0.1 SAN'da yok) |
| `verify-full` | B | doğru CA | başarılı (zincir + IP SAN) |
| `verify-full` | B | başka CA | hata, `kind = Tls` |

`verify-full` + `host=pgt-tls.test` (hosts girdisi olmadan, `hostaddr` ile) sınanmaz: `ServerConfig` yalnızca
`host` taşır ve bağlantı kurucu `hostaddr` ayarlamaz. Olumlu `verify-full` yolu bunun yerine IP SAN'lı B sunucusuyla
sınanır. İstemci sertifikası senaryosu bu testin kapsamı dışındadır.

## Performans testi
`cargo test -p pgt-catalog --test perf -- --nocapture` — 5.000 tablolu şemada liste/Properties/DDL süreleri
(spec §1.3 bütçeleri). Yavaş makinede `PGT_PERF_FACTOR=2` ile bütçeler gevşetilebilir (CI'da kullanmayın).

Bu test yalnızca loopback (aynı makine / Docker) üzerinde bir **gerileme bekçisidir**: ağ gecikmesi ~0 olduğu için
LAN/WAN gecikmesindeki davranışı ve sorguların `try_join` ile boru hattına alınmasından beklenen kazancı
doğrulayamaz. Uzak sunucu performansı ayrıca elle ölçülmelidir.

## DDL gidiş-dönüş testi

`crates/pgt-catalog/tests/roundtrip.rs` fixture veritabanındaki her nesnenin DDL'ini (`Catalog::ddl`) boş bir
`pgt_roundtrip` veritabanına uygular ve iki veritabanının katalog imzasını
(`crates/pgt-catalog/tests/fixtures/signature.sql`) karşılaştırır. Çalıştırma:

```bash
PGT_TEST_URLS="postgres://..." cargo test -p pgt-catalog --test roundtrip
```

**İmzanın kapsadıkları** (`app` ve `extra` şemaları):

- şemalar: sahip, ACL, yorum
- ilişkiler (tablo, partitioned tablo, view, matview, sequence): tür, kalıcılık (UNLOGGED), `reloptions`, RLS/FORCE RLS,
  sahip, ACL, yorum, partition anahtarı ve sınırı, INHERITS ebeveynleri, view tanımı, matview `relispopulated`
- kolonlar: tip, NOT NULL, varsayılan/üretilmiş ifade, identity, collation, kolon ACL'i, yorum
- kısıtlar (p/u/c/x/f): tanım, `convalidated`, yorum
- index'ler: tanım, yorum
- trigger'lar: tanım, etkinlik durumu (`tgenabled`), yorum
- policy'ler: komut, permissive/restrictive, roller, USING/WITH CHECK, yorum
- sequence'ler: tip, start/increment/min/max/cache/cycle ve sahiplik (`OWNED BY` / identity bağı)
- fonksiyon/prosedürler: `pg_get_functiondef`, ACL, sahip, yorum
- tipler: enum etiketleri, composite alanları, range alt tipi, domain tanımı/kısıtları, sahip, ACL, yorum
- extension'lar: ad, şema, sürüm

**Bilinçli olarak kapsam dışı:**

- extension üyeleri (extension'ın kendisi kurar)
- roller ve tablespace'ler (küme genelidir; aynı sunucuda iki veritabanı karşılaştırıldığı için zaten ortaktır)
- rule'lar, aggregate'ler, cast'ler, operatörler, istatistik nesneleri (bu türler için henüz DDL üretilmiyor)
- kolon düzeyinde storage, compression ve statistics target; tablo access method; replica identity
- partition'larda kolon düzeyi geçersiz kılmalar (varsayılan, NOT NULL vb.): partition DDL'i `PARTITION OF` biçimindedir
- base (C) tipler; range tiplerinde `SUBTYPE` dışındaki seçenekler

PG 10–18 (9 sürüm) üzerinde sürüm matrisiyle doğrulanır (aşağıya bakın). PG 10–11'de
`pg_attribute.attgenerated` olmadığı için imzanın `fixtures/signature.pg10.sql` varyantı kullanılır (generated
kolon alanı boş yazılır); geri kalanı `signature.sql` ile aynıdır.

## Bilinen DDL sınırları
- base type DDL'i desteklenmez; range type yalnızca `SUBTYPE` yazar.
- PG 18 adlandırılmış NOT NULL kısıt adları korunmaz.
- kolon `STORAGE`/`COMPRESSION` yazılmaz; GRANT veren (grantor) bilgisi kullanılmaz.
- partition DDL'i `CREATE TABLE ... PARTITION OF` biçimindedir; partition'daki kolon düzeyi geçersiz kılmalar
  (kolon varsayılanı, ek `NOT NULL` vb.) yazılmaz, yalnızca partition'a ait kısıtlar yazılır.
- partitioned tablodaki satır trigger'ları partition'lara klonlanır. PG 11–12'de klonlar `tgisinternal` olarak
  işaretlidir (partition'ın Triggers listesinde görünmez, DDL'de yazılmaz); PG 13+'da klonlar partition'ın
  Triggers listesinde görünür ama `tgparentid <> 0` olduğundan partition DDL'inde tekrar yazılmaz. (Plan
  taslağında PG 11–12'de tekrar yazıldığı varsayılmıştı; PG 11 ve 12 üzerinde canlı doğrulamada böyle olmadığı görüldü
  ve `extra.hits` fixture'ı + gidiş-dönüş testi bunu her sürümde korur.)

## Filtre performans testi
`src/features/explorer/tree-model.test.ts` içindeki filtre testi 10.000 yüklenmiş düğümlü bir ağaçta filtreyi
5 kez uygular (filtre `flatten` sırasında uygulanır) ve en kısa süreyi `filter 10k min ms: …` olarak yazdırır;
bütçe **< 50 ms** (2026-10-05 ölçümü 0,93 ms; `docs/performance.md`). `bun run test`
ile birlikte çalışır; ölçülen değeri görmek için
`npx vitest run src/features/explorer/tree-model.test.ts -t "10,000" --silent=false`.

## Query Tool ön yüzü (Plan 6)

Ön yüz mantığı DOM'dan ayrı, saf modellerde tutulur ve `bun run test` (vitest) ile sınanır; CodeMirror/DOM'a bağlı
kısım (`QueryTab.tsx`, `ResultGrid.tsx`, `editor.ts`) ince tutulur ve elle/CDP ile doğrulanır
(`docs/smoke-test.md` "Query Tool"). `src/features/query/*.test.ts`:

| Dosya | Kapsam |
|---|---|
| `offsets.test.ts` | UTF-16 (CodeMirror) ↔ Unicode scalar (arka uç) ofset dönüşümü; emoji/vekil çiftleri, sınır dışı kırpma |
| `confirm-model.test.ts` | Onay kararı (`decide`): WHERE'siz UPDATE/DELETE, DROP/TRUNCATE, üretim + yazma/`DO`/`CALL`, kilit; onay diyaloğu metni |
| `run-model.test.ts` | Çalıştırma durum makinesi (`runReduce`): açılış, çalışma, iptal, onay reddi/kilit/boş betik (`runAborted`), `scriptDone` ile bitiş, eski `runId` olayları |
| `result-model.test.ts` | Olay → sonuç (`applyEvent`): ifade başına şerit, satır parçaları, NOTICE, hata konumu, `scriptDone` bitirir, eski `runId` yok sayılır |
| `grid-model.test.ts` | Hücre gösterimi (NULL/boş ayrımı, satır sonu, 1000 karakterde kırpma), sütun genişlikleri (başlık adı, tür etiketi ve hücre kendi yazı tipleriyle ölçülür; kısa içerikte başlık kırpılmaz), seçim/kopyalama biçimi |
| `export.test.ts` | CSV dışa aktarma hedef seçimi (`exportTarget`: tek satır döndüren ifade), dosya adı sadeleştirme, ifade seçimi (`preferredIndex`) |
| `history-model.test.ts` | Geçmiş girdileri (`historyEntriesFor`): hassas ifadeyi dışarıda bırakma, başarısız/iptal işareti, emoji sonrası ofsetler, arama |
| `errors.test.ts` | `isQueryErrorCode` tür koruyucusu ve `hintFor` ipuçları (25001, `tx_failed`, `session_reset`, `locked`) |
| `completion.test.ts` | Tamamlama bağlamı (`contextAt`), `replaceRange`/`matchItems` (açık tırnak, otomatik kapanış tırnağı) |
| `tabs-store.test.ts` | Sekme deposu: Nesne sekmesi, başlık `<sunucu>/<db> #n`, kimlik çakışması, kapatma/seçim, sıra |
| `workspace-model.test.ts` | Çalışma alanı: `openContext`/`initialSql`, ortam istemi, `saveClosesSessions` (arka uçla aynı kural), `closePlan`/`bulkPolicy`, `routeError`, taslak dönüşümü, `swapEditorState`, zamanlayıcı biçimi |
| `check-model.test.ts` | Yazarken denetim (Plan 7): kapı (açık+boşta, Failed/meşgul/oturumsuz değil), 600 ms debounce, sürüm sayacıyla eski sonucun yok sayılması, sırasız sonuçlar, aynı hedefte yeniden istek yok, emojili UTF-16 eşleme, düzenlemede işaret temizleme |
| `format-edit.test.ts` | Biçimlendir komutu (Plan 7): aralık (seçim/tümü), seçim boşluklarının korunması, dize/yorum/tırnaklı ad içinde ya da belirteç ortasında başlayan/biten seçimin ifadeye genişletilmesi (`safeFormatSelection`), imleç eşleme, tek geri alma adımı (`EditorState` + `history`) |
| `settings-saver.test.ts` | Editör ayarları kaydı: değer hemen uygulanır, yazımlar sıralı (son yazım kazanır, önceki değişiklik kaybolmaz), başarısız yazım geri alınır |
| `query-controller.test.ts` | Denetleyici (sahte api + sahte zamanlayıcılar): kapanan sekmenin taslağı geri gelmez, sunucusu silinen sekme taslak yazmaz |

Ayrıca `src/features/explorer/actions.test.ts` (menüdeki `openQueryTool` ve kısayol etiketi) ve
`tree-model.test.ts` (sunucu listesi yeniden yüklenince bağlı sunucunun alt ağacı korunur) Plan 6'da genişletildi.

### GUI'nin CDP ile sürülmesi

Elle duman testi ve ölçümler otomatikleştirilmiş bir tarayıcı yerine WebView2'nin uzak hata ayıklama portuyla
(Chrome DevTools Protocol) yapıldı; ek bağımlılık gerekmez (Node ≥ 22'nin yerleşik `WebSocket`'i yeter):

1. Atılabilir PG: `docker run -d --name pgt-qt-ui … -p 127.0.0.1:55499:5432 postgres:18` (iş bitince `docker rm -f -v`).
2. Gerçek yapılandırmaya dokunmamak için `APPDATA` ve `LOCALAPPDATA` geçici dizinlere yönlendirilir; uygulama
   `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="<tauri.conf.json ayarları> --remote-debugging-port=9224"` ile başlatılır
   (bu değişken `additionalBrowserArgs`'ın yerine geçer: ayarları da yazın, yoksa bellek ölçümü bozulur).
3. `http://127.0.0.1:9224/json` → sayfa hedefinin `webSocketDebuggerUrl`'sine bağlanılır; `Runtime.evaluate`
   (`awaitPromise`, `returnByValue`) ile DOM okunur / `window.__TAURI_INTERNALS__.invoke(...)` ile komut çağrılır,
   `Input.dispatchMouseEvent` / `Input.dispatchKeyEvent` / `Input.insertText` ile gerçek girdi gönderilir (Enter
   tuşu yerine odaktaki düğme tıklanmalı: sentetik `keyDown` Enter bir formu göndermez), `Page.captureScreenshot` ile görüntü alınır.
4. Sunucu kaydı `invoke("save_server", …)` ile eklenir, işin sonunda `delete_server` ile silinir (`servers.json` boş doğrulanır).
   Parolalar betiğin dışına yazılmaz/yazdırılmaz. Yerel Windows kaydet diyaloğu CDP'nin dışındadır: UIAutomation + SendKeys.

Bu yöntemle Task 8'de akışlar (onay, transaction, iptal, CSV, geçmiş, 50.000 satır DOM sayımı, taslaklar, pencere
kapanışı) ve Task 9'da yayın exe'sinde sorgu sekmesi açılış süresi ile bellek (`docs/performance.md`) doğrulandı.

## Yayın exe duman testi
    bun run tauri build --no-bundle                 # dist + ön yüzü gömülü target\release\pg-tools.exe (NSIS yok)
    ./scripts/smoke-release.ps1                     # varsayılan: target\release\pg-tools.exe, 6 sn
    ./scripts/smoke-release.ps1 -Exe C:\yol\pg-tools.exe -Seconds 10

Betik exe'yi geçici, boş `APPDATA`/`LOCALAPPDATA` dizinleriyle başlatır (gerçek yapılandırmaya ve loglara
dokunmaz, sunucuya bağlanmaz, parola kullanmaz), ana pencerenin 10 sn içinde oluşmasını bekler, süreci
`-Seconds` boyunca izler, sonra uygulama + WebView2 süreç ağacını kapatır ve geçici
`%LOCALAPPDATA%\pg-tools\logs` altında `panicked` / `stack overflow` arar. Çıkış kodu 0 = başarılı; ≠ 0 =
exe yok, pencere oluşmadı, süre dolmadan çıktı (çıkış kodu yazdırılır) ya da logda panik var.
Betik önce exe'nin ön yüzü gömüp gömmediğini denetler (exe'de düz metin `assets/index-` varlık anahtarı); yoksa
"BAŞARISIZ: exe ön yüzü gömmüyor (cargo build?)" ile çıkar. Düz `cargo build --release -p pg-tools`, `tauri`
CLI'nin açtığı `custom-protocol` özelliği olmadan derlendiği için `devUrl`'ye (`http://localhost:1420`) yönelir: pencere
bir bağlantı hatası sayfası gösterir ve arayüzün açılışta çağırdığı komutlar (`list_servers`, `list_children`,
`startup_notice`, `qt_drafts_load`, `settings_get` …) hiç çalışmaz — yayın yığın taşması gibi gerilemeler kaçar.
(Doğrulama 2026-10-06: `cargo build` exe'si 14.146.560 bayt, `assets/index-` yok; `bun run tauri build --no-bundle`
exe'si 14.369.792 bayt, CDP hedef URL'si `http://tauri.localhost/`, `assets/index-` var; debug exe'de de yok.)
`scripts/measure.ps1` aynı denetimi yapar.

> **Geçmiş çalıştırmalar için not:** bu denetimden önce belgelenen `cargo build --release` + `smoke-release.ps1`
> çalıştırmaları (Plan 3, Plan 5 sonu ve Plan 6 Task 8 doğrulama/düzeltme turları) ön yüzü gömülü olmayan exe ile
> yapılmış olabilir; bunlar yalnızca açılışta çökme olmadığını gösterir, arayüz komutlarının yayın derlemesinde
> çalıştığını göstermez. Plan 2 (`bun tauri build --no-bundle`) ve Plan 6 Task 9/son düzeltme dalgası `tauri build` exe'siyle yapıldı.

Yalnızca debug derlemede görünmeyen hataları yakalamak içindir: Plan 2'de release exe açılıştan ~1 sn sonra
ana iş parçacığında yığın taşmasıyla (`STATUS_STACK_OVERFLOW`) çöküyordu; varsayılan 6 sn bu tür bir
gerilemeyi yakalayacak kadar uzundur. Her yayından önce çalıştırın.

## pgAdmin içe aktarma sınırı
Dosya önizleme ile içe aktarma arasında değiştirilirse sonuç değişebilir (uygulama aynı yolu yeniden okur; indeksler kayabilir).

Query Tool arayüzü (Plan 6) için arka uç devir notları: `docs/query-tool-plan6-notes.md`.

## Editör zekâsı testleri (Plan 7)

Arka uç testleri `crates/pgt-query` içindedir; DB'li olanlar `PGT_TEST_URLS` ister (yoksa atlanır) ve listedeki her
sunucuda ayrı çalışır, `scripts/test-matrix.ps1` hepsini PG 10–18'de koşar (2026-10-06 çalıştırması: 488 test geçti, 0
başarısız, 1 `ignored` = Windows Credential Manager testi; tek `cargo test` çalıştırması 9 sunucuya birden bağlanır,
sürüm başına ayrı sonuç satırı yoktur — bir test herhangi bir sürümde başarısız olursa çalıştırma düşer).

| Dosya | Kapsam |
|---|---|
| `src/scope.rs` (birim, sunucusuz) | Kapsam çözümleyici: `FROM`/`JOIN` öğeleri, alias'lar, `AS`, çift tırnaklı ad/küçük harfe katlama, CTE (`RECURSIVE`, `MATERIALIZED`, kolon listesi), alt sorgu/`LATERAL`, `UPDATE … FROM`, `DELETE … USING`, `INSERT … RETURNING`, fonksiyon öğeleri, iç içe/korelasyonlu bloklar, bozuk sözdiziminde kısmi sonuç, yorum/dize içindeki sözcükler |
| `tests/complete.rs` | Plan 5 tamamlama + Plan 7 `Scoped`: alias/tırnaklı ad/`search_path` çözümü (`scoped_resolves_aliases_quoted_names_and_search_path`), CTE ve alt sorgu kolonlarının Parse ile (çalıştırmadan) bulunması, transaction içinde Parse'ın transaction'a ve kilitlere dokunmaması, meşgulken boş liste |
| `tests/check.rs` + `src/check.rs` | Hata denetimi: hiçbir şey çalıştırılmaz (`check_executes_nothing`: DDL/DML/`VACUUM`/`SET` Parse'ta yalnızca ham ayrıştırılır, PG 10–18), açık transaction'da durum/kilit/yan etki yok ve `Failed`'da denetim yok, kilitli tabloda 200 ms'de vazgeçme, denetim sürerken başlayan `run` BUSY almaz, meşgulken boş liste, konumlar Unicode scalar + önceki DDL bağlamında isim hataları bilgi düzeyi, uzun betikte görünür pencere (`CheckTarget`) |
| `src/parse_guard.rs` (birim + DB) | Korumalı Parse: zaman aşımına uğrayan adımın iptal edilip sonucunun boşaltılması, bilinmeyen temizliğin yeniden denenmemesi ve kullanıcı savepoint'inin korunması, savepoint hatasında "bozuk" durum, bilinmeyen `SET lock_timeout` sonrası bekleyen geri yükleme (`restore_lock_timeout`) |
| `src/session.rs` (birim + DB) | Plan 7 ekleri: kullanıcı işlemi arka plan işini (tamamlama/denetim) yola getirir (`user_operation_makes_background_work_yield`; `busy` yalnızca başka kullanıcı işlemi kilidi tutuyorsa, en çok 3 sn bekleme), `lock_timeout`'a dokunan ifadelerin tanınması (`lock_timeout_touching_statements`), doğrulanamayan geri yüklemenin bir sonraki kullanıcı SQL'inden önce uygulanması (`unconfirmed_lock_timeout_restore_is_applied_before_the_next_user_sql`) |
| `tests/format.rs` + `tests/format/*.sql` | Biçimlendirici: 35 altın dosya çifti (`NN_ad.sql` → `NN_ad.expected.sql`), seçenek birleşimleri, korunan içerik bayt bayt aynı, `--` yorumu satırı bitirir, dize devamı, virgül/yorum, **fuzz** (belirteç eşitliği + eşkuvvetlilik, rastgele birleştirilmiş parçalar ve karakter çorbası), derin iç içelik taşma yapmaz, 5 MB üstü reddedilir, `ten_thousand_lines_are_fast` (10.000 satır: release < 200 ms, debug < 2 s) |
| `crates/pgt-core` (birim) | `settings_editor_fields_round_trip_and_old_file_loads`: `AppSettings.checkEnabled` / `format` gidiş-dönüşü, eski `settings.json`'ın açılması, geçersiz biçim seçeneğinde yalnızca `format`'ın varsayılana dönmesi |

Altın dosyaları bilerek yeniden üretmek için: `$env:PGT_BLESS = "1"; cargo test -p pgt-query --test format` (çıktıyı gözle
inceleyin; bu değişken yokken testler karşılaştırır). Yalnızca biçimlendirici (sunucusuz, hızlı):
`cargo test -p pgt-query --test format`; saf Rust süresi için `cargo test --release -p pgt-query --test format ten_thousand -- --nocapture`.
Denetim ve kapsamlı tamamlama testleri için Docker'lı tek sunucu (yukarıdaki "Query Tool arka ucu" tarifi):
`cargo test -p pgt-query --test check --test complete`  (oturum birim testleri için `cargo test -p pgt-query --lib`).

Ön yüz (`bun run test`): `check-model.test.ts`, `format-edit.test.ts` (tablo yukarıda) ve genişletilen `completion.test.ts`
(alias bağlamı, `Scoped` isteği, `statementBounds`). Lint katmanı/biçimlendir komutunun DOM kısmı elle/CDP ile
doğrulanır (`docs/smoke-test.md` "Editör zekâsı").

CDP ile Plan 7 ölçümü notları (Plan 6 yönteminin üstüne): CodeMirror'ın görünüm nesnesine `document.querySelector('.cm-content').cmTile.view`
ile erişilir (bu CodeMirror sürümünde `cmView` değil `cmTile`); büyük belgeyi `view.dispatch({changes: …})` ile tek işlemde yerleştirin —
`Input.insertText` çok satırlı metni satır satır işler ve belge boyutunun karesiyle yavaşlar (293 KB için 23 sn). `window.__TAURI_INTERNALS__.invoke`
sarmalanamaz (Tauri'ye yazılamaz görünüyor); IPC sürelerini `window.fetch` (`ipc.localhost/<komut>`) sarmalayarak ölçün. Ctrl+Shift+F için
`Input.dispatchKeyEvent` `modifiers: 10` (Ctrl 2 + Shift 8), `key: "F"`. Ölçüm betikleri depoda değildir.

## Veri düzenleyici testleri (Plan 16)

Arka uç `crates/pgt-ddl/src/data` altındadır; saf testler (insta anlık görüntüleri: `src/data/snapshots`) sunucusuzdur, Docker testleri `PGT_TEST_URLS` ister ve `scripts/test-matrix.ps1 -Versions 10..18 -SkipPerf` ile PG 10–18'de koşar (sürüme bağlı adımlar atlanır: üretilmiş kolon PG 12+, bölümlü PK PG 11+).

| Dosya | Kapsam |
|---|---|
| `crates/pgt-ddl/src/data/{plan,select,source,model}.rs` (birim) | Plan üretici (INSERT/UPDATE/DELETE, DEFAULT/NULL, hostile değerler, risk), SELECT üretici, anahtar seçimi, model JSON/özel `Debug` |
| `crates/pgt-ddl/tests/data_roundtrip.rs` | Kaynak yükleme (PK/benzersiz/anahtarsız/bölümlü/üretilmiş/kimlik/yetkisiz rol) ve tür gidiş-dönüşleri |
| `crates/pgt-ddl/tests/data_manager.rs` | `DataManager`: bayat `xmin` -> `row_conflict`, kısıt/tetikleyici -> tam geri alma, kilit zaman aşımı, iptal, üretim/kilit kapıları, bölümlü INSERT sürümü |
| `crates/pgt-ddl/tests/logging.rs` | Hücre/anahtar değerlerinin günlüğe düşmediği (yakalama testi) |
| `src-tauri` (data komutları) | `data_load/select/preview/apply/cancel` uçtan uca (testkit `fixture()` yalnız ilk URL'yi kullanır) |

## Nesne diyalogları testleri: Function/Procedure/Trigger/Type/Domain (Plan 18)

Arka uç `crates/pgt-ddl` altındadır; saf testler (insta anlık görüntüleri: `src/build/snapshots`) sunucusuzdur, Docker testleri `PGT_TEST_URLS` ister ve `scripts/test-matrix.ps1 -Versions 10..18 -SkipPerf` ile PG 10–18'de koşar (sürüme bağlı adımlar atlanır: Procedure PG 11+, `OR REPLACE TRIGGER` PG 14+, multirange PG 14+, `BEGIN ATOMIC` PG 14+).

| Dosya | Kapsam |
|---|---|
| `crates/pgt-ddl/src/build/{routine,trigger,pgtype,domain}.rs` (birim) | Saf üreticiler: create/alter/drop anlık görüntüleri, dolar etiketi seçimi, `needs_recreate` tablosu, hostile ad/değerler, sürüm kapıları |
| `crates/pgt-ddl/tests/routine_roundtrip.rs` | Function/Procedure/Trigger: `create → load → eşit`, sabit nokta, `alter(old, new) → load → new`, OR REPLACE sınırları, yeniden kurma, `OR REPLACE TRIGGER` / PG < 14 yeniden kurma, 2BP01, salt okunur yüklemeler |
| `crates/pgt-ddl/tests/type_roundtrip.rs` | Type (enum/composite/range/multirange) ve Domain: gidiş-dönüş, sabit nokta, enum `ADD VALUE` zinciri (PG < 12 transaction dışı + kısmi uygulama), CHECK kısıtları, base/array/shell tipin salt okunur yüklenmesi |
| `crates/pgt-ddl/tests/manager.rs` | Yönetici entegrasyonu: `find_created`, `defaults(…, preset)`, salt okunur kapısı, ipuçları (2BP01/42P13/42809/0A000/42501), sahte `editable` -> `plan_changed` |
| `crates/pgt-ddl/src/lookup.rs` (birim + DB) | `languages` ve `triggerFunctions` açılır listeleri |
| `crates/pgt-ddl/tests/logging.rs` | Gövde/ad/değerlerin günlüğe düşmediği (yakalama testi) |

## Ana paket bütçesi (Plan 21)

`bun run bundle:check` geçici dizine kaynak haritalı bir `vite build` yapar (`dist/` değişmez), `index.html`'in giriş parçasını bulur ve `scripts/bundle-budget.json` ile karşılaştırır: ana paket baytı (`//# sourceMappingURL` yorumu düşülür; `bun run build` çıktısıyla aynıdır), `__vite__mapDeps` girdi sayısı, `modulepreload` adları (`index.html` preload'ları tam olarak `bundle-budget.json` içindeki `htmlPreloads` ile eşit olmalı, şu an `["solid","web"]`; `htmlPreloads`: Plan 21 sonunda yalnız solid/web — lucide `Icon` artık ana pakette), kaynak haritasından VLQ çözülerek kaynak ve paket başına bayt tablosu (ilk 25) ve ana pakete sızan yasak paketler (Kobalte, floating-ui, corvu, …). **Açılış kümesi:** gerçek açılış maliyeti yalnız giriş parçası değil, girişin statik `import` kapanışıdır (`index.html` önyüklemesi); denetim derlenmiş parçalardaki statik `import … from "./x.js"` / `import "./x.js"` / `export * from "./x.js"` ifadelerini (yorum önekliler dahil; `./`, `../` ve `/assets/` belirteçleri çıktı köküne göre çözülür) geçişli izler (dinamik `import()` ve `__vite__mapDeps` hariç); çözülemeyen belirteç, eksik parça dosyası ya da haritasız açılış parçası açık hatayla düşer, toplam baytı ve parça listesini "Açılış kümesi" olarak basar, `startupMaxBytes` tavanını uygular ve yasak paket atfını bu kümedeki her parçanın kaynak haritasında yapar. Çıkış kodu 1: ana paket ya da açılış kümesi tavan aşımı, `enforceForbidden` açıkken (Plan 21 Task 5'ten beri açık) açılış kümesinde yasak paket, preload ihlali, harita yok ya da eşlenen toplam ana baytın %90'ından az. Saf işlevler `scripts/bundle-check-lib.mjs`'tedir ve `scripts/bundle-check-lib.test.mjs` ile `bun run test`'te koşar (vitest `include`'u `scripts/**/*.test.mjs`'i kapsar).

**Sonraki planlar için kural (Plan 21):** ana paket ≤ `mainMaxBytes` ve açılış kümesi ≤ `startupMaxBytes` (`scripts/bundle-budget.json`); tavanlar plan sonunda ölçülen değere çekilir ve sıfır pay bırakır: eklenen her bayt geri ödenmeli ya da tavan o planda gerekçesiyle açıkça yükseltilmelidir; `index.html` preload ⊆ solid/web/Icon (Plan 21 sonunda yalnız solid/web); ana pakette/açılış kümesinde yasak paket (Kobalte, floating-ui, corvu, …) yok. Yeni tembel parça eklenirse boşta ısıtma listesine (`src/app/prefetch.ts`'e `App.tsx` verir) ve elle kontrol listesine eklenir; `prefetch.ts` tembel modülleri içe aktarmaz.

## Yetkiler testleri (Plan 20)

Arka uç `crates/pgt-ddl` altındadır; saf testler (insta: `src/build/snapshots`) sunucusuzdur, Docker testleri `PGT_TEST_URLS` ister ve `scripts/test-matrix.ps1 -Versions 10..18 -SkipPerf` ile PG 10–18'de koşar (sürüme bağlı adımlar atlanır: `MAINTAIN` PG 17+, Procedure PG 11+).

| Dosya | Kapsam |
|---|---|
| `crates/pgt-ddl/src/acl.rs` (birim) | Yetki kataloğu: `privileges_for`/`default_privileges_for`, `acl_supported`, ACL harf eşlemesi, kanonik sıralama |
| `crates/pgt-ddl/src/build/{acl,default_acl}.rs` (birim) | Saf üreticiler: GRANT/REVOKE/`REVOKE GRANT OPTION FOR` farkı ve sırası, CASCADE riski, sahip/PUBLIC kuralları, kendini kilitleme uyarıları, sürüm kapıları, hostile adlar |
| `crates/pgt-ddl/tests/acl_roundtrip.rs` | Nesne ve varsayılan yetki yükleyicileri: `apply → load → beklenen`, sabit nokta, NULL ACL, yabancı veren, kolon ACL'leri, aggregate/salt okunur yüklemeler, `FOR ROLE` 42501, PG 18 LARGE OBJECTS |
| `crates/pgt-ddl/tests/manager.rs` (ACL bölümü) | Yönetici kapıları, 2BP01/42501/42704 ipuçları, uygulama sonrası `ACL_WARNING`, sahte `editable` -> `plan_changed` |
| `crates/pgt-ddl/tests/logging.rs` | Rol adı/yetki/SQL'in günlüğe düşmediği (yakalama testi) |

**Test rolleri:** roller küme geneldir; test rolleri `pgt_acl_rt_<etiket>_<n>` adını taşır ve nesneler benzersiz önekli şemada (`pgt_ddl_rt_<etiket>`) kurulur. Temizlik (`common::cleanup_acl`) başarısız doğrulamadan sonra bile çalışır: önce veritabanı/şema silinir, sonra her veritabanında `DROP OWNED BY` + `DROP ROLE IF EXISTS` ile roller temizlenir.

## Yetkiler ön yüzü testleri (Plan 22)

Tümü `bun run test` (vitest) altında koşar; Docker gerekmez. Arka uç `available` alanı `crates/pgt-ddl/src/acl.rs` birim testlerindedir; `role_not_found` kodu (`NotFound(ROLE_SUBJECT)`, ileti adsız) `crates/pgt-ddl/src/error_codes.rs` birim testindedir.

| Dosya | Kapsam |
|---|---|
| `src/features/designer/acl-grid-model.test.ts` | Izgara modeli: hücre döngüsü (yok → var → devredilebilir), PUBLIC/sahip satırında GRANT OPTION atlama, salt okunur ızgarada döngünün etkisizliği (`cycleCell`), alıcı ekle/kaldır ve yinelenen/boş giriş, PUBLIC sözde satır adı (`granteeLabel`) ve PUBLIC adlı gerçek rol ayrımı |
| `src/app/strings-privileges.test.ts` | Erişilebilir ad metinleri: hücre adı (`grid.cell`: "<alıcı> — <yetki>: <durum>"), bölüm ızgarası adı (`gridName`), PUBLIC sözde adının "PUBLIC" rolünden ayrı olması. Adlar `AclGrid.tsx`'te bu işlevlerle kurulur; bileşenin kendisi (DOM) birim testli değildir (elle kontrol) |
| `src/features/designer/privileges-paths.test.ts` | `aclGridPaths` / `defaultAclGridPaths`: `grants[i]…` ve `sections[i].grants…` hata yollarının hücre/satıra (bölüme), kalanların (`sections[i].baseline` dahil) genel şeride eşlenmesi; aynı hücrede ilk hata kazanır |
| `src/features/designer/default-acl-model.test.ts` | Varsayılan yetkiler: bölüm görünümleri (taban yolu, sahip, salt okunurluk, baseline), düzenleme sonrası her indeksin aynı bölümü taşıması (`<Index>` kararlılığı), rol değişiminde kirli/meşgul taslak kararı |
| `src/features/designer/designer-controller.test.ts` | Variant'lı denetleyici: CASCADE sıfırlama/yeniden önizleme, başarısız rol değişiminde önceki kapsamın geri yüklenmesi (`role_not_found` satır içi hata), rol değişiminde şema/veritabanı yokluğu (`not_found`) → gone, yeniden yüklemede kaybolan rolde bağlı role düşme ve bilgi notu (`aclRoleGone`) |
| `src/features/designer/errors.test.ts` | `role_not_found` → gone sınıfı (nesne/rol sekmeleri); kapı kodu değil |
| `src/features/designer/designer-model.test.ts` | `isObjectDef` koruması: hiçbir `ObjectDef` varyantı `viewer` taşımaz (tür düzeyi; varyant kazanırsa typecheck kırılır) |
| `src/features/designer/designer-open.test.ts` | `aclTabKey` / `defaultAclTabKey` ve `privileges` / `defaultPrivileges` açma kipleri |
| `src/features/explorer/actions.test.ts` | Menü kuralları: `privilegesObject` / `defaultPrivilegesObject` görünürlüğü (ACL türleri, `db`/`sch`), odak hedefleri ve ACL dışı türlerde gizli, kilitte devre dışı |

Elle kontrol: `docs/smoke-test.md` "Yetkiler arayüzü (Plan 22)".

## Fonksiyon gövdesi düzenleyicisi testleri (Plan 23)

Tümü `bun run test` (vitest, `environment: node`) altında koşar; DOM gerekmez. CodeMirror bileşeni (`SqlBodyEditor.tsx`: görünüm, klavye, odak, IME ertelemesi) birim testli değildir — elle kontrol.

| Dosya | Kapsam |
|---|---|
| `src/features/designer/sql-body-model.test.ts` | `separatorOf`, `displayText`, `applyDisplayEdit` (CRLF/LF/karışık satır sonu korunumu), `bodyLanguageMode` (`sql`/`plpgsql` büyük-küçük harf duyarsız → vurgu, diğerleri düz), `displayDiff` (dış değer → belge değişikliği), CodeMirror belge akışı (CRLF gövdede satır ekleme/silme/birleştirme, çok satırlı girinti, aynı metin → aynı ham) |
| `src/features/designer/sql-body-sync.test.ts` | `resyncState` (görünümsüz `EditorState` + `history()`): aynı metinde `null`, dış değer sonrası geri alma geçmişinin sıfırlanması (`undoDepth` 0, `undo` etkisiz), seçimin değişiklikle eşlenmesi; `syncDecision` (yankıda — bileşim sürse de — `noop`, gerçek dış değişiklikte bileşimde `defer`, değilse `apply`) |
| `src/features/inspector/codemirror-setup.test.ts` | Gövde girintisi: `copyIndentColumn` (en yakın boş olmayan önceki satır, sekme genişliği), `bodyIndentColumn` (satırın kendi girintisi; boşsa önceki dolu satır) ve `bodyEditingExtensions` ile görünümsüz Enter (`insertNewlineAndIndent`), düz ve SQL kipinde: ifadenin önünde, ilk satırda baştaki boşlukta, yalnız boşluk satırında, satır başında ve boş satırda |

Paket: `bun run bundle:check` değişmeden geçmelidir (ana paket / açılış kümesi / `__vite__mapDeps` aynı). `@codemirror/commands`'ı `codemirror-setup.ts` dışından ikinci bir tembel tüketiciden içe aktarmak QueryTab ile paylaşılan yeni bir parça böler ve ana paketi büyütür (Plan 23 Task 1'de ölçüldü: +29 B, mapDeps 34 → 35) — düzenleme uzantıları `bodyEditingExtensions()` üzerinden alınır.

Elle kontrol: `docs/smoke-test.md` "Fonksiyon gövdesi düzenleyicisi (Plan 23)".

## Bakım işlemleri arka ucu testleri (Plan 24)

- **Saf üretici** (`crates/pgt-ddl/src/build/maintenance.rs`, insta): her işlem × hedef × seçenek × sürüm; sürüm kapıları (kapının bir altında hata, kapıda serbest), risk/not, tek ifade ve `transactional = false`, düşmanca adlar. `cargo test -p pgt-ddl` (Docker gerekmez).
- **Birim** (Docker'sız): ileti kesme/sınır yardımcıları (`apply.rs`: `clip_field`, `MessageBuf`), `hint_for` bakım ipuçları, `progress_sql`/`progress_counts`, `plan_view`/`read_only_refusal`.
- **Docker** (`PGT_TEST_URLS` ya da `scripts/test-matrix.ps1 -Versions 10..18 -SkipPerf`):
  - `crates/pgt-ddl/tests/maintenance_roundtrip.rs`: yükleyici alanları (geçersiz kümeleme indeksi dahil), her işlemin gerçek etkisi (bölümlenmiş tabloda VACUUM/ANALYZE, PG 14+ REINDEX, PG 15+ CLUSTER USING), `PlanRequest::Maintenance` kapıları (kilitli, bayat hedef, onay), `lock_timeout` 55P03, iptal 57014 ve ilerleme (sınırlı yoklama).
  - `crates/pgt-ddl/src/manager.rs` (`tests::docker`): `messages` toplama/sınırları, arka uç pid'i (yalnız `op = "maintenance"`), iptalde iletiler ve pid temizliği, ilerleme sorgularının aşamaya göre sayaç seçimi (`VALUES` satırlarıyla).
  - `crates/pgt-ddl/tests/logging.rs`: SQL, nesne adı ve ileti metni günlükte yok.
- **Kapanış taramaları:** `rg "tracing::" crates/pgt-ddl/src/build/maintenance.rs crates/pgt-ddl/src/load_maintenance.rs` boş olmalı; `manager.rs` günlük çağrılarında ileti metni geçmemeli.
- Sürüm kapılı atlamalar matris çıktısında sürümle birlikte görünür (ör. PG 10–11'de cluster/create_index ilerlemesi sorgulanmaz, PARALLEL/INDEX_CLEANUP kapı testleri hata bekler).
- Sürüm kapısının sonucu ilerleme testinde zamanlamaya bağlıdır: satır dönerse alanlar tutarlı olmalı, `None` da kabul edilir; sorgu hatasız çalışmalıdır.

Elle kontrol: `docs/smoke-test.md` "Bakım işlemleri arka ucu (Plan 24)".

## Bakım işlemleri ön yüzü testleri (Plan 25)

- `src/features/maintenance/maintenance-model.test.ts`: saf model (işlem×hedef uygunluğu, `opBlocked`, sürüm kapıları, `maintenanceRequest`, PARALLEL kırpma, ilerleme/ileti yardımcıları, WARNING sayımı).
- `src/features/maintenance/maintenance-controller.test.ts`: denetleyici (yükleme, 150 ms önizleme debounce'u, uygulama/iptal, hedefi yeniden yükleme, canlı kilit, ilerleme yoklaması, kapatma onayı).
- `src/features/explorer/actions.test.ts`: "Bakım…" menü öğesinin hedef türlerine göre görünürlüğü.
- `crates/pgt-core/src/connection.rs` (`severity_tests::severity_is_non_localized`): `Notice` önem derecesi yerelleştirilmemiş okunur.
- Paket: `bun run bundle:check` tavanları ölçülen değerdedir (ana 129,476 B / açılış 157,149 B).

Elle kontrol: `docs/smoke-test.md` "Bakım işlemleri arayüzü (Plan 25)".

## Yedekleme arka ucu testleri (Plan 26)

- **Birim** (Docker'sız, `cargo test -p pgt-backup`): ANSI kod sayfası gidiş-dönüşü (`ansi`: 1252/1254 açık kod sayfasıyla `＂`, `－`, Türkçe; sistem ACP'sine bağlı testler ACP'ye göre dallanır), sürüm ayrıştırma ve araç seçimi (`choose_restore` dahil), argüman/ortam üretimi (insta anlık görüntüleri; her format ve seçenek, dışlamalar, düşmanca adlar), format algılama ve `pg_restore -l` ayrıştırma, satır sınıflandırma, ilerleme sayımı, ipuçları, iş kaydı. `src-tauri/src/backup.rs` testleri: kapı sırası, parola kararı, parametreli sayım sorguları, alan yolu eşlemesi (`cargo test -p pg-tools` ya da `cargo test --workspace`).
- **Sahte araç ikilisi** (`crates/pgt-backup/tests/support/fake_tool.rs`, `CARGO_BIN_EXE_pgt-fake-tool`): yürütücü testleri (`tests/runner.rs`, `tests/runner_env.rs`) gerçek PostgreSQL araçları olmadan akış/sınıflandırma, satır sınırları, atomik çıktı, iptal, alıcı gitmesi, ortam temizliği (`PG*`, `LC_ALL`, `LANGUAGE`, `PGPASSWORD`) ve taşıma hatasında korunan geçici çıktıyı sınar. Kod sayfasından bağımsızlık: Windows'ta yürütücü kod sayfasında birebir temsil edilemeyen argümanı/parolayı reddettiğinden kodlama konusu olmayan testlerin yol, ad ve parolaları ASCII'dir; ASCII dışı stderr satırı argv'ye girmeden `--line-hex` ile yazılır. Kodlama davranışı açık kod sayfalı `ansi` testlerinde ve beklentisini sistem ACP'sinden okuyan `best_fit_*` testlerinde sınanır.
- **Araç gerekliliği:** gerçek `pg_dump`/`pg_restore`/`psql` gerekir. `PGT_TEST_PGBIN` en yeni istemci araçlarının `bin` klasörünü verir (örn. `C:\Program Files\PostgreSQL\18\bin`); tanımsızsa Windows'ta varsayılan PostgreSQL 18 yolu denenir, araç yoksa ilgili testler atlanır (çıktıda "atlandı"). Araç bulma testi (`tools.rs`) aynı değişkeni kullanır.
- **Docker** (`PGT_TEST_URLS` + `PGT_TEST_PGBIN` ya da `scripts/test-matrix.ps1 -Versions 10..18 -SkipPerf`; her ikisi yoksa atlanır):
  - `tests/roundtrip.rs`: her formatta yedekle → yeni veritabanına yükle (tablo/satır eşitliği), şema ve tablo kapsamı, `--clean`, `psql -1` hatada geri alma, iptalde geçici dosyanın ve sunucu oturumunun temizliği, yanlış parola ipucu, ASCII dışı veritabanı adı (Windows'ta plan hatası).
  - `tests/roundtrip_log.rs`: günlükte parola, yol ve ad yok.
  - Bilinen: 18 araçları PG < 17 sunucuda `transaction_timeout` nedeniyle geri yüklemeyi başarısız bildirir; bu senaryolar sürüme göre beklenen sonucu doğrular (bkz. spec §5 "Bilinen sınırlar").
- **Kapanış taramaları:** `rg "PGPASSWORD" crates src-tauri` yalnız yürütücüde, argüman üreticide ve testlerde çıkmalı; `rg "tracing::" crates/pgt-backup` alanlarında yol, ad ya da metin içermemeli.

Elle kontrol: `docs/smoke-test.md` "Yedekleme arka ucu (Plan 26)".

## Yedekleme ön yüzü testleri (Plan 27)

vitest ortamı `node`'dur; mantık saf modelde ve denetleyicide tutulur, GUI elle sınanır.

| Dosya | Kapsam |
|---|---|
| `src/features/backup/backup-model.test.ts` | Saf model: kapsam (`backupScopeOf`), önerilen dosya adı ve uzantı değişimi (`suggestFileName`, `swapExtension`), alan yolu ayrıştırma (`splitFieldErrors`), seçenek dışlamaları, kapılar (`canStart`, `restoreGate`, `confirmFlags`), olay uygulama (`applyEvent`: satırlar taşma satırı dahil olduğu gibi tutulur, sınır arka uçtadır; uzun satır), araç seçimi (`toolFor`), geri yükleme sonrası yenilenecek düğümler (`restoreRefreshIds`), `progressView`, `resultView`/ipuçları, `toolAdvice` |
| `src/features/backup/backup-controller.test.ts` | Yedek/geri yükleme denetleyicileri: bağlantı ve `not_connected` yeniden denemesi, plan yenileme ve bayat yanıt, format değişince yol uyarlanması, onayın sıfırlanması, çalışırken kapatma/iptal yarışları, kapalı diyaloğa gelen olay, sonuç sonrası yeniden başlatma, Explorer yenileme |
| `src/features/explorer/actions.test.ts` | `backup`/`restore` menü görünürlüğü ve devre dışılığı (beş tür; sistem, bölüm, bağlı olmayan sunucu, kilit) |
| `src-tauri/src/backup.rs` (`reveal_arg`) | `backup_reveal` argümanı: boşluk/virgül/Türkçe karakter korunur; çift tırnak ve denetim karakteri reddedilir (`cargo test -p pg-tools reveal`) |

- **Paket tavanları:** `bun run bundle:check` ana paket 127,364 B ve açılış kümesi 155,037 B tavanlarıyla (sıfır pay) geçmelidir. Plan 27 aşımı yalnız taşımayla telafi edildi (spec §6 "Telafi kaydı"); tembel parça `BackupDialogs-*.js` ana modülleri içe aktarmaz (metin `strings-backup.ts`).
- **Kapanış taramaları:** `rg "strings-backup" src` yalnız `src/features/backup/*`; `rg "console\." src/features/backup` boş; `rg "@kobalte|plugin-dialog" src/app src/features/explorer src/ipc` yeni sonuç vermemeli.

Elle kontrol: `docs/smoke-test.md` "Yedekleme arayüzü (Plan 27)".

## Görsel EXPLAIN testleri (Plan 28)

- **Birim** (Docker'sız, `cargo test -p pgt-query`): `explain.rs` — EXPLAIN'e uygunluk tablosu, tek ifade kapsamı (`;`/sondaki yorum temizliği, baştaki yorum/ipucu korunur, çok ifade reddi), seçenek sürüm kapıları ve üretilen metin (insta), geri alma koşul tablosu (Idle/InTransaction/Failed × Write/Select); `session.rs` — kapıların sarmalanmış metinde çalışması, bağlantıdan önce ret; `classify.rs` — `EXPLAIN ANALYZE EXECUTE` yazma.
- **Docker** (`scripts/test-matrix.ps1 -Versions 10..18 -SkipPerf`): `crates/pgt-query/tests/explain.rs` — JSON plan ve NOTICE'lar, ANALYZE yazımlarının geri alınması, hata/iptal/`statement_timeout` sonrası geri alma ve `idle` oturum, açık ve başarısız transaction, satır kilitlerinin bırakılması, kilitli/üretim kapıları, kapsam/seçenek kapıları ve meşgul oturum.
- **Fixture üretimi:** `PGT_WRITE_PLAN_FIXTURES=1` ile matris çalıştırılırsa `plan_json_notices_and_fixtures` her sürüm için `src/features/query/fixtures/plan-pgNN.json` yazar; değişiklik commit edilir.
- **vitest:** `plan-model.test.ts` (PG 10/14/17/18 fixture'ları, dahil/özel süre, sapma eşikleri, `Never executed`, `Workers`, COSTS/TIMING OFF, bilinmeyen anahtarlar, bozuk/aşırı derin JSON, `looksLikePlanResult`, 1000 düğüm < 50 ms), `plan-view-model.test.ts`, `explain-model.test.ts` (seçenek kapıları, onay ve tek yeniden deneme), `explain-controller.test.ts` (meşgul/iptal, hata sonrası plan korunması, notlar, geçmiş), `editor-keys.test.ts` (F7/Shift+F7).
- **Kapanış taraması:** `rg -l "strings-plan" src` yalnız `src/features/query` altındaki tembel Query Tool dosyalarını döndürmeli.
- Paket: `bun run bundle:check` tavanları ölçülen değerdedir (ana 128,466 B / açılış 156,139 B; son inceleme düzeltmeleri sonrası).

Elle kontrol: `docs/smoke-test.md` "Görsel EXPLAIN arayüzü (Plan 28)".

## Şema karşılaştırma arka ucu testleri (Plan 29)

Sözleşme: `docs/superpowers/specs/2026-10-31-schema-diff-design.md` §2 ve §6. Karşılaştırma `pgt-diff` crate'indedir; Docker olmayan testler `cargo test -p pgt-diff` ile koşar.

| Dosya | Kapsam |
|---|---|
| `crates/pgt-diff/src/key.rs` | Nesne anahtarı ve eşleştirme: ilişkiler tek ad alanı, fonksiyon/prosedür ad + kimlik imzası, indeks/trigger tablo + ad, tür sınıfları, sıralama |
| `crates/pgt-diff/src/linediff.rs` | Myers satır farkı: eşit/eklenen/silinen satırlar, satır numaraları, 20.000 satır sınırında `None` |
| `crates/pgt-diff/src/normalize.rs` | Normalizasyon ve durum kararı: şema adı çevirisi, yok sayılan alanlar, seçenekler (sahiplik/tablespace/yorum), kolon sırası notu, `Manual` / `LoadFailed` kararları, ACL eşitliği |
| `crates/pgt-diff/src/generate.rs` | Öğe başına aşamalı DDL üretimi (insta snapshot): oluşturma, silme, değiştirme, yeniden kurma, tür değişimi, FK ayırma, yetkiler, `BuildFailed` / `Manual` |
| `crates/pgt-diff/src/script.rs` | Betik birleştirme: aşama sırası, bağımlılık (topolojik) sıralaması, silme sırası, transaction kararı ve uyarısı, başlıkta gizli bilgi olmaması, zaman damgası |
| `crates/pgt-diff/src/registry.rs` | Kayıt defteri: kopya kimlik, `MAX_READY = 8` kırpma, iptal/kapatma/temizleme, eski koruyucunun yeni kaydı silmemesi |
| `crates/pgt-diff/src/run.rs` | `same_side`, bağımlılık çözümleyici, betik/ayrıntı hataları ve `last_script` (sunucusuz) |
| `crates/pgt-diff/tests/list_snapshot.rs` | Docker: liste sorgusu (sürüme göre biçimler, hariç tutulanlar, sıra, bağımlılıklar), şema denetimi, ayrılmış bağlantı + `READ ONLY` transaction, `search_path`, ilerleme, iptal, nesne düzeyi hata |
| `crates/pgt-diff/tests/diff_roundtrip.rs` | Docker: `run_diff` uçtan uca (aşağıda) |
| `crates/pgt-ddl/tests/load_in.rs` | `pgt-ddl` istemci-alan iç yükleyicileri (`load_*_in`) `load` ile aynı sonucu verir; Designer/Inspector davranışı korunur |

`diff_roundtrip.rs` (veritabanları `pgt_diff_<ana sürüm>_<etiket>`):

- **Gidiş-dönüş** (iki biçim: aynı veritabanında `pgt_diff_src` -> `pgt_diff_tgt`; iki ayrı veritabanında aynı şema adı `app`): kaynak fikstür enum / composite / range / domain, `serial` PK + FK, CHECK / UNIQUE / ifade ve kısmi indeks, trigger, aşırı yüklü fonksiyonlar, procedure (PG 11+), `v1 <- v2` görünümleri, MV + indeks, `OWNED BY` dizi ve yorumları içerir; hedefte eksik tablo, kolon tipi / fazla / yeniden adlandırılmış kolon, eksik indeks ve trigger, farklı görünüm / fonksiyon gövdesi / dönüş tipi / domain CHECK'i, enum'da eksik değer (yalnız PG 12+), yalnız hedefte tablo (+ `serial` dizisi) ve yalnız sırası farklı tablo vardır. Beklenen durumlar tablo olarak sabittir; seçilebilen her öğe (yalnız-hedef dahil) seçilir, betik hedefe `batch_execute` ile uygulanır, yeniden karşılaştırma tümüyle `Same` olmalıdır. İlerleme olayları (her tarafta son olay `loaded == total`) ve havuz `search_path`'i de denetlenir.
- **Sıralama** (`script_is_dependency_ordered`): anahtarlar ters sırada verilse de tip < tablo < FK < görünüm zinciri < indeks; silmede bağımlı görünüm önce; aynı şema `same_schema` ile reddedilir (olay yok).
- **Sahiplik/yetki** (`ownership_and_grants_roundtrip`): seçenek kapalıyken fark yok; açıkken `OWNER TO` + GRANT/REVOKE betiği sonrası `Same`. İkinci rol `pgt_diff_rk_own`, test sonunda silinir.
- **Bölümleme:** yalnız kaynaktaki bölümlü üst tablo ve bölüm çocuğu `Manual` (seçilemez, betikte yok, `NotSelectable`).
- **Çapraz sürüm:** `PGT_TEST_URLS`'te ana sürüm 16 ve 13 birlikte varsa `UNIQUE NULLS NOT DISTINCT`'li tablo `BuildFailed` ("PG 15+ gerektirir"); sürümler yoksa `eprintln!` ile atlanır (ör. `-Versions 16` tek başına atlar; `-Versions 10,13,16,18` çalıştırır).
- **Uzantı:** `citext` nesneleri listede yoktur (eklenti yoksa atlanır).
- **İptal ve eşzamanlılık:** 400 tablolu kaynakta ilk ilerleme olayında iptal -> `Cancelled`, alıcının `false` dönmesi de iptal; ardından `idle in transaction` oturum yok. Eksik şema `Schema { Target, Missing }`. İş sürerken `mgr.run` havuz sorgusu başarılı.
- **Günlük:** süreç geneli `tracing-subscriber` yazıcısı; gidiş-dönüş boyunca günlük satırları veritabanı / şema / tablo / sütun adlarını, parolayı ve `CREATE` / `ALTER` / `SELECT` sözcüklerini içermez.
- **Performans** (`#[ignore]`, `diff_perf_500_tables`): taraf başına 500 tablo / 2.000 nesne; süre yazdırılır, ölçülmez (spec §4). Elle:

      $env:PGT_TEST_URLS = "postgres://postgres:PAROLA@127.0.0.1:5432/postgres"
      cargo test -p pgt-diff --test diff_roundtrip -- --ignored --nocapture

- **Hata ayıklama:** uygulanamayan betiğin metni yalnız `PGT_DIFF_SHOW_SQL=1` ile hata iletisine eklenir (varsayılan: eklenmez).

Matris: `powershell -File scripts/test-matrix.ps1 -Versions 10,11,12,13,14,15,16,17,18 -SkipPerf` (en az `-Versions 10,13,16,18`; çapraz sürüm testi 13 ve 16'yı birlikte ister).

Bilinen sınırlar fikstürün dışında tutulur (spec §5, §6.7): yeniden kurulan nesnenin bağımlısı yoktur (görünüm farkı yaprak `v2`'de, dönüş tipi farkı bağımlısız `fmt`'te), kolon tipi farkı görünümün bağlı olmadığı tabloda, enum değeri ekleme PG 12+'ta.

Elle kontrol: `docs/smoke-test.md` "Şema karşılaştırma arka ucu (Plan 29)".

## Hücre görüntüleyici testleri (Plan 31)

Ön yüz testleri `bun run test` (vitest, `environment: node`) altında koşar; Docker gerekmez. Bileşenler (`CellPanel.tsx`, `CellTabs.tsx`, `CellViewers.tsx`: DOM, iframe, CodeMirror görünümü, klavye) birim testli değildir; elle kontrol.

| Dosya | Kapsam |
|---|---|
| `src/features/query/cell-view-model.test.ts` | Uygulanabilirlik (`availability`), kendiliğinden seçim önceliği (`pickFormat`), sütun başına oturum hatırlama, boyut kararları (`sizeVerdict`/`previewAllowed`/`fileActionAllowed`), boş dize -> Metin, seçim işlevlerinin hafızaya yazmaması, metinde `byteLength = charLength`, devre dışı gerekçeleri, `nextTab` klavye gezinmesi |
| `src/features/query/cell-format.test.ts` | `decodeByteaHex` (sınırlı), `formatHtml`/`formatXml`/`reindentJson` (girinti sınırı, `xml:space`, CDATA, DOCTYPE alt kümesi), `previewDoc` (CSP meta, HTML boşluk sınıfı), imza tanıma, `hexTotal` (16 MiB sınırı, çok baytlı metin), `suggestSaveName`, `saveCell` |
| `src/features/query/cell-code.test.ts` | JSON/XML/HTML dillerinin ayrıştırma sözleşmesi (hata düğümü yok), aynı dil için aynı Promise, reddedilen yüklemenin önbellekten çıkıp yeniden denenmesi, `viewerHighlight` |
| `src-tauri/src/cell.rs` (Rust birim) | bytea onaltılık çözme, imza (`is_pdf`), yol bağımsız değişkeni, geçici ad, 24 saatlik süpürme (taşma güvenli), `CellTemp` silme, saf `check_size` (`too_large`), `decode_pdf` (PDF olmayan veri, boyut), `save_decoded` (gidiş-dönüş, geçersiz yol, var olmayan dizinde `io`); `cargo test -p pg-tools cell` |

**Paket tavanları:** `scripts/bundle-budget.json` ana paket 127,333 B, açılış kümesi 155,006 B (sıfır pay); Plan 31 `call` dışa aktarımını `t.query.errorMark` taşıması ve ölü `t.query.tabs.close` anahtarının silinmesiyle telafi etti (spec §7). Kural ve denetim: "Ana paket bütçesi (Plan 21)".

Elle kontrol: `docs/smoke-test.md` "Hücre görüntüleyici (Plan 31)".

## Şema karşılaştırma ön yüzü testleri (Plan 30)

Sözleşme: `docs/superpowers/specs/2026-10-31-schema-diff-design.md` §2.8, §6 ve §7. Tümü `bun run test` (vitest, `environment: node`) altında koşar; Docker gerekmez. Bileşenler (`DiffTabs.tsx`, `SchemaDiffView.tsx`, `DiffList.tsx`, `LineDiffView.tsx`, `SidePicker.tsx`, `ScriptDialog.tsx`: DOM, sanallaştırma, CodeMirror, klavye) birim testli değildir; mantık saf modüllerdedir, bileşenler elle kontrol edilir.

| Dosya | Kapsam |
|---|---|
| `src/features/schema-diff/diff-model.test.ts` | Kategori (sorun durumdan baskın), sayılar ve varsayılan filtre, `tr-TR` katlamalı arama (tablo, imza, tür etiketi), seçim (`initialSelection`, seçilemezde değişmeyen `toggleKey`, `setMany`, üç durumlu `selectAllState`, "N seçili (M görünmüyor)" özeti, sonuç sırasında `selectedKeys`), seçici kuralları (`sameSide`, `compareBlocked`/`scriptBlocked` öncelik sırası, `swapSides`), `entryFromTarget` (şema/veritabanı/tablo), `tabTitle`, `suggestScriptName`, ilerleme, etiketler, `errorText`, `targetBanner`, işaret sütunu |
| `src/features/schema-diff/diff-controller.test.ts` | Denetleyici: açılışta ön seçim ve liste yüklemeleri, bağlantı/`ddlTargetOf` hataları; seçicilerde sıfırlama ve kuşak sayacı (geç yanıt yazılmaz), ↔, bayat sonuç; karşılaştırma (ilerleme, sonuç, seçim, başlık, önceki `diffId`'nin kapatılması, çalışırken ikinci karşılaştırmanın engellenmesi); karşılaştırmadan önce iki tarafın sunucusuna bağlanma (sunucu başına bir kez; `false`/hata → "Sunucuya bağlanılamadı.", bağlanırken kapatma/iptal → `start` yok), `not_connected`/`connection_lost`/`unknown_server` eşlemesi, silinmiş sunucuda kapı, `comparedTarget`; spec §6.8 iptal sırası (ilk olaydan önce hemen bir kez gönderme + ilk olayda bekleyenin gönderilmesi, en çok iki çağrı; olaysız dönüşte düşürme, `cancelled` → "İptal edildi."); ayrıntı (120 ms gecikme, sıra dışı yanıt, önbellek, `moveFocus`); betik (kapılar, gizli seçili anahtarlar, Query Tool'a aktarım, kopyalama, kaydetmede yol içermeyen bildirim, `write_failed`); `diff_not_found` → "Sonuç artık yok"; çalışırken/çalışmıyorken kapatma; `servers()` |
| `src/features/schema-diff/diff-view-model.test.ts` | Görünüm yardımcıları: satır yükseklikleri, satırın erişilebilir adı (`rowAria`), satır farkı sınıfları, not/hata rozeti, "Tümü"/"Görünenler" kutusu (`bulkBox`), seçici listelerinin yükleniyor/gerekçe durumu (`pickerLists`) |
| `src/features/explorer/actions.test.ts` ("schemaDiff (Plan 30)") | Menü: şema (sistem dışı) ve veritabanında görünür, diğer düğümlerde gizli; sıra (`backup, restore, schemaDiff, dropObject`), grup 3, kilitli sunucuda açık, `openSchemaDiff(id)` çağrısı, metin |
| `src/features/query/tabs-store.test.ts` | Fark sekmeleri: her çağrı yeni `s` önekli sekme ve etkinleşme, `isDiffTabId`, kapatma ve yeniden adlandırma |

**Paket tavanları:** `scripts/bundle-budget.json` ana paket 127,314 B, açılış kümesi 154,987 B (sıfır pay; `__vite__mapDeps` 39 girdi). Plan 30'un ana paket artışı (+1,333 B: menü eylemi, sekme deposu, `QueryTabs` bağlantısı, `App` yükleyicisi, `Channel`) Query Tool'un yalnız tembel parçalarca kullanılan saf yardımcılarının ana paket modüllerinden `env-model.ts` (`tx-dialogs` parçası) ve `querytab-model.ts`'e (QueryTab parçası) taşınması ve `tabs-store.ts`'teki yinelenen kimlik/açma kodunun ortak yardımcılara toplanmasıyla telafi edildi (spec §7.3). Fark sekmesinin parçaları (`DiffTabs`, `SchemaDiffView`, `ScriptDialog`) tembeldir ve boşta ısıtma listesinde değildir (ilk kullanımda iner). Kural ve denetim: "Ana paket bütçesi (Plan 21)".

Elle kontrol: `docs/smoke-test.md` "Şema karşılaştırma (Plan 30)".

## Nesne arama testleri (Plan 32)

Sözleşme: `docs/superpowers/specs/2026-11-17-object-search-design.md` §2, §3 ve §7. Rust birim testleri `cargo test -p pgt-catalog --lib` ile, ön yüz testleri `bun run test` (vitest, `environment: node`) altında Docker'sız koşar. Diyalog bileşeni (`SearchDialog.tsx`: DOM, odak, klavye, kaydırma) birim testli değildir; mantık `search-model.ts`'tedir, bileşen elle kontrol edilir.

| Dosya | Kapsam |
|---|---|
| `crates/pgt-catalog/src/search.rs` (Rust birim) | `LIKE` kaçırma (`%`, `_`, `\`), uzunluk sınırı ve boş metin, tür süzgecine ve sürüme (PG10 `proisagg`/procedure yok) göre SQL parçalarının seçimi, tablo/kolon zincirinin ağaç kimlikleriyle eşleşmesi, bölüm zincirinin kök tablonun şemasından geçmesi, türetilmiş tablonun sabit sütun listesi, yabancı tablo bölümü kolonu, view/MV sahibi, şema ve veritabanı düzeyindeki türler |
| `crates/pgt-catalog/tests/search.rs` | Docker (fikstür `tests/fixtures/search.sql`, PG 11+ için `search_pg11.sql`): her sonucun `path` zinciri `list_children` ile yürünür ve `id` son adımın çocuğudur; gizli nesneler (kimlik sequence'ı, iç trigger, tablo satır tipi, dizi tipi) dönmez; bölüm zinciri kök şemadan geçer; `%`/`_` joker değildir; tür süzgeci; sistem nesneleri `show_system` ayarını izler; sıralama (tam eşleşme önce); boş ve 200 karakteri aşan metin |
| `src/features/search/search-commands.test.ts` | `search_objects` parametre adları arka uçla birebir; hata yükünün alanları (`code`, `message`, …) taşınır |
| `src/features/search/search-model.test.ts` | 250 ms gecikme (üç `setQuery` → tek arama), `searchNow`, nesil sayacı (eski yanıt yok sayılır), `toggleKind`/`setAllKinds`, boş sorgu `idle`, 200 karakter sınırı, `not_connected` → bir kez `connect` + yeniden deneme (ikincisinde hata metni, `connect` `false` → hata), `move` sınırları, `setActive` (aralık dışı yok sayılır), yazım/arama sürerken `activeHit` null (Enter eski sonuca gitmez), veritabanı başına bellek içi hafıza |
| `src/features/explorer/controller.test.ts` ("ExplorerController.reveal") | Grup açılır, sunucu bağlanır, zincir sırayla `expand` edilir, düğüm seçilir; ağaç süzgeci temizlenir; yüklü ama eskimiş liste tam bir kez yeniden yüklenir; silinmiş düğümde (en çok bir yeniden yükleme), bağlanamayan ve bilinmeyen sunucuda `false` |
| `src/features/explorer/actions.test.ts` ("searchObjects (Plan 32)") | Menü: veritabanında ve altındaki her düğümde (koleksiyonlar, tablo, kolon, indeks, bölüm, fonksiyon) görünür; sunucu, grup, Roller/Tablespace koleksiyonları ve altlarında gizli; grup 3; kilitli sunucuda açık; `openSearch(id)` çağrısı; metin "Nesne ara…". Mevcut tam menü listeleri `searchObjects`'i Query Tool eylemlerinin ardına alır |

Docker matrisi: `powershell -File scripts/test-matrix.ps1 -Versions 10,11,12,13,14,15,16,17,18 -SkipPerf` (Plan 32 Task 2'de PG 10–18 yeşil; `search.rs` 8 test).

**Paket tavanları:** `scripts/bundle-budget.json` ana paket 126,582 B, açılış kümesi 154,255 B (sıfır pay; `__vite__mapDeps` 42 girdi). Plan 32'nin ana paket artışı (`reveal`, menü eylemi, App kancası ve tembel diyalog yükleyicisi; Plan 32 öncesine göre +1,542 B) yalnız tembel parçaların kullandığı komut sarmalayıcılarının `src/ipc/commands.ts`'ten tembel modüllere taşınmasıyla telafi edildi (spec §7). Arama diyaloğu (`SearchDialog`, `search-model`, `search-commands`, `strings-search`) tembeldir ve boşta ısıtma listesinde değildir. Kural ve denetim: "Ana paket bütçesi (Plan 21)".

Elle kontrol: `docs/smoke-test.md` "Nesne arama (Plan 32)".

## Nesne diyalogları testleri: FDW / Server / User Mapping / Foreign Table (Plan 39a)

Sözleşme: `docs/superpowers/specs/2026-11-19-object-dialogs-remaining-design.md` §14. Birim testleri Docker'sız koşar (`cargo test -p pgt-ddl --lib`; üreticiler `build/{fdw,foreign_server,user_mapping,foreign_table,options}.rs`, hedefler `target.rs`, yönetici kapıları ve ipuçları `manager.rs`, açılır listeler `lookup.rs`).

| Dosya | Kapsam |
|---|---|
| `crates/pgt-ddl/tests/fdw_roundtrip.rs` (Docker) | Dört tür için create → load → eşit, alter sabit noktası, drop → `NotFound`; `postgres_fdw` salt okunur; parolalı server (set/değiştir/clear/rename); **loopback `postgres_fdw`**: somutlaştırılan parola uzak bağlantıda doğru gider (yanlış parola reddedilir); user mapping izin ve gizli anahtar davranışı; foreign table (RENAME/TYPE/varsayılan/kolon ekle-sil; CHECK, INHERITS, PARTITION OF, üretilmiş kolon salt okunur); SQLSTATE sabitleme (`HV00D`, `2BP01`, `42710`, `42501`); açılır listeler; yönetici uçtan uca (`defaults`, `created`, gizli değer, NOTICE sabitleme, kapılar). Her test sonunda yakalanan günlükte işaret/parola yoktur |
| `crates/pgt-ddl/tests/load_in.rs` (Docker) | Dört tür için `load == load_in`; olmayan oid iki yolda aynı `NotFound` |
| `crates/pgt-ddl/tests/logging.rs` (Docker) | `fdw_logging_is_secret_name_and_option_free`: işaret, parola ve seçenek adı/değerleri günlüğe girmez |

Gizli değer işareti yalnız `crates/` altındaki testlerde geçer; önizleme, hash, `Debug`, JSON, hata yükü, anlık görüntü ve günlükte aranır.

Docker matrisi: `powershell -NoProfile -File scripts/test-matrix.ps1 -Versions 10,11,12,13,14,15,16,17,18 -SkipPerf` (bu makinede Windows port dışlaması nedeniyle port tabanı 55600 olan kopyayla; `-PortBase` parametresi `fix/test-matrix-port-base` dalındadır). Plan 39a Task 7'de PG 10–18: 2007 geçti / 0 başarısız.

Elle kontrol: `docs/smoke-test.md` "Nesne diyalogları: FDW / Server / User Mapping / Foreign Table arka ucu (Plan 39a)".

## Nesne diyalogları testleri: Publication / Subscription (Plan 39b)

Sözleşme: `docs/superpowers/specs/2026-11-19-object-dialogs-remaining-design.md` §15. Birim testleri Docker'sız koşar (`cargo test -p pgt-ddl --lib`; üreticiler `build/{publication,subscription}.rs`, gizli değer `secret.rs`, bağlantı maskesi `crates/pgt-catalog/src/mask.rs`, hedefler `target.rs`, kapılar ve ipuçları `manager.rs`).

| Dosya | Kapsam |
|---|---|
| `crates/pgt-ddl/tests/pub_sub_roundtrip.rs` (Docker) | Publication create → load → eşit, alter sabit noktası, drop; Subscription transaction içi varyant (`connect = false`) ve slot varyantı (`wal_level = logical`; çoğaltılan satır somutlaştırılan bağlantının doğru gittiğini kanıtlar); REFRESH ve slotlu DROP transaction dışı; `keepSlot` üçlüsü; PG 17+ failover; PG 16+ `password_required`; okuma izinleri (PG 10–13 kısıtlı rol, `SUB_BY_STATS` yedeği); SQLSTATE sabitleme; yönetici uçtan uca ve kapılar |
| `crates/pgt-ddl/tests/load_in.rs` (Docker) | Publication için `load == load_in`; Subscription `Invalid` |
| `crates/pgt-ddl/tests/logging.rs` (Docker) | `pub_sub_logging_is_secret_name_free`: bağlantı dizgesi, ad, slot, süzgeç ve yorum günlüğe girmez |

Abonelik testleri küme geneli kaynaklar (replikasyon slotları, `pg_stat_subscription`) kullandığından `SUB_LOCK` ile serileşir ve `cleanup_replication` ile (abonelikler → slotlar → veritabanları → roller) temizlenir. Matris kapsayıcıları `wal_level=logical`, `max_replication_slots=20` ve `max_wal_senders=20` ile başlar (`scripts/test-matrix.ps1`); `wal_level` mantıksal değilse slot varyantı atlanır ve çıktıda not düşülür.

Gizli değer işareti yalnız `crates/` altındaki testlerde geçer; önizleme, hash, `Debug`, JSON, hata yükü, anlık görüntü, yüklenen tanım ve günlükte aranır.

Docker matrisi: bu makinede Windows port dışlaması nedeniyle matris, port tabanı 55600 olan bir betik kopyasıyla koşulur (`-PortBase` parametresi ayrı `fix/test-matrix-port-base` dalındadır). Plan 39b Task 7'de PG 10–18: `a335f7d` üzerinde 2075 geçti / 0 başarısız.

Elle kontrol: `docs/smoke-test.md` "Nesne diyalogları: Publication / Subscription arka ucu (Plan 39b)".

## CSV içe/dışa aktarma testleri (Plan 33a)

Sözleşme: `docs/superpowers/specs/2026-11-28-csv-import-export-design.md` §13.

Birim testleri Docker'sız koşar (`cargo test -p pgt-csv --lib`). Kapsamları:
- bölücü (`split.rs`): PG farkları, satır sonları, boş satır, BOM, `\.` koruması (iki alanlı kayıtta kabul edilen her ayırıcıyla tam `\.` satırı çıkmadığı test dahil) ve parça sınırının her bayt konumuna düştüğü özellik testi;
- iş kaydı (`jobs.rs`): iptal/COMMIT yarışı, ön iptal (64 sınırı, 60 s ömür, `cancel_all`);
- çözücüler ve öneriler (`decode.rs`);
- `csv_inspect` (`inspect.rs`);
- doğrulayıcı (`validate.rs`): sabit ileti ve işaret taraması dahil;
- eşleme (`mapping.rs`);
- SQL üretici (`sql.rs`, insta, düşmanca adlar);
- plan ve kapı sırası (`plan.rs`, `gate.rs`);
- CONTEXT ayrıştırıcı, ipucu seçimi, `pg_line_record` ve `rescan_record` (`errors.rs`);
- içe aktarmanın `pump`'ı ve sonuç eşlemesi (`import.rs`);
- `TmpFile` ve dışa aktarma hata eşlemesi (`export.rs`): başarısız `rename`, 32/33 yeniden denemesi (Windows'ta gerçek paylaşım ihlaliyle);
- `Debug` gizliliği (`model.rs`, `error.rs`).

Tauri katmanı `src-tauri/src/csv.rs` içinde test edilir (`error_codes_match_spec_table`).

| İkili | Kapsam |
|---|---|
| `crates/pgt-csv/tests/decode_tables.rs` (Docker) | `encoding_tables_match_pg_convert_from`: yedi tek baytlı tablonun her baytı (0x01–0xFF) `convert_from('\x..'::bytea, enc)` ile karşılaştırılır; PG hatası tablodaki `None`'a eşittir |
| `crates/pgt-csv/tests/validate_pg.rs` (Docker) | `mirrored_cases_are_rejected_by_validator` (saf) ve `validate_format_agrees_with_pg`: `PG_MIRRORED` vakalarının hepsi PG'de de reddedilir (SQLSTATE sürüm başına sabit: 0A000/22023). Kabul edilen 40 kombinasyonun hepsi PG'de `COPY … FROM STDIN` açar |
| `crates/pgt-csv/tests/import.rs` (Docker) | `csv_target` türleri, bayrakları ve rolleri; kimlik/varsayılan/üretilmiş kolonlar; 1234. kayıt hatası (çok satırlı alanlar, başlık, boş satırlar; PG `line N` → kayıt) ve 22P02/23505/23502 ipuçları; TRUNCATE (`ONLY`, bölümler, FK 0A000, başarısızlıkta eski satırlar, ön iptal); ~200 MB dosyada iptal ve kanal kopması (oturum kalmaz); kapılar (`locked` bağlantısız, `\`/`.` ayırıcı, onaylar, `plan_changed`/`file_changed`); `Table` türüyle sequence/indeks oid'i → `CSV_ONLY_TABLE_MSG` |
| `crates/pgt-csv/tests/export.rs` (Docker) | dışa → içe gidiş-dönüş (12 tip, `float8` uç değerleri) ve 12 seçenek temsilcisi, iki yönlü `EXCEPT ALL`; WIN1254 baytları ve LATIN5 22P05; kayıt sayımı ve dosya baytları (LF, NULL/`""`); `ONLY`, bölümlü tablo, üretilmiş kolon; 2 M satırda iptal; kapılar (`\`/`.` ayırıcı, ön iptal: hedef ve `.tmp` oluşmaz) ve kilitli sunucu; SELECT yetkisiz rol |
| `crates/pgt-csv/tests/matrix_extra.rs` (Docker) | yetki (INSERT yetkisiz → `invalid_request`, sequence `USAGE` ve TRUNCATE → 42501) ve RLS; 55P03 kilit zaman aşımı; salt okunur veritabanı varsayılanının ezilmesi; LATIN1/WIN1254 dönüşümü, 22021 ve 22P05; `\.` satırları; bölüm hedefleri (23514); karşılaştırmalı bölücü (istemci izdüşümü = ham `copy_in`); yerelleştirilmiş CONTEXT (yerel yoksa `C`) |
| `crates/pgt-csv/tests/logging.rs` (Docker) | `csv_logging_is_name_and_value_free`: ayrı ikilidir, çünkü süreç çapında yakalayıcı kullanır. Önizleme, hedef, plan, içe ve dışa aktarma günlüğünde ve nesnelerin (içe aktarma olayları dahil) `Debug` çıktısında tablo, kolon, yol ve değer işareti ile `COPY ` yoktur. Önizleme, hedef, plan ve komut hatası satırlarının yakalandığı olumlu olarak denetlenir |

- **Bellek sayacı (saf, B7):** 1 GB'lık Docker akışı yerine saf akışlar kullanılır.
  - `split.rs` `memory_bound_independent_of_size`: 8 ve 64 MiB, dört yapılandırma (kötü hizalanmış `\.` akışları dahil).
  - `import.rs` `pump_memory_bound_independent_of_size`: 8 ve 128 MiB.
  - İkisi de en büyük çıkış parçasının boyuttan bağımsız olduğunu ve `OUT_MAX`'ı (256 KiB) aşmadığını doğrular.
  - Bölücü testi debug derlemede yaklaşık 20 sn sürer.
- **Büyük dosyalar test içinde üretilir.** İptal testinin ~200 MB'lık dosyası ve hata satırı fikstürü `TempDir`'de yazılır, test sonunda silinir. Depoda büyük fikstür yoktur. Eşleme vaka tablosu `crates/pgt-csv/tests/fixtures/mapping_cases.json`'dur; 33b vitest'i de aynı dosyayı okur.
- **Docker ortamı:**
  - Testler `PGT_TEST_URLS` olmadan atlanır.
  - Her test sürüm başına ayrı bir veritabanı (`pgt_csv_<sürüm>_<etiket>`) açar ve panikte de siler. Test rolleri (`pgt_csv_role_*`) `cleanup_with_roles` ile önce veritabanı, sonra rol sırasıyla silinir.
  - Test panik iletileri SQLSTATE ve sayı yazar; değer, ad ve parola yazmaz.
- **Matris:**
  - Bu makinede Windows port dışlaması (55333–55532) nedeniyle matris, port tabanı 55600 olan bir betik kopyasıyla koşulur. Kopya depo dışındadır ve commit edilmez.
  - `-PortBase` parametresi ayrı `fix/test-matrix-port-base` dalındadır ve birleşmedi.
  - Plan 33a Task 9'da PG 10–18 (`-SkipPerf -NoFailFast`): `744d988` üzerinde 79 ikili, 2241 geçti / 0 başarısız / 2 yok sayıldı. pgt-csv: lib 135, `decode_tables` 1, `export` 6, `import` 6, `logging` 1, `matrix_extra` 8, `validate_pg` 2.
  - Task 10 yalnız belge içerdiğinden matris yeniden koşulmadı.
  - Son düzeltme turu (`a18f6b4`): 80 ikili, 2259 geçti / 0 başarısız / 2 yok sayıldı. pgt-csv: lib 153, `decode_tables` 1, `export` 6, `import` 6, `logging` 1, `matrix_extra` 8, `validate_pg` 2.
- **Kapanış taramaları:**
  - `rg "tracing::" crates/pgt-csv/src/{split,decode,validate,mapping,sql,errors,inspect,gate,plan}.rs` boştur. Günlüğü yalnız `lib.rs`, `import.rs` ve `export.rs` yazar.
  - `crates/pgt-csv` `PROGRAM` ya da sunucu dosyası (`FROM '`/`TO '`) üretmez. Eşleşmeler yalnız `sql.rs`'teki belge yorumu ve test iddiasıdır.
  - `copy_in`/`copy_out` yalnız `import.rs`/`export.rs`'tedir.
  - `snapshots/` içinde `pgt_csv_deger_k4` yoktur.
  - `export.rs`'te `check_target`'ın `map_err`'i yalnız `EXPORT_TARGET_MSG` üretir.
  - Ön yüz Plan 33a bindinglerini içe aktarmaz. Desen, Query Tool'un önceden var olan `CsvOptions`/`CsvDelimiter` türlerini dışlar (spec §13.8).
  - `git diff main --stat -- src/ ':!src/ipc/bindings'` boştur.

Elle kontrol: `docs/smoke-test.md` "CSV içe/dışa aktarma arka ucu (Plan 33a)". GUI maddeleri Plan 33b'dedir.

## CSV içe/dışa aktarma ön yüz testleri (Plan 33b)

Hepsi vitest'tir (`npm run test`), Docker gerektirmez; bileşen DOM testi yoktur (jsdom/happy-dom yok), GUI davranışı `docs/smoke-test.md` "CSV içe/dışa aktarma (Plan 33b)" bölümündedir. Sözleşme: spec `2026-11-28-csv-import-export-design.md` §13 ve §14.

- **Model dosyaları (saf, Solid içe aktarmaz):** `src/features/csv/csv-format-model.test.ts` (Rust `validate_format` aynası, ileti ve öncelik sırası, `\`/`.` ayırıcı, NULL kuralları, `validateExport` BOM kuralı), `csv-mapping-model.test.ts`, `csv-gate-model.test.ts` (`canStart`, `startFlags`, `gateKey`, gerekçe sırası), `csv-result-model.test.ts` (içe/dışa aktarma sonuç görünümleri, hatalı kayıt paneli, geç iptal metni), `csv-live.test.ts`, `csv-format-text.test.ts`, `csv-commands.test.ts` (IPC bağımsız değişken adları), `csv-memory.test.ts`.
- **Denetleyiciler (Solid sinyalli; dosya başında `vi.mock("solid-js", …)` ve sahte zamanlayıcı):** `csv-import-controller.test.ts` (açılış, `pickFile` ve öneri, 200 ms gecikmeli önizleme ve nesil sayacı, eşleme kurulumu, 150 ms plan, onay sıfırlama, her başlatmada yeni `jobId`, `not_connected` yeniden denemesi, `file_changed` / `plan_changed`, ön iptal, kapatma sorusu, `dispose`) ve `csv-export-controller.test.ts`.
- **Ortak eşleme vakaları:** `csv-mapping-model.test.ts` `crates/pgt-csv/tests/fixtures/mapping_cases.json` dosyasını **kopyalamadan** (`?raw` içe aktarımı; `@types/node` yoktur) okur ve 13 vakanın hepsini `autoMapByName` / `mapByOrder` ile Rust `mapping.rs`'in beklentileriyle karşılaştırır; vaka sayısı 13'ten azsa başarısızdır. Fikstürü değiştiren Rust PR'ı vitest'i de çalıştırmalıdır.
- **Eşlik testleri (kopyalanan yardımcılar özgünlerine bağlıdır; rolldown parça düzeni nedeniyle kopyadırlar, spec §14.2):** `csv-file-name.test.ts` ↔ `src/features/query/export.ts` (`defaultFileName` / `sanitizeFileBase`; aynı tablo girdi/çıktıları ve 10+ girdide çıktı eşitliği), `csv-visible.test.ts` ↔ `src/features/data/data-apply-model.ts` (`visibleControls`). Özgün modüller yalnız test dosyasından içe aktarılır.
- **Menü ve yönlendirme (ana paket):** `src/features/explorer/actions.test.ts` (tablo, sistem dışı, bölüm altında da; kilitte içe aktarma kapalı, dışa aktarma açık; görünüm / MV / yabancı tablo / sistem tablosunda yok), `menu-labels.test.ts`, `src/features/backup/job-route.test.ts` (`routeJob`: tam olarak bir diyalog açık), `src/features/search/search-reveal.test.ts` (telafi A: taşınan 6 `reveal` testi + `ROOT === ""` sabitlemesi).
- **Paket:** `npm run bundle:check` (tavanlar 124,734 / 152,407; `__vite__mapDeps` 44) ve spec §14.2'deki kapanış grep'leri.

## Bağımlılıklar arka uç testleri (Plan 41)

`crates/pgt-catalog` içinde; spec `2026-11-29-dependencies-design.md` §3 ve §7.

- **Birim testler (Docker gerektirmez):** düğüm → hedef eşlemesi (`target_of`), bağımlılık türü tablosu (`dep_type`, `is_hidden`), bellek içi graf üzerinde BFS (`walk`: derinlik, döngü, satır sınırı, hata yayılımı), sıralama ve özet satırları.
- **Entegrasyon testleri** (`crates/pgt-catalog/tests/deps.rs`, `PGT_TEST_URLS` ile; yoksa atlanır): ayrı `pgt_deps_fixture` ve `pgt_deps_other` veritabanları ile `pgt_dep_role` rolü kurulur (`tests/fixtures/deps.sql`). Ortak `pgt_fixture` kirlenmez. Sürüm matrisi: `scripts/test-matrix.ps1` (PG 10–18).
- **Katalog OID doğrulaması:** `deps::catalog_oids()` listesindeki her OID, her sürümde `'<ad>'::regclass::oid` ile karşılaştırılır.

## Bağımlılıklar ön yüzü testleri (Plan 42)

`src/features/inspector/` içinde; spec `2026-11-29-dependencies-design.md` §2.8, §3 ve §8. Bileşen DOM testi yoktur; `DepsView` ve Inspector bağlantısı GUI'de elle denenir (`docs/smoke-test.md` "Bağımlılıklar (Plan 42)").

- **`deps-kinds.test.ts`:** `hasDeps` 53 `NodeKind`'ı kapsar; sunucu, sunucu grubu ve her koleksiyon için `false`, kalan 25 tür için `true`. `shownTab` desteklenmeyen düğümde bağımlılık sekmelerini Özellikler'e düşürür, diğer durumlarda değeri olduğu gibi bırakır.
- **`deps-model.test.ts`:** `requestNeeded` (veritabanının bağımlıları istenmez), `cascadeAllowed` (veritabanı, rol, tablespace hariç), `current` (kimlik ve `cascade` eşitse değer, aksi halde `undefined`), `visibleRows` / `hiddenCount`, `moveSel` (seçim yokken, sınır, Home / End, boş liste), `canReveal`, `typeText` / `nameText` / `depText` (özet satırı dahil), `notes` ve `hiddenPref` (sekme türü başına bağımsız, oturum boyunca).
- **`deps-commands.test.ts`:** `objectDependencies` / `objectDependents` IPC parametre adları arka uçla birebir; hata yükünün alanları taşınır.
- **`deps-reveal.test.ts`:** ağaçta gösterme kopyası ve `serverIdOf` (tablo → sunucu, sunucunun kendisi, bilinmeyen kimlik ve sunucu atası olmayan düğüm → `null`).
- **Eşlik testi:** `deps-reveal.ts` içindeki `revealNode`, `features/search/search-reveal.ts`'in birebir kopyasıdır (iki tembel parçanın ortak modülü ayrı bir ortak parça doğurur). `search-reveal.test.ts` senaryoları iki gerçeklemeye de koşturulur: aynı ağaç, aynı çağrılar, aynı dönüş ve aynı `listChildren` çağrı sayısı. Kopya ayrışırsa bu test düşer. Test dosyası bilerek `search-reveal`'i değer olarak içe aktarır (yalnız test; pakete girmez).
- **Paket (`npm run bundle:check`):** tavanlar değişmedi, 124,734 / 152,407 B. Ölçülen: ana paket **124,692 B**, açılış kümesi **152,365 B** (pay 42 B), `__vite__mapDeps` **45** (önce 124,734 / 152,407 / 44). Tek yeni tembel parça `inspector-views-*.js` (DepsView + PropertiesView / PropertiesPanel). `deps-*`, `strings-deps-*`, `search-reveal-*` ve `copy-*` parçası **yoktur**; böyle bir parça çıkarsa ortak modül ya da simge ayrı parçaya bölünmüş demektir (Karar 7 / 8 ihlali).
- **Karar 8 denetimi:** `rg -n 'from "\.\./(search|explorer)/' src/features/inspector/Deps* src/features/inspector/deps-*` üretim modüllerinde yalnız `import type` satırları göstermelidir (`DepsView.tsx`, `deps-reveal.ts`); değer içe aktarımı yalnız `deps-reveal.test.ts`'tedir.
- **Telafi (Plan 42):** Inspector'a iki sekme ve `notify` eklenmesi ana paketi +410 B aştı. Uygulanan telafi "C1": `PropertiesView` `inspector-views.ts` ile tembel; DDL "Kopyala" düğmesi (`DdlCopy`) `DdlView` parçasına taşındı (lucide `Copy` simgesi Inspector'da kalır, `children` olarak geçer; simge taşınınca ayrı bir `copy-*` ortak parçası doğdu); Özellikler panelinin `Switch`'i tembel `PropertiesPanel`'e taşındı. Kural ve denetim: "Ana paket bütçesi (Plan 21)".

## Editörde arama testleri (Plan 43)

`src/features/inspector/`; spec `2026-11-29-editor-search-design.md` §7. Panel DOM'u, odak ve tema GUI'de elle denenir (`docs/smoke-test.md` "Editörde arama (Plan 43)").

- **`editor-search.test.ts` (9 test):** 15 Türkçe ifade ve `$` yer tutucusu; paket kaynağındaki her `phrase(...)` anahtarının çevrili olması (satıra git hariç; paket güncellenince kırılır); kısayollar yalnız `Mod-f`, `Mod-h`, `F3` (shift var), `Escape`, hepsi `editor search-panel` kapsamında ve `stopPropagation` ile, `preventDefault` Esc dışında `true` (Esc'te tanımsız: bayraklar tuş başına birleşir); Sorgu Aracı uygulama kısayollarıyla kesişim yok; paket yüklenmeden Esc saplaması `false` döner (başka saplamanın `run`'ı bu dosyada çağrılmaz, yoksa modül yüklenir); `installSearchEffect` yuvayı yalnız boşken kurar ve kurulunca arama durumu çalışır; `SEARCH_COMMANDS` paket komutlarına bağlı; salt okunurda Tümünü değiştir etkisiz; parça koruması: yedi editör modülü (`codemirror-setup.ts`, `query/editor.ts`, `query/cell-code.ts`, `SqlBodyEditor.tsx`, `DdlView.tsx`, `designer/SqlPreview.tsx`, `schema-diff/ScriptDialog.tsx`) `?raw` kaynağında `@codemirror/search` ya da `editor-search`'ü statik (yan etkili ve `.ts`/`.js` uzantılı biçimler dahil) içe aktarmaz; `codemirror-setup.ts` çalışma zamanı `searchLoad ??= import("./editor-search")` içerir (tür konumundaki `typeof import(...)` sayılmaz). Başarısız parça yüklemesinden sonra yeniden deneme (`searchLoad` sıfırlanır) birim testli değildir (dinamik `import()` taklidi gerekir); elle/gözle doğrulanır.
- **`codemirror-setup.test.ts` (Plan 43 bölümü):** `focusableReadOnly` içeriğe `tabindex="0"` verir.
- **Paket:** tavanlar değişmedi; ana paket 124,705 B, açılış 152,378 B, mapDeps 45; tek yeni parça tembel `editor-search-*.js` (~16,7 KB). `@codemirror/search` statik içerilirse CodeMirror çekirdeği yeni bir paylaşılan parçaya bölünür (ana +35 B, tavan aşılır); paket yalnız `editor-search.ts`'ten ve yalnız `codemirror-setup.ts`'in dinamik `import()`'uyla yüklenir.
