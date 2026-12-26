CREATE TABLE IF NOT EXISTS rooms (
    code TEXT PRIMARY KEY,
    owner TEXT NOT NULL,
    lease TEXT NOT NULL,
    public INTEGER NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    search_text TEXT NOT NULL,
    host TEXT NOT NULL,
    capacity INTEGER NOT NULL,
    players INTEGER NOT NULL,
    viewers INTEGER NOT NULL,
    locked INTEGER NOT NULL,
    protected INTEGER NOT NULL,
    invite TEXT,
    expires INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS visible_rooms ON rooms(public, expires DESC);
CREATE INDEX IF NOT EXISTS expired_rooms ON rooms(expires) WHERE invite IS NOT NULL;
