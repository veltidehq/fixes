-- The role of a person in a Project, and the Approvers by name.
CREATE TABLE access.project_roles (
    -- NOTE: no reference to projects.projects, because `access` does not know the tables of `projects`.
    project_id uuid NOT NULL,
    person_id uuid NOT NULL REFERENCES access.people (id) ON DELETE CASCADE,
    role text NOT NULL CHECK (role IN ('maintainer', 'viewer')),
    -- While no person of a Project has it, the Maintainers are the Approvers.
    is_named_approver boolean NOT NULL DEFAULT false,
    PRIMARY KEY (project_id, person_id)
);
-- Each request asks for the roles of its person.
CREATE INDEX project_roles_person_id ON access.project_roles (person_id);
