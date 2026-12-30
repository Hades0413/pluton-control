-- Para el auditor y el inventario: las copias de otro repositorio no se juzgan. Lo ya guardado queda como propio hasta
-- el siguiente descubrimiento.
ALTER TABLE repo ADD COLUMN fork INTEGER NOT NULL DEFAULT 0;

-- Lo leído de cada repositorio, en JSON: nombres de archivos, de acciones y de trabajos, nunca su contenido.
CREATE TABLE repo_audit (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    repo_id INTEGER NOT NULL,
    checked_at INTEGER NOT NULL,
    facts TEXT NOT NULL,
    PRIMARY KEY (user, profile, repo_id),
    FOREIGN KEY (user, profile, repo_id) REFERENCES repo ON DELETE CASCADE
) WITHOUT ROWID;
