-- User mapping (Plan 39a). $1 = pg_user_mappings.umid (yoksa satır yok → NotFound). umuser = 0 → PUBLIC (role NULL).
-- pg_user_mapping herkese açık değildir; pg_user_mappings görünümü umoptions'ı yetkisiz kullanıcıya NULL verir.
-- options_readable görünümün koşuludur (Plan 38 `user_mapping.sql` ile aynı ifade; seçeneksiz eşleme ile okunamayan
-- eşlemeyi ayırır). Gizli anahtarın (`password` ile biten) değeri SQL'de NULL'a çevrilir: ham parola istemciye hiç gelmez.
-- Gizli anahtar sınaması: `password` + sonda yalnız harf/rakam/_ olmayan karakterler (boşluk, sekme, NBSP …). Rust
-- `is_secret_key`'in (trim + ends_with) üst kümesidir: ham değer belleğe hiç girmez; fazladan NULL'lanan değeri
-- yükleyici gizli sayar (salt okunur).
SELECT s.srvname::text AS server,
       CASE WHEN u.umuser = 0 THEN NULL ELSE u.usename::text END AS role,
       u.umoptions IS NOT NULL
         OR (u.umuser <> 0 AND u.usename = current_user AND (pg_has_role(s.srvowner, 'USAGE') OR has_server_privilege(s.oid, 'USAGE')))
         OR (u.umuser = 0 AND pg_has_role(s.srvowner, 'USAGE'))
         OR COALESCE((SELECT r.rolsuper FROM pg_roles r WHERE r.rolname = current_user), false) AS options_readable,
       ARRAY(SELECT o.option_name::text
             FROM pg_options_to_table(COALESCE(u.umoptions, '{}')) WITH ORDINALITY o(option_name, option_value, n)
             ORDER BY o.n) AS option_names,
       ARRAY(SELECT CASE WHEN lower(o.option_name) ~ 'password[^[:alnum:]_]*$' THEN NULL ELSE o.option_value::text END
             FROM pg_options_to_table(COALESCE(u.umoptions, '{}')) WITH ORDINALITY o(option_name, option_value, n)
             ORDER BY o.n) AS option_values
FROM pg_user_mappings u
JOIN pg_foreign_server s ON s.oid = u.srvid
WHERE u.umid = $1
