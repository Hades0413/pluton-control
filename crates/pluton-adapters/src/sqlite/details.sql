-- Cuándo se abrió cada PR; lo ya guardado queda sin fecha hasta la siguiente lectura.
ALTER TABLE pull_request ADD COLUMN created_at INTEGER;

-- La última comprobación de versiones publicadas. `checked_at` sin versión: no hay ninguna publicada.
CREATE TABLE update_check (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    attempted_at INTEGER NOT NULL,
    checked_at INTEGER,
    version TEXT,
    published_at INTEGER,
    notes TEXT,
    notes_truncated INTEGER,
    url TEXT,
    PRIMARY KEY (user, profile)
) WITHOUT ROWID;
