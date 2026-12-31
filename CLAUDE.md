# Reglas de trabajo del repositorio

Repositorio **público** (AGPL-3.0-or-later, DCO). Nunca secretos, correos, rutas locales, IPs, nombres de equipo, de
empresas o de clientes; pruebas y ejemplos con datos ficticios.

- pnpm, nunca npm ni npx. Siempre PR; las fusiones las aprueba la persona responsable del repo.
- Commits firmados y con `Signed-off-by` (`git commit -s`).
- Código en inglés; comentarios, commits y PRs en español; interfaz en español con i18n.
- Arquitectura hexagonal: `pluton-domain` ← `pluton-application` sin Tauri; adaptadores en `pluton-adapters`; DTO en
  `pluton-contract` (los tipos de `ui/src/bindings` se generan, no se editan).
- Cada comando Tauri nuevo: `invoke_handler`, `apps/desktop/build.rs` y la capability. CSP sin relajar.
- API de GitHub: leer con `GET`; escribir solo con la lista cerrada de `RemoteAction` (`github/write.rs`), tras confirmarlo
  la persona, apuntado antes de enviar y sin reintentos; nunca `DELETE`. El token, solo en el llavero. «Git local» usa el
  `git` del sistema con las credenciales de la persona: remotos solo a petición, y nunca `--no-verify`, `--no-gpg-sign`, `push --force` ni `reset --hard`.
- Excepciones de `deny.toml`: solo con aprobación y fecha de revisión.
- Órdenes de comprobación: ver `CONTRIBUTING.md`.
