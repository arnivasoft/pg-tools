-- Yayındaki tablolar (PG 10–14; Plan 39b Karar 16): kolon listesi ve süzgeç yok (NULL). $1 = pg_publication oid'i.
SELECT n.nspname::text AS schema,
       c.relname::text AS name,
       NULL::text[] AS columns,
       NULL::text AS row_filter
FROM pg_publication_rel r
JOIN pg_class c ON c.oid = r.prrelid
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE r.prpubid = $1
ORDER BY n.nspname::text COLLATE "C", c.relname::text COLLATE "C"
