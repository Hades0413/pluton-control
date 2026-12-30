#!/usr/bin/env python3
"""Mide la aplicación compilada: arranque con caché sintética y sin red, CPU en reposo y memoria (PSS) con la ventana
visible, minimizada y oculta en la bandeja, y con `--idle`, qué hilos despiertan en reposo.

Todo ocurre aparte de la sesión: HOME y XDG temporales, un D-Bus privado sin servicios y con una bandeja falsa, sin red
(proxy a un puerto cerrado) y en un servidor X virtual: no aparece nada en pantalla ni se toca el llavero, la bandeja,
la configuración ni los datos de la persona. Con `--no-tray` no hay D-Bus ni bandeja.

Requiere Xvfb y openbox (`sudo apt install xvfb openbox`, o las variables XVFB, OPENBOX, OPENBOX_CONFIG), libX11,
dbus-daemon y, para la bandeja falsa, `python3-gi` en el Python del sistema.

Uso: python3 -I packaging/measure.py --app RUTA/pluton-control --cli RUTA/pluton [--idle 10] [--screenshot c.png]
"""

import argparse
import ctypes
import json
import mmap
import os
import shutil
import signal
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


# Bandeja falsa (StatusNotifierWatcher): se ejecuta con el Python del sistema, que trae `gi`. Escribe «ready» cuando
# está y «registered» cuando la aplicación pone su icono.
FAKE_TRAY = """
import sys
from gi.repository import Gio, GLib
FLAGS = Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION
bus = Gio.DBusConnection.new_for_address_sync(sys.argv[1], FLAGS, None, None)
XML = '<node><interface name="org.kde.StatusNotifierWatcher">' \
    '<method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>' \
    '<method name="RegisterStatusNotifierHost"><arg type="s" direction="in"/></method>' \
    '<property name="IsStatusNotifierHostRegistered" type="b" access="read"/>' \
    '<property name="ProtocolVersion" type="i" access="read"/>' \
    '<property name="RegisteredStatusNotifierItems" type="as" access="read"/></interface></node>'
VALUES = {"IsStatusNotifierHostRegistered": GLib.Variant("b", True), "ProtocolVersion": GLib.Variant("i", 0),
          "RegisteredStatusNotifierItems": GLib.Variant("as", [])}
def call(connection, sender, path, interface, method, parameters, invocation):
    if method == "RegisterStatusNotifierItem":
        print("registered", flush=True)
    invocation.return_value(None)
def get(connection, sender, path, interface, name):
    return VALUES[name]
bus.register_object("/StatusNotifierWatcher", Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0], call, get, None)
bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "RequestName",
              GLib.Variant("(su)", ("org.kde.StatusNotifierWatcher", 0)), None, 0, -1, None)
print("ready", flush=True)
GLib.MainLoop().run()
"""

# Sin carpetas de servicios: nada se arranca por D-Bus (ni el llavero).
BUS_CONFIG = """<busconfig><type>session</type><listen>unix:dir={folder}</listen><auth>EXTERNAL</auth>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/>
</policy></busconfig>
"""


