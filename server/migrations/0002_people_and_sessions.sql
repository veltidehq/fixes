-- The provider names a person with the pair (issuer, subject). `name` and `email` are only shown.
CREATE TABLE access.people (
    id uuid PRIMARY KEY,
    issuer text NOT NULL,
    subject text NOT NULL,
    name text NOT NULL,
    email text,
    is_admin boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_sign_in_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (issuer, subject)
);

-- Only the browser has the secret of a session; `token_hash` is its SHA-256.
CREATE TABLE access.sessions (
    id uuid PRIMARY KEY,
    person_id uuid NOT NULL REFERENCES access.people (id) ON DELETE CASCADE,
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL
);
