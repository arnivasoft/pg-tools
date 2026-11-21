-- Foreign table başlığı (Plan 39a). $1 = pg_class oid'i; yalnız relkind 'f' (yoksa satır yok → NotFound).
-- Seçenekler katalog sırasıyla iki paralel dizi; gizli anahtarın (`password` ile biten) değeri SQL'de NULL'a çevrilir.
-- Salt okunurluk girdileri: is_partition (PARTITION OF), inherits (bölüm OLMAYAN kalıtım çocuğu YA DA kalıtım üst
-- tablosu: kolon değişikliği çocuklara yayılır), CHECK kısıt adları
-- (bayt sırasıyla), extension (pg_depend deptype 'e'), is_system.
-- Gizli anahtar sınaması: `password` + sonda yalnız harf/rakam/_ olmayan karakterler (boşluk, sekme, NBSP …). Rust
-- `is_secret_key`'in (trim + ends_with) üst kümesidir: ham değer belleğe hiç girmez; fazladan NULL'lanan değeri
-- yükleyici gizli sayar (salt okunur).
SELECT n.nspname::text AS schema,
       c.relname::text AS name,
       pg_get_userbyid(c.relowner)::text AS owner,
       s.srvname::text AS server,
       ARRAY(SELECT o.option_name::text
             FROM pg_options_to_table(ft.ftoptions) WITH ORDINALITY o(option_name, option_value, n)
             ORDER BY o.n) AS option_names,
       ARRAY(SELECT CASE WHEN lower(o.option_name) ~ 'password[^[:alnum:]_]*$' THEN NULL ELSE o.option_value::text END
             FROM pg_options_to_table(ft.ftoptions) WITH ORDINALITY o(option_name, option_value, n)
             ORDER BY o.n) AS option_values,
       obj_description(c.oid, 'pg_class') AS comment,
       (SELECT e.extname::text FROM pg_depend d JOIN pg_extension e ON e.oid = d.refobjid
        WHERE d.classid = 'pg_class'::regclass AND d.objid = c.oid
          AND d.refclassid = 'pg_extension'::regclass AND d.deptype = 'e'
        ORDER BY 1 LIMIT 1) AS extension,
       c.relispartition AS is_partition,
       ((NOT c.relispartition AND EXISTS (SELECT 1 FROM pg_inherits i WHERE i.inhrelid = c.oid))
         OR EXISTS (SELECT 1 FROM pg_inherits i WHERE i.inhparent = c.oid)) AS inherits,
       ARRAY(SELECT k.conname::text FROM pg_constraint k
             WHERE k.conrelid = c.oid AND k.contype = 'c'
             ORDER BY k.conname::text COLLATE "C") AS checks,
       (left(n.nspname, 3) = 'pg_' OR n.nspname = 'information_schema') AS is_system
FROM pg_class c
JOIN pg_namespace n ON n.oid = c.relnamespace
JOIN pg_foreign_table ft ON ft.ftrelid = c.oid
JOIN pg_foreign_server s ON s.oid = ft.ftserver
WHERE c.oid = $1 AND c.relkind = 'f'
