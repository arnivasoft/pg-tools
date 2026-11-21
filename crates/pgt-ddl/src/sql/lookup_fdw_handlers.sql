-- FDW handler fonksiyonları (Plan 39a): dönüşü `fdw_handler`, argümansız. value = ad, detail = şema (ayrı alanlar:
-- `ForeignDataWrapperDef.handler` `ProcRef`; ad noktalı olabilir, birleşik metin ayrıştırılmaz). Ad sırası (C); en çok 5000.
SELECT p.proname::text AS value, n.nspname::text AS detail
FROM pg_proc p
JOIN pg_namespace n ON n.oid = p.pronamespace
WHERE p.prorettype = 'fdw_handler'::regtype AND p.pronargs = 0
ORDER BY p.proname::text COLLATE "C", n.nspname::text COLLATE "C"
LIMIT 5000
