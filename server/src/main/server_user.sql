-- Gives the user of `serve` its rights. `migrate` runs this after the migrations, with the name in `fixes.server_user`.
DO $$
DECLARE
    server text := current_setting('fixes.server_user');
    one text;
BEGIN
    -- NOTE: PostgreSQL makes `public` and the system schemas. A superuser owns them, and one has the password hashes.
    FOR one IN
        SELECT nspname FROM pg_namespace
        WHERE pg_get_userbyid(nspowner) = current_user
            AND nspname !~ '^pg_' AND nspname NOT IN ('information_schema', 'public')
    LOOP
        EXECUTE format('GRANT USAGE ON SCHEMA %I TO %I', one, server);
        EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA %I TO %I', one, server);
        EXECUTE format('GRANT USAGE ON ALL SEQUENCES IN SCHEMA %I TO %I', one, server);
    END LOOP;
    -- Also takes away a right that somebody gave by hand, and that this user gave to others.
    EXECUTE format('REVOKE ALL ON access.audit_entries, _sqlx_migrations FROM %I CASCADE', server);
    EXECUTE format('GRANT SELECT, INSERT ON access.audit_entries TO %I', server);
    EXECUTE format('GRANT SELECT ON _sqlx_migrations TO %I', server);
END
$$;
