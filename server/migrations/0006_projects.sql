-- The Projects, and the audit entry that names its doer, its object and its Project (AD-20 of the architecture).
CREATE SCHEMA projects;
CREATE TABLE projects.projects (
    -- It comes from nothing at GitHub, so a renamed or moved repository keeps its Project.
    id uuid PRIMARY KEY,
    name text NOT NULL,
    -- With these two, Fixes finds the repository again. One repository has one Project at most.
    github_address text NOT NULL,
    repository_id bigint NOT NULL,
    -- `owner/name`, which is only shown. GitHub can change it.
    repository text NOT NULL,
    -- The last connection test. Without a reason, it passed.
    tested_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    test_reason text,
    test_status integer,
    -- NULL until somebody sets both. Fixes has no default.
    runs_at_one_time integer CHECK (runs_at_one_time BETWEEN 1 AND 100),
    run_time_seconds integer CHECK (run_time_seconds BETWEEN 60 AND 86400 AND run_time_seconds % 60 = 0),
    CONSTRAINT projects_both_limits CHECK ((runs_at_one_time IS NULL) = (run_time_seconds IS NULL)),
    CONSTRAINT projects_one_for_each_repository UNIQUE (github_address, repository_id)
);

ALTER TABLE access.audit_entries
    ALTER person_id DROP NOT NULL,
    ALTER person_name DROP NOT NULL,
    ADD run_id uuid,
    ADD subject_kind text,
    ADD project_id uuid,
    ADD project_name text;

-- NOTE: a change of the type fills the old rows, because the trigger refuses an UPDATE for everybody.
ALTER TABLE access.audit_entries
    ALTER subject_kind TYPE text USING CASE WHEN subject_id IS NOT NULL THEN 'person' END;

-- NOTE: a CHECK also passes with NULL, so each comparison here gives true or false for a NULL too.
ALTER TABLE access.audit_entries
    DROP CONSTRAINT audit_entries_whole_subject,
    ADD CONSTRAINT audit_entries_one_doer CHECK ((person_id IS NULL) <> (run_id IS NULL)),
    ADD CONSTRAINT audit_entries_whole_person CHECK (
        (person_id IS NULL) = (person_name IS NULL) AND (person_id IS NOT NULL OR person_email IS NULL)
    ),
    ADD CONSTRAINT audit_entries_whole_subject CHECK (
        (subject_id IS NULL) = (subject_name IS NULL) AND (subject_id IS NULL) = (subject_kind IS NULL)
        AND (subject_email IS NULL OR subject_kind IS NOT DISTINCT FROM 'person')
    ),
    ADD CONSTRAINT audit_entries_whole_project CHECK ((project_id IS NULL) = (project_name IS NULL)),
    ADD CONSTRAINT audit_entries_project_of_a_run CHECK (run_id IS NULL OR project_id IS NOT NULL),
    ADD CONSTRAINT audit_entries_project_as_subject CHECK (
        subject_kind IS DISTINCT FROM 'project'
        OR (subject_id IS NOT DISTINCT FROM project_id AND subject_name IS NOT DISTINCT FROM project_name)
    );
