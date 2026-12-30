# Contribuir a Plutón Control

**English:** issues and pull requests in English are welcome. Sign off every commit (`git commit -s`).

## Requisitos

- Rust (la versión de `rust-toolchain.toml`; `rustup` la instala sola).
- Node 26 y **pnpm** (nunca npm ni npx).
- En Ubuntu 24.04: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`, `build-essential`, `pkg-config`; para el
  `.deb`, además `libayatana-appindicator3-dev` y `desktop-file-utils`.

## Desarrollo

```sh
pnpm install --frozen-lockfile
pnpm tauri dev                  # aplicación de escritorio
cargo run -p pluton-cli -- today --offline --json
```

`pluton` usa la caché y el llavero reales del usuario. Para probarlo aislado, apunta `HOME` y `XDG_DATA_HOME` a un
directorio temporal y usa `--offline`; las pruebas lo hacen así y nunca tocan el llavero.

Antes de abrir un PR:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked   # también regenera ui/src/bindings
cargo deny --locked check
pnpm lint && pnpm format:check && pnpm typecheck && pnpm test && pnpm build
packaging/build-deb.sh && packaging/check-deb.sh target/deb/*.deb
```

`ui/src/transport/fixtures/contract.json` son las respuestas reales de las órdenes del escritorio; lo comprueban las
pruebas de Rust y las de la interfaz. Si cambia el contrato, se regenera con
`UPDATE_FIXTURES=1 cargo test -p pluton-desktop`.

## Ramas

- `main`: publicado. `develop`: integración.
- El trabajo sale de `develop` en `feature/*`, `bugfix/*` o `chore/*` y vuelve por PR.
- `release/*` y `hotfix/*` van por PR a `main`.
- Commits convencionales (`feat:`, `fix:`, `chore:`…), en español.

## Publicar una versión

La aprueba la persona responsable del repositorio.

1. En una rama `release/X.Y.Z`: la misma versión en `Cargo.toml`, `package.json` y `ui/package.json`, y en
   `CHANGELOG.md` la fecha en la sección (`## [X.Y.Z] - AAAA-MM-DD`). En `README.md`, la versión de las órdenes de
   instalación. PR a `main`.
   Después, `UPDATE_FIXTURES=1 cargo test -p pluton-desktop --locked`: los datos de ejemplo llevan la versión.
2. Antes de fusionar, con el paquete compilado: `packaging/test-install.sh` y las mediciones
   (`python3 -I packaging/measure.py --app … --cli …`; ver su cabecera).
3. Con la CI de `main` en verde, crear y subir la etiqueta firmada: `git tag -s vX.Y.Z && git push origin vX.Y.Z`.
4. El flujo `Release` deja un **borrador**. Descargar el `.deb`, comprobar SHA-256 y atestación (ver README),
   probarlo y publicar el borrador a mano.

## DCO

Las contribuciones se aceptan bajo el [Developer Certificate of Origin](https://developercertificate.org/): cada commit
lleva la línea `Signed-off-by` (`git commit -s`). La CI lo comprueba.

## Convenciones

- Identificadores y archivos de código en inglés; comentarios en español.
- La interfaz no tiene textos fijos: español por defecto e inglés en `ui/src/locales`.
- La lógica vive en los casos de uso; los comandos de Tauri son finos.
- Solo `ui/src/transport` y `ui/src/platform` importan `@tauri-apps/*`.
- Ejemplos y pruebas, siempre con datos ficticios.

## Vulnerabilidades

No abras un issue público: sigue [SECURITY.md](SECURITY.md).
