"""Plan 49, the TUI half of `tests/context.rs`: in bare `orrery` in a real terminal
(ConPTY), at 80 and 40 columns, `/context`, `/skill:<name>` and `/compact <prompt>`
draw what the boards say, and what the model is sent changes with them.

    pip install pywinpty pyte
    cargo xtask dev-extensions --shipped --no-install
    python harness/core/crates/orrery-cli/tests/conpty/context.py --bin <orrery.exe>

A stub on this machine stands in for the model: nothing leaves it, and no model
runs. Every home is its own. The binary is copied first; the TUI is stopped by
its own handle, never by image name. Exit code = number of failures.
"""
import argparse
import http.server
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading

from bare_orrery import Tui


class Stub(http.server.BaseHTTPRequestHandler):
    """An OpenAI-compatible endpoint that answers `done` and keeps what it is sent."""

    seen = []

    def log_message(self, format, *args):
        pass

    def do_GET(self):
        body = b'{"object":"list","data":[{"id":"stub","object":"model"}]}'
        self.send_response(200)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        length = int(self.headers.get("content-length", 0))
        Stub.seen.append(json.loads(self.rfile.read(length) or b"{}"))
        chunk = lambda delta, finish=None: "data: " + json.dumps({
            "id": "m", "object": "chat.completion.chunk", "created": 1, "model": "stub",
            "choices": [{"index": 0, "delta": delta, "finish_reason": finish}],
            **({"usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}} if finish else {}),
        }) + "\n\n"
        body = (chunk({"role": "assistant", "content": "done"}) + chunk({}, "stop") + "data: [DONE]\n\n").encode()
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def system_of(request):
    return "\n".join(m.get("content") or "" for m in request.get("messages", []) if m.get("role") == "system")


def scenario(out, exe, staged, url, cols, mono, fails):
    Stub.seen.clear()
    name = f"c{cols}{'-mono' if mono else ''}"
    d = os.path.join(out, name)
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "repo")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), os.path.join(ws, ".git")):
        os.makedirs(p)
    skill = os.path.join(ws, ".orrery", "skills", "review")
    os.makedirs(skill)
    with open(os.path.join(skill, "SKILL.md"), "w", encoding="utf-8") as f:
        f.write("---\nname: review\ndescription: The checklist for a review\n---\nTHE BODY OF THE SKILL\n")
    with open(os.path.join(ws, "AGENTS.md"), "w", encoding="utf-8") as f:
        f.write("the project's rules\n")
    env = dict(os.environ, ORRERY_SHIPPED_DIR=staged, HOME=home, USERPROFILE=home,
               ProgramData=os.path.join(home, "ProgramData"))
    env.pop("ORRERY_HOME", None)
    for key in ("ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY"):
        env.pop(key, None)
    if mono:
        env["NO_COLOR"] = "1"

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {name}  {label}")
        if not ok:
            fails.append(f"{name}: {label}")
            if detail:
                print(detail)

    stranger = Tui([exe, "--provider", f"openai-compat:stub@{url}"], dict(env), cols, 40, cwd=ws)
    try:
        check("the trust question opens", stranger.wait_for("trust", 40), stranger.text())
        check("and names the instructions", stranger.wait_for("AGENTS.md", 5), stranger.text())
        check("and the skills", stranger.wait_for("1 skill", 5), stranger.text())
    finally:
        try:
            stranger.proc.terminate(force=True)
        except Exception:
            pass

    r = subprocess.run([exe, "trust", "grant"], cwd=ws, env=env, capture_output=True, text=True)
    check("the project is trusted", r.returncode == 0, r.stdout + r.stderr)

    deep = os.path.join(ws, "sub")
    os.makedirs(deep)
    tui = Tui([exe, "--provider", f"openai-compat:stub@{url}"], dict(env), cols, 40, cwd=deep)

    def type_line(text):
        tui.proc.write(text)
        tui.pump(0.4)
        tui.proc.write("\r")

    try:
        check("the TUI opens from a subfolder", tui.wait_for("Ask anything", 40), tui.text())
        tui.pump(1)

        type_line("the first thing")
        check("the first turn answers", tui.wait_for("done", 30), tui.text())
        check("the instructions reached the model", "the project's rules" in system_of(Stub.seen[0]))
        check("the index reached the model", "review" in system_of(Stub.seen[0]))
        check("the body did not", "THE BODY OF THE SKILL" not in json.dumps(Stub.seen[0]))
        tui.pump(1)

        type_line("/context")
        check("/context draws the parts", tui.wait_for("instructions", 15), tui.text())
        check("and what is free", tui.wait_for("free", 5), tui.text())
        check("and who answers the top", tui.wait_for("Orrery's", 5), tui.text())
        tui.pump(1)

        before = len(Stub.seen)
        type_line("/skill:review check this")
        check("/skill: sends a turn", tui.wait_for("/skill:review", 15), tui.text())
        tui.pump(2)
        check(
            "with the skill's body and the arguments",
            len(Stub.seen) > before
            and "THE BODY OF THE SKILL" in json.dumps(Stub.seen[-1])
            and "check this" in json.dumps(Stub.seen[-1]),
        )
        check("and a load's folded line", tui.wait_for("load", 5), tui.text())
        tui.pump(1)
        type_line("/context")
        check("/context names the load", tui.wait_for("skill review", 15), tui.text())
        tui.pump(1)

        # Decision 0128: `/mods:create` loads the built-in skill `builtin` ships.
        before = len(Stub.seen)
        type_line("/mods:create a PR board")
        # The typed line scrolls off a 40-row screen; the load row stays in view.
        check("/mods:create shows the skill's load row", tui.wait_for("create-mod", 15), tui.text())
        tui.pump(2)
        check(
            "and sends the built-in create-mod skill with the words",
            len(Stub.seen) > before
            and "Make a mod with the person" in json.dumps(Stub.seen[-1])
            and "a PR board" in json.dumps(Stub.seen[-1]),
        )
        tui.pump(1)

        before = len(Stub.seen)
        type_line("/compact keep the retry")
        marker = "summarized"
        check("/compact draws the marker", tui.wait_for(marker, 30), tui.text())
        check("and who asked", tui.wait_for("by you", 5), tui.text())
        check("and the prompt", tui.wait_for("keep the retry", 5), tui.text())
        check("one call: the summariser", len(Stub.seen) == before + 1, str(len(Stub.seen) - before))
        tui.pump(1)

        type_line("the second thing")
        tui.pump(3)
        last = Stub.seen[-1]
        check("the prompt is in the top now", "keep the retry" in system_of(last), system_of(last))
        check("the first thing is gone from what is sent", "the first thing" not in json.dumps(last.get("messages", [])[1:-2]))

        tui.proc.write("/skills\r")
        check("/skills says how each stands", tui.wait_for("review", 15), tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass

    # The example builder, in the same terminal: it answers the top.
    example = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../../../extensions/examples/node-review-mode")
    to = os.path.join(d, "review-mode")
    shutil.copytree(example, to, ignore=shutil.ignore_patterns("node_modules"))
    r = subprocess.run([exe, "install", to, "--yes"], cwd=d, env=env, capture_output=True, text=True)
    check("the example installs", r.returncode == 0, r.stdout + r.stderr)
    with open(os.path.join(ws, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
        f.write('context = "review-mode"\n')
    Stub.seen.clear()
    tui = Tui([exe, "--provider", f"openai-compat:stub@{url}"], dict(env), cols, 40, cwd=ws)
    try:
        tui.wait_for("Ask anything", 40)
        tui.pump(1)
        type_line("look at this")
        check("a builder answers", tui.wait_for("done", 30), tui.text())
        check("its top is what is sent", Stub.seen and "Review only" in system_of(Stub.seen[0]), str(Stub.seen[:1])[:400])
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass


def ink_mods(out, exe, staged, url, fails):
    """`/mods:create` typed in Ink: the host loads the built-in skill (decision 0128)."""
    ink_src = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../../../clients/ink")
    if not os.path.isfile(os.path.join(ink_src, "dist", "index.js")):
        print("FAIL  ink  no Ink build: pnpm -C harness/clients/ink run build")
        fails.append("ink: no build")
        return
    Stub.seen.clear()
    d = os.path.join(out, "ink")
    shutil.rmtree(d, ignore_errors=True)
    home, ws = os.path.join(d, "home"), os.path.join(d, "repo")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), os.path.join(ws, ".git")):
        os.makedirs(p)
    env = dict(os.environ, ORRERY_SHIPPED_DIR=staged, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"))
    env.pop("ORRERY_HOME", None)
    for key in ("ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY"):
        env.pop(key, None)
    pkg = os.path.join(d, "ink-pkg")
    os.makedirs(os.path.join(pkg, "dist"))
    shutil.copy2(os.path.join(ink_src, "orrery.toml"), pkg)
    shutil.copy2(os.path.join(ink_src, "dist", "index.js"), os.path.join(pkg, "dist"))

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  ink  {label}")
        if not ok:
            fails.append(f"ink: {label}")
            if detail:
                print(detail)

    r = subprocess.run([exe, "install", pkg, "--yes"], env=env, capture_output=True, text=True)
    check("Ink installs", r.returncode == 0, r.stdout + r.stderr)
    subprocess.run([exe, "trust", "grant"], cwd=ws, env=env, capture_output=True, text=True)
    tui = Tui([exe, "--provider", f"openai-compat:stub@{url}", "--ui", "ink"], dict(env), 80, 40, cwd=ws)
    try:
        check("Ink opens", tui.wait_for("Ask anything", 40), tui.text())
        tui.pump(1)
        tui.proc.write("/mods:create a PR board")
        tui.pump(0.4)
        tui.proc.write("\r")
        check("/mods:create is echoed as typed", tui.wait_for("/mods:create a PR board", 15), tui.text())
        tui.pump(2)
        check(
            "and sends the built-in create-mod skill with the words",
            bool(Stub.seen)
            and "Make a mod with the person" in json.dumps(Stub.seen[-1])
            and "a PR board" in json.dumps(Stub.seen[-1]),
        )
        check("and the answer is drawn", tui.wait_for("done", 15), tui.text())
    finally:
        try:
            tui.proc.terminate(force=True)
        except Exception:
            pass


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", required=True)
    parser.add_argument("--extensions")
    args = parser.parse_args()
    out = tempfile.mkdtemp(prefix="orrery-context-")
    exe = os.path.join(out, "orrery-under-test.exe")
    shutil.copy2(args.bin, exe)
    staged = args.extensions or os.path.join(os.path.dirname(args.bin), "extensions")

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Stub)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_address[1]}/v1"

    fails = []
    for cols, mono in ((80, False), (40, False), (40, True)):
        scenario(out, exe, staged, url, cols, mono, fails)
    ink_mods(out, exe, staged, url, fails)
    server.shutdown()
    print(f"{len(fails)} failure(s)")
    for fail in fails:
        print(" ", fail)
    return len(fails)


if __name__ == "__main__":
    sys.exit(main())
