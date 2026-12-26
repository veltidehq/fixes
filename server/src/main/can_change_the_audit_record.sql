-- Says whether a user is, or can become, one that can change the audit record or its protection.
-- $1 is the user of `serve`, for `migrate`, which makes the tables itself. NULL is the login of this connection.
-- NOTE: `session_user`, because a login can start with another role, and RESET ROLE brings its own rights back.
SELECT EXISTS (
    SELECT FROM pg_roles AS strong
    WHERE pg_has_role(coalesce($1::name, session_user), strong.oid, 'MEMBER') AND (
        strong.rolsuper
        -- PostgreSQL warns that a program or a file of its server is a way to become a superuser.
        OR strong.rolname IN ('pg_execute_server_program', 'pg_read_server_files', 'pg_write_server_files')
        OR ($1 IS NOT NULL AND strong.rolname = current_user)
        OR strong.oid IN (
            SELECT datdba FROM pg_database WHERE datname = current_database()
            UNION ALL
            SELECT nspowner FROM pg_namespace WHERE nspname = 'access'
            UNION ALL
            SELECT entries.relowner FROM pg_class AS entries
            JOIN pg_namespace AS place ON place.oid = entries.relnamespace
            WHERE place.nspname = 'access' AND entries.relname = 'audit_entries'
            UNION ALL
            SELECT refuses.proowner FROM pg_proc AS refuses
            JOIN pg_namespace AS place ON place.oid = refuses.pronamespace
            WHERE place.nspname = 'access' AND refuses.proname = 'refuse_change_of_audit_entries'
        )
    )
)
