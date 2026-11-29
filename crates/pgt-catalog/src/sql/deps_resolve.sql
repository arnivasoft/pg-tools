SELECT u.ord::int8 AS ord, o.type::text AS type_label, o.identity::text AS identity, o.schema::text AS obj_schema,
       (SELECT d.oid FROM pg_database d WHERE d.datname = current_database()) AS db_oid,
       h.kind, h.oid, h.attnum, h.name, h.schema_oid, h.schema_name, h.rel_oid, h.rel_kind, h.owner, h.is_system
FROM unnest($1::oid[], $2::oid[], $3::int4[]) WITH ORDINALITY AS u(classid, objid, objsubid, ord)
CROSS JOIN LATERAL pg_identify_object(u.classid, u.objid, u.objsubid) o
LEFT JOIN LATERAL (
  SELECT CASE WHEN c.relispartition THEN 'partition' WHEN c.relkind IN ('r', 'p') THEN 'table' WHEN c.relkind = 'v' THEN 'view'
              WHEN c.relkind = 'm' THEN 'matview' WHEN c.relkind = 'S' THEN 'sequence' ELSE 'foreignTable' END,
         c.oid, 0::int2, c.relname::text, n.oid, n.nspname::text,
         CASE WHEN c.relkind = 'S' OR (c.relkind = 'f' AND NOT c.relispartition) THEN 0::oid ELSE c.oid END,
         CASE WHEN c.relkind = 'S' OR (c.relkind = 'f' AND NOT c.relispartition) THEN '' ELSE c.relkind::text END,
         NULL::text, {SYS}
  FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE u.classid = 1259 AND u.objsubid = 0 AND c.oid = u.objid AND c.relkind IN ('r', 'p', 'v', 'm', 'S', 'f')
    AND NOT (c.relkind = 'S' AND EXISTS (SELECT 1 FROM pg_depend i WHERE i.classid = 1259 AND i.objid = c.oid AND i.deptype = 'i'))
  UNION ALL
  SELECT 'column', 0::oid, a.attnum, a.attname::text, n.oid, n.nspname::text, c.oid, c.relkind::text, c.relname::text, {SYS}
  FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE u.classid = 1259 AND u.objsubid > 0 AND a.attrelid = u.objid AND a.attnum = u.objsubid AND NOT a.attisdropped
    AND (c.relkind IN ('r', 'p', 'v', 'm') OR (c.relkind = 'f' AND c.relispartition))
  UNION ALL
  SELECT 'index', ic.oid, 0::int2, ic.relname::text, n.oid, n.nspname::text, c.oid, c.relkind::text, c.relname::text, {SYS}
  FROM pg_index x JOIN pg_class ic ON ic.oid = x.indexrelid JOIN pg_class c ON c.oid = x.indrelid JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE u.classid = 1259 AND u.objsubid = 0 AND x.indexrelid = u.objid AND c.relkind IN ('r', 'p', 'm')
  UNION ALL
  SELECT CASE WHEN p.prokind = 'p' THEN 'procedure' WHEN p.prorettype = 'trigger'::regtype THEN 'triggerFunction' ELSE 'function' END,
         p.oid, 0::int2, p.proname::text, n.oid, n.nspname::text, 0::oid, '', NULL::text, {SYS}
  FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
  WHERE u.classid = 1255 AND p.oid = u.objid AND p.prokind IN ('f', 'w', 'p') AND NOT {EXT}
  UNION ALL
  SELECT CASE WHEN t.typtype = 'd' THEN 'domain' ELSE 'type' END, t.oid, 0::int2, t.typname::text, n.oid, n.nspname::text, 0::oid, '', NULL::text, {SYS}
  FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace
  WHERE u.classid = 1247 AND t.oid = u.objid AND t.typtype IN ('d', 'e', 'c', 'r', 'b')
    AND (t.typtype <> 'c' OR EXISTS (SELECT 1 FROM pg_class c WHERE c.oid = t.typrelid AND c.relkind = 'c'))
    AND NOT EXISTS (SELECT 1 FROM pg_type el WHERE el.oid = t.typelem AND el.typarray = t.oid)
  UNION ALL
  SELECT 'constraint', k.oid, 0::int2, k.conname::text, n.oid, n.nspname::text, c.oid, c.relkind::text, c.relname::text, {SYS}
  FROM pg_constraint k JOIN pg_class c ON c.oid = k.conrelid JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE u.classid = 2606 AND k.oid = u.objid AND c.relkind IN ('r', 'p') AND k.contype IN ('p', 'u', 'c', 'x', 'f')
  UNION ALL
  SELECT 'trigger', g.oid, 0::int2, g.tgname::text, n.oid, n.nspname::text, c.oid, c.relkind::text, c.relname::text, {SYS}
  FROM pg_trigger g JOIN pg_class c ON c.oid = g.tgrelid JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE u.classid = 2620 AND g.oid = u.objid AND c.relkind IN ('r', 'p') AND NOT g.tgisinternal
  UNION ALL
  SELECT 'policy', o2.oid, 0::int2, o2.polname::text, n.oid, n.nspname::text, c.oid, c.relkind::text, c.relname::text, {SYS}
  FROM pg_policy o2 JOIN pg_class c ON c.oid = o2.polrelid JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE u.classid = 3256 AND o2.oid = u.objid AND c.relkind IN ('r', 'p')
  UNION ALL
  SELECT 'schema', n.oid, 0::int2, n.nspname::text, n.oid, n.nspname::text, 0::oid, '', NULL::text, {SYS}
  FROM pg_namespace n WHERE u.classid = 2615 AND n.oid = u.objid
  UNION ALL
  SELECT 'extension', e.oid, 0::int2, e.extname::text, 0::oid, NULL::text, 0::oid, '', NULL::text, false
  FROM pg_extension e WHERE u.classid = 3079 AND e.oid = u.objid
  UNION ALL
  SELECT 'foreignServer', s.oid, 0::int2, s.srvname::text, 0::oid, NULL::text, s.srvfdw, '', NULL::text, false
  FROM pg_foreign_server s WHERE u.classid = 1417 AND s.oid = u.objid
  UNION ALL
  SELECT 'publication', p2.oid, 0::int2, p2.pubname::text, 0::oid, NULL::text, 0::oid, '', NULL::text, false
  FROM pg_publication p2 WHERE u.classid = 6104 AND p2.oid = u.objid
  UNION ALL
  SELECT 'subscription', u.objid, 0::int2, ''::text, 0::oid, NULL::text, 0::oid, '', NULL::text, false
  WHERE u.classid = 6100
) h(kind, oid, attnum, name, schema_oid, schema_name, rel_oid, rel_kind, owner, is_system) ON true
WHERE o.identity IS NOT NULL
ORDER BY u.ord
