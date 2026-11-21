-- FDW doğrulayıcı fonksiyonları (Plan 39a): argümanlar `(text[], oid)` (`proargtypes` = '1009 26'; yerleşik
-- `pg_catalog.postgresql_fdw_validator` dahil). value = ad, detail = şema. Ad sırası (C); en çok 5000.
SELECT p.proname::text AS value, n.nspname::text AS detail
FROM pg_proc p
JOIN pg_namespace n ON n.oid = p.pronamespace
WHERE p.proargtypes::text = '1009 26'
ORDER BY p.proname::text COLLATE "C", n.nspname::text COLLATE "C"
LIMIT 5000
