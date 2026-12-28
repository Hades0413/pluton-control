#!/usr/bin/env python3
"""Mide la aplicación compilada: arranque con caché sintética y sin red, CPU en reposo y memoria (PSS).

Todo ocurre aparte de la sesión: HOME y XDG temporales, sin D-Bus, sin red (proxy a un puerto cerrado) y en un
servidor X virtual, así que no aparece nada en pantalla ni se toca el llavero ni los datos de la persona.

Requiere Xvfb y openbox (`sudo apt install xvfb openbox`, o las variables XVFB, OPENBOX, OPENBOX_CONFIG) y libX11.

Uso: python3 -I packaging/measure.py --app RUTA/pluton-control --cli RUTA/pluton [--screenshot captura.png]
"""

import argparse
import ctypes
import json
import mmap
import os
import shutil
import sqlite3
import statistics
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from pathlib import Path

WIDTH, HEIGHT = 1280, 800
# Límite de la especificación para la primera pantalla con caché y sin red.
FIRST_SCREEN_LIMIT = 2.0
# Píxeles distintos que se toleran al decidir que el contenido ya está (0,5 % de la pantalla).
SAME = WIDTH * HEIGHT // 200
TICKS = os.sysconf("SC_CLK_TCK")


def environment(root: Path) -> dict:
    env = {"PATH": "/usr/bin:/bin", "LANG": "es_ES.UTF-8"}
    for variable, name in (
        ("HOME", "home"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_RUNTIME_DIR", "runtime"),
    ):
        (root / name).mkdir(mode=0o700)
        env[variable] = str(root / name)
    nowhere = f"unix:path={root}/no-bus"
    env.update(
        DBUS_SESSION_BUS_ADDRESS=nowhere,
        DBUS_SYSTEM_BUS_ADDRESS=nowhere,
        NO_AT_BRIDGE="1",
        GDK_BACKEND="x11",
        HTTPS_PROXY="http://127.0.0.1:9",
        HTTP_PROXY="http://127.0.0.1:9",
        ALL_PROXY="http://127.0.0.1:9",
    )
    return env


def synthetic_cache(cli: str, env: dict, repos: int) -> None:
    """La CLI crea el esquema de su versión; después se rellena con datos inventados y recién «sincronizados»."""
    # Sin cuentas sale con 3 («incompleto»): lo que importa es que exista la base.
    subprocess.run([cli, "--offline", "today"], env=env, check=False, capture_output=True)
    now = int(time.time())
    db = sqlite3.connect(Path(env["XDG_DATA_HOME"], "pluton-control", "cache.db"))
    who = ("local", "default")

    def insert(table: str, *values) -> None:
        db.execute(f"INSERT INTO {table} VALUES ({','.join('?' * (len(values) + 2))})", who + values)

    accounts = ((1, "example-user", "user"), (2, "example-org", "organization"))
    for account, owner, kind in accounts:
        insert("account", account, owner, kind, now + 90 * 86400, "granted")
        for resource in ("repos", "dependabot_alerts", "secret_alerts", "pull_requests", "runs", "deployments"):
            insert("sync_state", account, resource, now, None, None)
    for repo in range(1, repos + 1):
        account, owner, _ = accounts[repo % 2]
        url = f"https://github.com/{owner}/sample-{repo}"
        visibility = "private" if repo % 3 else "public"
        insert("repo", repo, account, owner, f"sample-{repo}", visibility, "main", 0, now - repo * 3600)
        for resource in ("dependabot_alerts", "secret_alerts", "pull_requests", "runs", "deployments"):
            insert("repo_data", repo, resource, "synced", now)
        if repo % 9 == 0:
            severity = "critical" if repo % 27 == 0 else "high"
            insert("alert", repo, "dependabot", 1, severity, "open", "Sample advisory", f"{url}/security/1", now)
        if repo % 4 == 0:
            insert("pull_request", repo, repo, 1, "Sample change", "example-user", 0, "feature/sample",
                   "0" * 40, f"{url}/pull/1")
        for index in range(5):
            run = repo * 10 + index
            status = "failure" if index == 0 and repo % 11 == 0 else "success"
            insert("run", run, repo, "CI", "main", "0" * 40, "push", "example-user", status,
                   now - 7200 + index, now - 7100 + index, f"{url}/actions/runs/{run}", None)
    db.commit()
    db.close()


class Screen:
    """El archivo de imagen que Xvfb mantiene con `-fbdir` (formato XWD)."""

    def __init__(self, path: Path):
        with path.open("rb") as file:
            self.map = mmap.mmap(file.fileno(), 0, prot=mmap.PROT_READ)
        header = struct.unpack(">25I", self.map[:100])
        self.stride = header[12]
        self.start = header[0] + header[19] * 12

    def frame(self) -> bytes:
        return self.map[self.start : self.start + self.stride * HEIGHT]

    def blank(self) -> bool:
        return not any(self.map[self.start + self.stride * (HEIGHT // 2) :][: self.stride])

    def save(self, path: Path) -> None:
        rows = bytearray()
        for y in range(HEIGHT):
            row = self.map[self.start + y * self.stride : self.start + y * self.stride + WIDTH * 4]
            rgb = bytearray(WIDTH * 3)
            rgb[0::3], rgb[1::3], rgb[2::3] = row[2::4], row[1::4], row[0::4]
            rows += b"\0" + rgb

        def chunk(kind: bytes, data: bytes) -> bytes:
            return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

        path.write_bytes(
            b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", WIDTH, HEIGHT, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes(rows)))
            + chunk(b"IEND", b"")
        )


def stat_fields(pid: int) -> list | None:
    try:
        return Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    except OSError:
        return None


def tree(root: int) -> list:
    """El proceso y sus descendientes (los de WebKitGTK), por PPID; nunca por nombre."""
    parents = {}
    for entry in os.listdir("/proc"):
        if entry.isdigit() and (fields := stat_fields(int(entry))):
            parents[int(entry)] = int(fields[1])
    found = [root]
    for pid in found:
        found += [child for child, parent in parents.items() if parent == pid]
    return found


def cpu_seconds(pids: list) -> dict:
    used = {}
    for pid in pids:
        if fields := stat_fields(pid):
            used[pid] = (int(fields[11]) + int(fields[12])) / TICKS
    return used


def cpu_percent(root: int, window: float) -> float:
    before = cpu_seconds(tree(root))
    started = time.monotonic()
    time.sleep(window)
    after = cpu_seconds(tree(root))
    elapsed = time.monotonic() - started
    return 100 * sum(value - before.get(pid, 0) for pid, value in after.items()) / elapsed


def memory(root: int) -> dict:
    """PSS en MiB de cada proceso: la memoria compartida se reparte, así que sumar no la cuenta dos veces."""
    usage = {}
    for pid in tree(root):
        rollup = Path(f"/proc/{pid}/smaps_rollup").read_text()
        kib = next(int(line.split()[1]) for line in rollup.splitlines() if line.startswith("Pss:"))
        name = Path(f"/proc/{pid}/comm").read_text().strip()
        usage[f"{name} ({pid})"] = round(kib / 1024, 1)
    return usage


def x_output(env: dict, *command: str) -> str:
    return subprocess.run(command, env=env, check=True, capture_output=True, text=True).stdout


def window_of(env: dict, pid: int) -> int:
    for word in x_output(env, "xprop", "-root", "_NET_CLIENT_LIST").replace(",", "").split():
        if word.startswith("0x") and x_output(env, "xprop", "-id", word, "_NET_WM_PID").split()[-1] == str(pid):
            return int(word, 16)
    raise RuntimeError("no se encontró la ventana de la aplicación")


def iconify(display: str, window: int) -> None:
    x11 = ctypes.CDLL("libX11.so.6")
    x11.XOpenDisplay.restype = ctypes.c_void_p
    handle = ctypes.c_void_p(x11.XOpenDisplay(display.encode()))
    x11.XIconifyWindow(handle, ctypes.c_ulong(window), 0)
    x11.XCloseDisplay(handle)


def stop(process: subprocess.Popen) -> None:
    """Para el proceso propio y los hijos que dejara, por PID."""
    children = tree(process.pid)[1:]
    process.terminate()
    try:
        process.wait(5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()
    time.sleep(0.3)
    for pid in children:
        if stat_fields(pid):
            try:
                os.kill(pid, 9)
            except ProcessLookupError:
                pass


def different_pixels(one: bytes, other: bytes) -> int:
    total, row = 0, len(one) // HEIGHT
    for start in range(0, len(one), row):
        a, b = one[start : start + row], other[start : start + row]
        if a != b:
            total += sum(x != y for x, y in zip(memoryview(a).cast("I"), memoryview(b).cast("I")))
    return total


def start_up(app: str, env: dict, screen: Screen, seconds: float) -> tuple:
    """Devuelve el proceso, los segundos hasta que la ventana pinta algo y hasta que muestra su contenido.

    El contenido está cuando la pantalla difiere en menos de SAME de la del final: así no cuentan las animaciones
    pequeñas posteriores (la barra de desplazamiento superpuesta que se desvanece).
    """
    last = screen.frame()
    frames = []
    started = time.monotonic()
    process = subprocess.Popen([app], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    painted = None
    while (now := time.monotonic() - started) < seconds:
        if process.poll() is not None:
            raise RuntimeError(f"la aplicación terminó al arrancar (código {process.returncode})")
        current = screen.frame()
        if current != last:
            last = current
            frames.append((now, current))
            if painted is None and not screen.blank():
                painted = now
        time.sleep(0.02)
    settled = next(at for at, frame in frames if different_pixels(frame, last) <= SAME)
    return process, painted, settled


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--app", required=True, help="binario pluton-control")
    parser.add_argument("--cli", required=True, help="binario pluton de la misma versión")
    parser.add_argument("--runs", type=int, default=3, help="arranques a medir")
    parser.add_argument("--window", type=float, default=20, help="segundos de cada muestra de CPU")
    parser.add_argument("--repos", type=int, default=200)
    parser.add_argument("--screenshot", type=Path, help="guarda la primera pantalla para comprobar que es la buena")
    args = parser.parse_args()

    xvfb = os.environ.get("XVFB") or shutil.which("Xvfb")
    openbox = os.environ.get("OPENBOX") or shutil.which("openbox")
    if not xvfb or not openbox:
        print("Faltan Xvfb u openbox (sudo apt install xvfb openbox)", file=sys.stderr)
        return 2
    openbox_config = os.environ.get("OPENBOX_CONFIG", "/etc/xdg/openbox/rc.xml")

    with tempfile.TemporaryDirectory(prefix="pluton-measure-") as directory:
        root = Path(directory)
        env = environment(root)
        synthetic_cache(str(Path(args.cli).resolve()), env, args.repos)
        (root / "screen").mkdir()
        read, write = os.pipe()
        servers = []
        try:
            servers.append(subprocess.Popen(
                [xvfb, "-displayfd", str(write), "-screen", "0", f"{WIDTH}x{HEIGHT}x24", "-nolisten", "tcp",
                 "-fbdir", str(root / "screen")],
                pass_fds=(write,), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
            os.close(write)
            with os.fdopen(read) as pipe:
                env["DISPLAY"] = f":{pipe.readline().strip()}"
            servers.append(subprocess.Popen(
                [openbox, "--sm-disable", "--config-file", openbox_config],
                # El gestor de ventanas puede venir de fuera del sistema y necesitar sus bibliotecas.
                env=env | {name: os.environ[name] for name in ("LD_LIBRARY_PATH", "XDG_DATA_DIRS") if name in os.environ}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
            time.sleep(1)
            screen = Screen(root / "screen" / "Xvfb_screen0")
            app = str(Path(args.app).resolve())

            painted, settled = [], []
            for run in range(args.runs):
                process, first, stable = start_up(app, env, screen, 6)
                try:
                    painted.append(first)
                    settled.append(stable)
                    if run < args.runs - 1:
                        continue
                    if args.screenshot:
                        screen.save(args.screenshot)
                    window = window_of(env, process.pid)
                    wm_class = x_output(env, "xprop", "-id", hex(window), "WM_CLASS").strip()
                    time.sleep(5)
                    visible_cpu = cpu_percent(process.pid, args.window)
                    visible_memory = memory(process.pid)
                    iconify(env["DISPLAY"], window)
                    time.sleep(5)
                    state = x_output(env, "xprop", "-id", hex(window), "WM_STATE")
                    if "Iconic" not in state:
                        raise RuntimeError("la ventana no se ha minimizado")
                    hidden_cpu = cpu_percent(process.pid, args.window)
                    hidden_memory = memory(process.pid)
                finally:
                    stop(process)
        finally:
            for server in reversed(servers):
                stop(server)

        written = sorted({
            str(path.relative_to(root).parent) + "/"
            for path in root.rglob("*")
            if path.is_file() and path.relative_to(root).parts[0] != "screen"
        })

    median = statistics.median(settled)
    print(json.dumps({
        "cores": os.cpu_count(),
        "repos": args.repos,
        "first_paint_s": [round(value, 2) for value in painted],
        "first_screen_s": [round(value, 2) for value in settled],
        "first_screen_median_s": round(median, 2),
        "first_screen_limit_s": FIRST_SCREEN_LIMIT,
        "cpu_percent_of_one_core": {"visible": round(visible_cpu, 2), "hidden": round(hidden_cpu, 2)},
        "pss_mib": {"visible": visible_memory, "hidden": hidden_memory},
        "pss_total_mib": {
            "visible": round(sum(visible_memory.values()), 1),
            "hidden": round(sum(hidden_memory.values()), 1),
        },
        "wm_class": wm_class,
        "folders_written": written,
    }, indent=2, ensure_ascii=False))
    return 0 if max(settled) < FIRST_SCREEN_LIMIT else 1


if __name__ == "__main__":
    sys.exit(main())
