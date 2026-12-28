#!/usr/bin/env python3
"""Escribe los avisos de licencias de lo que se distribuye dentro del paquete.

Entran los crates que se enlazan en la aplicación y en la CLI (dependencias normales para Linux x86-64, sin las de
desarrollo, las de compilación ni las macros), la biblioteca estándar de Rust, el SQLite incluido, los paquetes de
producción de la interfaz y lo que Vite y Rolldown añaden al JavaScript. No usa la red: antes tienen que estar
descargadas las fuentes (`cargo fetch`) e instalados los paquetes (`pnpm install`).

Falla si algo no declara licencia, si su licencia no es compatible según `deny.toml` o si no trae el texto y no hay uno
estándar en `packaging/spdx/`.

Uso: python3 -I packaging/third-party-notices.py SALIDA.txt.gz
"""

import gzip
import html
import json
import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = "x86_64-unknown-linux-gnu"
PACKAGES = ("pluton-desktop", "pluton-cli")
UI_PACKAGE = "pluton-ui"
# Herramientas de compilación que además dejan código propio en el JavaScript distribuido.
JS_RUNTIMES = ("vite", "rolldown")
NOTICE_NAME = re.compile(r"^(licen[cs]es?|copying|notice|copyright|unlicense)([-._].*)?$", re.I)
CODE_SUFFIXES = {".rs", ".js", ".mjs", ".cjs", ".ts", ".py", ".c", ".h", ".json", ".toml", ".spdx", ".html"}
SKIPPED_FOLDERS = {"node_modules", "tests", "test", "benches", "examples", "fuzz", "target"}


class Problem(Exception):
    pass


def run(*command: str) -> str:
    return subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True, encoding="utf-8").stdout


def clean(text: str) -> str:
    return "\n".join(line.rstrip() for line in text.lstrip("\ufeff").splitlines()).strip("\n")


def satisfiable(expression: str, accepted) -> bool:
    """¿Se puede cumplir la expresión SPDX eligiendo solo licencias que `accepted` admite?"""
    tokens = re.findall(r"\(|\)|[^\s()]+", expression.replace("/", " OR "))
    python, index = [], 0
    while index < len(tokens):
        token = tokens[index]
        if token in ("(", ")"):
            python.append(token)
        elif token.upper() in ("AND", "OR"):
            python.append(token.lower())
        else:
            if index + 2 < len(tokens) and tokens[index + 1].upper() == "WITH":
                token = f"{token} WITH {tokens[index + 2]}"
                index += 2
            python.append(str(bool(accepted(token))))
        index += 1
    # Solo quedan `True`, `False`, `and`, `or` y paréntesis.
    return bool(eval(" ".join(python), {"__builtins__": {}}))


def license_ids(expression: str) -> list:
    words = re.sub(r"\bWITH\s+[^\s()]+", " ", expression.replace("/", " "))
    return sorted({word for word in re.findall(r"[^\s()]+", words) if word not in ("AND", "OR")})


def standard_texts(expression: str, holders: list) -> list:
    """Los textos de SPDX de una dependencia que no trae el suyo."""
    folder = ROOT / "packaging" / "spdx"
    available = {path.stem for path in folder.glob("*.txt")}
    if not satisfiable(expression, lambda name: name in available):
        raise Problem(f"sin texto de licencia y falta el estándar en packaging/spdx/ para «{expression}»")
    texts = []
    who = ", ".join(holders) if holders else "sus autores"
    for name in license_ids(expression):
        if name in available:
            text = clean((folder / f"{name}.txt").read_text(encoding="utf-8"))
            texts.append(f"[Texto estándar SPDX de {name}; titulares: {who}]\n\n{text}")
    return texts


def notice_files(folder: Path, extra: str | None = None) -> list:
    found = set()
    for current, folders, files in os.walk(folder):
        folders[:] = sorted(name for name in folders if name not in SKIPPED_FOLDERS)
        inside = re.fullmatch(r"licen[cs]es", Path(current).name, re.I) is not None
        for name in files:
            if Path(name).suffix.lower() not in CODE_SUFFIXES and (inside or NOTICE_NAME.match(name)):
                found.add(Path(current) / name)
    if extra:
        found.add((folder / extra).resolve())
    return sorted(found)


