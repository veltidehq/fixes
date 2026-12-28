-- The GitHub App of the company, and the registrations that wait for GitHub. `secrets` holds the two credentials of the App.
CREATE SCHEMA github;
CREATE TABLE github.registrations (
    id uuid PRIMARY KEY,
    -- GitHub sends it back. Only with it, and only for this person, Fixes takes the code of GitHub.
    state text NOT NULL UNIQUE,
    address text NOT NULL,
    -- NULL when the App belongs to the person who confirms the form.
    organisation text,
    person_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE TABLE github.app (
    -- One row at most: Fixes has one App.
    is_only boolean PRIMARY KEY DEFAULT true CHECK (is_only),
    app_id bigint NOT NULL,
    address text NOT NULL,
    name text NOT NULL,
    url text NOT NULL,
    owner text NOT NULL,
    -- As in the audit record: the time after the wait for a lock, and the person of that moment.
    connected_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    connected_by_id uuid NOT NULL,
    connected_by_name text NOT NULL
);
