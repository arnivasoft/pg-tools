SELECT s.classid, s.objid, s.objsubid, s.deptype::text AS code,
       (s.dbid = 0 OR s.dbid = (SELECT d.oid FROM pg_database d WHERE d.datname = current_database())) AS local,
       db.datname::text AS datname
FROM pg_shdepend s LEFT JOIN pg_database db ON db.oid = s.dbid
WHERE s.refclassid = $1::oid AND s.refobjid = $2::oid AND s.deptype <> 'p'
UNION ALL
SELECT 1259::oid, c.oid, 0, 't', true, NULL::text FROM pg_class c
WHERE $1::oid = 1213 AND c.reltablespace = $2::oid AND c.relkind IN ('r', 'p', 'm', 'i', 'I')
UNION ALL
SELECT 1262::oid, d.oid, 0, 't', true, NULL::text FROM pg_database d
WHERE $1::oid = 1213 AND d.dattablespace = $2::oid
ORDER BY 1, 2, 3, 4
LIMIT 20001
