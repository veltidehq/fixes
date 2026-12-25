-- The model endpoint and its encrypted key. `secrets` holds each credential of Fixes; `agent` holds the settings of the model.
CREATE SCHEMA secrets;
CREATE TABLE secrets.credentials (
    name text PRIMARY KEY,
    -- The value goes only to this address. The encryption binds the name and the address to the value.
    address text NOT NULL,
    encrypted_value bytea NOT NULL,
    -- As in the audit record: the time after the wait for a lock, and the person of that moment.
    saved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    saved_by_id uuid NOT NULL,
    saved_by_name text NOT NULL
);

CREATE SCHEMA agent;
CREATE TABLE agent.model_settings (
    -- One row at most: Fixes has one model endpoint.
    is_only boolean PRIMARY KEY DEFAULT true CHECK (is_only),
    address text NOT NULL,
    model text NOT NULL
);

-- A change of a setting is not about a person. An entry has a whole changed person or none.
ALTER TABLE access.audit_entries
    ALTER subject_id DROP NOT NULL,
    ALTER subject_name DROP NOT NULL,
    ADD CONSTRAINT audit_entries_whole_subject CHECK (
        (subject_id IS NULL) = (subject_name IS NULL) AND (subject_id IS NOT NULL OR subject_email IS NULL)
    );
