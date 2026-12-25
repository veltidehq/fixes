-- Who changed what. An entry keeps the name and address of that moment, so it refers to no row of `access.people`.
CREATE TABLE access.audit_entries (
    id uuid PRIMARY KEY,
    -- The time after the wait for a lock. `now()` is the start of the transaction, which can be before an earlier change.
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    action text NOT NULL,
    person_id uuid NOT NULL,
    person_name text NOT NULL,
    person_email text,
    subject_id uuid NOT NULL,
    subject_name text NOT NULL,
    subject_email text
);

CREATE INDEX audit_entries_order ON access.audit_entries (created_at, id);

CREATE FUNCTION access.refuse_change_of_audit_entries() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'an audit entry cannot be changed or deleted' USING ERRCODE = 'insufficient_privilege';
END
$$;

-- NOTE: a trigger, because REVOKE has no effect on a superuser. ALWAYS, because `session_replication_role` switches others off.
CREATE TRIGGER audit_entries_stay BEFORE UPDATE OR DELETE OR TRUNCATE ON access.audit_entries
    FOR EACH STATEMENT EXECUTE FUNCTION access.refuse_change_of_audit_entries();
ALTER TABLE access.audit_entries ENABLE ALWAYS TRIGGER audit_entries_stay;
