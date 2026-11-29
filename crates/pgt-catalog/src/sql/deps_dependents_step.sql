SELECT s.classid, s.objid, s.objsubid, min(s.code COLLATE "C") AS code, bool_or(s.keep) AS keep, bool_and(s.leaf) AS leaf FROM (
  SELECT f.classid AS f_class, f.objid AS f_oid, f.objsubid AS f_sub,
         CASE WHEN rw.oid IS NOT NULL OR ad.oid IS NOT NULL THEN 1259::oid ELSE d.classid END AS classid,
         COALESCE(rw.ev_class, ad.adrelid, d.objid) AS objid,
         CASE WHEN rw.oid IS NOT NULL THEN 0 WHEN ad.oid IS NOT NULL THEN ad.adnum::int4 ELSE d.objsubid END AS objsubid,
         d.deptype::text AS code, (d.classid = 1259 AND d.refclassid = 2606) AS keep,
         (ad.oid IS NOT NULL AND COALESCE(ga.attgenerated, '') = '') AS leaf
  FROM unnest($1::oid[], $2::oid[], $3::int4[]) AS f(classid, objid, objsubid)
  JOIN pg_depend d ON d.refclassid = f.classid AND d.refobjid = f.objid AND (f.objsubid = 0 OR d.refobjsubid = f.objsubid)
  LEFT JOIN pg_rewrite rw ON d.classid = 2618 AND rw.oid = d.objid AND rw.rulename = '_RETURN'
  LEFT JOIN pg_attrdef ad ON d.classid = 2604 AND ad.oid = d.objid
  LEFT JOIN pg_attribute ga ON ga.attrelid = ad.adrelid AND ga.attnum = ad.adnum
  WHERE d.deptype <> 'p'
) s
WHERE NOT (s.classid = s.f_class AND s.objid = s.f_oid AND (s.f_sub = 0 OR s.objsubid = s.f_sub OR s.objsubid = 0))
GROUP BY s.classid, s.objid, s.objsubid
ORDER BY s.classid, s.objid, s.objsubid
LIMIT 20001
