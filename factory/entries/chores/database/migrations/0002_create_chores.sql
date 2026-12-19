CREATE TABLE chores (
    id bigserial PRIMARY KEY,
    title text NOT NULL,
    who text,
    done boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now()
);
