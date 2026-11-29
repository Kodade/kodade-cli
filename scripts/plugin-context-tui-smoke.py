#!/usr/bin/env python3
import fcntl, json, os, pty, re, signal, struct, subprocess, sys, tempfile, termios, threading, time
from pathlib import Path

BINARY = Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug/kodade-cli").resolve()

def wait(label, predicate):
    end = time.monotonic() + 10
    while time.monotonic() < end:
        if predicate(): return
        time.sleep(.05)
    raise RuntimeError("timed out: " + label)

def controlling_terminal():
    os.setsid(); fcntl.ioctl(0, termios.TIOCSCTTY, 0)

def drawn_cell(transcript, marker):
    skipped_cells = rb"(?:\x1b\[[0-9;:]*[Hm]| )*"
    words = skipped_cells.join(re.escape(word) for word in marker.split())
    pattern = re.compile(rb"\x1b\[(\d+);(\d+)H(?:\x1b\[[0-9;:]*m)*" + words)
    found = pattern.findall(bytes(transcript))
    if not found: return None
    row, column = found[-1]
    return int(column), int(row)

with tempfile.TemporaryDirectory(prefix="kc-plugin-context-") as tmp:
    root = Path(tmp); fixture = root / "fixture"; fixture.mkdir()
    env = {k:v for k,v in os.environ.items() if not k.startswith("KODADE_")}
    env.update(HOME=tmp, XDG_CONFIG_HOME=str(root / ".config"), XDG_RUNTIME_DIR=str(root / "run"), XDG_STATE_HOME=str(root / "state"), SHELL="/bin/sh", TERM="xterm-256color")
    out, pane_path, pane_id = root / "action.json", root / "pane-path", root / "pane-id"
    (fixture / "kodade-plugin.toml").write_text(f'''manifest_version = 1
id = "context-fixture"
name = "Context fixture"
version = "0.1.0"
[[actions]]
id = "zzbackground"
name = "TUI context Zzbackground"
command = 'cp "$KODADE_PLUGIN_CONTEXT" {out}; sleep 1'
contexts = ["selection"]
[[actions]]
id = "zzpane"
name = "TUI context Zzpane"
command = 'printf "%s" "$KODADE_PLUGIN_CONTEXT" > {pane_path}; printf "%s" "$KODADE_PANE" > {pane_id}; sleep 30'
pane = true
contexts = ["selection"]
''')
    def cli(*args):
        result = subprocess.run([str(BINARY), "-s", "context", *args], env=env, capture_output=True, text=True, timeout=12)
        if result.returncode: raise RuntimeError(result.stderr)
        return result.stdout
    master = slave = tui = None
    try:
        cli("run", "--", "sh"); cli("plugin", "link", str(fixture))
        master, slave = pty.openpty(); fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 120, 0, 0))
        tui = subprocess.Popen([str(BINARY), "-s", "context"], stdin=slave, stdout=slave, stderr=slave, env=env, preexec_fn=controlling_terminal)
        transcript = bytearray()
        def drain():
            try:
                while True:
                    chunk = os.read(master, 65536)
                    if not chunk: return
                    transcript.extend(chunk)
            except OSError: pass
        threading.Thread(target=drain, daemon=True).start()
        wait("attach", lambda: b"?2004h" in transcript)
        os.write(master, b"stty -echo; printf '\\033[2J\\033[5;10H\\123\\105\\114\\105\\103\\124\\040\\115\\105'; stty echo\r")
        panes = json.loads(cli("pane", "ls", "--json"))
        focused = next(p["id"] for p in panes if p["focused"])
        wait("pane text", lambda: "SELECT ME" in cli("pane", "read", str(focused)))
        wait("marker drawn by the client", lambda: drawn_cell(transcript, b"SELECT ME"))
        start_x, start_y = drawn_cell(transcript, b"SELECT ME")
        end_x = start_x + len("SELECT ME") - 1
        os.write(master, f"\x1b[<0;{start_x};{start_y}M\x1b[<32;{end_x};{start_y}M\x1b[<0;{end_x};{start_y}m".encode())
        shown = len(transcript)
        os.write(master, b"\x02 ")
        wait("palette lists the background action", lambda: b"Zzbackground" in transcript[shown:])
        os.write(master, b"zzbackground\r")
        wait("background context", out.exists)
        context = json.loads(out.read_text())
        assert context["selected_text"] == "SELECT ME", context
        assert context["endpoint"] == "local" and context["pane"] and context["cwd"], context
        shown = len(transcript)
        os.write(master, b"\x02 ")
        wait("palette lists the pane action", lambda: b"Zzpane" in transcript[shown:])
        os.write(master, b"zzpane\r")
        wait("pane context", pane_path.exists)
        wait("pane id", pane_id.exists)
        private = Path(pane_path.read_text())
        assert private.exists(), private
        if "--handoff" in sys.argv[2:]:
            original_context = private.read_bytes()
            for _ in range(2):
                cli("session", "upgrade")
                assert private.read_bytes() == original_context, "upgrade removed or changed live action context"
        cli("pane", "send-keys", str(focused), "printf 'RESPONSIVE\\n'", "Enter")
        wait("responsive input", lambda: "RESPONSIVE" in cli("pane", "read", str(focused)))
        cli("pane", "kill", pane_id.read_text())
        wait("pane cleanup", lambda: not private.exists())
        def detach_diagnostics():
            return f"TUI exit={tui.poll()}; transcript tail={bytes(transcript[-6000:])!r}"
        assert tui.poll() is None, "TUI exited before detach: " + detach_diagnostics()
        try:
            os.write(master, b"\x02d")
        except OSError as error:
            raise RuntimeError(detach_diagnostics()) from error
        try:
            status = tui.wait(timeout=5)
        except subprocess.TimeoutExpired as error:
            raise RuntimeError("TUI did not detach: " + detach_diagnostics()) from error
        assert status == 0, detach_diagnostics()
    finally:
        if tui and tui.poll() is None: tui.kill(); tui.wait()
        if slave: os.close(slave)
        if master: os.close(master)
        subprocess.run([str(BINARY), "-s", "context", "kill-session"], env=env, capture_output=True)
print("Plugin context TUI smoke passed")
