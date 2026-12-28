# Contribuir a Plutón Control

**English:** issues and pull requests in English are welcome. Sign off every commit (`git commit -s`).

## Requisitos

- Rust (la versión de `rust-toolchain.toml`; `rustup` la instala sola).
- Node 26 y **pnpm** (nunca npm ni npx).
- En Ubuntu 24.04: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`, `build-essential`, `pkg-config`.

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
pnpm tauri build --no-bundle
```

`ui/src/transport/fixtures/contract.json` son las respuestas reales de las órdenes del escritorio; lo comprueban las
pruebas de Rust y las de la interfaz. Si cambia el contrato, se regenera con
`UPDATE_FIXTURES=1 cargo test -p pluton-desktop`.

## Ramas

- `main`: publicado. `develop`: integración.
- El trabajo sale de `develop` en `feature/*`, `bugfix/*` o `chore/*` y vuelve por PR.
- `release/*` y `hotfix/*` van por PR a `main`.
- Commits convencionales (`feat:`, `fix:`, `chore:`…), en español.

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
