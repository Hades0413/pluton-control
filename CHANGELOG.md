# Cambios

Lo que cambia en cada versión para quien usa Plutón Control. Formato de [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/);
versiones según [SemVer](https://semver.org/lang/es/).

## [0.1.0] - sin publicar

Primera versión, para Ubuntu 24.04 (x86-64).

### Qué puedes hacer

- Ver en **Hoy** lo que necesita tu atención, por orden: secretos expuestos, alertas críticas, CI rota en la rama
  principal, despliegues fallidos, alertas altas, PR en verde y tokens a punto de caducar.
- Revisar la salud de cada repositorio (alertas de Dependabot y de secretos, PR abiertos, CI) y filtrar la lista.
- Seguir las ejecuciones de GitHub Actions, sus trabajos, pasos y registros, y los despliegues.
- Conectar varias cuentas u organizaciones, cada una con su token de solo lectura, guardado en el llavero del sistema.
- Abrir sin red: se muestran los últimos datos guardados, con su antigüedad.
- Usar lo mismo desde la terminal con `pluton` (`today`, `repos`, `ci`, `account`; con `--json` y `--offline`).

### Límites

- Solo lee: no puede fusionar, relanzar ni cambiar nada en GitHub.
- El archivo de etiquetas `labels.toml` todavía no se admite: si existe, la aplicación no consulta nada.
- Sin actualizaciones automáticas: se actualiza instalando el paquete nuevo.
