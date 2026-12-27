-- Read from toddwbucy/WeaverAgent at 3d54fb6d0675735ac14ca38f3be41702b24bf8fd,
-- docs/crates/weaver-state/weaver-state-Spec.md, section 3: its three sql fences, byte for byte.
CREATE TABLE IF NOT EXISTS event (
    id       INTEGER PRIMARY KEY,
    session  TEXT NOT NULL,
    run      TEXT NOT NULL,
    turn     TEXT,
    kind     TEXT NOT NULL,
    sequence INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS field (
    event_id INTEGER NOT NULL REFERENCES event(id),
    key      TEXT NOT NULL,
    value    TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS message (
    event_id INTEGER PRIMARY KEY REFERENCES event(id),
    role     TEXT,
    parts    INTEGER
);
CREATE TABLE IF NOT EXISTS part (
    event_id  INTEGER NOT NULL REFERENCES event(id),
    ordinal   INTEGER NOT NULL,
    block     TEXT NOT NULL,
    text      TEXT,
    name      TEXT,
    arguments TEXT,
    content   TEXT
);
CREATE TABLE IF NOT EXISTS measurement (
    event_id   INTEGER PRIMARY KEY REFERENCES event(id),
    perplexity REAL,
    entropies  INTEGER,
    surprisals INTEGER
);
CREATE TABLE IF NOT EXISTS series (
    event_id INTEGER NOT NULL REFERENCES event(id),
    member   TEXT NOT NULL,
    ordinal  INTEGER NOT NULL,
    value    REAL NOT NULL
);
CREATE TABLE IF NOT EXISTS turn (
    run          TEXT NOT NULL,
    turn         TEXT NOT NULL,
    event_id     INTEGER NOT NULL REFERENCES event(id),
    channel      INTEGER,
    dialer       INTEGER,
    conversation TEXT,
    loop         TEXT,
    PRIMARY KEY (run, turn)
);
