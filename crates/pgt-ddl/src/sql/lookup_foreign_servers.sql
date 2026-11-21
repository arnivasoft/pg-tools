-- Foreign server'lar (Plan 39a; foreign table seçicisi). value = server adı, detail = FDW adı. Ad sırası (C); en çok 5000.
SELECT s.srvname::text AS value, w.fdwname::text AS detail
FROM pg_foreign_server s
JOIN pg_foreign_data_wrapper w ON w.oid = s.srvfdw
ORDER BY s.srvname::text COLLATE "C"
LIMIT 5000
