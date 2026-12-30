-- Archivo y línea de un secreto. Nulos en las alertas de dependencias, si GitHub no los da y hasta la siguiente
-- sincronización (la caché de ETag está en memoria: al reiniciar con esta versión se vuelve a pedir todo).
ALTER TABLE alert ADD COLUMN path TEXT;
ALTER TABLE alert ADD COLUMN line INTEGER;
-- El título del commit o del PR de cada ejecución. Vacío hasta la siguiente sincronización.
ALTER TABLE run ADD COLUMN title TEXT NOT NULL DEFAULT '';