def private_tray(root: Path, env: dict, processes: list) -> Path:
    """Arranca un D-Bus privado con la bandeja falsa y apunta `env` a él. Devuelve el registro de la bandeja."""
    (root / "bus.conf").write_text(BUS_CONFIG.format(folder=root))
    bus = subprocess.Popen(
        ["dbus-daemon", f"--config-file={root}/bus.conf", "--nofork", "--print-address"],
        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    processes.append(bus)
    env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
    log = root / "tray.log"
    with log.open("w") as output:
        processes.append(subprocess.Popen(
            ["/usr/bin/python3", "-I", "-c", FAKE_TRAY, env["DBUS_SESSION_BUS_ADDRESS"]],
            stdout=output, stderr=subprocess.STDOUT))
    for _ in range(100):
        if "ready" in log.read_text():
            return log
        time.sleep(0.05)
    raise RuntimeError(f"no arrancó la bandeja falsa: {log.read_text()}")


def threads(root: int) -> dict:
    """Por hilo: veces que ha cedido la CPU por esperar (cada una acaba en un despertar) y CPU usada."""
    found = {}
    for pid in tree(root):
        try:
            process = Path(f"/proc/{pid}/comm").read_text().strip()
            for tid in os.listdir(f"/proc/{pid}/task"):
                task = Path(f"/proc/{pid}/task/{tid}")
                status = dict(line.split(":", 1) for line in (task / "status").read_text().splitlines() if ":" in line)
                fields = (task / "stat").read_text().rsplit(")", 1)[1].split()
                found[(process, (task / "comm").read_text().strip(), int(tid))] = (
                    int(status["voluntary_ctxt_switches"]), (int(fields[11]) + int(fields[12])) / TICKS)
        except OSError:
            continue
    return found


def wakeups(root: int, minutes: float) -> dict:
    """Despertares y CPU por minuto, agrupados por proceso y nombre de hilo."""
    total = {}
    before = threads(root)
    started = time.monotonic()
    while time.monotonic() - started < minutes * 60:
        # Se muestrea a menudo para no perder los hilos que duran poco.
        time.sleep(5)
        after = threads(root)
        for (process, name, tid), (switches, cpu) in after.items():
            old = before.get((process, name, tid), (0, 0.0))
            entry = total.setdefault(f"{process}/{name}", [0, 0.0])
            entry[0] += switches - old[0]
            entry[1] += cpu - old[1]
        before = after
    spent = (time.monotonic() - started) / 60
    rows = {
        name: {"wakeups_per_min": round(switches / spent, 1), "cpu_ms_per_min": round(1000 * cpu / spent, 1)}
        for name, (switches, cpu) in sorted(total.items(), key=lambda item: -item[1][0])
        if switches
    }
    return {
        "minutes": round(spent, 1),
        "wakeups_per_min": round(sum(row["wakeups_per_min"] for row in rows.values()), 1),
        "cpu_ms_per_min": round(sum(row["cpu_ms_per_min"] for row in rows.values()), 1),
        "threads": rows,
    }


def viewable_windows(env: dict) -> int:
    """Ventanas de la aplicación que se ven en el servidor virtual."""
    count = 0
    for line in x_output(env, "xwininfo", "-root", "-tree").splitlines():
        if '"Plutón Control"' in line:
            count += "IsViewable" in x_output(env, "xwininfo", "-id", line.split()[0])
    return count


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
        # Las columnas que añaden las migraciones van al final y se quedan con su valor por defecto.
        row = who + values
        columns = [name for _, name, *_ in db.execute(f"PRAGMA table_info({table})")][: len(row)]
        db.execute(f"INSERT INTO {table} ({','.join(columns)}) VALUES ({','.join('?' * len(row))})", row)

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
                   "0" * 40, f"{url}/pull/1", now - repo * 600)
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
    parser.add_argument("--no-tray", action="store_true", help="sin D-Bus ni bandeja (no mide la oculta)")
    parser.add_argument("--idle", type=float, default=0, help="minutos observando despertares con la ventana oculta (sin bandeja, minimizada)")
    parser.add_argument("--screenshot", type=Path, help="guarda la primera pantalla para comprobar que es la buena")
    args = parser.parse_args()
    # Si se corta la medición, se paran igualmente los procesos propios y se borra lo temporal.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))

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
        cpu, pss, idle = {}, {}, None
        try:
            servers.append(subprocess.Popen(
                [xvfb, "-displayfd", str(write), "-screen", "0", f"{WIDTH}x{HEIGHT}x24", "-nolisten", "tcp",
                 "-fbdir", str(root / "screen")],
                pass_fds=(write,), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
            os.close(write)
            with os.fdopen(read) as pipe:
                env["DISPLAY"] = f":{pipe.readline().strip()}"
            # El gestor de ventanas puede venir de fuera del sistema y necesitar sus bibliotecas.
            extra = {name: os.environ[name] for name in ("LD_LIBRARY_PATH", "XDG_DATA_DIRS") if name in os.environ}
            servers.append(subprocess.Popen(
                [openbox, "--sm-disable", "--config-file", openbox_config],
                env=env | extra, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
            tray = None if args.no_tray else private_tray(root, env, servers)
            time.sleep(1)
            screen = Screen(root / "screen" / "Xvfb_screen0")
            app = str(Path(args.app).resolve())

            def sample(state: str, process: subprocess.Popen) -> None:
                cpu[state] = round(cpu_percent(process.pid, args.window), 2)
                pss[state] = memory(process.pid)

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
                    registered = tray is not None and "registered" in tray.read_text()
                    # Pasados los 10 s que la aplicación espera a la bandeja.
                    time.sleep(8)
                    sample("visible", process)
                    iconify(env["DISPLAY"], window)
                    time.sleep(5)
                    if "Iconic" not in x_output(env, "xprop", "-id", hex(window), "WM_STATE"):
                        raise RuntimeError("la ventana no se ha minimizado")
                    sample("minimized", process)
                    if args.idle and tray is None:
                        idle = wakeups(process.pid, args.idle)
                finally:
                    stop(process)

            if tray is not None:
                if not registered:
                    raise RuntimeError("la aplicación no puso su icono en la bandeja")
                tray.write_text("")
                process = subprocess.Popen(
                    [app, "--hidden"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                try:
                    time.sleep(15)
                    if "registered" not in tray.read_text() or viewable_windows(env) != 0:
                        raise RuntimeError("con --hidden no quedó oculta en la bandeja")
                    sample("tray", process)
                    if args.idle:
                        idle = wakeups(process.pid, args.idle)
                    if viewable_windows(env) != 0:
                        raise RuntimeError("la ventana apareció durante la medición")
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
        "tray": not args.no_tray,
        "cpu_percent_of_one_core": cpu,
        "pss_mib": pss,
        "pss_total_mib": {state: round(sum(usage.values()), 1) for state, usage in pss.items()},
        "idle_hidden": idle and {"state": "tray" if not args.no_tray else "minimized", **idle},
        "wm_class": wm_class,
        "folders_written": written,
    }, indent=2, ensure_ascii=False))
    return 0 if max(settled) < FIRST_SCREEN_LIMIT else 1


if __name__ == "__main__":
    sys.exit(main())
