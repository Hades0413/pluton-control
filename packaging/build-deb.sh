#!/usr/bin/env bash
# Compila el paquete .deb (aplicación y CLI `pluton`) y lo deja en target/deb/.
# Uso: packaging/build-deb.sh   (con `pnpm` en el PATH y las dependencias ya instaladas)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${root}"
target="$(realpath -m "${CARGO_TARGET_DIR:-${root}/target}")"
export CARGO_TARGET_DIR="${target}"

# El código en C (SQLite, criptografía) guarda rutas con __FILE__, que `trim-paths` no cubre.
map="-ffile-prefix-map=${CARGO_HOME:-${HOME}/.cargo}=/cargo -ffile-prefix-map=${target}=/target -ffile-prefix-map=${root}=."
export CFLAGS="${CFLAGS:-} ${map}"

# La CLI va en el paquete: comparte la caché con la aplicación y deben ser de la misma versión.
cargo build --release --locked -p pluton-cli
# `tauri.conf.json` la recoge de aquí, esté donde esté el directorio de compilación.
install -D -m 755 "${target}/release/pluton" "${root}/target/deb/pluton"

# Avisos de licencias de lo que va dentro de los programas. Se generan sin red, con las fuentes ya descargadas.
cargo fetch --locked --target x86_64-unknown-linux-gnu
python3 -I packaging/third-party-notices.py "${root}/target/deb/THIRD-PARTY-NOTICES.txt.gz"

rm -rf "${target}/release/bundle/deb"
pnpm tauri build --bundles deb -- --locked

version="$(cargo metadata --no-deps --format-version 1 --locked |
  python3 -I -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "pluton-desktop"))')"
shopt -s nullglob
built=("${target}"/release/bundle/deb/*.deb)
if [ "${#built[@]}" -ne 1 ]; then
  echo "Se esperaba un .deb en ${target}/release/bundle/deb y hay ${#built[@]}" >&2
  exit 1
fi
# Tauri mete siempre un complemento de GStreamer precompilado para reproducir `asset://`, que la aplicación no usa: se
# quita y se vuelve a montar el paquete (de paso, sin los espacios que Tauri pone en el nombre del archivo).
work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
dpkg-deb -R "${built[0]}" "${work}/package"
rm -r "${work}/package/usr/lib"
(cd "${work}/package" && find usr -type f -print0 | LC_ALL=C sort -z | xargs -0 md5sum >DEBIAN/md5sums)
size="$(du -sk --apparent-size "${work}/package/usr" | cut -f1)"
sed -i "s/^Installed-Size: .*/Installed-Size: ${size}/" "${work}/package/DEBIAN/control"

out="${root}/target/deb/pluton-control_${version}_$(dpkg --print-architecture).deb"
dpkg-deb --root-owner-group -Zgzip --build "${work}/package" "${out}"
echo "Paquete: ${out}"
