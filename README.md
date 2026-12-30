# Plutón Control

A desktop command center that answers one question: *how is everything going?* Repository health, security alerts
and CI/CD across your GitHub accounts, in one prioritized inbox. Linux first (Tauri v2, Rust, React).

**Status:** early development. Published versions are in [Releases](https://github.com/Hades0413/pluton-control/releases).
Ubuntu 24.04, x86-64. The user guide is
[in Spanish](#guía-en-español).

- Read-only: it only sends `GET` requests to the GitHub API. The optional «Connect with GitHub» also sends `POST` to
  two paths on github.com (`/login/device/code` and `/login/oauth/access_token`): to sign in, while polling for your
  approval and every time the session is renewed.
- Tokens and API keys are stored only in the system keyring.
- No telemetry. It only talks to GitHub, unless you turn the optional AI assistant on; then it also sends what you ask
  about to the provider you chose. The first time for each destination you have to see the preview of exactly what
  is sent (`--yes` alone does not skip it).
- What is masked inside third-party text (credentials, emails, names of repositories you do not share) is found by
  rules and can miss things; short, common repository names are not masked on their own.
- Weekly notes already written keep what you exclude or hide later: delete them if that matters.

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
pluton account github             # sign in with the GitHub App and list what it can reach
pluton account add example-user --github
pluton note                       # writes this week's Markdown note
pluton ai key                     # asks for the provider API key without echoing it (--delete removes it)
pluton ai models
pluton ai ask "what is urgent?" --preview   # shows exactly what would be sent, and sends nothing
pluton ai ask "what is urgent?" --yes       # sends without asking; the first time with a destination only if you
                                            # have already been shown the preview (--preview or a previous run)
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
argument or environment variable. Instead of a token you can use a GitHub App: see
[docs/github-app.md](docs/github-app.md) (in Spanish).

## Configuration

Both files live in `$XDG_CONFIG_HOME/pluton-control` (usually `~/.config/pluton-control`). The desktop app creates them
with commented examples; the command line only reads them. The app can also edit labels and exclusions, keeping your
comments.

- `config.toml`: preferences (theme, language, density, text size, fonts, `hidden_owners`, `check_updates`, and for
  desktop notifications `notifications`, `muted_notices`, `notice_repo_names` and `quiet_hours`). An invalid value is
  reported and the default is used. A hidden owner is neither shown nor synced, but keeps its token and
  cache; to never store anything about it, exclude it in `labels.toml` instead.
  Off by default: `assistant`, `ai_provider` (`anthropic` or `openai`, meaning any OpenAI-compatible server),
  `ai_base_url`, `ai_model`, `ai_max_output_tokens`, `ai_daily_tokens`, `ai_monthly_tokens`, `ai_input_price` and
  `ai_output_price` (USD per million tokens, yours); `note_weekly`, `note_folder`, `note_hide_private`;
  `github_app_client_id` and `github_app_slug`.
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
cambia `0.2.0` por la versión que hayas descargado:

```sh
sha256sum --check SHA256SUMS
gh attestation verify pluton-control_0.2.0_amd64.deb --repo Hades0413/pluton-control \
  --signer-workflow Hades0413/pluton-control/.github/workflows/release.yml --source-ref refs/tags/v0.2.0
```

El primer comando detecta una descarga dañada. El segundo (con [GitHub CLI](https://cli.github.com) y la sesión
iniciada) comprueba que el paquete lo compiló el flujo de publicación de este repositorio. Si alguno falla, no lo
instales.

```sh
sudo apt install ./pluton-control_0.2.0_amd64.deb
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
| Tokens, clave del asistente y sesión de «Conectar con GitHub» | Solo en el llavero del sistema (servicio `pluton-control`) |
| Caché de repositorios, alertas, PR y CI (incluye nombres de repos privados) | `~/.local/share/pluton-control/` (solo tu usuario) |
| Preferencias, etiquetas y exclusiones | `~/.config/pluton-control/` |
| Lo pospuesto y lo ya avisado (claves de elementos y nombres de repos) | `~/.local/state/pluton-control/` (solo tu usuario) |
| Tokens gastados y repos incluidos en el asistente (`ai.json`); foto de cada semana para la nota (`note.json`) | `~/.local/state/pluton-control/` |
| La nota semanal | La carpeta que elijas (`note_folder`) |
| Datos del motor web (WebKitGTK) | `~/.local/share/io.github.hades0413.plutoncontrol/` |

No hay telemetría. Con el asistente apagado (como viene), la aplicación solo se conecta a GitHub, con peticiones de
lectura («Conectar con GitHub», si lo usas, envía además las dos peticiones de inicio de sesión a github.com). Como mucho una vez al día puede
mirar si hay una versión nueva, sin token (GitHub ve tu dirección IP); se apaga con `check_updates = false`. Los
registros de un trabajo los sirve GitHub desde su almacenamiento, en otro servidor, que nunca recibe el token. Si tienes
un proxy configurado en el entorno, se usa.

### Asistente de IA (opcional)

Apagado por defecto. Usa **tu clave** con Anthropic o con cualquier servidor compatible con OpenAI (OpenAI, OpenRouter,
Gemini por su punto compatible, o Ollama y LM Studio en tu equipo). Fuera de tu equipo solo por HTTPS.

```toml
assistant = true
ai_provider = "anthropic"   # o "openai", con ai_base_url
ai_model = "…"              # lista: pluton ai models
```

- Solo contesta: no tiene herramientas, no abre enlaces y no cambia nada. Su respuesta es texto plano; puede
  equivocarse.
- Nada se envía solo: cada llamada la pides tú. La primera vez con cada destino es obligatorio ver antes la vista
  previa, con exactamente lo que se envía; después puedes verla cuando quieras. En la terminal, `--yes` envía sin
  preguntar, pero con un destino nuevo solo si ya se te había enseñado la vista previa (con `--preview` o en un intento
  anterior). `--offline` solo admite `ai ask --preview`.
- Nunca se envían valores de secretos, tokens, contenido de archivos ni correos. El registro de un paso de CI solo si
  lo incluyes, y tapado. Se tapa por reglas, que pueden no reconocerlo todo: revisa la vista previa.
- Dentro de títulos, descripciones y registros se tapa `propietario/nombre` de lo que no se comparte, y también el
  nombre suelto si es distintivo (lleva `-`, `_`, `.` o una cifra, o tiene 8 letras o más). Los cortos y comunes
  (`api`, `web`, `docs`) no se tapan sueltos, ni uno que se llame igual que algo que sí se comparte.
- Los repositorios privados y los etiquetados `client` o `work` no se incluyen salvo que los añadas uno a uno. Los
  excluidos y los propietarios ocultos, nunca.
- Hay un tope diario y mensual de tokens (por fecha UTC). Si el proveedor no informa del gasto (respuesta detenida o
  cortada), cuenta todo lo apartado; si ignora el máximo de salida, se corta. Si el reloj estuvo adelantado, lo gastado
  entonces cuenta además contra el día y el mes en que se descubre; moverlo no devuelve lo gastado hoy. El coste solo se
  estima si pones tus precios.
- La conversación solo está en memoria y no se reenvía a un destino distinto.
- El proveedor recibe lo enviado según sus condiciones. Con Anthropic, usa una clave de un *workspace*.

### Nota semanal

`pluton note` escribe `Estado de mis repos AAAA-Www.md` en `note_folder` (por ejemplo, una carpeta de Obsidian), sin IA.
Con `note_weekly = true` la aplicación abierta la escribe una vez por semana. Solo reescribe lo que hay entre sus dos
marcas: lo que añadas fuera se conserva. Por defecto no nombra repositorios privados ni de clientes
(`note_hide_private`); los excluidos y ocultos no aparecen en las notas que se escriben a partir de entonces, con las
mismas reglas de tapado que el asistente. **Las notas de semanas anteriores no se tocan:** si excluyes u ocultas algo
después, sigue en ellas hasta que las borres.

### Desinstalar

Si quieres borrar también los tokens, antes desconecta cada cuenta (**Ajustes → Desconectar** o
`pluton account remove <propietario>`): así se borran del llavero. Si usaste el asistente o «Conectar con GitHub»,
`pluton ai key --delete` y `pluton account github --sign-out`. Después:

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
