-- Yayındaki şemalar (`TABLES IN SCHEMA`, PG 15+; Plan 39b Karar 16). $1 = pg_publication oid'i; ad sırası (COLLATE "C").
SELECT n.nspname::text AS name
FROM pg_publication_namespace pn
JOIN pg_namespace n ON n.oid = pn.pnnspid
WHERE pn.pnpubid = $1
ORDER BY n.nspname::text COLLATE "C"
