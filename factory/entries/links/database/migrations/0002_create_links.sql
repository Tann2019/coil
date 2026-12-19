CREATE TABLE links (
    id bigserial PRIMARY KEY,
    user_id bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    code text NOT NULL UNIQUE,
    url text NOT NULL,
    follows bigint NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX links_user_id ON links (user_id);
