#!/usr/bin/env bash
# Instala y desinstala el paquete en un Ubuntu 24.04 desechable (contenedor de podman o docker sin sudo).
# Uso: packaging/test-install.sh target/deb/pluton-control_X.Y.Z_amd64.deb
set -euo pipefail

deb="$(realpath "${1:?Uso: test-install.sh <paquete.deb>}")"

engine=""
for candidate in podman docker; do
  if command -v "${candidate}" >/dev/null && "${candidate}" info >/dev/null 2>&1; then
    engine="${candidate}"
    break
  fi
done
if [ -z "${engine}" ]; then
  echo "No hay podman ni docker utilizables sin sudo (¿está arrancado el servicio?). No se ha probado nada." >&2
  exit 2
fi

"${engine}" run --rm -i -v "${deb}:/tmp/package.deb:ro" ubuntu:24.04 bash -s <<'CONTAINER'
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
# Como en un escritorio: con los recomendados.
apt-get install -y -qq /tmp/package.deb >/dev/null
dpkg -s pluton-control | grep -E '^(Status|Version|Depends):'
pluton --version
if ldd /usr/bin/pluton-control /usr/bin/pluton | grep 'not found'; then
  echo 'FALLO: faltan bibliotecas' >&2
  exit 1
fi
command -v xdg-open

# Datos ficticios de una persona: desinstalar no debe tocarlos.
export HOME=/root
mkdir -p ~/.local/share/pluton-control ~/.config/pluton-control
echo sample > ~/.local/share/pluton-control/sample
echo sample > ~/.config/pluton-control/sample
apt-get purge -y -qq pluton-control >/dev/null
for path in /usr/bin/pluton /usr/bin/pluton-control '/usr/share/applications/Pluton Control.desktop'; do
  [ ! -e "${path}" ] || { echo "FALLO: queda ${path}" >&2; exit 1; }
done
[ -f ~/.local/share/pluton-control/sample ] && [ -f ~/.config/pluton-control/sample ]
echo 'Instalación y desinstalación correctas'
CONTAINER