def component(kind: str, name: str, version: str, expression: str | None, url: str, texts: list, holders: list,
              allowed: set, has_license_file: bool = False) -> dict:
    label = f"{name} {version}"
    if not expression and not has_license_file:
        raise Problem(f"{label}: no declara licencia")
    if expression and not satisfiable(expression, lambda item: item in allowed):
        raise Problem(f"{label}: «{expression}» no está entre las licencias admitidas en deny.toml")
    standard = not texts
    if standard:
        try:
            texts = standard_texts(expression or "", holders)
        except Problem as problem:
            raise Problem(f"{label}: {problem}") from problem
    return {"kind": kind, "name": name, "version": version, "license": expression or "ver el texto", "url": url,
            "texts": [clean(text) for text in texts], "standard": standard}


def crates(allowed: set) -> list:
    metadata = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked", "--offline",
                              "--filter-platform", TARGET))
    packages = {(package["name"], package["version"]): package for package in metadata["packages"]}
    ours = set(metadata["workspace_members"])
    linked = set()
    # Uno a uno, como se compilan: así cada binario aporta sus propias `features`.
    for member in PACKAGES:
        tree = run("cargo", "tree", "-p", member, "--target", TARGET, "-e", "normal,no-proc-macro", "--prefix",
                   "none", "--locked", "--offline", "-f", "{p}")
        for line in tree.splitlines():
            words = line.split()
            if words:
                linked.add((words[0], words[1].removeprefix("v")))
    found = []
    for key in sorted(linked):
        package = packages[key]
        if package["id"] in ours:
            continue
        folder = Path(package["manifest_path"]).parent
        texts = [path.read_text(encoding="utf-8", errors="replace")
                 for path in notice_files(folder, package.get("license_file"))]
        url = package.get("repository") or package.get("homepage") or f"https://crates.io/crates/{key[0]}"
        holders = [re.sub(r"\s*<[^>]*>", "", author) for author in package.get("authors", [])]
        found.append(component("crate de Rust", *key, package.get("license"), url, texts, holders, allowed,
                               bool(package.get("license_file"))))
        if key[0] == "libsqlite3-sys":
            found.append(sqlite(folder))
    return found


def sqlite(folder: Path) -> dict:
    """SQLite va compilado dentro: es de dominio público y su aviso está en la cabecera."""
    header = (folder / "sqlite3" / "sqlite3.h").read_text(encoding="utf-8", errors="replace")
    version = re.search(r'#define SQLITE_VERSION\s+"([^"]+)"', header)
    blessing = header[: header.index("*****")]
    if not version or "disclaims copyright" not in blessing:
        raise Problem("no se reconoce el aviso de SQLite en sqlite3.h")
    return {"kind": "código en C", "name": "SQLite", "version": version[1], "license": "dominio público",
            "url": "https://sqlite.org", "texts": [clean(blessing)], "standard": False}


def rust_standard_library(allowed: set) -> list:
    """La biblioteca estándar y sus crates, con los avisos que publica el propio compilador."""
    documents = Path(run("rustc", "--print", "sysroot").strip()) / "share" / "doc" / "rust"
    version = run("rustc", "--version").split()[1]
    page = documents / "COPYRIGHT-library.html"
    if not page.is_file():
        raise Problem(f"falta {page.name} en el toolchain (componente `rustc`)")
    own = [(documents / "licenses" / f"{name}.txt").read_text(encoding="utf-8")
           for name in ("MIT", "Apache-2.0", "LLVM-exception", "Unicode-3.0")]
    found = [component("biblioteca estándar de Rust", "std", version, "MIT OR Apache-2.0",
                       "https://github.com/rust-lang/rust",
                       ["Copyright (c) The Rust Project Developers (https://thanks.rust-lang.org)", *own], [], allowed)]
    contents = page.read_text(encoding="utf-8")
    _, separator, external = contents.partition('id="out-of-tree-dependencies"')
    sections = external.split("<h3>📦 ")[1:]
    if not separator or not sections:
        raise Problem("no se reconoce el formato de COPYRIGHT-library.html")
    # La página incluye además lo que solo sirve para probarla: se queda lo que hay compilado para esta plataforma.
    libraries = Path(run("rustc", "--print", "target-libdir", "--target", TARGET).strip())
    linked = {path.stem.removeprefix("lib").rsplit("-", 1)[0] for path in libraries.glob("*.rlib")}
    for section in sections:
        title = html.unescape(section.partition("</h3>")[0])
        split = re.fullmatch(r"(.+?)-(\d+\.\d+\.\d+.*)", title)
        expression = re.search(r"<b>License:</b>\s*([^<]+)</p>", section)
        if not split or not expression:
            raise Problem(f"no se entiende la entrada «{title}» de la biblioteca estándar")
        if split[1].replace("-", "_") not in linked:
            continue
        texts = [html.unescape(text) for text in re.findall(r"<pre>(.*?)</pre>", section, re.S)]
        authors = re.search(r"<b>Authors:</b>\s*([^<]*)</p>", section)
        holders = [re.sub(r"\s*<[^>]*>", "", html.unescape(authors[1]))] if authors else []
        found.append(component("crate de la biblioteca estándar", split[1], split[2],
                               html.unescape(expression[1]).strip(), f"https://crates.io/crates/{split[1]}", texts,
                               holders, allowed))
    return found


