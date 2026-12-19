CREATE TABLE users (
    id bigserial PRIMARY KEY,
    name text NOT NULL,
    email text NOT NULL UNIQUE,
    password text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE sightings (
    id bigserial PRIMARY KEY,
    user_id bigint REFERENCES users (id) ON DELETE SET NULL,
    spotted_by text NOT NULL,
    species text NOT NULL CHECK (species IN ('coral', 'diamondback', 'timber', 'garter', 'green', 'kingsnake')),
    place text NOT NULL,
    seen_on text NOT NULL,
    note text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX sightings_user_id ON sightings (user_id);
