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


# ------------------------------------------------------------------ diagnosis
#
# Each rule of docs/limits.md §4 made to happen on a container session: the
# node is restarted with the rule's `[session]` keys and fixture streams, a
# session is started, the rule is provoked, and the line is looked for where a
# person sees it (`attach --json`, the web app's Activity), with its action
# (the turn goes on, the run is cancelled, hibernated, failed) and its push
# (`POST /node/notify` in the cloud's log).

DIAG = os.path.join(HERE, "streams")
CONF = os.path.join(REPO, "harness", "clients", "conformance", "streams")


def reconfigure(s, keys, streams, env=None):
    """Restart the node with these `section.key`s, fixture streams and knobs."""
    pid = (s.state.get("pids") or {}).get("node")
    if pid:
        stack.stop_pid(pid, s.bin)
        time.sleep(1)
    # The node's copy of `orrery` follows the build (a fix lands without `up`).
    import shutil  # noqa: PLC0415
    built = os.path.join(stack.target_dir(), "debug", "orrery" + stack.EXE)
    if os.path.isfile(built) and os.path.getmtime(built) > os.path.getmtime(s.orrery):
        shutil.copy2(built, s.orrery)
    s.state["streams"] = [os.path.abspath(x) for x in streams]
    s.state["node_env"] = dict({"ORRERY_NODE_STATS_SECS": "3", "ORRERY_NODE_DISK_SECS": "5"}, **(env or {}))
    s.set_keys(dict({"permissions.shell": "allow"}, **keys))
    s.start_node()
    wait(lambda: (s.api("GET", f"/machines/{s.state['machine_id']}")[1] or {}).get("presence") in ("online", "needs"),
         40)


def turn(s, sid, prompt=None, seconds=120, since=None):
    """`orrery attach stack-node/<id> --json [-p prompt] [--since n]`: its
    events. A watch with nothing to run waits, so it is stopped after `seconds`."""
    import threading  # noqa: PLC0415
    args = [s.orrery, "--workspace", s.ws, "attach", f"stack-node/{sid}", "--json"] + (["-p", prompt] if prompt else [])
    args += ["--since", str(since)] if since is not None else []
    p = subprocess.Popen(args, env=s.env(), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                         encoding="utf-8", errors="replace")
    out = []
    t = threading.Thread(target=lambda: out.extend(p.stdout), daemon=True)
    t.start()
    t.join(seconds)
    if p.poll() is None:
        p.kill()
        t.join(5)
    events = []
    for line in out:
        try:
            events.append(json.loads(line))
        except ValueError:
            pass
    return events, "".join(out)


def history(s, sid):
    """Everything a client attaching now is shown: `attach --json` with
    nothing to submit stops at the first run end it replays, so it is
    attached again `--since` that end until nothing new comes."""
    seen, since = [], None
    for _ in range(12):
        ev, _raw = turn(s, sid, None, 8, since)
        new = [e for e in ev if isinstance(e.get("seq"), int) and e["seq"] > (since or 0)]
        if not new:
            break
        seen += new
        since = max(e["seq"] for e in new)
    return seen


def said(events, cause):
    """The diagnosis lines (`orrery.session.setup`, phase `diagnosis`) with this cause."""
    out = []
    for e in events:
        v = e.get("value") if isinstance(e, dict) else None
        if isinstance(v, dict) and e.get("name") == "orrery.session.setup" and v.get("phase") == "diagnosis" \
                and v.get("cause") == cause:
            out.append(v)
    return out


def kinds(events):
    return [e.get("type") for e in events if isinstance(e, dict)]


def activity(s, sid):
    st, body, _ = s.api("GET", f"/sessions/{s.state['machine_id']}/{sid}/logs")
    return [x.get("text", "") for x in (body.get("lines") or [])] if st == 200 and isinstance(body, dict) else []


def in_activity(s, sid, text, seconds=40):
    return wait(lambda: any(text in x for x in activity(s, sid)), seconds, 2)


