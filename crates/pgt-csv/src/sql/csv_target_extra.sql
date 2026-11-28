-- csv_target ek bayrakları ($1 = tablo oid'i; PG 10–18 tek sürüm). RLS etkinliği PG'nin check_enable_rls kuralıdır:
-- süper kullanıcı ve BYPASSRLS atlar; sahip (ya da sahip rolün üyesi) yalnız FORCE ROW LEVEL SECURITY ile tabidir.
SELECT c.relrowsecurity
         AND NOT (r.rolsuper OR r.rolbypassrls)
         AND (c.relforcerowsecurity OR NOT pg_has_role(c.relowner, 'USAGE')) AS rls_active,
       has_table_privilege(c.oid, 'TRUNCATE') AS can_truncate,
       c.relhastriggers AS has_triggers,
       c.relhasrules AS has_rules
FROM pg_class c JOIN pg_roles r ON r.rolname = current_user
WHERE c.oid = $1
