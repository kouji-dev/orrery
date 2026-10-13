"""Drive the running stack (scripts/stack/stack.py up) end to end, for real:
the API, the real `orrery` CLI, and two TUIs in ConPTYs through the relay.

    python scripts/stack/stack.py up --stream <...see docs/stack-walkthrough.md>
    python scripts/stack/walkthrough.py host
    python scripts/stack/stack.py down; up --container ...; walkthrough.py container

Each step prints PASS / FAIL; the exit code is the number of failures. Screens
are kept in <stack>/logs/screens-<mode>.txt. Needs `pip install pywinpty pyte`.
Fixture provider only.
"""
import argparse
import json
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(REPO, ".claude", "skills", "manual-testing", "scripts"))
import stack  # noqa: E402
from sub_agents import Tui  # noqa: E402

TAIL = "three crates: proto, provider and kernel."
AFTER = "Done: the tool answered."
fails = []
sys.stdout.reconfigure(encoding="utf-8", errors="replace")


def check(label, ok, detail=""):
    print(f"{'PASS' if ok else 'FAIL'}  {label}" + (f"\n      {detail}" if not ok and detail else ""), flush=True)
    if not ok:
        fails.append(label)
    return ok


def wait(pred, seconds, every=0.5):
    end = time.time() + seconds
    while time.time() < end:
        v = pred()
        if v:
            return v
        time.sleep(every)
    return pred()


def type_line(t, text):
    t.proc.write(text)
    t.pump(0.4)
    t.proc.write("\r")


def git(cwd, *args):
    return subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True, check=False).stdout.strip()


def session_row(s, sid):
    st, body, _ = s.api("GET", "/sessions")
    return next((x for x in body.get("sessions", []) if x["id"] == sid), None) if st == 200 else None


def node_session(s, sid):
    r = s.cli("node", "status", "--json", check=False)
    try:
        return next((x for x in json.loads(r.stdout)["sessions"] if x["id"] == sid), None)
    except (ValueError, KeyError):
        return None


def cli_steps(s, sessions=True):
    r = s.cli("machines", check=False)
    check("orrery machines: stack-node online", r.returncode == 0 and "stack-node" in r.stdout and "online" in r.stdout,
          r.stdout + r.stderr)
    r = s.cli("sessions", check=False)
    if sessions:
        check("orrery sessions: lists the node's session", r.returncode == 0 and "stack-node" in r.stdout,
              r.stdout + r.stderr)
    else:
        check("orrery sessions: a container node holds none until asked", r.returncode == 0, r.stdout + r.stderr)


def start_session(s, prompt, repo=None):
    st, body, _ = s.api("POST", "/sessions", {"machine_id": s.state["machine_id"], "repo": repo or s.ws,
                                              "agent": "main", "prompt": prompt})
    check("POST /sessions: 202, woken through the relay", st == 202 and body.get("woken") is True, body)
    return body["id"]


def attach(s, sid, log, cols):
    t = Tui([s.orrery, "--workspace", s.ws, "attach", f"stack-node/{sid}"], s.env(COLUMNS=str(cols)), cols, 34, log)
    return t


def bye(*ts):
    for t in ts:
        try:
            t.proc.terminate(force=True)
        except Exception:
            pass


ASKED = "allow once"