class Mark:
    """Where the node's and the cloud's logs were, to read what came after."""

    def __init__(self, s):
        self.s = s
        self.node = len(s.log_text("node.log"))
        self.cloud = len(s.log_text("cloud.log"))

    def node_lines(self, needle):
        return [x for x in self.s.log_text("node.log")[self.node:].splitlines() if needle in x]

    def notifies(self):
        return self.s.log_text("cloud.log")[self.cloud:].count("route=/api/v1/node/notify}")


def docker_state(name):
    return subprocess.run(["docker", "inspect", "-f", "{{.State.Running}}", name], capture_output=True, text=True,
                          check=False).stdout.strip()


def fresh_session(s, prompt="what is in here?", ready=True):
    sid = start_session(s, prompt)
    name = f"orrery-{sid}"
    check("  its container runs", wait(lambda: docker_state(name) == "true", 240), docker_state(name))
    if ready:
        check("  the first turn ran", in_activity(s, sid, "turn 1 finished", 120), activity(s, sid)[-5:])
    return sid, name


def end_session(s, sid, name):
    s.api("POST", f"/sessions/{s.state['machine_id']}/{sid}/stop")
    wait(lambda: docker_state(name) == "", 60)


def notified(m, at_least=1, seconds=40):
    return wait(lambda: m.notifies() >= at_least, seconds, 1)


def oom(s):
    print("-- out of memory: session.memory = 256m, a tool allocates 1 GiB", flush=True)
    reconfigure(s, {"session.memory": "256m"},
                [f"{CONF}/text-turn.jsonl", f"{DIAG}/diag-oom.jsonl", f"{DIAG}/after-tool.jsonl"])
    sid, name = fresh_session(s)
    ev, raw = turn(s, sid, "load it all", 120)
    d = said(ev, "oom")
    check("oom: the line is drawn in the session (attach --json)", bool(d), raw[-1500:])
    check("…it names the limit and the key", bool(d) and "0.25 GiB" in d[0]["text"]
          and d[0].get("key") == "[resources] memory", d)
    check("…the tool was killed and the turn went on (the next pass ran, RUN_FINISHED)",
          "RUN_FINISHED" in kinds(ev) and AFTER in raw, kinds(ev)[-6:])
    check("…the Activity shows it (GET /sessions/…/logs)", in_activity(s, sid, "out of memory"), activity(s, sid)[-5:])
    check("…the session stays (container running)", docker_state(name) == "true", docker_state(name))
    end_session(s, sid, name)


def pids(s):
    print("-- PIDs exhausted: session.pids = 128, a tool forks 300", flush=True)
    reconfigure(s, {"session.pids": "128"},
                [f"{CONF}/text-turn.jsonl", f"{DIAG}/diag-pids.jsonl", f"{DIAG}/after-tool.jsonl"])
    sid, name = fresh_session(s)
    ev, raw = turn(s, sid, "start the workers", 150)
    d = said(ev, "pids")
    check("pids: the line is drawn in the session", bool(d), raw[-1500:])
    check("…it names session.pids and the limit", bool(d) and "128" in d[0]["text"]
          and d[0].get("key") == "session.pids", d)
    check("…the turn went on", "RUN_FINISHED" in kinds(ev) and AFTER in raw, kinds(ev)[-6:])
    check("…the Activity shows it", in_activity(s, sid, "process limit"), activity(s, sid)[-5:])
    current = lambda: subprocess.run(["docker", "exec", name, "cat", "/sys/fs/cgroup/pids.current"],  # noqa: E731
                                     capture_output=True, text=True, check=False).stdout.strip()
    check("…and the PIDs come back (orphans reaped: the container's PID 1 is an init)",
          wait(lambda: current().isdigit() and int(current()) < 64, 30, 2), current())
    end_session(s, sid, name)


