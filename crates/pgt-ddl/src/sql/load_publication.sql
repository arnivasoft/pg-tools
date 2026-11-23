-- Publication (Plan 39b Karar 16). $1 = pg_publication oid'i (yoksa satır yok → NotFound). Sürüme bağlı bayraklar
-- (`pubtruncate`, `pubviaroot`, `pubgencols`) ayrı sorguda (`PUBLICATION_FLAGS_SQL`). Eklentiye ait yayın: eklenti adı.
SELECT p.pubname::text AS name,
       pg_get_userbyid(p.pubowner)::text AS owner,
       obj_description(p.oid, 'pg_publication') AS comment,
       p.puballtables AS all_tables,
       p.pubinsert AS ins,
       p.pubupdate AS upd,
       p.pubdelete AS del,
       (SELECT e.extname::text FROM pg_depend d JOIN pg_extension e ON e.oid = d.refobjid
        WHERE d.classid = 'pg_publication'::regclass AND d.objid = p.oid AND d.deptype = 'e') AS extension
FROM pg_publication p
WHERE p.oid = $1
