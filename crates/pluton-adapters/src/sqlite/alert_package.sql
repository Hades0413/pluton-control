-- El paquete de una alerta de dependencias, para poder buscar por él en «Hoy». Vacío hasta la siguiente
-- sincronización y en los secretos.
ALTER TABLE alert ADD COLUMN package TEXT NOT NULL DEFAULT '';
