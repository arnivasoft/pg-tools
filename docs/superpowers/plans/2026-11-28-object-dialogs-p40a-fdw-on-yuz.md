# Nesne Diyalogları — FDW / Foreign Server / User Mapping / Foreign Table Arayüzü (Plan 40a) Uygulama Planı

> **Ajan çalıştırıcılar için:** ZORUNLU ALT-BECERİ: superpowers:subagent-driven-development (önerilen) ya da superpowers:executing-plans ile görev görev uygulayın. Adımlar `- [ ]` ile izlenir.

**Hedef:** Plan 39a arka ucunun üstüne Grup C'nin ilk dört türünün **arayüzü**: Explorer'dan **Foreign Data Wrapper** (`fdws` koleksiyonu, `fdw:` düğümü), **Foreign Server** (`fservers`, `fsrv:`), **User Mapping** (`umaps`, `um:`) ve **Foreign Table** (`ftables`, `ftbl:` + kolon düğümleri) için **Oluştur… / Düzenle… / Yeniden adlandır… / Sil…** (User Mapping'de Yeniden adlandır **yok**; foreign table kolonunda yalnız **Düzenle…**); tembel formlar (`FdwForm`, `ForeignServerForm`, `UserMappingForm`, `ForeignTableForm`), ortak **`OptionsEditor`** (genel `OPTIONS` satır düzenleyicisi), ortak **gizli değer alanı** (`SecretField`) ve denetleyicinin parola isteminin Server / User Mapping / Subscription'a genişletilmesi, silme seçenekleri (FDW/Server/Foreign Table CASCADE; User Mapping CASCADE'siz), uygulama sonrası yenilemeler ve elle kontrol listesi. Rust değişikliği **yoktur** (sözleşme boşluğu bulunursa düzeltilmez, raporlanır).

**Mimari:** Plan 11/13/15/19/35/37 kalıbı aynen: istemci SQL üretmez, `ObjectDef` düzenler; mantık saf modüllerde (`secret-model.ts`, `options-model.ts`, `fdw-model.ts`, `foreign-table-model.ts`), Solid bileşenleri ince; metinler tembel modüllerde (`src/app/strings-fdw.ts` yeni; gizli alan ve kapı metinleri mevcut tembel `strings-designer.ts`'e). Ana pakete yalnız menü görünürlüğü (`ddl-kinds.ts` dört tür, `actions.ts` iki küçük koşul) girer ve **aynı görevde adı konmuş telafiyle** karşılanır. Açıcı (`designer-open.ts`), yenileme (`refresh-model.ts`) ve denetleyici (`designer-controller.ts`) tembel parçadadır.

**Teknoloji:** SolidJS, Tailwind 4, vitest (env `node`), mevcut designer çerçevesi (`designer-controller`, `SqlPreview`, `ApplyBar`, `FormParts` — `FieldRow`, `OwnerSelect`, `CommentField`, `FreeSqlNote`, `CheckRow`, `createFocusOnRequest` —, `ReadOnlyReasons`, `RowList`, `TypeInput`, `DropDialog`/`drop-controller`).

**Spec:** `docs/superpowers/specs/2026-11-19-object-dialogs-remaining-design.md` — §1 kararlar (özellikle ana paket kuralı), §4.2 diyaloglar, §5 arayüz, §6 güvenlik, §7 test, §13 Plan 38 düğüm kimlikleri; **§14 "Plan 39a sözleşme notları" ve §15.4 (gizli bağlantı sözleşmesinin ön yüz maddesi) bağlayıcıdır** (§4.2 taslağından ayrıldığı yerde §14 geçerlidir). Önceki arayüz planları: `docs/superpowers/plans/2026-11-20-object-dialogs-p35-policy-tablespace-on-yuz.md`, `docs/superpowers/plans/2026-11-20-object-dialogs-p37-partition-on-yuz.md` — burada tekrarlanmayan Global Constraints maddeleri geçerlidir.

## Bölme kararı (Plan 40 → 40a + 40b)

Plan 40'ın tamamı altı form (ikisi — Foreign Table ve Publication — kendi içinde satır listesi + iç içe liste taşıyan büyük formlar; Subscription ~20 alan ve sürüm kapısı taşır), ortak `OptionsEditor`, gizli değer altyapısı, silme diyaloğuna yeni bir seçenek (`keepSlot`), iki ayrı menü kancası telafisi ve iki ayrı elle kontrol bölümüdür. Önceki ön yüz planları bir–iki formu 5 görevde taşıdı (Plan 35: 2 form; Plan 37: 1 form + ayırma diyaloğu). Tek planda yaklaşık 12–13 görev, tek dalda büyük bir inceleme yüzeyi ve tek ölçümde iki telafinin karışması demektir. Ayrıca iki aile birbirinden bağımsızdır: Publication/Subscription `OptionsEditor` kullanmaz, FDW ailesi `keepSlot`/`refreshPublication` kullanmaz; ortak olan yalnız gizli değer altyapısıdır ve o 40a'da kurulur. Bu yüzden:

- **Plan 40a (bu belge):** FDW, Foreign Server, User Mapping, Foreign Table + `OptionsEditor` + gizli değer altyapısı (Subscription bağlantı dizgesi dahil, model ve denetleyici düzeyinde) + bu dört türün silme seçenekleri.
- **Plan 40b (kapsam notu sonda):** Publication, Subscription formları, silme diyaloğunda "Slotu bırakarak sil" (`keepSlot`), `refreshPublication` alanı, PG 10–13 kısıtlı rolde satır içi yetki hatası, kendi menü kancası ve kendi adı konmuş telafisi.

## Kararlar

1. **Menü (ana paket):** `DDL_OBJECT_KINDS`'e `"foreignDataWrapper", "foreignServer", "userMapping", "foreignTable"` (NodeKind adları bindings'te doğrulandı); `DDL_CREATE_COLLECTIONS` türetilmiş kalır (`foreignDataWrapperCollection`, `foreignServerCollection`, `userMappingCollection`, `foreignTableCollection` kendiliğinden gelir). `publication`/`subscription` **bu planda eklenmez** (40b). `ACL_KINDS`, `MAINTENANCE_KINDS`, `BACKUP_KINDS`, `DEFAULT_ACL_KINDS` değişmez (FDW/server/foreign table yetkileri Plan 20 matrisinde yoktur — spec §14.8). Kilitli sunucuda mevcut `disabledReason` kuralı aynen.
2. **User Mapping'de Yeniden adlandır yok:** `actionsFor` `renameObject`'i `node.kind !== "userMapping"` iken ekler (spec §4.2: "Ad yoktur"). Açıcı savunma olarak `rename` + `user_mapping` hedefini `tdes.open.none` ile reddeder.
3. **Foreign table kolonunda Düzenle…:** `ownedByTable` ilk sahibi `table` **ya da** `foreignTable` olan kolonu kabul eder (spec §14.5 hedef tablosu `…/ftbl:O/col:A` → `focus = Column { id: A }`). Kısıt satırı foreign table'da yoktur (Plan 38 ağacı kolonları listeler); `isTableRowKind` değişmez. Kolon düğümünde Sil/Yeniden adlandır yoktur (mevcut `rowInTable` kuralı).
4. **Oluşturma bağlamı:** Server ve User Mapping oluşturmada `CreateContext.parentOid` arka ucun `ddl_target_of` sonucundaki `target.create.context`'ten gelir (spec §14.5: `fservers` → `parentOid = F`, `umaps` → `parentOid = S`); arayüz kimlik ayrıştırmaz, bağlamı **olduğu gibi** `openCreate` → `ddlDefaults`'a taşır (mevcut akış; yalnız test eklenir). Foreign Table `schemaOid` aynı yoldan.
5. **Gizli değer türleri (tek karar noktası):** saf `secretKindOf(def)` → `"rolePassword"` (role, `password === "set"`), `"optionPassword"` (foreign_server / user_mapping, `password === "set"`), `"connection"` (subscription, `connection === "set"`), aksi halde `null`. Denetleyicinin `setSecret` kabulü ve `editDef`'in `forgetSecret` koşulu bu işleve bağlanır (spec §14.4 ve §15.4 ön yüz maddeleri). Subscription kolu 40a'da modele ve denetleyiciye girer (form 40b'de), böylece altyapı tek yerde kalır.
6. **Gizli alan biçimi:** Server/User Mapping parolası ve (40b) bağlantı dizgesi **tek satırlık** `type="password"` alanıdır (`autocomplete="new-password"`, `spellcheck={false}`, `autocapitalize="off"`); rol parolasının iki alanlı biçimi değişmez. Gerekçe: spec §15.4 "tek satır" der; uzak sunucu parolasındaki yazım hatası kendini kilitleme değildir, yeniden girilerek düzeltilir (pgAdmin de tek alan kullanır). Yerel denetim (engelleyici değil, yalnız ileti; değer yankılanmaz): boş → "Değer boş olamaz.", NUL → "Değer NUL karakteri içeremez.", UTF-8 bayt sınırı aşımı (parola 1024, bağlantı 8192) → "Değer çok uzun." Geçersiz değer denetleyiciye **verilmez** (`setSecret(null)`), dolayısıyla kapı `password` nedeniyle kapalı kalır.
7. **Parola niyeti seçimi:** `secretChoices(mode, passwordSet)`: create → `keep` ("Parola yok"), `set` ("Parola ayarla"); alter → `keep` ("Değiştirme"), `set` ("Yeni parola"), `clear` ("Parolayı kaldır") **yalnız `passwordSet === true` iken** (aksi halde arka uç "Tanımlı parola yok." alan hatası verirdi). Alter'da durum satırı: "Parola tanımlı" / "Parola tanımlı değil" (`passwordSet`; salt okunur alan, form yazmaz).
8. **Gizli değerin yaşam döngüsü (Plan 15 kalıbı, değişmez):** değer yalnız `SecretField`'in yerel sinyalinde ve denetleyicinin tepkisiz `secrets` haritasındadır; yalnız `ddl_apply`'ın `options.password` alanıyla gider (`applyOptionsFor` zaten yalnız `planHasRedacted` iken yazar). Silinir: başarılı uygulama, yeniden yükleme, sekme kapanışı (denetleyici `close` + bileşen `onCleanup`), sekme düşmesi (`markDown`), niyetin `set` dışına çıkması. Modele, `PlanRequest`'e, kirli karşılaştırmasına, önizleme isteğine, bildirime, `console.*`'a, `localStorage`/`sessionStorage`'a girmez. Önizleme arka ucun maskeli metnini gösterir (`********`); "Kopyala" ve "Query Tool'da aç" `scriptActionsEnabled` ile planda herhangi bir `redacted` ifade varken kapalıdır (mevcut tek karar noktası; yalnız test eklenir).
9. **Kapı metni türe göre:** `ApplyBar` `blocked: "password"` gerekçesini `secretGateText(kind)` ile seçer: rol → mevcut "Parolayı iki alana aynı girin.", `optionPassword` → "Parolayı girin.", `connection` → "Bağlantı dizgesini girin." (metinler `tdes.gate.secret*`). `role_password_missing` reddi (`errors.ts` `passwordMissing`) metni değişmez ("Parola gönderilmedi; …" seçenek parolası için de doğrudur; bağlantı dizgesi metni 40b'de).
10. **Genel seçenekler (`OptionsEditor`):** satır = ad + değer (değer düz metin; gizli değildir, çünkü gizli adlar bu listede yazılamaz). Ekle sona yazar (`original: null`), Sil satırı çıkarır; silinen **yüklü** satırlar "Kaldırılacaklar" listesinde "Geri al" ile döner (`SettingsEditor` kalıbı). Yüklü satırın adı değişirse not: "Ad değişince seçenek kaldırılıp yeniden eklenir." (spec §14.1 `original` kuralı). Sıra değişikliği yoktur (fark ada göredir). İstemci uyarıları **engellemez** (asıl doğrulama arka uç alan hatası): boş ad, `=` içeren ad, yinelenen ad (büyük/küçük harf duyarlı), gizli anahtar adı (`isSecretOptionName`), değerde NUL, değer > 8192 bayt. Gizli anahtar iletisi kapsama göre: Server/User Mapping → "Parola için parola alanını kullanın."; FDW / Foreign Table / kolon → "Gizli seçenekler buradan düzenlenemez." (spec §14.1 iletileriyle birebir). `=` denetimi gizli anahtar denetiminden önce yapılır (arka uç sırası).
11. **FDW handler/validator:** `fdwHandlers` / `fdwValidators` lookup'ından `select`; seçenek etiketi `şema.ad`, ilk seçenek "(yok)" → `null`; seçim `ProcRef { schema: item.detail, name: item.value }` yazar (birleşik metin ayrıştırılmaz — spec §14.1). Yüklü `ProcRef` lookup'ta yoksa seçenek olarak korunur. Alter'da değişim varsa not "Yıkıcı: …" (spec §14.3 not metinleriyle aynı, `fdwHandlerNotes`). Create/alter üstünde bilgi notu "FDW oluşturmak ve değiştirmek süper kullanıcı yetkisi ister." (42501 ipucu arka uçtan da gelir).
12. **Server:** `fdw` salt okunur metin (bağlamdan); `serverType` yalnız create'te düzenlenir (alter'da salt okunur metin, boşsa `—`, ipucu "Tür değiştirilemez; yeniden oluşturun."); `version` metin (boş → `null` → alter'da `VERSION NULL`); ipucu "postgres_fdw server'ında parola user mapping'de tutulur; server'da `password` geçersiz seçenektir (HV00D)."
13. **User Mapping:** `server` salt okunur; `role` create'te `select` ("PUBLIC" → `null` + `roles` lookup'ı, `public` adı öğe olarak sunulmaz), alter'da salt okunur metin ("PUBLIC" ya da rol adı). Ad/sahip/yorum alanı yoktur. "seçenekler okunamadı (yetki)" gerekçeli eşleme salt okunur açılır; ek not "Seçenekleri görmek için server sahibi ya da eşlemenin kendi kullanıcısı olmalısınız; bu eşleme buradan silinemez de." (spec §14.1).
14. **Foreign Table:** Genel (şema `schemas` lookup — alter'da `SET SCHEMA`; ad; sahip; server: create'te `foreignServers` lookup `select`, etiket `ad (FDW)`, alter'da salt okunur + ipucu "Foreign table başka bir server'a taşınamaz."; yorum), **Kolonlar** (`RowList`, `reorderable={false}`, yeni kolon yalnız sona; satır: ad, tip `TypeInput`, NOT NULL, DEFAULT metin + `FreeSqlNote`, COLLATE `collations` lookup `datalist`, kolon seçenekleri iç içe `OptionsEditor`), silinen yüklü kolonlar "Geri al" ile **özgün konumuna** döner (`restoreForeignColumn`: sıradaki yeni kolonlardan önce, `attnum` sırasıyla), tablo **Seçenekleri**. Notlar (spec §14.3 metinleri; Safe ama notlu): tip değişen yüklü kolon "Uzak veri dönüştürülmez; yalnız yerel tanım değişir.", silinen yüklü kolon "Yalnız yerel tanımdan çıkar; uzak veri etkilenmez.". `attnum` ve `original` formda **yazılmaz** (yeni kolonda `null`). Kolon döngüsel yeniden adlandırma ve sıra hatası arka uç alan hatasıdır (`columns` üst-düzey hatası `groupIssues` gereği genel şeride düşer).
15. **Kolon odağı `attnum` ile:** `…/ftbl:O/col:A` açılışında `focus = "column:A"`; form `parseFocusField` ile `attnum = A`'yı bulur (`foreignColumnIndexByAttnum`), Kolonlar bölümüne kaydırır, satırın ad alanını odaklar, satırı vurgular ve isteği tüketir; bulunamazsa not "Bu kolon tanımda bulunamadı (yeniden yükleyin)." ve istek tüketilir. Ad isteği (`name`) Genel'deki ad alanına gider (`createFocusOnRequest`).
16. **Salt okunur / desteklenmeyen:** `editable === false` iken (eklentiye ait FDW/server/foreign table; seçenekleri okunamayan user mapping; gizli seçenek `<ad>`; foreign table INHERITS — alt ve üst —, PARTITION OF, üretilmiş/identity kolon, CHECK; geçersiz UTF-8) form `ReadOnlyReasons` ile gerekçeleri gösterir ve tüm denetimler `disabled`. Menü gizlenmez; Sil'de arka ucun `object` reddi silme diyaloğunun hata şeridinde görünür (spec §14.1: R5 nesneler silinemez).
17. **Silme:** `dropOptionsFor` mevcut hâliyle doğrudur — FDW/Server/Foreign Table → yalnız CASCADE (işaretliyken plan DataLoss; üretimde mevcut ad yazma kapısı), User Mapping → seçenek yok (`dependentsNoCascade` metni). Kod değişmez; testlerle sabitlenir. User Mapping diyalog başlığı/adı düğüm etiketi (`rol` ya da `PUBLIC`).
18. **Yenileme ve başlık:** `titleAfterApply` adı olmayan User Mapping'de `null` döner (mevcut). Foreign table alter'ında `extraRefreshIds` foreign table düğümünün yüklü `columnCollection`'ını ve üst koleksiyonunu (kolon düğümünden açıldıysa) ekler; şema taşımada yeni şemanın `foreignTableCollection`'ı (`SCHEMA_MOVE_COLLECTION`'a `foreign_table`). Açıcı foreign table kolonundan açılan sekmenin başlığını kolonun değil **foreign table'ın** etiketiyle kurar ve `OpenContext.tableNodeId`'ye foreign table düğümünü yazar.
19. **Geçici koruma kısmen kalkar:** `DesignerView` `FORMS`'ta dört tür tembel formlara bağlanır; `formMissing` yalnız `publication`/`subscription` için kalır (yorum "Plan 40b'de kalkar"). Menüde de bu iki tür için eylem yoktur.
20. **Kapsam dışı (40a):** Publication/Subscription (40b); `IMPORT FOREIGN SCHEMA`; FDW/server/foreign table yetkileri; foreign table için veri/Query Tool menüsü; `password` dışındaki gizli anahtarların düzenlenmesi; foreign table kolon yorumları, CHECK, kalıtım; seçenek adları için sunucu tarafı öneri listesi (FDW'ye özgü geçerli seçenekler bilinmez).

## Global Constraints

- **Paket bütçesi (bağlayıcı):** `scripts/bundle-budget.json` tavanları **yükseltilmez** (`mainMaxBytes 126132`, `startupMaxBytes 153805`; 2026-11-28'de `main` 87deecf üzerinde ölçüldü: ana 126,132 B, başlangıç 153,805 B, `__vite__mapDeps` 44 girdi). Ana pakete yalnız Task 1'in değişiklikleri (`ddl-kinds.ts`, `actions.ts` iki koşul) girer; **aynı görevde** Task 1'de adı konmuş telafiyle karşılanır. `src/ipc/commands.ts`'te tembel-yalnız komut **kalmamıştır** (2026-11-28 taraması: `qt*` → `query-controller.ts`, `getProperties`/`getDdl` → `Inspector.tsx`/`actions.ts`, `setShowSystem`/`startupNotice` → `App.tsx`, `win` → `WindowControls.tsx`/`App.tsx`, `appReady` → `main.tsx`, `saveServer` → `query-controller.ts`; hepsi ana pakette), bu yüzden telafi Plan 37/38 emsaliyle (`error-badge-card-text.ts`, `labels.ts`) **yalnız tembel parçada çizilen metinlerin** tembel modüle taşınmasıdır (spec §1 "komut taşıma" örneğinin genellemesi; ayrıntı Task 1). Aday kuralı: her taşınan dizge/kod için `grep -rn` ile tüm tüketiciler listelenir; ana paket modülünde (`src/app/*` — `strings-*.ts` hariç —, `src/features/explorer/*`, `src/features/query/{QueryTabs,tabs-store,query-controller,workspace-model}.ts(x)`, `src/features/inspector/*`, `src/ui/{ConfirmDialog,lazy-load,delete-confirm,Button,Field,TabStrip}.ts(x)`, `src/ipc/commands.ts`, `ddl-kinds.ts`, `App.tsx`'in statik içe aktardıkları) tüketicisi olan **taşınmaz**. Taşıma davranışı değiştirmez. Telafi yetmezse **dur ve sor**. Görev sonunda tavanlar **ölçülen değere indirilir** (yalnız düşürme) ve ölçüm commit mesajına yazılır; `__vite__mapDeps` girdi sayısı ve preload listesi (`solid`, `web`) ölçüm satırında raporlanır (spec §5).
- **Boyut doğrulaması (her UI görevinin son adımı):** `npm run build` ve `npm run bundle:check` geçer (ana ve başlangıç Task 1 sonrası tavanların altında/eşit); yeni form metinlerinden en az iki benzersiz dizge ana `index-*.js`'te **bulunmaz** (`Select-String -Path dist/assets/index-*.js -SimpleMatch "<dizge>"` boş). Yeni tembel parçalar (`FdwForm-*.js`, `ForeignServerForm-*.js`, `UserMappingForm-*.js`, `ForeignTableForm-*.js`) ayrı dosyadır; `OptionsEditor`/`SecretField` paylaşılan küçük bir parçaya düşebilir (kabul; ana paket değişmemeli).
- **Tembel kural:** ana paket modülleri yeni form/model/metin modüllerini **statik içe aktarmaz**. Tembel formlarda Kobalte yok; lucide simgelerinden yalnız mevcut designer formlarının kullandıkları (`Trash2`, `Undo`). Formlara yalnız `DesignerView`'ın `lazy(() => import(…))` girdileriyle erişilir.
- **İstemci SQL üretmez:** seçenek değerleri, kolon `default`, tip ve collation metinleri olduğu gibi gönderilir (kırpılmaz, tırnak eklenmez; yalnız seçenek **adı** ve `serverType`/`version` için boş → `null`/satır kuralı modelde belgelidir). DEFAULT altında `FreeSqlNote`.
- **Sözleşme (spec §14):** yeni tanımlar `editable: true, unsupported: []` ile gider (`ddl_defaults` doldurur; form alanları düşürmez); `passwordSet`, `attnum`, `editable`, `unsupported` formda **yazılmaz**; `original` (seçenek ve kolon satır kimliği) yalnız modeldeki kurallarla taşınır (yeni satırda `null`; mevcut satırın ad düzenlemesi `original`'i korur); alter'da `fdw`, `serverType`, `server`, `role` düzenlenemez (salt okunur metin); Server/User Mapping `password` niyeti yükte `keep`'tir.
- **FieldError yolları** spec §14.2: FDW `name, owner, comment, options, handler, validator, object` (+ `handler.schema|name`, `validator.schema|name`, `options[i].name|value`); Server `name, fdw, serverType, version, owner, options, password, comment, object`; User Mapping `server, role, options, password, object`; Foreign Table `schema, name, owner, server, columns, options, comment, object` (+ `columns[j].name|typeName|default|collation|original`, `columns[j].options[i].name|value`). `*_PATHS` kümeleri kök anahtarlarla yazılır; `groupIssues` alt yolları kapsar; `old.*` ve üst-düzey `columns` genel şeride düşer (mevcut kural). `cascade` yalnız silme diyaloğunda.
- **Uygulama güvenliği** Plan 11 ile aynı ve **değişmez** (`applyGate`, onay kutusu, kilit, tek uçuş, `plan_changed` sonrası otomatik yükleme yok). Gizli değer kapısı (`secretMissing`) mevcut `planHasRedacted && !secretReady` kuralıdır; yeni bayrak eklenmez.
- **Tepkisellik dersleri:** denetleyicide okunan her yeni yapı mevcut `registry` sinyaline bağlanır; Solid sinyali kullanan her test dosyası başında `vi.mock("solid-js", async () => await import("solid-js/dist/solid.js" as string));`; saf model testleri Solid içe aktarmaz.
- **Gizlilik/erişilebilirlik/tema:** gizli değer, seçenek değerleri, adlar ve SQL `console.*`'a ve depolamaya (`localStorage`/`sessionStorage`/IndexedDB) yazılmaz; gizli değer hiçbir zaman `value` özniteliğine/metin düğümüne/`title`'a/`aria-*`'a/ileti metnine konmaz (yalnız `input.value` özelliği); arayüz metinleri Türkçe, PostgreSQL terimleri İngilizce (`HANDLER`, `VALIDATOR`, `OPTIONS`, `PUBLIC`, `TYPE`, `VERSION`, `NOT NULL`, `DEFAULT`, `COLLATE`, `CASCADE`, `postgres_fdw`); renkler yalnız CSS değişkenleri; her alan etiketli, hatalar `aria-describedby`; parola niyeti radio grubu `fieldset`/`legend`; satır silme/geri al düğmeleri klavyeyle erişilir ve `aria-label`'ları satır adını içerir.
- **Test:** `npm run test` (vitest), `npm run typecheck`, `npm run build`, `npm run bundle:check`; `cargo test --workspace` (Docker'sız) yeşil kalır (Rust değişmez). `cargo test` `src/ipc/bindings/*.ts`'i LF ile yeniden yazarsa `git checkout -- src/ipc/bindings/`. Git worktree **kullanılmaz** (dal `feat/fdw-pub-sub-forms`; 40b aynı dalda sürer ya da 40a birleştikten sonra yeni dal açılır — kullanıcı kararı). Ajanlar GUI'yi elle denemez: elle kontrol maddeleri `docs/smoke-test.md`'ye `[—]` olarak yazılır. Commit eki: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. `graphify-out/` ve `.superpowers/` commit edilmez. Crate genelinde `cargo fmt` yok. Dosyalar CRLF'dir; düzenlemeler satır sonunu korur.

## Review Focus

- **Paket bütçesi:** Task 1 sonrası ve her UI görevinde `bundle:check` geçer; telafi taşıması davranışı değiştirmez (sunucu silme onayı aynı başlık/ileti/düğme ile açılır, aynı sözü çözer); tavanlar yalnız düşer; yeni metinler ana pakette yok.
- **Menü doğruluğu:** dört koleksiyonda Oluştur; FDW/Server/Foreign Table düğümünde Düzenle/Yeniden adlandır/Sil, Yetkiler/Bakım/Yedekle **yok**; User Mapping'de Düzenle/Sil, Yeniden adlandır **yok**; foreign table kolonunda yalnız Düzenle (tablo kolonunda davranış aynı; görünüm/MV kolonunda yok); Publication/Subscription düğümlerinde designer eylemi **henüz yok**; kilitli sunucuda kapalı.
- **Gizli değer yaşam döngüsü:** değer yalnız yerel sinyal + `secrets` haritası + tek `ddl_apply` çağrısının `options.password`'ü; önizleme isteğinde, modelde, kirli karşılaştırmasında, bildirimde, depolamada yok; niyet `keep`/`clear`'a dönünce, yeniden yüklemede, başarıda, kapanışta, bağlantı kaybında silinir ve alan temizlenir; redacted planda Kopyala/Query Tool'da aç kapalı; kapı `password` nedeniyle değer girilene kadar kapalı ve metin türe uygun; `clear` yalnız `passwordSet` iken sunulur.
- **OptionsEditor ↔ model:** ekle/sil/geri al sonrası `options[i]` hataları doğru satırda (kayma yok); yüklü satır adı değişince `original` korunur ve not görünür; gizli anahtar ve `=` uyarıları kapsama göre doğru metin; uyarılar gönderimi engellemez; iç içe kolon seçeneklerinde yol `columns[j].options[i]`.
- **Foreign table kolonları:** yeni kolon yalnız sona; yüklü kolon geri alınınca özgün konumuna döner (yeni kolonlardan önce); `attnum`/`original` taslakta korunur; tip değişimi ve silme notları yalnız yüklü kolonda; kolon düğümünden açılışta doğru satır (`attnum` eşleşmesi) odaklanır, sekme başlığı foreign table adıdır.
- **Salt okunurluk ve bağlam:** `editable = false` türlerin hepsinde tüm denetimler kapalı ve gerekçeler listeli; alter'da kimlik alanları salt okunur; Server/User Mapping create'te `parentOid` bağlamı `ddlDefaults`'a değişmeden gider; `editable`/`unsupported`/`passwordSet` gönderilen taslakta korunur.

---

## Dosya Yapısı

| Dosya | Sorumluluk |
|---|---|
| `src/features/designer/ddl-kinds.ts`, `src/features/explorer/actions.ts` (+ `actions.test.ts`), `src/ui/ConfirmDialog.tsx`, `src/ui/ConfirmDialogView.tsx`, yeni `src/ui/server-delete-text.ts`, `src/app/strings.ts`, `scripts/bundle-budget.json` | **Ana paket (Task 1):** menü kancası, adı konmuş telafi, tavan düşürme |
| yeni `src/features/designer/secret-model.ts` (+ test), yeni `src/features/designer/SecretField.tsx`, `designer-controller.ts` (+ `designer-controller.test.ts`), `designer-reactivity.test.ts`, `designer-model.test.ts`, `ApplyBar.tsx`, `src/app/strings-designer.ts` | Gizli değer altyapısı (Task 2) |
| yeni `src/features/designer/options-model.ts` (+ test), yeni `src/features/designer/OptionsEditor.tsx`, yeni `src/app/strings-fdw.ts` | Ortak genel seçenek düzenleyicisi (Task 3) |
| yeni `src/features/designer/fdw-model.ts` (+ test), yeni `FdwForm.tsx`, yeni `ForeignServerForm.tsx`, `forms-model.ts` (+ test), `DesignerView.tsx` | FDW ve Server formları (Task 4) |
| yeni `UserMappingForm.tsx`, `fdw-model.ts` (+ test), `designer-open.ts` (+ `designer-open.test.ts`), `drop-model.test.ts`, `drop-controller.test.ts`, `forms-model.ts`, `DesignerView.tsx` | User Mapping formu, açıcı savunması, silme seçenekleri (Task 5) |
| yeni `src/features/designer/foreign-table-model.ts` (+ test), yeni `ForeignTableForm.tsx`, `designer-open.ts` (+ test), `refresh-model.ts` (+ test), `forms-model.ts`, `DesignerView.tsx` | Foreign Table formu, kolon odağı, yenileme (Task 6) |
| `docs/smoke-test.md`, spec | Elle kontrol listesi, durum, §16 notları (Task 7) |

---

### Task 1: Ana paket — menü kancası ve adı konmuş telafi

**Dosyalar:** Değiştir `src/features/designer/ddl-kinds.ts`, `src/features/explorer/actions.ts`, `src/features/explorer/actions.test.ts`, `src/ui/ConfirmDialog.tsx`, `src/ui/ConfirmDialogView.tsx`, `src/app/strings.ts`, `scripts/bundle-budget.json` (yalnız düşürme); Oluştur `src/ui/server-delete-text.ts` (+ gerekirse `src/ui/server-delete-text.test.ts`).

**Arayüzler:**
- `ddl-kinds.ts`: `DDL_OBJECT_KINDS` sonuna `// Plan 40a: FDW ailesi (yetki/bakım/yedek yok).` yorumuyla `"foreignDataWrapper", "foreignServer", "userMapping", "foreignTable"`; dosya bağımlılıksız kalır; diğer listeler değişmez.
- `actions.ts`:
  - `ownedByTable`: `if (!isCollection(kind)) return kind === "table" || kind === "foreignTable";` (yorum: "foreign table kolonu → foreign table diyaloğu, attnum odağı; Plan 40a").
  - `actionsFor`: `out.push("editObject", "renameObject")` → `out.push("editObject"); if (node.kind !== "userMapping") out.push("renameObject");` (yorum: "User mapping'in adı yok"). Başka değişiklik yok (`executeAction` designer kolu zaten tüm `…Object` eylemlerini kapsar).
- **Telafi — birincil aday (A): sunucu silme onayı metinleri.** `t.menu.confirmTitle`, `t.menu.confirmMessage`, `t.menu.confirmLabel` yalnız `src/ui/ConfirmDialog.tsx`'teki ana paket sarmalayıcısında okunur ve yalnız tembel `ConfirmDialogView` içinde çizilir (grep: başka tüketici yok). Taşıma:
  - Yeni `src/ui/server-delete-text.ts` (bağımlılıksız; yalnız `ConfirmDialogView.tsx` içe aktarır — tek içe aktarıcı olduğundan parçaya gömülür, yeni parça/`__vite__mapDeps` girdisi doğmaz): `export const serverDeleteText = { title: "Sunucu silinsin mi?", message: (name: string) => \`‘${name}’ kaydı ve kayıtlı parolası silinir. PostgreSQL sunucusundaki hiçbir şey etkilenmez.\`, confirm: "Sil" } as const;` (metinler birebir aynı).
  - `ConfirmDialogView.tsx`'e adlandırılmış dışa aktarım `export function ServerDeleteConfirmView(props: { open: boolean; name: string; onConfirm: () => void; onCancel: () => void })` → mevcut `ConfirmDialog`'u `title/message/confirmLabel/danger` ile çizer.
  - `ConfirmDialog.tsx`: `const ServerDeleteConfirmView = lazy(() => loadConfirmDialogView().then((m) => ({ default: m.ServerDeleteConfirmView })));` ve `<ServerDeleteConfirmView open={…} name={m.request()?.name ?? ""} onConfirm onCancel />`; `loadConfirmDialogView` (App önyüklemesi) ve `createLoader` aynen; `t` içe aktarımı yalnız `t.app.chunkLoadFailed` için kalır.
  - `strings.ts`: `menu.confirmTitle/confirmMessage/confirmLabel` silinir.
  - Ölçülen kaynak: üç dizge 173 B (+ üç prop ≈ 70 B) çıkar, `.then(…)` ≈ 45 B girer → **tahmini net −180…−200 B**. Kancanın tahmini maliyeti: dört tür dizgesi ≈ 70 B + iki koşul ≈ 65 B → **≈ +135…+150 B**.
- **Telafi — yedek aday (B), yalnız A yetmezse:** Explorer menü etiketleri. `t.menu`'deki 25 eylem etiketi + `openQueryToolShortcut` (ölçülen dizge 759 B) yalnız tembel `ExplorerMenuPopup`'ta çizilir; `ExplorerMenu.tsx` bunları `label={(a) => t.menu[a]}` ve `shortcut` prop'larıyla geçirir. Taşıma: yeni `src/features/explorer/menu-labels.ts` (`export const MENU_LABELS: Record<ActionId, string>`, `MENU_SHORTCUTS: Partial<Record<ActionId, string>>`; yalnız `ExplorerMenuPopup.tsx` içe aktarır), `ExplorerMenuPopupProps`'tan `label`/`shortcut` kalkar, `actions.test.ts`'teki "menü metinleri ana t.menu'de" testleri yeni modüle uyarlanır; bildirim metinleri (`gone`, `disconnected`, `deleted`, `copied`, `noDdl`) `t.menu`'de kalır. **Tahmini net −800 B.** Not: B 40a'da kullanılmazsa 40b'nin birincil adayıdır (40b kapsam notu); A ile B birlikte kullanılırsa 40b için yeni aday aranır.
- Reddedilen adaylar (taranıp ana tüketicisi bulundu): `commands.ts` kalan komutları (Global Constraints), `t.server.labelSuggestions` (`workspace-model.ts` `envLabel`), `t.import.title` (`App.tsx`), `t.query.*` (QueryTabs/query-controller), `result-model`/`run-model` dışa aktarımları (query-controller zinciri).

- [ ] **Adım 1: Başlangıç ölçümü.** `npm run build` + `npm run bundle:check`: ana **126132**, başlangıç **153805**, `__vite__mapDeps` 44 girdi (değilse dur ve raporla).
- [ ] **Adım 2: Başarısız testler** (`actions.test.ts`, mevcut `add(...)` ağaç kurucusuyla; düğüm kimlikleri spec §13 biçiminde: `db:1/fdws`, `db:1/fdw:10`, `db:1/fdw:10/fservers`, `db:1/fdw:10/fsrv:20`, `db:1/fdw:10/fsrv:20/umaps`, `db:1/fdw:10/fsrv:20/um:30`, `db:1/sch:2/ftables`, `db:1/sch:2/ftbl:40`, `db:1/sch:2/ftbl:40/columns`, `…/col:1`): dört koleksiyonda `createObject`; `foreignDataWrapper`, `foreignServer`, `foreignTable` düğümlerinde `editObject`, `renameObject`, `dropObject` var, `privilegesObject`, `defaultPrivilegesObject`, `maintenance`, `backup`, `boundObject` **yok**; `userMapping`'de `editObject`, `dropObject` var, `renameObject` **yok**; foreign table kolonunda yalnız `editObject` (drop/rename yok); view kolonunda `editObject` **yok** (gerileme); `publicationCollection`/`subscriptionCollection`'da `createObject` ve `publication`/`subscription` düğümlerinde designer eylemi **yok**; kilitli sunucuda dört türün designer eylemleri `disabledReason` ile kapalı. Telafi testi: `serverDeleteText.message("x")` beklenen metni verir; `t.menu` `confirmTitle` anahtarını taşımaz (`"confirmTitle" in t.menu === false`); `delete-confirm.test.ts` değişmeden geçer.
- [ ] **Adım 3: Başarısızlığı gör** (`npm run test -- actions`).
- [ ] **Adım 4: Uygula** (ddl-kinds + actions + telafi A).
- [ ] **Adım 5: Doğrulama.** `npm run test`, `npm run typecheck`, `npm run build`, `npm run bundle:check`. Ana ≤ 126132 ve başlangıç ≤ 153805 olmalı; olmazsa telafi B (ve yine olmazsa **dur ve sor**). Geçince `scripts/bundle-budget.json` tavanlarını ölçülen değerlere **indir** (eşitse dokunma). `grep -rn "confirmTitle\|confirmMessage" src/app` → boş; `Select-String -Path dist/assets/index-*.js -SimpleMatch "kayıtlı parolası silinir"` → boş; mapDeps girdi sayısı ve preload listesi raporlanır.
- [ ] **Adım 6: Commit** (`feat(explorer): FDW/Server/User Mapping/Foreign Table menü kancası (user mapping'de yeniden adlandırma yok, foreign table kolonunda Düzenle); sunucu silme onayı metinleri tembel görünüme (ana paket telafisi, index N B)`).

---

### Task 2: Gizli değer altyapısı

**Dosyalar:** Oluştur `src/features/designer/secret-model.ts`, `src/features/designer/secret-model.test.ts`, `src/features/designer/SecretField.tsx`; Değiştir `src/features/designer/designer-controller.ts`, `src/features/designer/designer-controller.test.ts`, `src/features/designer/designer-reactivity.test.ts`, `src/features/designer/designer-model.test.ts`, `src/features/designer/ApplyBar.tsx`, `src/app/strings-designer.ts`.

**Arayüzler (`secret-model.ts`, saf; Solid içe aktarmaz):**

```ts
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { PasswordChange } from "../../ipc/bindings/PasswordChange";
import type { DesignerDef } from "./designer-model";

/** Karar 5: taslağın gizli değer niyeti (yalnız `set` iken tür döner). Yetki tanımları ve diğer türler → null. */
export type SecretKind = "rolePassword" | "optionPassword" | "connection";
export function secretKindOf(def: DesignerDef | ObjectDef | null): SecretKind | null;
/** UTF-8 bayt sınırları (spec §14.4: 1024; §15.4: 8192). Rol parolası için sınır yok (mevcut `passwordIssue`). */
export const SECRET_MAX_BYTES: { readonly optionPassword: 1024; readonly connection: 8192 };
/** Karar 6 — yerel denetim; değer yankılanmaz. */
export type SecretIssue = "empty" | "nul" | "tooLong";
export function secretValueIssue(kind: Exclude<SecretKind, "rolePassword">, value: string): SecretIssue | null;
/** Karar 7 — sunulan niyetler (sıra: keep, set, clear). */
export function secretChoices(mode: "create" | "alter", passwordSet: boolean | null): PasswordChange[];
```

- `secretKindOf`: `isObjectDef` değilse `null`; `role` + `password === "set"` → `rolePassword`; `foreign_server`/`user_mapping` + `password === "set"` → `optionPassword`; `subscription` + `connection === "set"` → `connection`; aksi `null`.
- `secretValueIssue`: `value === ""` → `empty` (yalnız boşluktan oluşan değer **geçerlidir**, kırpılmaz); `value.includes("\u0000")` → `nul`; `new TextEncoder().encode(value).length > SECRET_MAX_BYTES[kind]` → `tooLong`.
- `secretChoices`: create → `["keep", "set"]`; alter → `passwordSet === true ? ["keep", "set", "clear"] : ["keep", "set"]`.
- **Denetleyici (`designer-controller.ts`):** `editDef` sonundaki koşul `if (!(variant === "object" && secretKindOf(next) !== null)) forgetSecret(tabId);`; `setSecret` kabulü `accept = !!value && m.status === "ready" && m.variant === "object" && (k = secretKindOf(d)) !== null && (k === "rolePassword" || secretValueIssue(k, value) === null)`; dosya başındaki "Parola (Plan 15)" yorumu "rol parolası, gizli seçenek değeri ya da bağlantı dizgesi (Plan 40a)" olarak güncellenir. Başka davranış değişmez (silme noktaları zaten türden bağımsızdır).
- **`ApplyBar.tsx`:** `g.reason === "password" ? secretGateText(secretKindOf(props.model.draft)) : …` — `secretGateText` `strings-designer.ts`'te: `rolePassword`/`null` → `tdes.gate.password` (mevcut), `optionPassword` → `tdes.gate.secretOption` ("Parolayı girin."), `connection` → `tdes.gate.secretConnection` ("Bağlantı dizgesini girin.").
- **`SecretField.tsx`** (tembel; `RoleForm` `PasswordInputs` kalıbı, tek alan): `export function SecretField(props: FormProps & { kind: "optionPassword" | "connection"; mode: "create" | "alter"; intent: PasswordChange; passwordSet: boolean | null; disabled: boolean; onIntent: (c: PasswordChange) => void; path: string /* "password" | "connection" */ })`.
  - `fieldset` + `legend` (`tdes.secret.legend[kind]`: "Parola (password seçeneği)" / "Bağlantı dizgesi"); radio grubu `secretChoices` (etiketler `tdes.secret.choice(c, mode)`); alter'da durum satırı (`passwordSet` true/false; `null` → "Bilinmiyor (okunamadı)").
  - `intent === "set"` iken tek `input type="password"` (`autocomplete="new-password"`, `spellcheck={false}`, `autocapitalize="off"`, `aria-describedby` hata + gizlilik notu); değer yerel `createSignal("")`; her girdide `sync`: `secretValueIssue(kind, v) === null` → `props.designer.setSecret(tabId, v)`, aksi hâlde daha önce verildiyse `setSecret(tabId, null)`; yerel ileti yalnız alan bir kez değiştikten sonra (`touched`) gösterilir.
  - Etkiler: (1) `secretReady` false'a düşünce ve daha önce verilmişse alan temizlenir; (2) `intent !== "set" || status !== "ready"` → alan temizlenir + `setSecret(null)`; (3) `onCleanup` → alan temizlenir + `setSecret(null)`.
  - `intent === "clear"` → uyarı satırı `tdes.secret.clearNote` ("Kaydedilen parola sunucudan kaldırılır."); her zaman gizlilik notu `tdes.secret.privacy[kind]` ("Değer yalnız uygulamada gönderilir ve kaydedilmez; önizlemede ******** görünür. Sunucu günlüğüne düşebilir (log_statement, pg_stat_statements)."). Hatalar `issuesFor(props.issues, props.path)`.
- **Metinler** `strings-designer.ts`: `tdes.gate.secretOption`, `tdes.gate.secretConnection`, `tdes.secret = { legend, choice, set, clearNote, privacy, issue: { empty, nul, tooLong }, state: { set, unset, unknown } }`.

- [ ] **Adım 1: Başarısız testler.**
  - `secret-model.test.ts`: `secretKindOf` tablosu (rol keep/set/clear; server keep/set/clear; user mapping set; subscription connection keep/set; fdw, foreign table, schema → null; ACL tanımı → null; `null` → null); `secretValueIssue` (`""` empty; `" "` geçerli; `"a\u0000b"` nul; `"x".repeat(1024)` geçerli, `"x".repeat(1025)` tooLong; `"ş".repeat(512)` (1024 B) geçerli, `"ş".repeat(513)` tooLong; bağlantı 8192/8193 sınırı); `secretChoices` (create; alter `passwordSet` true/false/null).
  - `designer-controller.test.ts` (Solid mock satırı; mevcut Plan 15 parola testlerinin kalıbı, `foreign_server` ve `user_mapping` tanım üreticileriyle; işaret değeri `"Gizli-40a-ş"`): (a) server `password: "set"` + redacted plan (`ALTER SERVER s OPTIONS (ADD password ********)`, `redacted: true`) → `setSecret` sonrası `ddlApply`'ın `options.password === işaret`; hiçbir `ddlPreview` çağrısının argüman JSON'unda ve `JSON.stringify(ctl.model(id))`'de işaret yok; (b) `setSecret` kabul tablosu: `keep`/`clear` niyetinde, FDW/foreign table taslağında, `status !== "ready"` iken, boş ve 1025 baytlık değerde reddedilir (`secretReady === false`); (c) user mapping `set` → değer saklanır; `edit` ile `password: "keep"` → `secretReady === false`; (d) başarılı uygulama, `reload`, `close`, bağlantı kaybı (`markDown`) sonrası `secretReady === false`; (e) redacted planda değer yokken `peekApplyGate` → `blocked/password`, değer girilince `ready`; (f) gizli ifadesi olmayan planda (yalnız `OPTIONS (SET host …)`) verilen değer `options.password === null` ile gider; (g) **depolama:** `vi.stubGlobal("localStorage", spy)` ve `sessionStorage` sahteleriyle (a)–(d) akışı koşulur, `setItem` hiç çağrılmaz; (h) subscription `connection: "set"` taslağında 8192 baytlık değer kabul, 8193 ret.
  - `designer-reactivity.test.ts`: user mapping sekmesinde `createMemo(() => ctl.secretReady(id))` ve kapı memo'su `setSecret` / `edit(keep)` / `close` sonrası güncellenir (harita tepkisiz; `registry` dürtülür); aynı değerle ikinci `setSecret` memo'yu yeniden çalıştırmaz.
  - `designer-model.test.ts`: server redacted görünümünde `scriptActionsEnabled(view)` → `{ copy: false, open: false }`; `applyOptionsFor` redacted server planında değeri yazar, redacted olmayanda `null`.
  - `strings-designer` için küçük test: `secretGateText` üç tür + `null`.
- [ ] **Adım 2: Başarısızlığı gör.**
- [ ] **Adım 3: Uygula** (model, denetleyici, ApplyBar, SecretField, metinler). `SecretField` henüz hiçbir forma bağlı değildir (Task 4–5 bağlar); `typecheck` geçer.
- [ ] **Adım 4: Doğrulama.** `npm run test`, `npm run typecheck`, **Boyut doğrulaması** (ana paket değişmedi — denetleyici ve ApplyBar tembel; "Bağlantı dizgesini girin." ana pakette yok); `grep -rn "localStorage\|sessionStorage\|console\." src/features/designer/{secret-model.ts,SecretField.tsx}` → boş.
- [ ] **Adım 5: Commit** (`feat(designer): gizli değer altyapısı — server/user mapping parolası ve abonelik bağlantı dizgesi için parola istemi, SecretField, türe göre kapı metni`).

---

### Task 3: Ortak genel seçenek düzenleyicisi (`OptionsEditor`)

**Dosyalar:** Oluştur `src/features/designer/options-model.ts`, `src/features/designer/options-model.test.ts`, `src/features/designer/OptionsEditor.tsx`, `src/app/strings-fdw.ts`.

**Arayüzler (`options-model.ts`, saf):**

```ts
import type { GenericOption } from "../../ipc/bindings/GenericOption";

/** Gizli anahtar iletisinin kapsamı (Karar 10): Server/User Mapping parola alanına yönlendirir; diğerleri yasaklar. */
export type OptionScope = "withSecretField" | "noSecret";
export function addOption(list: readonly GenericOption[]): GenericOption[];                       // sona { name: "", value: "", original: null }
export function updateOption(list: readonly GenericOption[], i: number, patch: Partial<Pick<GenericOption, "name" | "value">>): GenericOption[]; // original korunur; indeks dışı no-op
export function removeOption(list: readonly GenericOption[], i: number): GenericOption[];
/** Yüklü listede olup taslakta `original` kimliği kalmayan satırlar (özgün sırayla). */
export function removedOptions(original: readonly GenericOption[] | null, list: readonly GenericOption[]): GenericOption[];
/** Yüklü satırı (özgün ad/değerle) sona geri ekler; zaten varsa no-op. */
export function restoreOption(list: readonly GenericOption[], original: readonly GenericOption[], originalName: string): GenericOption[];
/** Yüklü satırın adı değişti mi (`original !== null && name !== original`). */
export function isRenamedOption(o: GenericOption): boolean;
/** Arka uç kuralının aynası: `lower(name)` `password` + yalnız harf/rakam/_ olmayan son karakterler ile biter. */
export function isSecretOptionName(name: string): boolean;
export type OptionWarning = "emptyName" | "hasEquals" | "duplicate" | "secretKey" | "nul" | "valueTooLong";
/** Satır başına engellemeyen uyarılar (ad için en çok bir, değer için en çok bir). */
export function optionWarnings(list: readonly GenericOption[], scope: OptionScope): Array<{ name: OptionWarning | null; value: OptionWarning | null }>;
```

- `isSecretOptionName`: `/password[^\p{L}\p{N}_]*$/iu.test(name)` (`password`, `sslpassword`, `PASSWORD `, `password!` → true; `password_required`, `passwd`, `secret` → false — spec §13 "yalnız `*password`" sınırı).
- `optionWarnings` ad sırası: boş/yalnız boşluk → `emptyName`; `=` → `hasEquals`; gizli → `secretKey`; aynı ad (birebir, büyük/küçük harf duyarlı) önceki bir satırda → `duplicate` (ikinci ve sonrakiler). Değer: NUL → `nul`; > 8192 UTF-8 bayt → `valueTooLong`.
- **Bileşen (`OptionsEditor.tsx`):** `export function OptionsEditor(props: FormProps & { path: string; label: string; list: GenericOption[]; original: GenericOption[] | null; scope: OptionScope; onChange: (l: GenericOption[]) => void })`. Bölüm başlığı (`aria-labelledby`); boş listede "Seçenek yok."; satır: ad (`font-mono`, `spellcheck={false}`, `aria-label` "Seçenek adı i"), değer (düz `input`, `font-mono`, `aria-label` "<ad> değeri"), Sil (`Trash2`, `aria-label` `tfdw.options.remove(ad || i+1)`); satır altında hata (`issuesFor(issues, \`${path}[${i}].name\`)` / `.value`), uyarı (`text-warn-text`), ad değişimi notu; liste düzeyi hatalar `exactIssues(issues, path)` + `orphanRowIssues(issues, path, list.length)`; "Kaldırılacaklar" (`removedOptions`) + "Geri al" (`Undo`, `aria-label` `tfdw.options.restore(ad)`); "Seçenek ekle" düğmesi (yeni satırın ad alanı odaklanır). `props.readOnly` → tüm denetimler `disabled`.
- **Metinler** `src/app/strings-fdw.ts` (`export const tfdw = { options: { … }, fdw: {}, server: {}, userMapping: {}, table: {} } as const;` — bu görevde yalnız `options`): başlık "Seçenekler (OPTIONS)", "Seçenek yok.", "Seçenek ekle", `remove`, `restore`, "Kaldırılacaklar", ad değişimi notu "Ad değişince seçenek kaldırılıp yeniden eklenir.", uyarılar (`emptyName` "Seçenek adı boş.", `hasEquals` "Seçenek adı '=' içeremez.", `duplicate` "Bu ad listede zaten var.", `secretKey` kapsama göre iki metin (Karar 10), `nul` "Değer NUL karakteri içeremez.", `valueTooLong` "Değer 8192 baytı aşıyor."), ipucu "Değerler olduğu gibi gönderilir; geçerli seçenekler FDW'ye göre değişir.".

- [ ] **Adım 1: Başarısız testler** (`options-model.test.ts`): `addOption` (sona, `original: null`, girdi değişmez); `updateOption` (`original` korunur; indeks dışı no-op); `removeOption`; `removedOptions` (ad değiştirilmiş yüklü satır kaldırılmış **sayılmaz**; silinen yüklü satır özgün sırayla; yeni satırlar hiç görünmez; `original === null` → []); `restoreOption` (yeniden ekler, ikinci çağrı no-op); `isRenamedOption`; `isSecretOptionName` tablosu (yukarıdaki örnekler + `"PassWord"`, `"x password"`, NBSP sonlu `"password "` → true); `optionWarnings` (sıra: `"a=b"` hem `=` hem değil gizli → `hasEquals`; `"password=x"` → `hasEquals` (önce); `"sslpassword"` scope'a göre aynı uyarı türü; yinelenen ad yalnız ikinci satırda; `"A"` ve `"a"` yinelenen değil; boş ad; NUL ve 8193 baytlık değer).
- [ ] **Adım 2: Başarısızlığı gör.**
- [ ] **Adım 3: Uygula** (model, bileşen, metinler).
- [ ] **Adım 4: Doğrulama.** `npm run test`, `npm run typecheck`, `npm run build`, `npm run bundle:check` (ana paket değişmedi; `OptionsEditor` henüz kullanılmadığı için ayrı parça olmayabilir — kabul).
- [ ] **Adım 5: Commit** (`feat(designer): ortak genel seçenek düzenleyicisi (OptionsEditor; ad değişimi, gizli anahtar ve '=' uyarıları, geri al)`).

---

### Task 4: FDW ve Foreign Server formları

**Dosyalar:** Oluştur `src/features/designer/fdw-model.ts`, `src/features/designer/fdw-model.test.ts`, `src/features/designer/FdwForm.tsx`, `src/features/designer/ForeignServerForm.tsx`; Değiştir `src/app/strings-fdw.ts` (`fdw`, `server`), `src/features/designer/forms-model.ts` (`FDW_PATHS`, `FOREIGN_SERVER_PATHS`), `src/features/designer/forms-model.test.ts`, `src/features/designer/DesignerView.tsx` (`foreign_data_wrapper` → `lazy(() => import("./FdwForm"))`, `foreign_server` → `lazy(() => import("./ForeignServerForm"))`).

**Arayüzler (`fdw-model.ts`, saf; dört türün daraltıcıları ve FDW/Server yardımcıları):**

```ts
import type { ForeignDataWrapperDef } from "../../ipc/bindings/ForeignDataWrapperDef";
import type { ForeignServerDef } from "../../ipc/bindings/ForeignServerDef";
import type { ForeignTableDef } from "../../ipc/bindings/ForeignTableDef";
import type { LookupItem } from "../../ipc/bindings/LookupItem";
import type { ObjectDef } from "../../ipc/bindings/ObjectDef";
import type { ProcRef } from "../../ipc/bindings/ProcRef";
import type { UserMappingDef } from "../../ipc/bindings/UserMappingDef";

export function asFdw(d: ObjectDef | null): (ForeignDataWrapperDef & { kind: "foreign_data_wrapper" }) | null;
export function asForeignServer(d: ObjectDef | null): (ForeignServerDef & { kind: "foreign_server" }) | null;
export function asUserMapping(d: ObjectDef | null): (UserMappingDef & { kind: "user_mapping" }) | null;
export function asForeignTable(d: ObjectDef | null): (ForeignTableDef & { kind: "foreign_table" }) | null;
/** Tür uyuşmazlığında aynı nesne (Plan 35 kalıbı). */
export function fdwPatch(d: ObjectDef, patch: Partial<ForeignDataWrapperDef>): ObjectDef;
export function foreignServerPatch(d: ObjectDef, patch: Partial<ForeignServerDef>): ObjectDef;
export function userMappingPatch(d: ObjectDef, patch: Partial<UserMappingDef>): ObjectDef;
export function foreignTablePatch(d: ObjectDef, patch: Partial<ForeignTableDef>): ObjectDef;
/** Karar 11: `schema.name` (null → ""). */
export function procRefLabel(p: ProcRef | null): string;
/** Seçenek anahtarı (`JSON.stringify([schema, name])`), "" = (yok). */
export function procRefKey(p: ProcRef | null): string;
/** Lookup (`value` = ad, `detail` = şema) + mevcut değer (listede yoksa başa eklenir); ad sırası korunur. */
export function procChoices(items: readonly LookupItem[], current: ProcRef | null): Array<{ key: string; ref: ProcRef; label: string }>;
export function procFromKey(choices: ReadonlyArray<{ key: string; ref: ProcRef }>, key: string): ProcRef | null;
/** Alter notları (create → []): yalnız gerçekten değişen yan tümce. */
export type FdwNote = "handlerChanged" | "validatorChanged";
export function fdwNotes(original: ForeignDataWrapperDef | null, d: ForeignDataWrapperDef): FdwNote[];
```

- `fdwNotes`: `procRefKey(original.handler) !== procRefKey(d.handler)` → `handlerChanged` (metin spec §14.3: "Bu FDW'yi kullanan foreign table'ların davranışı değişir (Yıkıcı)."); validator aynı ("Mevcut seçenekler yeni doğrulayıcıyla yeniden denetlenmez; geçersiz kalabilir (Yıkıcı).").
- `FDW_PATHS = new Set(["name", "owner", "handler", "validator", "options", "comment", "object"])`; `FOREIGN_SERVER_PATHS = new Set(["name", "fdw", "serverType", "version", "owner", "options", "password", "comment", "object"])`.
- **`FdwForm.tsx`:** `ReadOnlyReasons` (üstte); süper kullanıcı bilgi notu (Karar 11); **Genel**: ad (create "Ad"; alter "Yeniden adlandır" + `createFocusOnRequest(props, "name", …)`), sahip (`OwnerSelect`), yorum (`CommentField`); **HANDLER / VALIDATOR**: iki `select` (`fdwHandlers` / `fdwValidators` lookup'ı `props.designer.lookup`; hata olursa yalnız "(yok)" + mevcut değer), ipuçları "HANDLER yoksa FDW yalnız seçenek doğrulaması için kullanılır; foreign table sorgulanamaz." ve "pg_catalog.postgresql_fdw_validator yerleşik doğrulayıcıdır."; alan hataları `issuesFor(issues, "handler")` (alt yollar dahil); `fdwNotes` (uyarı rengi, `role="note"`); **Seçenekler** `OptionsEditor` (`path="options"`, `scope="noSecret"`, `original` = yüklü tanımın `options`'ı). `props.readOnly || !d.editable` → hepsi `disabled`.
- **`ForeignServerForm.tsx`:** `ReadOnlyReasons`; **Genel**: FDW (salt okunur metin `d.fdw`), ad (+ odak), tür (create metin, boş → `null`; alter salt okunur, Karar 12 ipucu), sürüm (metin, `normalizeEmpty`), sahip, yorum; **Seçenekler** (`scope="withSecretField"`); **Parola** `SecretField` (`kind="optionPassword"`, `path="password"`, `intent={d.password}`, `passwordSet={mode === "alter" ? d.passwordSet : null}`, `onIntent` → `foreignServerPatch({ password })`) + postgres_fdw ipucu (Karar 12).
- **Metinler** `tfdw.fdw`, `tfdw.server`: bölüm başlıkları, etiketler, ipuçları, not metinleri.

- [ ] **Adım 1: Başarısız testler** (`fdw-model.test.ts`): dört `as*` başka türde `null`; dört `*Patch` tür uyuşmazlığında aynı nesne, aksi yeni nesne; `procRefLabel`/`procRefKey` (`null` → `""`; şema ve ad içinde nokta olan referans iki ayrı anahtar üretir — `{schema:"a.b",name:"c"}` ≠ `{schema:"a",name:"b.c"}`); `procChoices` (lookup sırası; listede olmayan mevcut değer başta; mevcut listede ise yinelenmez; `pg_catalog` öğesi listede kalır); `procFromKey` (`""` → null; bilinmeyen anahtar → null); `fdwNotes` (create → []; değişmedi → []; handler null→ref, ref→null, ref→başka ref → `handlerChanged`; validator ayrı; ikisi birden). `forms-model.test.ts`: `FORM_PATHS.foreign_data_wrapper === FDW_PATHS`, `FORM_PATHS.foreign_server === FOREIGN_SERVER_PATHS`; `groupIssues` örneği: `handler.schema` → alan, `options[2].name` → alan, `password` → alan, `old.options` → genel.
- [ ] **Adım 2: Başarısızlığı gör.**
- [ ] **Adım 3: Uygula** (model, iki form, metinler, yollar, `DesignerView` girdileri; `formMissing` yorumu güncellenir).
- [ ] **Adım 4: Doğrulama.** `npm run test`, `npm run typecheck`, **Boyut doğrulaması** (`FdwForm-*.js`, `ForeignServerForm-*.js` ayrı parça; "postgresql_fdw_validator yerleşik" ve "parola user mapping'de tutulur" ana pakette yok; `grep -rn "strings-fdw" src` yalnız designer form/model dosyaları).
- [ ] **Adım 5: Commit** (`feat(designer): FDW formu (HANDLER/VALIDATOR, seçenekler) ve Foreign Server formu (tür/sürüm, seçenekler, gizli parola)`).

---

### Task 5: User Mapping formu, açıcı savunması ve silme seçenekleri

**Dosyalar:** Oluştur `src/features/designer/UserMappingForm.tsx`; Değiştir `src/features/designer/fdw-model.ts` (+ test), `src/app/strings-fdw.ts` (`userMapping`), `src/features/designer/forms-model.ts` (`USER_MAPPING_PATHS`) (+ test), `src/features/designer/DesignerView.tsx` (`user_mapping` → `lazy(() => import("./UserMappingForm"))`), `src/features/designer/designer-open.ts` (+ `designer-open.test.ts`), `src/features/designer/drop-model.test.ts`, `src/features/designer/drop-controller.test.ts`, `src/features/designer/designer-controller.test.ts`.

**Arayüzler:**

```ts
// fdw-model.ts
export const PUBLIC_ROLE_KEY = "";   // select değeri; taslakta `role: null`
/** Karar 13: rol lookup'ı (ad sırası, `public` hariç; büyük/küçük harf duyarsız) + listede olmayan mevcut rol. */
export function userMappingRoleChoices(lookup: readonly string[], current: string | null): string[];
export function userMappingRolePatch(d: UserMappingDef, key: string): UserMappingDef; // "" → null
/** Seçenekleri okunamayan eşleme (spec §14.1 gerekçesi; sabit metin `seçenekler okunamadı (yetki)` ile başlar). */
export function userMappingOptionsUnreadable(d: UserMappingDef): boolean;
```

- `USER_MAPPING_PATHS = new Set(["server", "role", "options", "password", "object"])`.
- **`UserMappingForm.tsx`:** `ReadOnlyReasons`; `userMappingOptionsUnreadable` → ek not (Karar 13); **Genel**: Server (salt okunur), Rol (create: `select` — ilk seçenek "PUBLIC (tüm roller)", sonra `userMappingRoleChoices`; alter: salt okunur "PUBLIC" ya da rol adı + ipucu "Eşlemenin rolü değiştirilemez; yeniden oluşturun."); **Seçenekler** (`scope="withSecretField"`, ipucu "postgres_fdw için tipik seçenekler: user, password (parola alanından)"); **Parola** `SecretField` (`kind="optionPassword"`, `path="password"`). Ad/sahip/yorum alanı yok; `createFocusOnRequest` kullanılmaz.
- **Açıcı (`designer-open.ts`):** `mode === "rename"` ve `kind === "user_mapping"` → `notify(tdes.open.none, "info")` ve dönüş (savunma; Karar 2). Create akışı değişmez; test `parentOid`'in taşındığını sabitler.
- **Silme:** kod değişmez (`dropOptionsFor`, `dropStatusText` mevcut). Testler sabitler.

- [ ] **Adım 1: Başarısız testler.**
  - `fdw-model.test.ts`: `userMappingRoleChoices` (`public`/`PUBLIC` çıkar; sıra korunur; listede olmayan mevcut rol eklenir; `null` mevcut → eklenmez); `userMappingRolePatch` (`""` → `null`, ad → ad; girdi değişmez); `userMappingOptionsUnreadable` (gerekçe var/yok; başka gerekçe → false).
  - `forms-model.test.ts`: `FORM_PATHS.user_mapping === USER_MAPPING_PATHS`; `role` alan, `cascade` genel (formda yok), `options[0].value` alan.
  - `designer-open.test.ts` (mevcut sahte `ddlTargetOf` kalıbı): (a) `db:1/fdw:10/fservers` → `target.create = { kind: "foreign_server", context: { schemaOid: null, tableOid: null, parentOid: 10 } }` → `designer.openCreate` çağrısının `create.context.parentOid === 10`; (b) `…/umaps` → `parentOid = 20` aynı biçimde; (c) `um:30` düğümünde `rename` → `notify(tdes.open.none)`, sekme açılmaz; (d) `um:30` `drop` → `openDrop` `name` = düğüm etiketi (`PUBLIC`), `object.kind === "user_mapping"`.
  - `designer-controller.test.ts`: create sekmesinde `ddlDefaults` dördüncü argümanı `{ …, parentOid: 10 }` (Server) ve `createContext.parentOid` modelde.
  - `drop-model.test.ts`: `dropOptionsFor` — `foreign_data_wrapper`, `foreign_server`, `foreign_table` → `{ cascade: true, force: false, concurrently: false }`; `user_mapping` → hepsi `false`; `dropRequest` dört türde `concurrently`/`keepSlot` alanı **yazmaz**; `dropStatusText(…, failed 2BP01, cascadable=false)` → `dependentsNoCascade`.
  - `drop-controller.test.ts`: user mapping diyaloğunda `setCascade(true)` no-op (sürüm ve istek değişmez); FDW diyaloğunda `setCascade(true)` önizlemeyi `cascade: true` ile yeniden ister ve onayı sıfırlar; `data_loss` önizlemesinde üretim sunucusunda ad yazma kapısı (mevcut kalıp) FDW için de geçerli.
- [ ] **Adım 2: Başarısızlığı gör.**
- [ ] **Adım 3: Uygula.**
- [ ] **Adım 4: Doğrulama.** `npm run test`, `npm run typecheck`, **Boyut doğrulaması** (`UserMappingForm-*.js` ayrı parça; "PUBLIC (tüm roller)" ve "Eşlemenin rolü değiştirilemez" ana pakette yok).
- [ ] **Adım 5: Commit** (`feat(designer): User Mapping formu (PUBLIC/rol, seçenekler, gizli parola); yeniden adlandırma savunması; FDW ailesi silme seçenekleri testleri`).

---

### Task 6: Foreign Table formu, kolon odağı ve yenileme

**Dosyalar:** Oluştur `src/features/designer/foreign-table-model.ts`, `src/features/designer/foreign-table-model.test.ts`, `src/features/designer/ForeignTableForm.tsx`; Değiştir `src/app/strings-fdw.ts` (`table`), `src/features/designer/forms-model.ts` (`FOREIGN_TABLE_PATHS`) (+ test), `src/features/designer/DesignerView.tsx` (`foreign_table` → `lazy(() => import("./ForeignTableForm"))`), `src/features/designer/designer-open.ts` (+ test), `src/features/designer/refresh-model.ts` (+ `refresh-model.test.ts`).

**Arayüzler (`foreign-table-model.ts`, saf):**

```ts
import type { ForeignColumnDef } from "../../ipc/bindings/ForeignColumnDef";
import type { ForeignTableDef } from "../../ipc/bindings/ForeignTableDef";
import type { LookupItem } from "../../ipc/bindings/LookupItem";

export function newForeignColumn(): ForeignColumnDef; // { attnum: null, name: "", typeName: "", notNull: false, default: null, collation: null, options: [], original: null }
export function addForeignColumn(d: ForeignTableDef): ForeignTableDef;                         // yalnız sona
export function updateForeignColumn(d: ForeignTableDef, i: number, patch: Partial<Omit<ForeignColumnDef, "attnum" | "original">>): ForeignTableDef;
export function removeForeignColumn(d: ForeignTableDef, i: number): ForeignTableDef;
/** Yüklü olup taslakta `attnum`'u kalmayan kolonlar (attnum sırasıyla). */
export function removedForeignColumns(original: ForeignTableDef | null, d: ForeignTableDef): ForeignColumnDef[];
/** Karar 14: yüklü kolonu özgün haliyle, kalan yüklü kolonlar arasında attnum sırasındaki yerine (yeni kolonlardan önce) koyar; zaten varsa no-op. */
export function restoreForeignColumn(d: ForeignTableDef, original: ForeignTableDef, attnum: number): ForeignTableDef;
/** Karar 15: `attnum` → satır indeksi; yoksa -1. */
export function foreignColumnIndexByAttnum(d: ForeignTableDef, attnum: number): number;
/** Satır notları (yalnız yüklü kolon; create → hepsi boş). */
export type ForeignColumnNote = "typeChanged";
export function foreignColumnNotes(original: ForeignTableDef | null, d: ForeignTableDef): ForeignColumnNote[][];
/** `foreignServers` lookup → { value: ad, label: "ad (FDW)" }; listede olmayan mevcut server başa. */
export function foreignServerChoices(items: readonly LookupItem[], current: string): Array<{ value: string; label: string }>;
```

- `foreignColumnNotes`: satır `i` yüklü (`attnum !== null`) ve özgündeki aynı `attnum`'lu kolonun `typeName` ya da `collation`'ı farklıysa `["typeChanged"]`; değilse `[]`.
- `FOREIGN_TABLE_PATHS = new Set(["schema", "name", "owner", "server", "columns", "options", "comment", "object"])`.
- **`ForeignTableForm.tsx`:** `ReadOnlyReasons`; **Genel**: şema (`schemas` lookup `select`; create varsayılanı tanımdaki şema), ad (+ `createFocusOnRequest(props, "name", …)`), server (Karar 14), sahip, yorum; **Kolonlar**: `RowList` (`label` "Kolonlar", `reorderable={false}`, `newItem={newForeignColumn}`, `addIndex` = sona, `emptyText` "Kolon yok (foreign table kolonsuz olabilir)."); satır alanları: ad (`aria-label` "Kolon i adı"; ref haritası `attnum` → input), tip (`TypeInput`), NOT NULL (`CheckRow`), DEFAULT (font-mono metin, `normalizeEmpty`, `FreeSqlNote`), COLLATE (`collations` lookup `datalist`, boş → `null`), iç içe `OptionsEditor` (`path={\`columns[${i}].options\`}`, `label` "Kolon seçenekleri", `scope="noSecret"`, `original` = özgündeki aynı `attnum`'lu kolonun seçenekleri ya da `null`); satır hataları `issuesFor(issues, \`columns[${i}]\`)` yalnız seçenek dışı alt yollar için alanların altında (`columns[i].name|typeName|default|collation|original`); notlar (`foreignColumnNotes`), silinen yüklü kolonlar listesi + "Geri al" (`restoreForeignColumn`) ve her biri için not "Yalnız yerel tanımdan çıkar; uzak veri etkilenmez."; **Seçenekler** (tablo, `scope="noSecret"`); sürekli ipucu "Kolon sırası değiştirilemez; yeni kolonlar sona eklenir.".
- **Odak (Karar 15):** form içinde tek `createEffect`: `props.designer.focusRequest(tabId)`; `field === "name"` → yok sayılır (ad alanının `createFocusOnRequest`'i tüketir); `parseFocusField(field)` `kind === "column"` → `foreignColumnIndexByAttnum` → bulunduysa `scrollIntoView({ block: "nearest" })` + ad alanı `focus()` + satır vurgusu (`ring-1 ring-accent`, yeni düzenlemeye kadar) + `consumeFocus`; bulunamadıysa `columnMissing` notu + `consumeFocus`. `status !== "ready"` iken istek bekler (mevcut kural).
- **Açıcı (`designer-open.ts`):** `tableNode` hesabı `object.kind === "table"` → `["table"]`, `object.kind === "foreign_table"` → `["foreignTable"]` atası (düğümün kendisi o türdense kendisi); başlık `(tableNode ?? node).label`; `OpenContext.tableNodeId` = bu düğüm.
- **Yenileme (`refresh-model.ts`):** `extraRefreshIds`'te tablo bloğu `info.kind === "table" || info.kind === "foreign_table"` olur; foreign table için `wanted` yalnız `["columnCollection"]` (indeks/kısıt koleksiyonu yoktur); create'ten dönüşte etiket eşleşmesi `kindOf(c) === "foreignTable"`; `SCHEMA_MOVE_COLLECTION.foreign_table = "foreignTableCollection"`. `OpenContext.tableNodeId` yorumu güncellenir.

- [ ] **Adım 1: Başarısız testler.**
  - `foreign-table-model.test.ts`: `newForeignColumn` alanları; `addForeignColumn` sona ekler; `updateForeignColumn` `attnum`/`original` değiştirmez (yamada olsa bile tip düzeyinde engelli; çalışma anında da korunur); `removeForeignColumn`; `removedForeignColumns` (ad değişen yüklü kolon kaldırılmış sayılmaz; yeni kolon hiç görünmez; attnum sırası); `restoreForeignColumn` (özgün [1,2,3] + taslak [1,3,yeni] → 2 geri gelince [1,2,3,yeni]; [3,yeni] → 1 geri gelince [1,3,yeni]; ikinci çağrı no-op; özgün değerlerle döner); `foreignColumnIndexByAttnum` (bulunan/yok/yeni kolonlu); `foreignColumnNotes` (create → hepsi []; tip değişimi; collation değişimi; yalnız ad değişimi → []; yeni kolon → []); `foreignServerChoices` (etiket `ad (fdw)`; mevcut listede yoksa başta; boş mevcut → eklenmez).
  - `forms-model.test.ts`: `FORM_PATHS.foreign_table === FOREIGN_TABLE_PATHS`; `columns[1].options[0].name` → alan (`columns` kökü); üst-düzey `columns` → genel; `server` → alan; **her `ObjectKind` için `FORM_PATHS` girdisi** — `publication`/`subscription` dışındaki her tür boş olmayan bir küme (iki tür 40b'ye kadar boş; test bunu açıkça yazar).
  - `designer-open.test.ts`: `…/ftbl:40/col:2` düğümünden `edit` → `openAlter({ object: { kind: "foreign_table", oid: 40 } })`, başlık `tdes.tab.edit("Foreign Table", "<ftbl etiketi>")` (kolon etiketi değil), `requestFocus(id, "column:2")`; aynı foreign table'ın açık sekmesi varsa etkinleşir ve odak istenir; kolon düğümünde `drop` → `tdes.open.rowInTable`.
  - `refresh-model.test.ts`: foreign table alter (kolon düğümünden açılmış `ctx.tableNodeId`) → yüklü `columnCollection` + üst `ftables` koleksiyonu; yüklü değilse eklenmez; şema değişiminde yeni şemanın yüklü `foreignTableCollection`'ı; create'ten dönüşte etiketle bulunan `foreignTable` düğümünün kolonları; tablo davranışı aynı (gerileme).
- [ ] **Adım 2: Başarısızlığı gör.**
- [ ] **Adım 3: Uygula.**
- [ ] **Adım 4: Doğrulama.** `npm run test`, `npm run typecheck`, **Boyut doğrulaması** (`ForeignTableForm-*.js` ayrı parça; "Kolon sırası değiştirilemez; yeni kolonlar sona" ve "Yalnız yerel tanımdan çıkar" ana pakette yok; ana paket değişmedi — açıcı/yenileme tembel).
- [ ] **Adım 5: Commit** (`feat(designer): Foreign Table formu (kolonlar, kolon seçenekleri, geri al, attnum odağı); foreign table yenilemesi ve başlığı`).

---

### Task 7: Elle kontrol listesi, spec notları ve bütünleşik doğrulama

**Dosyalar:** Değiştir `docs/smoke-test.md`, `docs/superpowers/specs/2026-11-19-object-dialogs-remaining-design.md`.

- [ ] **Adım 1: `docs/smoke-test.md`** — Plan 39a bölümündeki "diyalog ve menü Plan 40'tadır" cümlesini "Plan 40a bölümündedir" olarak güncelle (39b bölümü "Plan 40b"); ardına **"## Nesne diyalogları: FDW / Server / User Mapping / Foreign Table arayüzü (Plan 40a)"** (ön koşul: Docker PG 10, 13 ve 16+; `CREATE EXTENSION postgres_fdw`; kendi FDW'niz `CREATE FOREIGN DATA WRAPPER my_fdw` (NO HANDLER); loopback server (`host 127.0.0.1`, aynı konteyner); süper kullanıcı ve USAGE yetkisi olmayan süper kullanıcı dışı rol; üretim etiketli sunucu; INHERITS'li ve CHECK'li foreign table). Maddeler (hepsi `- [ ] … **[—]**`):
  - menü: FDWs/Foreign Servers/User Mappings/Foreign Tables koleksiyonlarında Oluştur; FDW/server/foreign table düğümünde Düzenle/Yeniden adlandır/Sil, Yetkiler/Bakım/Yedekle yok; user mapping'de Yeniden adlandır **yok**; foreign table kolonunda yalnız Düzenle; Publications/Subscriptions'da henüz designer eylemi yok; kilitli sunucuda kapalı;
  - FDW: oluştur (NO HANDLER, `pg_catalog.postgresql_fdw_validator` seç, seçenek ekle; süper kullanıcı olmayanla 42501 ipucu); düzenle (handler/validator değişince Yıkıcı notu + onay; seçenek SET/ADD/DROP tek ifade; ad değişimi sonrası sekme başlığı ve ağaç); `postgres_fdw` salt okunur gerekçeli (altındaki server düzenlenebilir); sil CASCADE kutusu, işaretliyken DataLoss ve üretimde ad yazma; bağlı server varken CASCADE'siz silme → 2BP01 Türkçe ipucu;
  - Server: FDW altında oluştur (FDW salt okunur, `parentOid` bağlamı); tür alter'da salt okunur; sürüm boşaltma → `VERSION NULL`; seçeneklere `password` yazınca uyarı "Parola için parola alanını kullanın." ve arka uç alan hatası; `sslpassword`'lü server salt okunur gerekçeli; parola alanı (aşağıdaki gizli değer maddeleri); postgres_fdw server'ında parola → HV00D ipucu ve sabit gizli hata iletisi; sil CASCADE;
  - User Mapping: PUBLIC ve rol için oluştur; `user` + parola; alter'da rol salt okunur; parola tanımlıyken "Parolayı kaldır" sunulur, değilken sunulmaz; seçenekleri okunamayan eşleme (başka rolün eşlemesi, süper kullanıcı olmayan bağlantı) salt okunur notlu ve silme reddi diyalog şeridinde; sil CASCADE kutusu **yok**; loopback eşleme ile `SELECT` foreign table'dan çalışır (parola doğru gitti);
  - **gizli değer:** parola alanı noktalı (`type=password`); önizlemede `********`, Kopyala ve "Query Tool'da aç" kapalı; değer girilmeden Uygula kapalı ve gerekçe "Parolayı girin."; niyet "Değiştirme"ye dönünce alan boşalır ve Uygula yeniden kapanır; başarılı uygulama/yeniden yükleme/sekme kapatma sonrası alan boş; DevTools'ta (geliştirici yapısı) `localStorage`/`sessionStorage`'da değer yok; hata toast'unda ve sekme hata alanında değer yok (sabit ileti); düz metin uyarısı (`log_statement`) planda görünür;
  - Foreign Table: oluştur (server listesi `ad (fdw)`, kolon ekle/tip/NOT NULL/DEFAULT/COLLATE, kolon seçeneği `column_name`, tablo seçeneği `table_name`); düzenle (kolon ekle sona; kolon sil + Geri al özgün konuma; tip değişimi notu; yeniden adlandırma; a↔b takası alan hatası; kolon sırası hatası genel şeritte; `SET SCHEMA` sonrası yeni şemanın Foreign Tables koleksiyonu yenilenir); kolon düğümünden Düzenle → doğru kolon odaklanır ve vurgulanır, sekme başlığı foreign table adı; INHERITS/CHECK'li foreign table salt okunur gerekçeli; server değişimi alanı alter'da salt okunur; sil CASCADE (yerel veri yok notu);
  - klavye/erişilebilirlik/tema: seçenek ve kolon satırlarında Sil/Geri al klavyeyle ve anlamlı `aria-label`; parola radio grubu; açık/koyu tema; dar pencere ≈1100 px;
  - "Ölçümler" altına son paket ölçümü (ana, başlangıç, mapDeps, telafi kaydı).
- [ ] **Adım 2: Spec** — durum satırı "Plan 34–39b ve 40a uygulandı; Plan 40b (Publication/Subscription ön yüzü) kalan"; §15'in ardına **"## 16. Plan 40a notları (Grup C ön yüzü, FDW ailesi)"**: bölme kararı ve gerekçesi; telafi kaydı ve ölçümler (önce/sonra ana ve başlangıç baytları, mapDeps); gizli değer altyapısı (`secretKindOf` tek karar noktası, tek alan kararı, `clear` yalnız `passwordSet`; subscription kolu modelde hazır); `OptionsEditor` kuralları (uyarılar engellemez, `original` korunur, kapsam iletileri); foreign table kolon geri al konumu ve `attnum` odağı; User Mapping'de Yeniden adlandır yok; `formMissing` yalnız publication/subscription için; backlog (seçenek adı öneri listesi, foreign table veri menüsü, FDW yetkileri, kolon yorumları).
- [ ] **Adım 3: Bütünleşik doğrulama.** `npm run test`, `npm run typecheck`, `npm run build`, `npm run bundle:check`; `cargo test --workspace` (Docker'sız; Rust değişmedi; bindings gürültüsü `git checkout -- src/ipc/bindings/` ile geri alınır), `cargo clippy --workspace --all-targets -- -D warnings`.
- [ ] **Adım 4: Kapanış grep'leri:** `console\.` / `localStorage|sessionStorage|indexedDB` / `innerHTML` `src/features/designer` → yeni dosyalarda boş; `strings-fdw` yalnız designer form/model dosyalarında; `formMissing` yalnız `publication`/`subscription` girdilerinde; `src/app/strings.ts`'te `confirmTitle` yok; `kind === "role"` biçiminde gizli değer koşulu `designer-controller.ts`'te kalmadı (`secretKindOf` kullanılıyor).
- [ ] **Adım 5: Commit** (`docs(designer): FDW ailesi arayüzü elle kontrol listesi, spec §16 ve durum; bütünleşik doğrulama`).

---

## Kapanış kontrolü (Plan 40a bitişi)

- Dört tür için tam akış: menü → açma (create'te doğru `parentOid`/`schemaOid` bağlamı) → düzenleme → önizleme (gizli değer maskeli) → kapılı uygulama (gizli değer yalnız `ApplyOptions.password`) → başlık + ağaç yenileme; silme seçenekleri türe uygun; salt okunur nesneler gerekçeli.
- `bundle:check` geçer; tavanlar yalnız düşmüş olabilir; yeni kod/metin yalnız tembel parçalarda; telafi davranışı değiştirmedi.
- Elle kontrol maddeleri `[—]`; final inceleme sonrası `main`'e yerel birleştirme **yalnızca kullanıcı onayıyla** ("main'e yerel birleştir").

## Öz inceleme (plan yazımı sonrası)

- **Spec kapsamı:** §1 ana paket kuralı → Global Constraints + Task 1 (adı konmuş telafi, yalnız düşürme, dur ve sor); §1 gizli değerler → Karar 5–8, Task 2; §1 genel `OPTIONS` → Karar 10, Task 3; §1 salt okunur (eklentiye ait) → Karar 16; §4.2 FDW → Task 4 (handler/validator lookup, Destructive notları, süper kullanıcı ipucu); §4.2 Server → Task 4 (`fdw` bağlamdan, `TYPE` alter'da salt okunur, CASCADE); §4.2 User Mapping → Task 5 (ad yok → Yeniden adlandır yok, rol kimliği, okunamayan seçenekler); §4.2 Foreign Table → Task 6 (kolon işlemleri, server değişmez, CHECK/kalıtım/PARTITION OF salt okunur); §5 tembel formlar, ortak `OptionsEditor`, parola alanı, Query Tool kapalı, mapDeps ölçümü → Task 1–6; §6 güvenlik (günlüğe/depolamaya yazmama) → Global Constraints + Task 2 testleri + Task 7 grep'leri; §7 ön yüz testleri (doğrulama, fark, gizli değer yaşam döngüsü, reaktivite) → her görevin Adım 1'i; §13 düğüm kimlikleri → Task 1/5/6 testleri; §14.1 (`editable`/`unsupported` varsayılansız, `attnum` salt okunur, `passwordSet` yetkisiz, `=` ve gizli anahtar kuralları) → Global Constraints, Karar 10/14; §14.2 yollar → `*_PATHS`; §14.3 notlar → `fdwNotes`, `foreignColumnNotes`; §14.4 ön yüz parola istemi genişletmesi → Task 2; §14.5 `parentOid` ve `attnum` odağı → Karar 4/15, Task 5/6; §14.6 lookup'lar → Task 4/6; §15.4 ön yüz maddesi (subscription `connection === "set"`) → Task 2 (form 40b).
- **Yer tutucu taraması:** "TBD/TODO" yok; `formMissing` publication/subscription için bilinçli olarak 40b'ye kalır (Karar 19). Telafi B koşulludur ve tetik koşulu (A yetmezse) yazılıdır.
- **Tip tutarlılığı:** `ForeignDataWrapperDef`/`ForeignServerDef`/`UserMappingDef`/`ForeignTableDef`/`ForeignColumnDef` (`attnum: number | null`)/`GenericOption`/`ProcRef`/`PasswordChange`/`CreateContext.parentOid`/`ApplyOptions.password`/`LookupRequest` (`fdw_handlers`, `fdw_validators`, `foreign_servers`, `roles`, `schemas`, `collations`, `types`) bindings'ten; `secretKindOf` (Task 2) → denetleyici, ApplyBar, SecretField; `OptionsEditor` (Task 3) → Task 4–6; `as*`/`*Patch` (`fdw-model.ts`, Task 4) → Task 5–6; `FDW_PATHS`/`FOREIGN_SERVER_PATHS`/`USER_MAPPING_PATHS`/`FOREIGN_TABLE_PATHS` → `FORM_PATHS`.
- **Bayt riski:** Task 1 kancasının tahmini maliyeti ≈ +135…+150 B, telafi A ≈ −180…−200 B; A'nın yetmediği durumda B ≈ −800 B vardır. Diğer görevler ana paketi değiştirmez (her UI görevinde ölçülür).

---

## Plan 40b kapsam notu (Publication ve Subscription ön yüzü)

Ayrı plan belgesi (`docs/superpowers/plans/<tarih>-object-dialogs-p40b-pub-sub-on-yuz.md`) 40a birleştikten sonra yazılır; bağlayıcı kaynak spec §15 ve §16 (40a notları). Öngörülen görevler (~6):

1. **Ana paket:** `DDL_OBJECT_KINDS`'e `"publication", "subscription"` (koleksiyonlar türetilir; ACL/bakım/yedek yok) + adı konmuş telafi: birincil aday **Explorer menü etiketlerinin** (`t.menu` 25 eylem etiketi + kısayol, ölçülen 759 B) tembel `ExplorerMenuPopup`'a taşınması (40a'da kullanılmadıysa; tahmini net −800 B); kullanıldıysa yeni aday taraması (dur ve sor kuralı aynen). Tavanlar ölçülen değere indirilir.
2. **Publication formu (`PublicationForm`, `publication-model.ts`):** `allTables` yalnız create (alter salt okunur), tablolar satır listesi (`tables` lookup; tablo başına isteğe bağlı kolon listesi `table_columns` lookup ve `WHERE` serbest SQL `textarea` + `FreeSqlNote`; PG 15+ ipuçları), şemalar (`schemas` lookup; PG 15+), `publish` dört onay kutusu (`truncate` PG 11+), `viaPartitionRoot` (PG 13+, not), `publishGeneratedColumns` (PG 18+; `null` ≡ `none`), sahip, yorum; istemci notları: tablo/şema çıkarma ve işlem kapatma Yıkıcı, kolon/süzgeç değişimi DROP+ADD notu; kolon listesi + şema birlikteliği uyarısı; `PUBLICATION_PATHS` (spec §15.2). Eklentiye ait yayın salt okunur.
3. **Subscription formu (`SubscriptionForm`, `subscription-model.ts`):** bağlantı dizgesi `SecretField kind="connection" path="connection"` (create'te `set` zorunlu ve tek seçenek; alter'da `keep`/`set`, `clear` hiç sunulmaz; `connectionMasked` salt okunur gösterim, `null` → "görüntülemek için yetki gerekir"); yayın adları serbest liste (en az bir); `enabled`; slot (`slotName` / "Slot yok" `noSlot`, `[a-z0-9_]` ipucu); yalnız create `createSlot`/`copyData`/`connect` (`connect = false` iken diğer ikisi kapalı ve temizlenir); `synchronousCommit`, `binary`, `streaming`, `twoPhase` (yalnız create), `disableOnError`, `origin`, `passwordRequired`, `runAsOwner`, `failover` — sürüm ipuçları, gizleme yok; **`refreshPublication`** alanı (yalnız alter: "Yayınları yenile (REFRESH PUBLICATION)" kutusu + `copyData` alt kutusu; etkin abonelik ve two_phase notları; Yıkıcı + transaction dışı notu); durum kuralı ipuçları (slot/failover değişimi için devre dışı bırakma); aynı küme `createSlot` uyarısı arka uçtan; `SUBSCRIPTION_PATHS`; `errors.ts`'te `role_password_missing` için abonelikte "Bağlantı dizgesi gönderilmedi; …" metni (`secretKindOf` ile).
4. **Silme diyaloğu `keepSlot`:** `dropOptionsFor` dönüşüne `keepSlot: boolean` (yalnız `subscription`), `drop-controller` `setKeepSlot` (cascade kalıbı: sürüm ilerler, onay sıfırlanır, önizleme yeniden), `dropRequest(…, keepSlot)` alanı yalnız subscription'da yazar; `DropDialog`'da **"Slotu bırakarak sil"** kutusu + `KEEP_SLOT_NOTE` açıklaması ve XX000/08006 ipucunun bu kutuyu önermesi; Publication/Subscription'da CASCADE yok (mevcut). Testler: model, denetleyici, istek JSON'u.
5. **Okuma izni ve hatalar:** PG 10–13 kısıtlı rolde `ddl_load` `Invalid(SUBSCRIPTION_PRIVILEGE_MSG)` → designer sekmesi **satır içi** hata (toast yok; mevcut `error` durumu + yeniden dene); `subconninfo` okunamıyorsa düzenlenebilir form + not; `formMissing` korumasının tamamen kaldırılması (`tdes.view.formMissing` silinir; her `ObjectKind` için `FORM_PATHS` boş olmayan küme testi).
6. **Elle kontrol (Plan 40b bölümü; iki `wal_level=logical` konteyner), spec §17 notları, bütünleşik doğrulama.**
