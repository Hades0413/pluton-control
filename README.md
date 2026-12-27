# Plutón Control

A desktop command center that answers one question: *how is everything going?* Repository health, security alerts
and CI/CD across your GitHub accounts, in one prioritized inbox. Linux first (Tauri v2, Rust, React).

**Status:** early development, nothing to install yet.

- Read-only: it only sends `GET` requests to GitHub.
- Tokens are stored only in the system keyring.
- No telemetry.

## Command line

`pluton` runs the same use cases in a terminal (Linux). The interface is in Spanish. Build it from source with
`cargo install --path apps/cli --locked`.

```sh
pluton account add example-user   # asks for the token without echoing it (or reads it from stdin)
pluton                            # same as `pluton today`
pluton repos --json
pluton ci --offline               # only reads the local cache
pluton account list
pluton account remove example-user
```

Data that is due is refreshed first (progress goes to stderr); every view says how old its data is. Standard output
carries only data; warnings go to standard error. No colours.

| Exit code | Meaning |
|---|---|
| 0 | OK |
| 1 | Error (cache, configuration, network while connecting an account) |
| 2 | Wrong arguments |
| 3 | Data shown but incomplete, or a source failed |
| 4 | Token rejected, or keyring locked or unavailable |
| 130 | Interrupted |

### Token

One *fine-grained* token per owner, with **read-only** repository permissions: Metadata, Actions, Contents,
Pull requests, Deployments, Dependabot alerts and Secret scanning alerts. No Administration. Never pass it as an
argument or environment variable.

`labels.toml` (labels and exclusions) is not supported yet: while the file exists, `pluton` refuses to run rather than
query what it excludes.

## Contributing

Contributions are accepted under the [Developer Certificate of Origin](https://developercertificate.org/):
sign off every commit with `git commit -s`. See [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

[AGPL-3.0-or-later](LICENSE). Copyright (C) 2026 Hades0413.

## En español

Centro de mando de escritorio que responde a «¿cómo va?»: salud de los repos, alertas de seguridad y CI/CD de tus
cuentas de GitHub en una sola bandeja priorizada. Está en desarrollo temprano: todavía no hay nada que instalar.

La CLI (`pluton today`, `repos`, `ci`, `account add|list|remove`, con `--json` y `--offline`) se compila desde el
código. Pide un token *fine-grained* por propietario, solo de lectura (permisos arriba), que se escribe sin eco o llega
por la entrada estándar; nunca como argumento ni variable de entorno.
