-- PG 10–14: `TABLES IN SCHEMA` yok → her zaman boş (parametre türü sabit kalsın diye $1 kullanılır).
SELECT NULL::text AS name WHERE false AND $1::oid IS NOT NULL
