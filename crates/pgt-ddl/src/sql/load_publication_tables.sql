-- Yayındaki tablolar (PG 15+; Plan 39b Karar 16). $1 = pg_publication oid'i. `pg_publication_rel` satırları birebir
-- (kalıtım çocukları kendi satırlarıyla; üretici `ONLY` yazar). Kolon listesi `attnum` sırasıyla (NULL = tüm kolonlar),
-- süzgeç `pg_get_expr`. Sıra: şema, ad (COLLATE "C").
SELECT n.nspname::text AS schema,
       c.relname::text AS name,
       CASE WHEN r.prattrs IS NULL THEN NULL
            ELSE ARRAY(SELECT a.attname::text FROM pg_attribute a
                       WHERE a.attrelid = r.prrelid AND a.attnum = ANY (r.prattrs::int2[])
                       ORDER BY a.attnum)
       END AS columns,
       pg_get_expr(r.prqual, r.prrelid) AS row_filter
FROM pg_publication_rel r
JOIN pg_class c ON c.oid = r.prrelid
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE r.prpubid = $1
ORDER BY n.nspname::text COLLATE "C", c.relname::text COLLATE "C"
