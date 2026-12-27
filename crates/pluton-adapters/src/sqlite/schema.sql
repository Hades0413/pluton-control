-- Caché de Plutón Control: todo se puede volver a descargar. Cada fila pertenece a un usuario y un perfil.
-- No hay columnas para tokens ni para registros de CI.

CREATE TABLE account (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    id INTEGER NOT NULL,
    owner TEXT NOT NULL,
    owner_type TEXT NOT NULL,
    expires_at INTEGER,
    access_state TEXT NOT NULL,
    PRIMARY KEY (user, profile, id)
) WITHOUT ROWID;

CREATE TABLE repo (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    id INTEGER NOT NULL,
    account_id INTEGER NOT NULL,
    owner TEXT NOT NULL,
    name TEXT NOT NULL,
    visibility TEXT NOT NULL,
    default_branch TEXT NOT NULL,
    archived INTEGER NOT NULL,
    last_activity INTEGER,
    PRIMARY KEY (user, profile, id),
    FOREIGN KEY (user, profile, account_id) REFERENCES account ON DELETE CASCADE
) WITHOUT ROWID;
CREATE INDEX repo_by_account ON repo (user, profile, account_id);

CREATE TABLE repo_data (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    repo_id INTEGER NOT NULL,
    resource TEXT NOT NULL,
    state TEXT NOT NULL,
    updated_at INTEGER,
    PRIMARY KEY (user, profile, repo_id, resource),
    FOREIGN KEY (user, profile, repo_id) REFERENCES repo ON DELETE CASCADE
) WITHOUT ROWID;

-- `summary` es el resumen del aviso o, en los secretos, el nombre de su tipo; nunca su valor.
CREATE TABLE alert (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    repo_id INTEGER NOT NULL,
    kind TEXT NOT NULL,
    number INTEGER NOT NULL,
    severity TEXT,
    state TEXT NOT NULL,
    summary TEXT NOT NULL,
    url TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (user, profile, repo_id, kind, number),
    FOREIGN KEY (user, profile, repo_id) REFERENCES repo ON DELETE CASCADE
) WITHOUT ROWID;

CREATE TABLE pull_request (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    repo_id INTEGER NOT NULL,
    id INTEGER NOT NULL,
    number INTEGER NOT NULL,
    title TEXT NOT NULL,
    author TEXT NOT NULL,
    draft INTEGER NOT NULL,
    branch TEXT NOT NULL,
    sha TEXT NOT NULL,
    url TEXT NOT NULL,
    PRIMARY KEY (user, profile, repo_id, id),
    FOREIGN KEY (user, profile, repo_id) REFERENCES repo ON DELETE CASCADE
) WITHOUT ROWID;

CREATE TABLE run (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    id INTEGER NOT NULL,
    repo_id INTEGER NOT NULL,
    workflow TEXT NOT NULL,
    branch TEXT NOT NULL,
    sha TEXT NOT NULL,
    event TEXT NOT NULL,
    actor TEXT NOT NULL,
    status TEXT NOT NULL,
    started_at INTEGER,
    ended_at INTEGER,
    url TEXT NOT NULL,
    jobs_updated_at INTEGER,
    PRIMARY KEY (user, profile, id),
    FOREIGN KEY (user, profile, repo_id) REFERENCES repo ON DELETE CASCADE
) WITHOUT ROWID;
-- Cubre el resumen de actividad que consulta el planificador.
CREATE INDEX run_by_repo ON run (user, profile, repo_id, status, started_at);

CREATE TABLE job (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    id INTEGER NOT NULL,
    run_id INTEGER NOT NULL,
    name TEXT NOT NULL,
    origin TEXT NOT NULL,
    runner TEXT,
    status TEXT NOT NULL,
    started_at INTEGER,
    ended_at INTEGER,
    PRIMARY KEY (user, profile, id),
    FOREIGN KEY (user, profile, run_id) REFERENCES run ON DELETE CASCADE
) WITHOUT ROWID;
CREATE INDEX job_by_run ON job (user, profile, run_id);

CREATE TABLE step (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    job_id INTEGER NOT NULL,
    number INTEGER NOT NULL,
    name TEXT NOT NULL,
    status TEXT NOT NULL,
    started_at INTEGER,
    ended_at INTEGER,
    PRIMARY KEY (user, profile, job_id, number),
    FOREIGN KEY (user, profile, job_id) REFERENCES job ON DELETE CASCADE
) WITHOUT ROWID;

CREATE TABLE deployment (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    repo_id INTEGER NOT NULL,
    id INTEGER NOT NULL,
    environment TEXT NOT NULL,
    version TEXT NOT NULL,
    state TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    actor TEXT NOT NULL,
    url TEXT NOT NULL,
    PRIMARY KEY (user, profile, repo_id, id),
    FOREIGN KEY (user, profile, repo_id) REFERENCES repo ON DELETE CASCADE
) WITHOUT ROWID;

CREATE TABLE sync_state (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    account_id INTEGER NOT NULL,
    resource TEXT NOT NULL,
    last_ok INTEGER,
    error TEXT,
    error_at INTEGER,
    PRIMARY KEY (user, profile, account_id, resource),
    FOREIGN KEY (user, profile, account_id) REFERENCES account ON DELETE CASCADE
) WITHOUT ROWID;