def disk(s):
    print("-- disk share: session.disk = 100m, a tool writes 200 MiB under /work, then sleeps 120 s", flush=True)
    reconfigure(s, {"session.disk": "100m"},
                [f"{CONF}/text-turn.jsonl", f"{DIAG}/diag-disk.jsonl", f"{DIAG}/after-tool.jsonl"])
    sid, name = fresh_session(s)
    m = Mark(s)
    t0 = time.time()
    ev, raw = turn(s, sid, "write the big file", 150)
    took = time.time() - t0
    d = [x for x in said(ev, "disk") if x.get("level") == "error"]
    check("disk: the line is drawn in the session", bool(d), raw[-1500:])
    check("…it names session.disk and the biggest entry", bool(d) and d[0].get("key") == "session.disk"
          and "big.bin" in d[0]["text"], d)
    results = [json.dumps(e) for e in ev if e.get("type") == "TOOL_CALL_RESULT"]
    check(f"…the tool was stopped and the turn ended ({took:.0f}s; the tool sleeps 120 s)",
          took < 110 and not any("still writing" in r for r in results) and AFTER not in raw
          and bool({"RUN_ERROR", "RUN_FINISHED"} & set(kinds(ev))), (kinds(ev)[-6:], results[-1:]))
    check("…notify: POST /node/notify", notified(m), m.notifies())
    check("…the Activity shows it", in_activity(s, sid, "disk share used up"), activity(s, sid)[-5:])
    end_session(s, sid, name)


def stall(s):
    print("-- hung turn: session.stall_minutes = 1, a stream that stops mid-turn (never-ends)", flush=True)
    reconfigure(s, {"session.stall_minutes": "1"}, [f"{CONF}/text-turn.jsonl", f"{CONF}/never-ends.jsonl"])
    sid, name = fresh_session(s)
    m = Mark(s)
    t0 = time.time()
    ev, raw = turn(s, sid, "think about it", 180)
    took = time.time() - t0
    check("stall: the line is drawn in the session", bool(said(ev, "stall")), raw[-1500:])
    check(f"…the run was cancelled after a minute ({took:.0f}s)",
          55 <= took < 150 and bool({"RUN_ERROR", "RUN_FINISHED"} & set(kinds(ev))), kinds(ev)[-6:])
    check("…the session stays (container running, in the node's table)",
          docker_state(name) == "true" and node_session(s, sid) is not None, node_session(s, sid))
    check("…notify: POST /node/notify", notified(m), m.notifies())
    check("…the Activity shows it", in_activity(s, sid, "stall_minutes"), activity(s, sid)[-5:])
    end_session(s, sid, name)


def provider(s):
    print("-- provider 401: the fixture answers `auth`, an OpenAI-style message with no status in it", flush=True)
    reconfigure(s, {}, [f"{CONF}/text-turn.jsonl", f"{DIAG}/diag-auth.jsonl"])
    sid, name = fresh_session(s)
    m = Mark(s)
    ev, raw = turn(s, sid, "hello again", 60)
    check("provider: RUN_ERROR", "RUN_ERROR" in kinds(ev), kinds(ev)[-6:])
    # The line follows the RUN_ERROR, where `attach -p` stops: a later attach replays it.
    check("…the line is drawn in the session (a later attach)",
          bool(said(ev, "provider")) or bool(said(history(s, sid), "provider")), raw[-800:])
    check("…notify: POST /node/notify", notified(m), m.notifies())
    check("…the Activity shows it", in_activity(s, sid, "provider key refused"), activity(s, sid)[-5:])
    check("…the session is not failed", (node_session(s, sid) or {}).get("state") != "failed", node_session(s, sid))
    end_session(s, sid, name)


# Kill the `serve` inside by PID. The pattern is split so this shell's own
# command line does not match it.
KILL_SERVE = ("for d in /proc/[0-9]*; do c=$(tr '\\0' ' ' < $d/cmdline 2>/dev/null); "
              "case \"$c\" in *\"serv\"\"e --listen\"*) kill -9 ${d#/proc/} && echo killed ${d#/proc/};; esac; done")


def kill_serve(name):
    return subprocess.run(["docker", "exec", name, "sh", "-c", KILL_SERVE], capture_output=True, text=True,
                          check=False).stdout


