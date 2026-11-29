WITH tgt(classid, objid, own) AS (
  SELECT $1::oid, $2::oid, true
  UNION ALL
  SELECT 2618::oid, r.oid, false FROM pg_rewrite r
  WHERE $1::oid = 1259 AND $3::int4 = 0 AND r.ev_class = $2::oid AND r.rulename = '_RETURN'
  UNION ALL
  SELECT 2604::oid, a.oid, false FROM pg_attrdef a
  WHERE $1::oid = 1259 AND a.adrelid = $2::oid AND ($3::int4 = 0 OR a.adnum = $3::int4)
),
raw(classid, objid, objsubid, code, src, keep) AS (
  SELECT CASE WHEN rw.oid IS NOT NULL OR ad.oid IS NOT NULL THEN 1259::oid ELSE d.refclassid END,
         COALESCE(rw.ev_class, ad.adrelid, d.refobjid),
         CASE WHEN rw.oid IS NOT NULL THEN 0 WHEN ad.oid IS NOT NULL THEN ad.adnum::int4 ELSE d.refobjsubid END,
         d.deptype::text, 'd'::text, (d.classid = 1259 AND d.refclassid = 2606)
  FROM tgt t
  JOIN pg_depend d ON d.classid = t.classid AND d.objid = t.objid AND (NOT t.own OR d.objsubid = $3::int4)
  LEFT JOIN pg_rewrite rw ON d.refclassid = 2618 AND rw.oid = d.refobjid AND rw.rulename = '_RETURN'
  LEFT JOIN pg_attrdef ad ON d.refclassid = 2604 AND ad.oid = d.refobjid
  WHERE d.deptype <> 'p'
  UNION ALL
  SELECT s.refclassid, s.refobjid, 0, s.deptype::text, 's', false
  FROM pg_shdepend s
  WHERE s.classid = $1::oid AND s.objid = $2::oid AND s.objsubid = $3::int4 AND s.deptype <> 'p'
    AND s.dbid IN (0, (SELECT db.oid FROM pg_database db WHERE db.datname = current_database()))
),
own_removed AS (
  SELECT * FROM raw x
  WHERE NOT (x.classid = $1::oid AND x.objid = $2::oid AND ($3::int4 = 0 OR x.objsubid IN (0, $3::int4)))
)
SELECT y.classid, y.objid, y.objsubid, y.code, y.src, y.keep FROM (
  SELECT o.classid, o.objid, o.objsubid, min(o.code COLLATE "C") AS code, 'd'::text AS src, bool_or(o.keep) AS keep
  FROM own_removed o WHERE o.src = 'd'
  GROUP BY o.classid, o.objid, o.objsubid
  UNION ALL
  SELECT DISTINCT o.classid, o.objid, o.objsubid, o.code, 's'::text, false
  FROM own_removed o WHERE o.src = 's'
) y
ORDER BY y.classid, y.objid, y.objsubid, y.src, y.code COLLATE "C"
LIMIT 5001
