# Registrar la GitHub App de «Conectar con GitHub»

Se hace una vez, desde la cuenta o la organización que vaya a figurar como autora. La aplicación usa el *device flow*:
solo necesita el ***client ID***, que es público. **No generes ni guardes un *client secret* ni una clave privada.**

## Registro

GitHub → *Settings* → *Developer settings* → *GitHub Apps* → **New GitHub App**.

| Campo | Valor |
|---|---|
| GitHub App name | El que quieras (hasta 34 caracteres, único en GitHub) |
| Homepage URL | La dirección del repositorio de la aplicación |
| Callback URL | Vacío |
| Expire user authorization tokens | **Marcada** (viene así) |
| Request user authorization (OAuth) during installation | Sin marcar |
| Enable Device Flow | **Marcada** |
| Setup URL | Vacío |
| Webhook → Active | **Sin marcar** |
| Where can this GitHub App be installed? | *Any account* si la van a usar otras cuentas u organizaciones; si no, *Only on this account* |

### Permisos

En *Repository permissions*, **solo «Read-only»** en estos; el resto, *No access*:

- Actions
- Checks (opcional: para ver los avisos de cada trabajo; sin él, el resto de la ejecución se ve igual)
- Contents
- Dependabot alerts
- Deployments
- Metadata (obligatorio)
- Pull requests
- Secret scanning alerts

Sin *Administration*, sin permisos de organización ni de cuenta, sin eventos.

## Después de crearla

1. Copia el **Client ID** (no el *App ID*) y el nombre corto de la dirección `https://github.com/apps/<nombre-corto>`.
2. Dáselos a la aplicación de una de estas formas:
   - Al compilar: `PLUTON_GITHUB_APP_CLIENT_ID` y `PLUTON_GITHUB_APP_SLUG`.
   - En `config.toml`: `github_app_client_id` y `github_app_slug` (mandan sobre lo compilado).
3. **Instala la aplicación** (*Install App*) en cada usuario u organización que quieras ver, con todos los repositorios
   o los que elijas. En una organización puede tener que aprobarlo quien la administra.

Sin *client ID* la opción no se ofrece.

## Cómo se comporta

- `pluton account github` enseña un código para escribir en <https://github.com/login/device> y, autorizado, lista las
  instalaciones y sus repositorios. `pluton account add <propietario> --github` conecta uno con esa sesión.
- El acceso caduca a las 8 horas y se renueva solo; la sesión, a los 6 meses sin usarse. Se guarda en el llavero. Si
  el llavero no deja guardar la renovada, se usa desde memoria y se reintenta.
- Si GitHub rechaza la renovación, la sesión queda como **caducada**: no se vuelve a preguntar y se ofrece entrar de
  nuevo. Sin red no se pierde.
- Así la aplicación solo lee: para actuar en GitHub desde ella hace falta un token clásico. Las únicas peticiones que no
  son `GET` son `POST` a dos rutas: `github.com/login/device/code` (al empezar) y
  `github.com/login/oauth/access_token` (cada 5 segundos o más mientras se espera tu permiso, y en cada renovación).
- `pluton account github --sign-out` borra la sesión de este equipo. Para retirar la autorización, hazlo en GitHub.
- Los tokens siguen valiendo como opción avanzada, y se puede mezclar: unas cuentas con token y otras no.
