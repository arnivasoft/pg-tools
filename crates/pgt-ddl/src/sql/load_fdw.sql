-- Foreign data wrapper (Plan 39a). $1 = pg_foreign_data_wrapper oid'i (yoksa satır yok → NotFound).
-- handler/validator: şema ve ad ayrı (0 → NULL). Seçenekler katalog sırasıyla (WITH ORDINALITY) iki paralel dizi;
-- gizli anahtarın (`password` ile biten) değeri SQL'de NULL'a çevrilir: ham değer istemciye hiç gelmez.
-- Gizli anahtar sınaması: `password` + sonda yalnız harf/rakam/_ olmayan karakterler (boşluk, sekme, NBSP …). Rust
-- `is_secret_key`'in (trim + ends_with) üst kümesidir: ham değer belleğe hiç girmez; fazladan NULL'lanan değeri
-- yükleyici gizli sayar (salt okunur).
SELECT w.fdwname::text AS name,
       pg_get_userbyid(w.fdwowner)::text AS owner,
       nh.nspname::text AS handler_schema,
       ph.proname::text AS handler_name,
       nv.nspname::text AS validator_schema,
       pv.proname::text AS validator_name,
       ARRAY(SELECT o.option_name::text
             FROM pg_options_to_table(w.fdwoptions) WITH ORDINALITY o(option_name, option_value, n)
             ORDER BY o.n) AS option_names,
       ARRAY(SELECT CASE WHEN lower(o.option_name) ~ 'password[^[:alnum:]_]*$' THEN NULL ELSE o.option_value::text END
             FROM pg_options_to_table(w.fdwoptions) WITH ORDINALITY o(option_name, option_value, n)
             ORDER BY o.n) AS option_values,
       obj_description(w.oid, 'pg_foreign_data_wrapper') AS comment,
       (SELECT e.extname::text FROM pg_depend d JOIN pg_extension e ON e.oid = d.refobjid
        WHERE d.classid = 'pg_foreign_data_wrapper'::regclass AND d.objid = w.oid
          AND d.refclassid = 'pg_extension'::regclass AND d.deptype = 'e'
        ORDER BY 1 LIMIT 1) AS extension
FROM pg_foreign_data_wrapper w
LEFT JOIN pg_proc ph ON ph.oid = w.fdwhandler AND w.fdwhandler <> 0
LEFT JOIN pg_namespace nh ON nh.oid = ph.pronamespace
LEFT JOIN pg_proc pv ON pv.oid = w.fdwvalidator AND w.fdwvalidator <> 0
LEFT JOIN pg_namespace nv ON nv.oid = pv.pronamespace
WHERE w.oid = $1
