CREATE TABLE polls (
    id bigserial PRIMARY KEY,
    question text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE options (
    id bigserial PRIMARY KEY,
    poll_id bigint NOT NULL REFERENCES polls (id) ON DELETE CASCADE,
    label text NOT NULL,
    UNIQUE (poll_id, label),
    UNIQUE (poll_id, id)
);

-- `visitor` is a hash of the session's token. The constraints keep a visitor to one vote in a poll, and a vote to an
-- option of its own poll, also when two requests come at once.
CREATE TABLE votes (
    id bigserial PRIMARY KEY,
    poll_id bigint NOT NULL,
    option_id bigint NOT NULL,
    visitor text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (poll_id, visitor),
    FOREIGN KEY (poll_id, option_id) REFERENCES options (poll_id, id) ON DELETE CASCADE
);

CREATE INDEX votes_option_id ON votes (option_id);