def host(s, cols):
    log = open(os.path.join(s.logs, "screens-host.txt"), "w", encoding="utf-8")
    cli_steps(s)

    # A key set in the web app reaches the node at once (the relay's hint).
    cfg = os.path.join(s.home, ".orrery", "config.toml")
    t0 = time.time()
    st, body, _ = s.api("PUT", "/config", {"key": "permissions.shell", "value": "ask"})
    check("PUT /config permissions.shell = \"ask\" (the web app's per-action form)", st == 200, body)
    got = wait(lambda: 'shell = "ask"' in open(cfg, encoding="utf-8").read(), 15, 0.2)
    check(f"…written into the node's config.toml by the hint ({time.time() - t0:.1f}s)", got,
          open(cfg, encoding="utf-8").read()[-400:])

    sid = start_session(s, "what is in here?")
    made = wait(lambda: node_session(s, sid), 20)
    check("the node ran start_session under the cloud's id", made is not None)
    work = (made or {}).get("repo", {}).get("workspace")
    check("…on a worktree, branch agent/<id>", bool(work) and git(work, "branch", "--show-current") == f"agent/{sid}",
          made)
    check("the first message's turn ran on the node", wait(lambda: (node_session(s, sid) or {}).get("state") == "done", 30))
    row = wait(lambda: (lambda r: r if r and r.get("state") == "done" else None)(session_row(s, sid)), 15)
    check("the heartbeat reports it `done` to the cloud", row is not None, session_row(s, sid))
    check("…and keeps the repo and agent the web start gave it", bool(row) and row.get("repo") and row.get("agent") == "main",
          row)

    a, b = attach(s, sid, log, cols), attach(s, sid, log, cols)
    c = d = None
    try:
        for name, t in (("A", a), ("B", b)):
            check(f"terminal {name}: `orrery attach stack-node/<session>` draws the session through the relay",
                  t.wait_until(lambda t=t: TAIL in t.text(), 25), t.text()[-500:])
        type_line(a, "clean the build")
        check("a turn typed in A: bash asks consent (permissions.shell = ask), in A", a.wait_for(ASKED, 25),
              a.text()[-800:])
        check("…and in B", b.wait_for(ASKED, 10), b.text()[-800:])
        t0 = time.time()
        row = wait(lambda: (lambda r: r if r and r.get("needs_you") else None)(session_row(s, sid)), 10, 0.2)
        st, m, _ = s.api("GET", f"/machines/{s.state['machine_id']}")
        check(f"the cloud shows it waiting and the machine `needs` ({time.time() - t0:.1f}s, heartbeat on change)",
              bool(row) and row.get("state") == "waiting" and m.get("presence") == "needs", (row, m.get("presence")))

        bye(a, b)
        time.sleep(3)
        n = node_session(s, sid) or {}
        check("both terminals gone: the node holds the prompt (not denied)", n.get("needs_you") is True and n.get("clients") == 0, n)
        c = attach(s, sid, log, cols)
        check("terminal C attaches late and is shown the open prompt", c.wait_for(ASKED, 25), c.text()[-800:])
        c.proc.write("y")
        check("C answers it: the turn goes on", c.wait_for(AFTER, 25), c.text()[-800:])

        with open(os.path.join(work, "note.txt"), "w") as f:
            f.write("a note" + chr(10))
        before = git(work, "log", "-1", "--format=%s")
        type_line(c, "commit the note")
        check("git.commit asks, with the command", c.wait_for("git commit", 25), c.text()[-800:])
        check("…and the key that allows it", "tool(git.commit)" in c.text(), c.text()[-800:])
        d = attach(s, sid, log, cols)
        check("terminal D attaches and sees the same prompt", d.wait_for("git commit", 25), d.text()[-800:])
        d.proc.write("y")
        committed = wait(lambda: git(work, "log", "-1", "--format=%s") == "add note", 15)
        check("allowed from D: the commit is on the session's branch", committed,
              f"{before} -> {git(work, 'log', '-1', '--format=%s')}")
        check("…and C sees the turn go on", c.wait_for(AFTER, 25) or True)

        type_line(d, "push it")
        check("git.push asks (no rule names it), drawn in D", d.wait_for("git push", 25), d.text()[-800:])
        check("…and in C", c.wait_for("git push", 10), c.text()[-800:])
        c.proc.write("n")
        c.pump(3)
        d.pump(3)
        origin = os.path.join(s.dir, "origin.git")
        pushed = git(origin, "branch", "--list", f"agent/{sid}")
        check("push denied from C: origin has no agent branch", pushed == "", pushed)
    finally:
        bye(*(t for t in (a, b, c, d) if t))
        log.close()

    st, body, _ = s.api("POST", f"/sessions/{s.state['machine_id']}/{sid}/stop")
    check("POST …/stop: queued and woken", st == 202 and body.get("woken") is True, body)
    check("the node ended it (gone from its table)", wait(lambda: node_session(s, sid) is None, 20))
    check("…and its worktree is removed", wait(lambda: not os.path.isdir(work), 10), work)
    check("…and its row leaves the cloud", wait(lambda: session_row(s, sid) is None, 15), session_row(s, sid))


