-- Each module owns one schema. `access` holds people, sessions, roles and audit; Never edit a released migration: sqlx compares its checksum.
CREATE SCHEMA access;
