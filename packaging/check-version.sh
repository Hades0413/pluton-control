#!/usr/bin/env bash
# Comprueba que la etiqueta coincide con la versión de todos los manifiestos y que el CHANGELOG tiene fecha.
# Uso: packaging/check-version.sh v0.1.0
set -euo pipefail

tag="${1:?Uso: check-version.sh vX.Y.Z}"
cd "$(dirname "${BASH_SOURCE[0]}")/.."

fail() {
  echo "::error::$*" >&2
  exit 1
}

# La etiqueta es un dato de fuera: solo se admite esta forma.
[[ "${tag}" =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || fail "La etiqueta no tiene la forma vX.Y.Z"
version="${tag#v}"

crates="$(cargo metadata --no-deps --format-version 1 --locked | jq -r '.packages[] | "\(.name) \(.version)"')"
while read -r name found; do
  [ "${found}" = "${version}" ] || fail "El crate ${name} está en la versión ${found}, no en ${version}"
done <<<"${crates}"

for file in package.json ui/package.json; do
  found="$(jq -r '.version' "${file}")"
  [ "${found}" = "${version}" ] || fail "${file} está en la versión ${found}, no en ${version}"
done

# Sin `version`, Tauri usa la del crate; si algún día se pone, tiene que coincidir.
found="$(jq -r '.version // empty' apps/desktop/tauri.conf.json)"
[ -z "${found}" ] || [ "${found}" = "${version}" ] || fail "tauri.conf.json está en la versión ${found}, no en ${version}"

grep -Eq "^## \[${version//./\\.}\] - [0-9]{4}-[0-9]{2}-[0-9]{2}$" CHANGELOG.md ||
  fail "CHANGELOG.md no tiene la sección «## [${version}] - AAAA-MM-DD»"

grep -qF "pluton-control_${version}_amd64.deb" README.md ||
  fail "Las órdenes de instalación de README.md no son de la versión ${version}"

echo "Versión ${version} coherente"