def javascript_package(kind: str, folder: Path, allowed: set) -> dict:
    manifest = json.loads((folder / "package.json").read_text(encoding="utf-8"))
    texts = [path.read_text(encoding="utf-8", errors="replace") for path in notice_files(folder)]
    if manifest["name"] == "vite":
        # El resto de su archivo son licencias de lo que Vite usa al compilar, que no se distribuye.
        texts = [text.partition("# Licenses of bundled dependencies")[0] for text in texts]
    author = manifest.get("author") or ""
    holders = [author.get("name", "") if isinstance(author, dict) else re.sub(r"\s*[<(].*", "", author)]
    expression = manifest.get("license")
    return component(kind, manifest["name"], manifest["version"],
                     expression if isinstance(expression, str) else None,
                     f"https://www.npmjs.com/package/{manifest['name']}", texts, [x for x in holders if x], allowed)


def javascript(allowed: set) -> list:
    listed = json.loads(run("pnpm", "--filter", UI_PACKAGE, "licenses", "list", "--prod", "--json"))
    folders = sorted({Path(path) for group in listed.values() for item in group for path in item["paths"]})
    if not folders:
        raise Problem("pnpm no lista ningún paquete de producción")
    found = [javascript_package("paquete de JavaScript", folder, allowed) for folder in folders]
    vite = (ROOT / "ui" / "node_modules" / "vite").resolve()
    for name in JS_RUNTIMES:
        folder = vite if name == "vite" else (vite.parent / name).resolve()
        found.append(javascript_package("código añadido al compilar", folder, allowed))
    return found


def render(components: list) -> str:
    components.sort(key=lambda item: (item["kind"], item["name"], item["version"]))
    numbers = {}
    lines = []
    for item in components:
        used = sorted({numbers.setdefault(text, len(numbers) + 1) for text in item["texts"]})
        mark = " (texto estándar SPDX: el paquete no trae el suyo)" if item["standard"] else ""
        lines.append(f"- {item['name']} {item['version']} · {item['kind']} · {item['license']}\n"
                     f"  {item['url']}\n  Textos: {', '.join(f'[{n}]' for n in used)}{mark}")
    parts = [
        "AVISOS DE LICENCIAS DE TERCEROS DE PLUTÓN CONTROL",
        "",
        "Generado al compilar el paquete. Plutón Control es AGPL-3.0-or-later (ver LICENSE); lo que sigue se distribuye",
        "dentro de sus programas y conserva su propia licencia. Las bibliotecas del sistema (WebKitGTK, GTK…) no van en",
        "el paquete. Cuando una licencia ofrece elegir («OR»), se reproducen los textos que trae cada componente.",
        "",
        f"== Componentes ({len(components)}) ==",
        "",
        *lines,
        "",
        f"== Textos ({len(numbers)}) ==",
    ]
    for text, number in numbers.items():
        parts += ["", f"---------- [{number}] ----------", "", text]
    return "\n".join(parts) + "\n"


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    output = Path(sys.argv[1])
    allowed = set(tomllib.loads((ROOT / "deny.toml").read_text(encoding="utf-8"))["licenses"]["allow"])
    try:
        components = crates(allowed) + rust_standard_library(allowed) + javascript(allowed)
    except Problem as problem:
        print(f"Avisos de terceros: {problem}", file=sys.stderr)
        return 1
    except subprocess.CalledProcessError as error:
        print(f"Avisos de terceros: falló {' '.join(error.cmd)}\n{error.stderr}", file=sys.stderr)
        return 1
    text = render(components)
    output.parent.mkdir(parents=True, exist_ok=True)
    # Sin nombre ni fecha en la cabecera: las mismas entradas dan los mismos bytes.
    output.write_bytes(gzip.compress(text.encode("utf-8"), 9, mtime=0))
    counts = {}
    for item in components:
        counts[item["kind"]] = counts.get(item["kind"], 0) + 1
    for kind, count in sorted(counts.items()):
        print(f"  {kind}: {count}")
    for item in components:
        if item["standard"]:
            print(f"  texto estándar: {item['name']} {item['version']} ({item['license']})")
    print(f"Avisos: {output.name}, {len(text.encode())} bytes, {output.stat().st_size} comprimidos")
    return 0


if __name__ == "__main__":
    sys.exit(main())
