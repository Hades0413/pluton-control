-- Datos de un repositorio cuyo último intento falló o quedó sin hacer. Solo el código del fallo y su fecha.
CREATE TABLE repo_failure (
    user TEXT NOT NULL,
    profile TEXT NOT NULL,
    repo_id INTEGER NOT NULL,
    resource TEXT NOT NULL,
    error TEXT NOT NULL,
    error_at INTEGER NOT NULL,
    PRIMARY KEY (user, profile, repo_id, resource),
    FOREIGN KEY (user, profile, repo_id) REFERENCES repo ON DELETE CASCADE
) WITHOUT ROWID;

-- La versión anterior no decía qué repositorio había fallado: quedan pendientes los que tienen «sin permiso» y, en una
-- fuente con error, los que no se han leído desde entonces. Así ningún fallo se oculta al actualizar.
INSERT INTO repo_failure
SELECT d.user, d.profile, d.repo_id, d.resource,
    CASE d.state WHEN 'no_permission' THEN 'forbidden' ELSE s.error END,
    coalesce(s.error_at, d.updated_at, 0)
FROM repo_data d
JOIN repo r ON r.user = d.user AND r.profile = d.profile AND r.id = d.repo_id
LEFT JOIN sync_state s ON s.user = d.user AND s.profile = d.profile AND s.account_id = r.account_id
    AND s.resource = d.resource
WHERE d.state = 'no_permission'
    OR (s.error IS NOT NULL AND (d.updated_at IS NULL OR d.updated_at <= s.error_at));
