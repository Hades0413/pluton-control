#!/usr/bin/env bash
# Comprueba el contenido del paquete sin instalarlo.
# Uso: packaging/check-deb.sh target/deb/pluton-control_X.Y.Z_amd64.deb
# Requiere dpkg-deb, objdump, desktop-file-validate y apt-cache.
set -euo pipefail

deb="$(realpath "${1:?Uso: check-deb.sh <paquete.deb>}")"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

failures=0
fail() {
  echo "FALLO: $*" >&2
  failures=$((failures + 1))
}
ok() { echo "ok: $*"; }

for tool in dpkg-deb objdump desktop-file-validate apt-cache md5sum; do
  command -v "${tool}" >/dev/null || {
    echo "Falta ${tool}" >&2
    exit 2
  }
done

dpkg-deb -x "${deb}" "${work}/data"
dpkg-deb -e "${deb}" "${work}/control"
control="${work}/control/control"
cat "${control}"

field() { dpkg-deb -f "${deb}" "$1"; }

version="$(cargo metadata --no-deps --format-version 1 --locked --manifest-path "${root}/Cargo.toml" |
  python3 -I -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "pluton-desktop"))')"
[ "$(field Package)" = pluton-control ] || fail "Package no es pluton-control"
[ "$(field Version)" = "${version}" ] || fail "Version no es ${version}"
[ "$(field Section)" = devel ] || fail "Section no es devel"
[[ "$(field Maintainer)" == *"@users.noreply.github.com>" ]] || fail "Maintainer sin el identificador público"
[ -n "$(field Homepage)" ] || fail "Falta Homepage"
depends="$(field Depends)"
for name in libc6 libwebkit2gtk-4.1-0 libgtk-3-0 xdg-utils; do
  [[ ", ${depends}" == *", ${name}"* ]] || fail "Depends no incluye ${name}"
done

# Sin scripts de instalación: instalar y desinstalar no ejecuta nada como root ni toca datos de la persona.
for script in preinst postinst prerm postrm config; do
  [ ! -e "${work}/control/${script}" ] || fail "El paquete lleva ${script}"
done

(cd "${work}/data" && md5sum --quiet -c "${work}/control/md5sums") || fail "md5sums no coincide"

# Todo de root, sin setuid ni escritura de grupo u otros; solo los dos binarios son ejecutables.
dpkg-deb -c "${deb}" >"${work}/list"
while read -r mode owner _ _ _ path; do
  [ "${owner}" = root/root ] || [ "${owner}" = 0/0 ] || fail "${path}: propietario ${owner}"
  case "${mode}" in
    drwxr-xr-x) ;;
    -rwxr-xr-x) [[ "${path#./}" =~ ^usr/bin/(pluton|pluton-control)$ ]] || fail "${path}: ejecutable inesperado" ;;
    -rw-r--r--) ;;
    *) fail "${path}: permisos o tipo ${mode}" ;;
  esac
done <"${work}/list"

# Lista exacta de archivos.
expected="$(
  {
    printf '%s\n' usr/bin/pluton usr/bin/pluton-control \
      "usr/share/applications/Pluton Control.desktop" \
      usr/share/doc/pluton-control/CHANGELOG.md \
      usr/share/doc/pluton-control/LICENSE \
      usr/share/doc/pluton-control/THIRD-PARTY-NOTICES.txt.gz \
      usr/share/doc/pluton-control/copyright
    for size in 32x32 48x48 64x64 128x128 256x256 512x512; do
      echo "usr/share/icons/hicolor/${size}/apps/pluton-control.png"
    done
  } | LC_ALL=C sort
)"
found="$(cd "${work}/data" && find . ! -type d -printf '%P\n' | LC_ALL=C sort)"
if [ "${expected}" = "${found}" ]; then
  ok "lista de archivos"
else
  fail "la lista de archivos no es la esperada"
  diff <(echo "${expected}") <(echo "${found}") || true
fi

desktop="${work}/data/usr/share/applications/Pluton Control.desktop"
desktop-file-validate "${desktop}" || fail "desktop-file-validate"
for line in 'Name=Plutón Control' 'Exec=pluton-control' 'Icon=pluton-control' 'StartupWMClass=pluton-control' \
  'Categories=Development;'; do
  grep -qxF "${line}" "${desktop}" || fail ".desktop sin «${line}»"
done
grep -q '^Comment=.' "${desktop}" || fail ".desktop sin Comment"

cli_version="$(env -i HOME="${work}" "${work}/data/usr/bin/pluton" --version)"
[ "${cli_version}" = "pluton ${version}" ] || fail "la CLI dice «${cli_version}», no ${version}"