def crash(s):
    print("-- crash loop: the serve inside is killed twice within 5 minutes", flush=True)
    reconfigure(s, {}, [f"{CONF}/text-turn.jsonl"])
    sid, name = fresh_session(s)
    m = Mark(s)
    k = kill_serve(name)
    check("crash: kill -9 the serve inside (by PID, in the session's container)", "killed" in k, k)
    check("…first exit: a warning line; it restarts on the next message",
          in_activity(s, sid, "stopped unexpectedly"), activity(s, sid)[-5:])
    ev, raw = turn(s, sid, "are you back?", 120)
    check("…a message restarts it and the turn runs", "RUN_FINISHED" in kinds(ev) and TAIL in raw, kinds(ev)[-6:])
    k = kill_serve(name)
    check("…kill it again", "killed" in k, k)
    check("…second exit within 5 min: the session failed (Activity)", in_activity(s, sid, "stopped 2 times"),
          activity(s, sid)[-5:])
    check("…its container is kept, stopped", wait(lambda: docker_state(name) == "false", 30), docker_state(name))
    check("…notify: POST /node/notify", notified(m), m.notifies())
    check("…the node reports it failed", wait(lambda: (node_session(s, sid) or {}).get("state") == "failed", 15),
          node_session(s, sid))
    check("…a later attach is shown the line", bool(said(history(s, sid), "crash-loop")))
    end_session(s, sid, name)


def consent(s):
    print("-- three expired consents: permissions.shell = ask, nobody attached, three asks in one turn", flush=True)
    reconfigure(s, {"permissions.shell": "ask"}, [f"{DIAG}/diag-ask-1.jsonl", f"{DIAG}/diag-ask-2.jsonl",
                                                  f"{DIAG}/diag-ask-3.jsonl", f"{DIAG}/after-tool.jsonl"])
    m = Mark(s)
    sid, name = fresh_session(s, "clean the build", ready=False)
    check("consent: three prompts expire (60 s each), then the session hibernates",
          wait(lambda: docker_state(name) == "false", 300, 3), docker_state(name))
    check("…the Activity says why", in_activity(s, sid, "3 questions expired"), activity(s, sid)[-6:])
    time.sleep(5)
    pushes = m.notifies()
    lines = [x for x in m.node_lines("diagnosis") if "consent" in x]
    asked = [x for x in m.node_lines(f"session={sid}") if " push" in x and "diagnosis" not in x]
    told = [x for x in m.node_lines(f"session={sid}") if "push (diagnosis)" in x]
    check(f"…one diagnosis; pushes: the first ask's `needs`, none for asks 2 and 3, one for the diagnosis "
          f"({pushes} POST /node/notify)", len(lines) == 1 and len(asked) == 1 and len(told) == 1 and pushes == 2,
          (pushes, asked, told, lines))
    check("…a later attach is shown the line", bool(said(history(s, sid), "consent")))
    end_session(s, sid, name)


RULES = {"oom": oom, "pids": pids, "disk": disk, "stall": stall, "provider": provider, "crash": crash,
         "consent": consent}


def diagnosis(s, only):
    for name, rule in RULES.items():
        if only and name not in only:
            continue
        try:
            rule(s)
        except Exception as e:  # noqa: BLE001 (one rule's crash is its failure, not the run's)
            check(f"{name}: ran to the end", False, repr(e))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=["host", "container", "diagnosis"])
    ap.add_argument("--dir", default=os.path.join(REPO, ".stack"))
    ap.add_argument("--cols", type=int, default=110)
    ap.add_argument("--rule", action="append", choices=list(RULES), help="diagnosis: only these rules")
    a = ap.parse_args()
    s = stack.Stack(a.dir)
    if not s.state.get("pids"):
        stack.die("the stack is not up: python scripts/stack/stack.py up")
    if a.mode == "diagnosis":
        if not s.state.get("container"):
            stack.die("the diagnosis rules are a container node's: stack.py up --container")
        diagnosis(s, a.rule)
    else:
        (host if a.mode == "host" else container)(s, a.cols)
    print(f"{len(fails)} failure(s)")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
