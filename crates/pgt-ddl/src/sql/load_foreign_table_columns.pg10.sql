-- Foreign table kolonları, attnum sırasıyla (Plan 39a). $1 = pg_class oid'i. PG 10–11: attgenerated yok (üretilmiş
-- kolon PG 12+); yalnız attidentity sınanır.
-- type_name: format_type (arama yolunda görünmeyen tip şema nitelikli). default: pg_get_expr. collation yalnızca
-- tipin varsayılanından FARKLIysa. Kolon seçenekleri katalog sırasıyla iki paralel dizi; gizli anahtarın değeri
-- SQL'de NULL'a çevrilir.
-- Gizli anahtar sınaması: `password` + sonda yalnız harf/rakam/_ olmayan karakterler (boşluk, sekme, NBSP …). Rust
-- `is_secret_key`'in (trim + ends_with) üst kümesidir: ham değer belleğe hiç girmez; fazladan NULL'lanan değeri
-- yükleyici gizli sayar (salt okunur).
SELECT a.attnum,
       a.attname::text AS name,
       format_type(a.atttypid, a.atttypmod)::text AS type_name,
       a.attnotnull AS not_null,
       pg_get_expr(d.adbin, d.adrelid) AS default_expr,
       CASE WHEN a.attcollation <> 0 AND a.attcollation <> t.typcollation THEN co.collname::text END AS collation,
       (a.attidentity::text <> '') AS generated,
       ARRAY(SELECT o.option_name::text
             FROM pg_options_to_table(a.attfdwoptions) WITH ORDINALITY o(option_name, option_value, n)
             ORDER BY o.n) AS option_names,
       ARRAY(SELECT CASE WHEN lower(o.option_name) ~ 'password[^[:alnum:]_]*$' THEN NULL ELSE o.option_value::text END
             FROM pg_options_to_table(a.attfdwoptions) WITH ORDINALITY o(option_name, option_value, n)
             ORDER BY o.n) AS option_values
FROM pg_attribute a
JOIN pg_type t ON t.oid = a.atttypid
LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
LEFT JOIN pg_collation co ON co.oid = a.attcollation
WHERE a.attrelid = $1 AND a.attnum > 0 AND NOT a.attisdropped
ORDER BY a.attnum