# Rutas de la máquina que compiló.
for binary in "${work}/data/usr/bin/pluton" "${work}/data/usr/bin/pluton-control"; do
  name="$(basename "${binary}")"
  for path in "${HOME:-/nonexistent}/" "${root}/" "${CARGO_HOME:-/nonexistent}/" "${CARGO_TARGET_DIR:-/nonexistent}/" \
    /home/runner/; do
    count="$({ grep -aoF "${path}" "${binary}" || true; } | wc -l)"
    [ "${count}" -eq 0 ] || fail "${name} contiene ${count} veces una ruta de compilación (${path})"
  done
done

# Avisos de terceros: completos en lo esencial y sin rutas de la máquina que compiló.
notices="${work}/notices.txt"
if zcat "${work}/data/usr/share/doc/pluton-control/THIRD-PARTY-NOTICES.txt.gz" >"${notices}" && [ -s "${notices}" ]; then
  javascript="$(python3 -I -c 'import json,sys; print(*json.load(open(sys.argv[1]))["dependencies"])' "${root}/ui/package.json")"
  for name in std SQLite aws-lc-sys rustls serde tauri tokio ${javascript}; do
    grep -q "^- ${name} " "${notices}" || fail "los avisos de terceros no incluyen ${name}"
  done
  for path in "${HOME:-/nonexistent}/" "${root}/" "${CARGO_HOME:-/nonexistent}/" "${CARGO_TARGET_DIR:-/nonexistent}/" \
    /home/runner/; do
    if grep -qF "${path}" "${notices}"; then fail "los avisos contienen una ruta de compilación (${path})"; fi
  done
  ok "avisos de terceros: $(grep -c '^- ' "${notices}") líneas de componente"
else
  fail "faltan los avisos de terceros o están vacíos"
fi

# Cada biblioteca enlazada la aporta un paquete alcanzable desde Depends.
closure="$(
  echo "${depends}" | tr ',' '\n' | awk '{print $1}' |
    xargs apt-cache depends --recurse --no-recommends --no-suggests --no-conflicts --no-breaks --no-replaces \
      --no-enhances |
    grep -E '^[a-z0-9]' | sed 's/:.*//' | sort -u
)"
glibc_declared="$(echo "${depends}" | grep -oP 'libc6 \(>= \K[0-9.]+' || true)"
for binary in "${work}/data/usr/bin/pluton" "${work}/data/usr/bin/pluton-control"; do
  name="$(basename "${binary}")"
  while read -r library; do
    file="$(ldconfig -p 2>/dev/null || /sbin/ldconfig -p)"
    file="$(awk -v lib="${library}" '$1 == lib && !done { print $NF; done = 1 }' <<<"${file}")"
    # `dpkg -S` conoce la ruta con o sin el enlace /lib -> /usr/lib.
    package="$(dpkg -S "$(realpath "${file}")" 2>/dev/null || dpkg -S "${file}" 2>/dev/null || true)"
    package="${package%%:*}"
    if [ -z "${package}" ]; then
      fail "${name}: no se sabe qué paquete aporta ${library}"
    elif ! grep -qxF "${package}" <<<"${closure}"; then
      fail "${name}: ${library} (${package}) no llega desde Depends"
    else
      echo "  ${name}: ${library} <- ${package}"
    fi
  done < <(objdump -p "${binary}" | awk '$1 == "NEEDED" { print $2 }')

  needed="$(objdump -T "${binary}" | grep -oP 'GLIBC_\K[0-9.]+' | sort -Vu | tail -1)"
  if [ -n "${glibc_declared}" ] && dpkg --compare-versions "${needed}" le "${glibc_declared}"; then
    ok "${name} pide glibc ${needed} (declarado >= ${glibc_declared})"
  else
    fail "${name} pide glibc ${needed} y se declara «${glibc_declared}»"
  fi
done

# La bandeja carga AppIndicator en ejecución (no sale en NEEDED). Sin la biblioteca la aplicación funciona sin icono,
# así que basta con recomendarla: `apt` instala lo recomendado por defecto.
if grep -aq 'libayatana-appindicator3\.so' "${work}/data/usr/bin/pluton-control"; then
  [[ "${depends}, $(field Recommends)" == *libayatana-appindicator3-1* ]] || fail "usa AppIndicator y el paquete no lo pide"
fi

echo "Tamaño: $(stat -c %s "${deb}") bytes; instalado: $(field Installed-Size) KiB"
if [ "${failures}" -ne 0 ]; then
  echo "${failures} fallos" >&2
  exit 1
fi
echo "Paquete correcto"
