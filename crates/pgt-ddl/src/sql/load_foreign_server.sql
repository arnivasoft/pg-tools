-- Foreign server (Plan 39a). $1 = pg_foreign_server oid'i (yoksa satır yok → NotFound).
-- Seçenekler katalog sırasıyla iki paralel dizi; gizli anahtarın (`password` ile biten) değeri SQL'de NULL'a çevrilir:
-- ham parola istemciye hiç gelmez (yükleyici yalnız `password` anahtarının varlığını `password_set` olarak bildirir).
SELECT s.srvname::text AS name,
       w.fdwname::text AS fdw,
       s.srvtype::text AS server_type,
       s.srvversion::text AS version,
       pg_get_userbyid(s.srvowner)::text AS owner,
       ARRAY(SELECT o.option_name::text
             FROM pg_options_to_table(s.srvoptions) WITH ORDINALITY o(option_name, option_value, n)
             ORDER BY o.n) AS option_names,
       ARRAY(SELECT CASE WHEN lower(o.option_name) LIKE '%password' THEN NULL ELSE o.option_value::text END
             FROM pg_options_to_table(s.srvoptions) WITH ORDINALITY o(option_name, option_value, n)
             ORDER BY o.n) AS option_values,
       obj_description(s.oid, 'pg_foreign_server') AS comment,
       (SELECT e.extname::text FROM pg_depend d JOIN pg_extension e ON e.oid = d.refobjid
        WHERE d.classid = 'pg_foreign_server'::regclass AND d.objid = s.oid
          AND d.refclassid = 'pg_extension'::regclass AND d.deptype = 'e'
        ORDER BY 1 LIMIT 1) AS extension
FROM pg_foreign_server s
JOIN pg_foreign_data_wrapper w ON w.oid = s.srvfdw
WHERE s.oid = $1
