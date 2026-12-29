# Plutón Control

A desktop command center that answers one question: *how is everything going?* Repository health, security alerts
and CI/CD across your GitHub accounts, in one prioritized inbox. Linux first (Tauri v2, Rust, React).

**Status:** early development. Published versions are in [Releases](https://github.com/Hades0413/pluton-control/releases).
Ubuntu 24.04, x86-64. The user guide is
[in Spanish](#guía-en-español).

- Read-only: it only sends `GET` requests to GitHub.
- Tokens are stored only in the system keyring.
- No telemetry.

## Command line

`pluton` runs the same use cases in a terminal (Linux). The interface is in Spanish. It ships in the same `.deb` as
the app; to build only the CLI from source use `cargo install --path apps/cli --locked`.

```sh
pluton account add example-user   # asks for the token without echoing it (or reads it from stdin)
pluton                            # same as `pluton today`
pluton today --all                # also what was postponed or hidden in the app
pluton repos --json
pluton ci --offline               # only reads the local cache
pluton today --owner example-org  # one connected owner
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

## Configuration

Both files live in `$XDG_CONFIG_HOME/pluton-control` (usually `~/.config/pluton-control`). The desktop app creates them
with commented examples; the command line only reads them. The app can also edit labels and exclusions, keeping your
comments.

- `config.toml`: preferences (theme, language, density, text size, fonts, `hidden_owners`, `check_updates`, and for
  desktop notifications `notifications`, `muted_notices`, `notice_repo_names` and `quiet_hours`). An invalid value is
  reported and the default is used. A hidden owner is neither shown nor synced, but keeps its token and
  cache; to never store anything about it, exclude it in `labels.toml` instead.
- `labels.toml`: labels and exclusions, by owner or `owner/repository`. It may hold private names: keep it out of public
  dotfiles. If anything in it cannot be understood, nothing is queried or shown until it is fixed.

```toml
exclude = ["example-owner", "example-org/example-repo"]

[labels]
"example-org" = ["work"]
"example-org/website" = ["client"]
```

## Contributing

Contributions are accepted under the [Developer Certificate of Origin](https://developercertificate.org/):
sign off every commit with `git commit -s`. See [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

[AGPL-3.0-or-later](LICENSE). Copyright (C) 2026 Hades0413.

## Guía en español

Centro de mando de escritorio que responde a «¿cómo va?»: salud de los repos, alertas de seguridad y CI/CD de tus
cuentas de GitHub en una sola bandeja priorizada. Solo lee. Cambios de cada versión: [CHANGELOG.md](CHANGELOG.md).

### Requisitos

- Ubuntu 24.04 (x86-64). Otras distribuciones y versiones no se han probado.
- Un llavero compatible con *Secret Service* (GNOME Keyring viene con Ubuntu) y desbloqueado.
- Un token *fine-grained* de GitHub de solo lectura por cada usuario u organización.

### Instalar

Descarga el `.deb` y `SHA256SUMS` de la última versión de
[Releases](https://github.com/Hades0413/pluton-control/releases) en una misma carpeta y compruébalos. En estas órdenes,
cambia `0.1.0` por la versión que hayas descargado:

```sh
sha256sum --check SHA256SUMS
gh attestation verify pluton-control_0.1.0_amd64.deb --repo Hades0413/pluton-control \
  --signer-workflow Hades0413/pluton-control/.github/workflows/release.yml --source-ref refs/tags/v0.1.0
```

El primer comando detecta una descarga dañada. El segundo (con [GitHub CLI](https://cli.github.com) y la sesión
iniciada) comprueba que el paquete lo compiló el flujo de publicación de este repositorio. Si alguno falla, no lo
instales.

```sh
sudo apt install ./pluton-control_0.1.0_amd64.deb
```

Instala la aplicación «Plutón Control» y la orden `pluton`. Las licencias y los avisos de copyright del código de
terceros que llevan dentro están en `/usr/share/doc/pluton-control/THIRD-PARTY-NOTICES.txt.gz` (se lee con `zless`).

### Actualizar

No hay actualización automática. Cierra la aplicación, descarga la versión nueva, compruébala e instálala con el mismo
`sudo apt install`. La aplicación y `pluton` se actualizan juntas: comparten la caché, y una `pluton` antigua
(por ejemplo, instalada antes con `cargo install`) la recrea y se pierden las cuentas conectadas. Si la tienes,
quítala con `cargo uninstall pluton-cli`.

### Conectar la primera cuenta

1. En GitHub, *Settings → Developer settings → Fine-grained tokens*: elige el propietario, sus repositorios y, solo de
   **lectura**, Metadata, Actions, Contents, Pull requests, Deployments, Dependabot alerts y Secret scanning alerts.
   Sin Administration. En una organización puede que un administrador tenga que aprobarlo.
2. En la aplicación, **Ajustes → Conectar cuenta**: escribe el propietario y pega el token. También vale
   `pluton account add <propietario>`, que lo pide sin mostrarlo.

### Usar la aplicación

- **Detalle.** Pulsa cualquier elemento y se abre al lado (o encima, en ventanas estrechas). ↑ y ↓ pasan al anterior y
  al siguiente; Esc lo cierra. Las alertas dicen qué versión lo arregla; los PR, si se pueden fusionar. Para cambiar
  algo hay que ir a GitHub.
- **Secretos filtrados.** **La alerta** dice si sigue activo y lo que GitHub sabe de él; **El archivo** enseña las
  líneas de alrededor, con **Ver más líneas**. El archivo se descarga (permiso Contents de lectura), la clave se tapa
  antes de llegar a la ventana y no se guarda. Lo que la rodea se tapa por reglas (prefijos conocidos, cadenas de
  aspecto aleatorio, valores de nombres como `password` o `token`, y todo valor en `.env` y claves), que pueden no
  reconocer alguna otra credencial: una contraseña corta sin un nombre que la delate puede verse.
- **Listas largas.** Van por páginas; el tamaño (25, 50 o 100) se elige abajo.
- **Propietarios.** Con dos o más, **Viendo**, en la cabecera, deja ver solo uno. En **Ajustes**, *Ocultar* hace que
  un propietario deje de verse y de consultarse sin borrar su cuenta ni su token; para eso está **Desconectar**.
- **Posponer.** En el detalle de un elemento, o bajo los de un repositorio, **Posponer** lo aparta 1 día, 1 semana o
  1 mes, u **Ocultar hasta que cambie** (no para secretos filtrados). Es solo en este equipo: en GitHub no cambia nada.
  Vuelve al vencer o si empeora, no cuenta en los totales ni en el icono, y se recupera en **Pospuestos u ocultos**, al
  final de «Hoy».
- **Avisos.** El escritorio avisa de lo que aparece nuevo (secreto filtrado, alerta crítica, rama principal rota,
  despliegue fallido, token por caducar o rechazado), agrupado y sin repetir. No avisa con la ventana delante ni de lo
  que ya había. Como se puede leer con la pantalla bloqueada, solo dice clase y cantidad; el nombre del repositorio, si
  lo activas. En **Ajustes → Avisos del escritorio** se apagan y se pone el horario de silencio. La aplicación tiene que
  estar abierta (puede ser solo en la bandeja).
- **Etiquetar y excluir.** En **Ajustes → Etiquetas y exclusiones**, o en el detalle de un repositorio. Ocultar un
  propietario solo deja de enseñarlo; posponer vuelve solo; **excluir** borra lo guardado y deja de pedirlo.
- **Versión nueva.** Si la hay, aparece un aviso con sus novedades y el enlace a la publicación. En **Ajustes →
  Versión** puedes buscarla a mano o apagar la comprobación diaria.

### Qué datos guarda y dónde

| Qué | Dónde |
|---|---|
| Tokens | Solo en el llavero del sistema (servicio `pluton-control`) |
| Caché de repositorios, alertas, PR y CI (incluye nombres de repos privados) | `~/.local/share/pluton-control/` (solo tu usuario) |
| Preferencias, etiquetas y exclusiones | `~/.config/pluton-control/` |
| Lo pospuesto y lo ya avisado (claves de elementos y nombres de repos) | `~/.local/state/pluton-control/` (solo tu usuario) |
| Datos del motor web (WebKitGTK) | `~/.local/share/io.github.hades0413.plutoncontrol/` |

No hay telemetría. La aplicación solo se conecta a GitHub, con peticiones de lectura. Como mucho una vez al día puede
mirar si hay una versión nueva, sin token (GitHub ve tu dirección IP); se apaga con `check_updates = false`. Los
registros de un trabajo los sirve GitHub desde su almacenamiento, en otro servidor, que nunca recibe el token. Si tienes
un proxy configurado en el entorno, se usa.

### Desinstalar

Si quieres borrar también los tokens, antes desconecta cada cuenta (**Ajustes → Desconectar** o
`pluton account remove <propietario>`): así se borran del llavero. Después:

```sh
sudo apt remove pluton-control
```

Si activaste el arranque automático, desactívalo antes en **Ajustes** (o borra
`~/.config/autostart/pluton-control.desktop`). Desinstalar no toca tus datos. Para borrarlos:

```sh
rm -rf ~/.local/share/pluton-control ~/.config/pluton-control ~/.local/state/pluton-control \
  ~/.local/share/io.github.hades0413.plutoncontrol
```

Si borras los datos sin haber desconectado antes, los tokens siguen en el llavero: bórralos con «Contraseñas y claves»,
buscando `pluton-control`. Un token borrado aquí sigue siendo válido en GitHub: revócalo allí si ya no lo vas a usar.

### Límites conocidos

- Solo lee: no fusiona, relanza ni cambia nada.
- Un propietario excluido sigue apareciendo en la lista de cuentas, para poder desconectarlo; sus repositorios no.
- Con un error en `labels.toml` no se consulta ni se enseña nada hasta corregirlo: es a propósito, para no saltarse una
  exclusión. La aplicación indica la línea.
- El icono de bandeja necesita una extensión de AppIndicator (Ubuntu la trae activada). Sin ella, cerrar la ventana
  cierra la aplicación.
- El registro de un paso en marcha no está disponible en GitHub hasta que el paso termina.
- Con funciones de seguridad desactivadas en un repositorio, sus alertas aparecen como «no disponible».

### Compilar el paquete

Con los requisitos de [CONTRIBUTING.md](CONTRIBUTING.md):

```sh
pnpm install --frozen-lockfile
packaging/build-deb.sh                        # deja el .deb en target/deb/
packaging/check-deb.sh target/deb/*.deb       # contenido, permisos, dependencias y .desktop
packaging/test-install.sh target/deb/*.deb    # instala y desinstala en un contenedor desechable
```