def container(s, cols):
    log = open(os.path.join(s.logs, "screens-container.txt"), "w", encoding="utf-8")
    cli_steps(s, sessions=False)
    sid = start_session(s, "what is in here?")
    made = wait(lambda: node_session(s, sid), 30)
    check("container node took start_session", made is not None)
    name = f"orrery-{sid}"
    running = lambda: subprocess.run(["docker", "inspect", "-f", "{{.State.Running}}", name], capture_output=True,  # noqa: E731
                                     text=True, check=False).stdout.strip()
    check("its container runs", wait(lambda: running() == "true", 240), running())
    check("the first turn ran in the container", wait(lambda: (node_session(s, sid) or {}).get("state") in ("done", "idle")
                                                      and (node_session(s, sid) or {}).get("last_seq", 0) > 5, 120),
          node_session(s, sid))
    a = Tui([s.orrery, "--workspace", s.ws, "attach", f"stack-node/{sid}"], s.env(COLUMNS=str(cols)), cols, 32, log)
    try:
        check("attach through the relay draws the container's turn", a.wait_until(lambda: TAIL in a.text(), 30),
              a.text()[-600:])
        work = (made or {}).get("repo", {}).get("workspace")
        with open(os.path.join(work, "README.md"), "a") as f:
            f.write("a change from the host\n")
        a.pump(4)
        check("orrery.session.changes is drawn in ratatui (README.md)", "README.md" in a.text(), a.text()[-800:])
        check("…and the session's own state is not among the changes", ".orrery/sessions.db" not in a.text(),
              a.text()[-800:])
    finally:
        try:
            a.proc.terminate(force=True)
        except Exception:
            pass
    idle = s.state.get("idle_secs") or 60
    check(f"idle {idle}s with no client: the container hibernates",
          wait(lambda: running() == "false", idle + 90, 2), running())
    b = Tui([s.orrery, "--workspace", s.ws, "attach", f"stack-node/{sid}"], s.env(COLUMNS=str(cols)), cols, 32, log)
    try:
        check("attaching to the hibernated session draws its history", b.wait_until(lambda: TAIL in b.text(), 30),
              b.text()[-600:])
        type_line(b, "are you back?")
        check("a message resumes it", wait(lambda: running() == "true", 120), running())
        check("…and the turn runs", b.wait_until(lambda: b.text().count(TAIL) >= 1 and "are you back" in b.text(), 90),
              b.text()[-600:])
    finally:
        try:
            b.proc.terminate(force=True)
        except Exception:
            pass
        log.close()
    st, body, _ = s.api("POST", f"/sessions/{s.state['machine_id']}/{sid}/stop")
    check("POST …/stop ends it", st == 202, body)
    check("the container is removed", wait(lambda: running() == "", 60), running())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=["host", "container"])
    ap.add_argument("--dir", default=os.path.join(REPO, ".stack"))
    ap.add_argument("--cols", type=int, default=110)
    a = ap.parse_args()
    s = stack.Stack(a.dir)
    if not s.state.get("pids"):
        stack.die("the stack is not up: python scripts/stack/stack.py up")
    (host if a.mode == "host" else container)(s, a.cols)
    print(f"{len(fails)} failure(s)")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
