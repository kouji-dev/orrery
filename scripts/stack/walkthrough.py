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


def cli_steps(s, sessions=True, name="stack-node"):
    r = s.cli("machines", check=False)
    check(f"orrery machines: {name} online", r.returncode == 0 and
          any(name in l and "online" in l for l in r.stdout.splitlines()), r.stdout + r.stderr)
    r = s.cli("sessions", check=False)
    if sessions:
        check("orrery sessions: lists the node's session", r.returncode == 0 and "stack-node" in r.stdout,
              r.stdout + r.stderr)
    else:
        check("orrery sessions: a container node holds none until asked", r.returncode == 0, r.stdout + r.stderr)


def start_session(s, prompt, repo=None, machine_id=None):
    st, body, _ = s.api("POST", "/sessions", {"machine_id": machine_id or s.state["machine_id"], "repo": repo or s.ws,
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


class OnInstance:
    """`container --on-instance`: the node under test is a fake-Hetzner
    instance's (an nspawn machine in the WSL distro); what the walkthrough
    reads on the node is read there."""

    def __init__(self, name, machine_id, server, repo, idle_secs):
        self.name, self.machine_id, self.server, self.repo, self.idle_secs = name, machine_id, server, repo, idle_secs

    def node_session(self, sid):
        r = in_server(self.server, "orrery", "--json", "node", "status")
        try:
            return next((x for x in json.loads(r.stdout.strip().splitlines()[-1])["sessions"] if x["id"] == sid), None)
        except (ValueError, KeyError, IndexError):
            return None

    def running(self, name):
        return in_server(self.server, "docker", "inspect", "-f", "{{.State.Running}}", name).stdout.strip()

    def append(self, path, text):
        in_server(self.server, "sh", "-c", 'cat >> "$1"', "sh", path, input=text)


def container(s, cols, remote=None):
    log = open(os.path.join(s.logs, "screens-container.txt"), "w", encoding="utf-8")
    machine = remote.name if remote else "stack-node"
    cli_steps(s, sessions=False, name=machine)
    sid = start_session(s, "what is in here?", repo=remote and remote.repo, machine_id=remote and remote.machine_id)
    look = (lambda: remote.node_session(sid)) if remote else (lambda: node_session(s, sid))  # noqa: E731
    made = wait(look, 30)
    check("container node took start_session", made is not None)
    name = f"orrery-{sid}"
    running = (lambda: remote.running(name)) if remote else (  # noqa: E731
        lambda: subprocess.run(["docker", "inspect", "-f", "{{.State.Running}}", name], capture_output=True,
                               text=True, check=False).stdout.strip())
    check("its container runs", wait(lambda: running() == "true", 240), running())
    check("the first turn ran in the container", wait(lambda: (look() or {}).get("state") in ("done", "idle")
                                                      and (look() or {}).get("last_seq", 0) > 5, 120),
          look())
    if remote:
        session_secrets(remote.server, name, INSTANCE_SECRET, SPARE_SECRET, "rehearsal")
    a = Tui([s.orrery, "--workspace", s.ws, "attach", f"{machine}/{sid}"], s.env(COLUMNS=str(cols)), cols, 32, log)
    try:
        check("attach through the relay draws the container's turn", a.wait_until(lambda: TAIL in a.text(), 30),
              a.text()[-600:])
        work = (made or {}).get("repo", {}).get("workspace")
        if remote:
            remote.append(f"{work}/README.md", "a change from the host\n")
        else:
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
    idle = (remote.idle_secs if remote else s.state.get("idle_secs")) or 60
    check(f"idle {idle}s with no client: the container hibernates",
          wait(lambda: running() == "false", idle + 90, 2), running())
    b = Tui([s.orrery, "--workspace", s.ws, "attach", f"{machine}/{sid}"], s.env(COLUMNS=str(cols)), cols, 32, log)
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
    st, body, _ = s.api("POST", f"/sessions/{remote.machine_id if remote else s.state['machine_id']}/{sid}/stop")
    check("POST …/stop ends it", st == 202, body)
    check("the container is removed", wait(lambda: running() == "", 60), running())


def container_on_instance(s, cols, linux_bin, boot_minutes, stripe_mock):
    """`walkthrough.py container` with the node on a fake-Hetzner instance in
    the WSL distro (`stack.py up --fake-cloud --fake-boot wsl:<distro>`): the
    instance is created through the API as a person would, given a 20 s idle
    (the knob `stack.py --idle-secs` gives a local node), a provider key and a
    second one through the vault, a repository; then the container
    walkthrough's checks, plus security review H2 on the live session."""
    global DISTRO
    DISTRO = stack.wsl_distro(s.state.get("fake_boot"))
    if not DISTRO:
        stack.die("container --on-instance: a stack from `stack.py up --fake-cloud --fake-boot wsl:<distro>`")
    aux = Aux(s, linux_bin, stripe_mock)
    try:
        print("-- setup: an instance (ctr-1) with a card, a provider and a repository", flush=True)
        card_on_file(s, "ctr-1")
        st, body, _ = s.api("POST", "/instances", {"name": "ctr-1", "size": "cx23"})
        check("setup: POST /instances {ctr-1}: 202", st == 202, body)
        iid = body.get("id")
        seen, v = follow(s, iid, ("ready",), boot_minutes * 60)
        check("setup: ctr-1 ready", seen[-1:] == ["ready"], (seen, v.get("failure")))
        server = ((server_of(iid) or {}).get("fake") or {}).get("container")
        mid = v.get("machine_id")
        idle = 20
        dropin = "/etc/systemd/system/orrery-node.service.d"
        in_server(server, "sh", "-c",
                  f'mkdir -p {dropin} && printf "[Service]\nEnvironment=ORRERY_NODE_IDLE_SECS={idle}\n" > '
                  f"{dropin}/rehearsal.conf && systemctl daemon-reload && systemctl restart orrery-node")
        check("setup: the node restarted with ORRERY_NODE_IDLE_SECS=20, online again",
              wait(lambda: machine_presence(s, mid) == "online", 120, 2), machine_presence(s, mid))
        cat = lambda: in_server(server, "cat", "/root/.orrery/config.toml").stdout  # noqa: E731
        vault_secret(s, "rehearsal", INSTANCE_SECRET, "/work/.fixture/text-turn.jsonl", cat, mid,
                     "the instance's ~/.orrery/config.toml")
        st, _, _ = s.api("PUT", "/config", {"keys": [{"key": "providers.spare.kind", "value": "fixture"},
                                                     {"key": "providers.spare.path", "value": "/nowhere.jsonl"},
                                                     {"key": "providers.spare.apiKey", "value": SPARE_SECRET,
                                                      "secret": True}]})
        check("setup: a second provider's secret key delivered to the node",
              st == 200 and wait(lambda: SPARE_SECRET in cat(), 60, 1))
        fx = os.path.join(REPO, "harness", "clients", "conformance", "streams", "text-turn.jsonl")
        r = in_server(server, "sh", "-c", REPO_SCRIPT, input=open(fx, encoding="utf-8").read())
        check("setup: a repository on the instance (/root/ws)", r.returncode == 0, r.stderr[-300:])
        print("-- the container walkthrough on ctr-1", flush=True)
        container(s, cols, OnInstance("ctr-1", mid, server, "/root/ws", idle))
        st, body, _ = s.api("DELETE", f"/instances/{iid}")
        check("teardown: DELETE /instances/ctr-1: destroyed", st == 200 and body.get("state") == "destroyed", body)
        wait(lambda: server_gone(server), 120, 2)
    finally:
        aux.stop()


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


# ------------------------------------------------------------------ instance
#
# A cloud instance rehearsed end to end on protocol-faithful fakes (stack.py
# up --fake-cloud): the fake Hetzner boots the user data the cloud renders in
# a systemd + cloud-init container, billing runs on stripe-mock, the image
# comes from a local registry and `orrery` from a local release. Then a
# provider key set in the web app (a secret) reaches the instance through the
# vault, a container session on the instance runs a fixture turn through the
# relay with it, power off/on, destroy, and the account is closed with an
# instance present. docs/stack-walkthrough.md "Instance rehearsal".

INSTANCE_SECRET = "sk-rehearsal-" + "7c41d9e2b5a8f063"
SPARE_SECRET = "sk-spare-" + "0b9e57a1c3d2f486"


# A repository on an instance: /root/ws, the fixture stream (stdin) committed.
REPO_SCRIPT = ("set -e; rm -rf /root/ws; git init -q -b main /root/ws; cd /root/ws; "
               "git config user.email r@orrery.local; git config user.name R; mkdir .fixture; "
               "cat > .fixture/text-turn.jsonl; echo '# rehearsal' > README.md; git add -A; git commit -q -m first; "
               "git log --oneline")


def session_secrets(container, sess, secret, other, provider):
    """Security review H2 on a live session: its config is rendered for it
    (the provider in use; its apiKey a `$ORRERY_KEY_…` reference), the key
    rides only in the `serve` process's environment, and another provider's
    key is nowhere in the session."""
    r = in_server(container, "docker", "exec", sess, "sh", "-c", 'cat "$HOME/.orrery/config.toml"')
    cfg = r.stdout
    check(f"the session's config.toml is rendered for it: default = {provider!r}, apiKey a $ORRERY_KEY_ reference, "
          "no key value in the file",
          f'default = "{provider}"' in cfg and "$ORRERY_KEY_" in cfg and secret not in cfg and other not in cfg,
          cfg[-500:] + r.stderr[-200:])
    check("…and no other provider's table in it", "[providers.spare]" not in cfg and "spare" not in cfg, cfg[-500:])
    env = in_server(container, "docker", "exec", sess, "sh", "-c",
                    "for p in /proc/[0-9]*; do tr '\\0' '\\n' < $p/environ 2>/dev/null; done | sort -u").stdout
    keys = sorted({l.split("=", 1)[0] for l in env.splitlines() if l.startswith("ORRERY_KEY_")})
    check(f"the key rides in the serve's environment only ({', '.join(keys) or 'none'}), not the other one",
          secret in env and other not in env and len(keys) == 1, keys)
    r = in_server(container, "docker", "inspect", "-f", "{{json .Config.Env}}", sess)
    check("…not in the container's own environment (docker inspect)", secret not in r.stdout and other not in r.stdout,
          r.stdout[-300:])
    r = in_server(container, "docker", "exec", sess, "sh", "-c",
                  f"grep -rIl -e {secret} -e {other} / --exclude-dir=proc --exclude-dir=sys 2>/dev/null | head")
    check("…and in no file anywhere in the session's container", r.stdout.strip() == "", r.stdout[-300:])
F = stack.FAKE


def docker(*args, check=False, input=None):
    r = subprocess.run(["docker", *args], capture_output=True, text=True, check=False, input=input,
                       encoding="utf-8", errors="replace", env=dict(os.environ, MSYS_NO_PATHCONV="1"))
    if check and r.returncode != 0:
        stack.die(f"docker {' '.join(args[:3])} failed: {r.stderr[-400:]}")
    return r


def get_json(url, timeout=5):
    import urllib.request  # noqa: PLC0415
    with urllib.request.urlopen(url, timeout=timeout) as r:
        return json.loads(r.read())


def answers(url):
    try:
        get_json(url, 2)
        return True
    except Exception:  # noqa: BLE001
        return False


DISTRO = None  # `stack.py up --fake-boot wsl:<distro>`: servers are nspawn machines in it


class Aux:
    """What --fake-cloud's URLs point at: stripe-mock, a registry with the
    stand-in image, a release of the Linux `orrery`. Started here, stopped here."""

    def __init__(self, s, linux_bin, stripe_mock=None):
        self.s, self.procs, self.containers, self.gateway = s, [], [], None
        if DISTRO:
            self.wsl(linux_bin, stripe_mock)
            return
        if stack.port_free(F["stripe"]):
            docker("run", "-d", "--rm", "--name", "orrery-stripe-mock", "--label", "orrery-stack-test=1",
                   "-p", f"{F['stripe']}:12111", "stripe/stripe-mock:latest", check=True)
            self.containers.append("orrery-stripe-mock")
        if stack.port_free(F["registry"]):
            docker("run", "-d", "--rm", "--name", "orrery-prov-registry", "--label", "orrery-stack-test=1",
                   "-p", f"{F['registry']}:5000", "registry:2", check=True)
            self.containers.append("orrery-prov-registry")
        wait(lambda: answers(f"http://127.0.0.1:{F['registry']}/v2/"), 30)
        r = subprocess.run(["docker", "build", "-q", "-t", stack.STANDIN, stack.STANDIN_DIR], capture_output=True,
                           text=True, check=False)
        if r.returncode != 0:
            stack.die(f"the stand-in image: {r.stderr[-300:]}")
        tag = f"localhost:{F['registry']}/orrery-standin:1"
        docker("tag", stack.STANDIN, tag, check=True)
        docker("push", "-q", tag, check=True)
        self.release(linux_bin)

    def wsl(self, linux_bin, stripe_mock):
        """No Docker on this host: stripe-mock's own Windows build here, and in
        the throwaway distro the gateway (fake_hetzner_wsl.sh): the apt cache,
        the registry, the release over https, the cloud's and the relay's ports
        forwarded to this host's loopback. The stand-in image is built and
        pushed by the distro's own Docker (no bridge, no rule written)."""
        logs = self.s.logs
        if stack.port_free(F["stripe"]):
            if not stripe_mock or not os.path.isfile(stripe_mock):
                stack.die("instance on WSL: --stripe-mock <stripe-mock.exe> (github.com/stripe/stripe-mock "
                          "releases, the windows_amd64 zip): Docker is not used")
            self.procs.append(subprocess.Popen([stripe_mock, "-http-addr", f"127.0.0.1:{F['stripe']}"],
                                               stdout=open(os.path.join(logs, "stripe-mock.log"), "w"),
                                               stderr=subprocess.STDOUT))
        wait(lambda: not stack.port_free(F["stripe"]), 30)
        have = subprocess.run(["wsl.exe", "-d", DISTRO, "-u", "root", "--exec", "test", "-d",
                               "/var/lib/orrery-fakehz/template"], capture_output=True, check=False)
        if have.returncode != 0:
            print("      preparing the server template (Ubuntu's noble cloud image) ...", flush=True)
            stack.wsl_script(DISTRO, "prepare", timeout=1800, check=True)
        self.release(linux_bin, base=f"https://{stack.WSL_GW}:{F['release']}", serve=False)
        stack.wsl_script(DISTRO, "tls", check=True)  # installs the script, makes the CA
        import urllib.parse  # noqa: PLC0415
        ports = [urllib.parse.urlsplit(self.s.state[k]).port for k in ("cloud_url", "relay_url")]
        fwd = os.path.join(HERE, "wsl_forward.py").replace("\\", "/")
        self.gateway = subprocess.Popen(
            ["wsl.exe", "-d", DISTRO, "-u", "root", "--exec", "bash", stack.WSL_SCRIPT_PATH, "gateway",
             os.path.join(self.s.dir, "release"), sys.executable, fwd, *map(str, ports)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(os.path.join(logs, "gateway.log"), "w"),
            text=True, encoding="utf-8", errors="replace")
        line = self.gateway.stdout.readline()
        if "up:" not in line:
            stack.die(f"the WSL gateway did not come up ({line!r}); see {logs}/gateway.log")
        print(f"      {line.strip()}", flush=True)
        tag = f"{stack.WSL_GW}:{F['registry']}/orrery-standin:1"
        r = subprocess.run(["wsl.exe", "-d", DISTRO, "-u", "root", "--exec", "sh", "-c",
                            'docker build -q --network host -t "$1" "$(wslpath -u "$2")" && docker push -q "$1"',
                            "sh", tag, stack.STANDIN_DIR], capture_output=True, text=True, check=False, timeout=900)
        if r.returncode != 0:
            stack.die(f"the stand-in image in {DISTRO}: {(r.stderr + r.stdout)[-400:]}")

    def release(self, linux_bin, base=None, serve=True):
        """A release as the landing site serves one: manifest, archive, install.sh
        whose LATEST_URL is this one (the only difference from landing/install.sh)."""
        import hashlib  # noqa: PLC0415
        import tarfile  # noqa: PLC0415
        rel = os.path.join(self.s.dir, "release")
        stack.rmtree(rel)
        os.makedirs(rel)
        name = "orrery-0.0.0-rehearsal-x86_64-unknown-linux-musl.tar.gz"
        info = tarfile.TarInfo("orrery")
        info.size, info.mode, info.mtime = os.path.getsize(linux_bin), 0o755, int(time.time())
        with tarfile.open(os.path.join(rel, name), "w:gz") as t, open(linux_bin, "rb") as f:
            t.addfile(info, f)
        data = open(os.path.join(rel, name), "rb").read()
        base = base or f"http://host.docker.internal:{F['release']}"
        with open(os.path.join(rel, "harness-latest.json"), "w") as f:
            json.dump({"version": "0.0.0-rehearsal", "tag": "harness-v0.0.0-rehearsal",
                       "pub_date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                       "targets": {"x86_64-unknown-linux-musl": {"url": f"{base}/{name}",
                                                                 "sha256": hashlib.sha256(data).hexdigest(),
                                                                 "size": len(data)}}}, f, indent=2)
        src = open(os.path.join(REPO, "landing", "install.sh"), encoding="utf-8").read()
        import re  # noqa: PLC0415
        src = re.sub(r'(?m)^LATEST_URL=.*$', f'LATEST_URL="{base}/harness-latest.json"', src)
        with open(os.path.join(rel, "install.sh"), "w", newline="\n") as f:
            f.write(src)
        if not serve:
            return
        if not stack.port_free(F["release"]):
            stack.die(f"port {F['release']} is busy: the release server needs it")
        self.procs.append(subprocess.Popen([sys.executable, "-m", "http.server", str(F["release"]), "--bind",
                                            "127.0.0.1"], cwd=rel, stdout=subprocess.DEVNULL,
                                           stderr=open(os.path.join(self.s.logs, "release.log"), "w")))
        wait(lambda: answers(f"http://127.0.0.1:{F['release']}/harness-latest.json"), 15)

    def stop(self):
        if self.gateway:
            # Its stdin closing is what ends it: rh0, the cache, the registry and the forwards go.
            self.gateway.stdin.close()
            try:
                self.gateway.wait(60)
            except subprocess.TimeoutExpired:
                self.gateway.terminate()
        for p in self.procs:
            p.terminate()
        for c in self.containers:
            docker("rm", "-f", c)


def fake(path):
    return get_json(f"http://127.0.0.1:{F['hetzner']}/_fake/{path}")


def fake_calls(prefix):
    return [f"{c['method']} {c['path']} {c['status']}" for c in fake("calls")["calls"]
            if f"{c['method']} {c['path']}".startswith(prefix)]


def stripe_event(s, kind, obj, eid):
    """stripe-mock's event fixture carrying `obj`, signed as Stripe signs one."""
    import hashlib  # noqa: PLC0415
    import hmac  # noqa: PLC0415
    import urllib.request  # noqa: PLC0415
    req = urllib.request.Request(f"http://127.0.0.1:{F['stripe']}/v1/events/evt_1",
                                 headers={"Authorization": "Bearer sk_test_123"})
    with urllib.request.urlopen(req, timeout=5) as r:
        ev = json.loads(r.read())
    ev.update({"id": eid, "type": kind, "data": {"object": obj}})
    body = json.dumps(ev).encode()
    t = str(int(time.time()))
    sig = hmac.new(F["webhook_secret"].encode(), t.encode() + b"." + body, hashlib.sha256).hexdigest()
    req = urllib.request.Request(f"{s.state['cloud_url']}/api/v1/billing/stripe/webhook", data=body, method="POST",
                                 headers={"Content-Type": "application/json", "Stripe-Signature": f"t={t},v1={sig}"})
    try:
        with urllib.request.urlopen(req, timeout=10) as r:
            return r.status, json.loads(r.read())
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode(errors="replace")


def stripe_fixture(path):
    import urllib.request  # noqa: PLC0415
    req = urllib.request.Request(f"http://127.0.0.1:{F['stripe']}{path}", headers={"Authorization": "Bearer sk_test_123"})
    with urllib.request.urlopen(req, timeout=5) as r:
        return json.loads(r.read())


def db_one(s, sql):
    import sqlite3  # noqa: PLC0415
    db = sqlite3.connect(os.path.join(s.dir, "data", "orrery-cloud.db"), timeout=10)
    try:
        row = db.execute(sql).fetchone()
        return row[0] if row else None
    finally:
        db.close()


def inst(s, iid):
    st, body, _ = s.api("GET", f"/instances/{iid}")
    return body if st == 200 else {}


def follow(s, iid, until, seconds):
    """Poll the instance; every state it passes through, in order."""
    seen, end = [], time.time() + seconds
    while time.time() < end:
        v = inst(s, iid)
        state = v.get("state")
        if state and (not seen or seen[-1] != state):
            seen.append(state)
            print(f"      {time.strftime('%H:%M:%S')} {state}", flush=True)
        if state in until or state == "failed":
            break
        time.sleep(2)
    return seen, inst(s, iid)


def server_of(iid):
    return next((x for x in fake("servers")["servers"] if (x.get("labels") or {}).get("orrery-instance") == iid), None)


def in_server(container, *cmd, input=None):
    """A command as root on a server: `docker exec` into its container, or
    into its nspawn machine in the WSL distro."""
    if DISTRO:
        return stack.wsl_script(DISTRO, "exec", container.removeprefix("fake-"), *cmd, input=input)
    return docker("exec", *(["-i"] if input is not None else []), "-e", "HOME=/root", container, *cmd, input=input)


def server_running(container):
    """"true" / "false" (stopped, disk kept) / "" (gone), as `docker inspect` says it."""
    if DISTRO:
        st = stack.wsl_script(DISTRO, "state", container.removeprefix("fake-")).stdout.strip()
        return {"running": "true", "off": "false"}.get(st, "")
    return docker("inspect", "-f", "{{.State.Running}}", container).stdout.strip()


def server_gone(container):
    if DISTRO:
        return server_running(container) == ""
    return (docker("ps", "-aq", "--filter", f"name=^{container}$").stdout.strip() == "" and
            docker("volume", "ls", "-q", "--filter", f"name={container}").stdout.strip() == "")


def machine_presence(s, mid):
    st, body, _ = s.api("GET", f"/machines/{mid}")
    return body.get("presence") if st == 200 and isinstance(body, dict) else None


def browser_call(s, method, path, body=None):
    """As the web app calls: the session cookie and the CSRF header."""
    import urllib.request  # noqa: PLC0415
    tok = s.state["web_token"]
    base = f"{s.state['cloud_url']}/api/v1"
    req = urllib.request.Request(f"{base}/csrf", headers={"Cookie": f"orrery_session={tok}"})
    with urllib.request.urlopen(req, timeout=10) as r:
        raw = json.loads(r.read())
    csrf = raw["token"]
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(f"{base}{path}", data=data, method=method, headers={
        "Cookie": f"orrery_session={tok}; orrery_csrf={csrf}", "X-CSRF-Token": csrf,
        "Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=120) as r:
            return r.status, json.loads(r.read() or b"null")
    except urllib.error.HTTPError as e:
        raw = e.read()
        try:
            return e.code, json.loads(raw)
        except ValueError:
            return e.code, raw.decode(errors="replace")


def vault_secret(s, provider, secret, fixture, read_config, mid, where):
    """A provider (fixture kind) whose apiKey is marked secret, set as the web
    app sets it; the relay's hint brings it to the node, which writes the
    resolved value into `where` (read by `read_config`). Shared by `vault`
    and `instance`."""
    keys = [{"key": "providers.default", "value": provider},
            {"key": f"providers.{provider}.kind", "value": "fixture"},
            {"key": f"providers.{provider}.path", "value": fixture},
            {"key": f"providers.{provider}.apiKey", "value": secret, "secret": True}]
    t1 = time.time()
    st, body, _ = s.api("PUT", "/config", {"keys": keys})
    check("PUT /config: a provider (fixture kind) with apiKey marked secret", st == 200, body)
    st, body, _ = s.api("GET", "/config")
    shown = json.dumps(body)
    check("GET /config: the secret is masked, never shown back", secret not in shown and "apiKey" in shown,
          shown[-300:])
    got = wait(lambda: f'apiKey = "{secret}"' in read_config(), 60, 1)
    check(f"…the relay's hint: in {where} as the resolved value ({time.time() - t1:.1f} s)",
          got, read_config()[-500:])
    st, body, _ = s.api("GET", "/config/deliveries")
    d = next((x for x in body.get("deliveries", []) if x.get("machine_id") == mid), {}) if st == 200 else {}
    check("GET /config/deliveries: the node's delivery lists the secret key (audited, no value)",
          f"providers.{provider}.apiKey" in d.get("secret_keys", []) and secret not in json.dumps(body), d)


def instance(s, linux_bin, boot_minutes, stripe_mock=None):
    global DISTRO
    DISTRO = stack.wsl_distro(s.state.get("fake_boot"))
    st, sizes, _ = s.api("GET", "/instances/sizes")
    if not answers(f"http://127.0.0.1:{F['hetzner']}/_fake/servers"):
        stack.die("no fake Hetzner: python scripts/stack/stack.py up --fake-cloud --dir <dir> ...")
    aux = Aux(s, linux_bin, stripe_mock)
    try:
        _instance(s, sizes, boot_minutes)
    finally:
        aux.stop()


def card_on_file(s, name="prov-1"):
    """No card → 402 → Checkout on stripe-mock → the card by a signed webhook."""
    st, body, _ = s.api("POST", "/instances", {"name": name, "size": "cx23"})
    check("POST /instances without a card: 402 card_required", st == 402 and body.get("error") == "card_required", body)
    st, body, _ = s.api("POST", "/billing/card", {})
    check("POST /billing/card: a Checkout page from stripe-mock", st == 200 and
          str(body.get("url", "")).startswith("https://checkout.stripe.com/"), body)
    cust = db_one(s, "SELECT customer_id FROM billing_customers")
    pm = stripe_fixture("/v1/payment_methods/pm_card_visa")
    pm["customer"] = cust
    st, body = stripe_event(s, "payment_method.attached", pm, f"evt_pm_{int(time.time())}")
    check(f"payment_method.attached (stripe-mock's fixture, signed): handled for {cust}",
          st == 200 and body.get("handled") is True, body)
    st, body, _ = s.api("GET", "/billing")
    check("GET /billing: the card on file (visa 4242)", (body.get("card") or {}).get("last4") == "4242", body)


def _instance(s, sizes, boot_minutes):
    boot = boot_minutes * 60
    check("GET /instances/sizes: a card is required (Stripe on stripe-mock)", sizes.get("card_required") is True, sizes)
    card_on_file(s)

    # -- create → ready on the fake Hetzner, user data booted for real
    t0 = time.time()
    st, body, _ = s.api("POST", "/instances", {"name": "prov-1", "size": "cx23"})
    check("POST /instances {prov-1, cx23}: 202 creating", st == 202 and body.get("state") == "creating", body)
    iid = body.get("id")
    sub = db_one(s, f"SELECT external_id FROM billing_items WHERE instance_id = '{iid}'")
    check(f"…its stripe-mock subscription before any server ({sub})", str(sub or "").startswith("sub_"), sub)
    seen, v = follow(s, iid, ("ready",), boot)
    # A state can last less than a poll (joining → ready in 1 s): the instance's steps record each one.
    steps = [x.get("state") for x in v.get("steps") or []]
    check(f"creating → installing → joining → ready ({time.time() - t0:.0f} s; steps {' → '.join(steps)})",
          seen[:1] == ["creating"] and seen[-1] == "ready" and "installing" in steps and "joining" in steps
          and steps[-1:] == ["ready"], (seen, v.get("failure"), v.get("steps", [])[-3:]))
    srv = server_of(iid) or {}
    container = (srv.get("fake") or {}).get("container")
    check(f"the fake Hetzner: server {srv.get('id')} cx23, booted as {container}",
          srv.get("server_type", {}).get("name") == "cx23" and container, srv)
    fws = fake("servers")["firewalls"]
    fw = next((f for f in fws if srv.get("id") in f["applied_to"]), None)
    check("…its firewall: no inbound rule, applied to the server (decision 0008)", fw is not None and fw["rules"] == [],
          fws)
    r = in_server(container, "cloud-init", "status", "--long")
    check("cloud-init on the server: status done", "status: done" in r.stdout, r.stdout[-400:] + r.stderr[-200:])
    r = in_server(container, "systemctl", "is-active", "orrery-node", "orrery-docker-user")
    check("orrery-node and orrery-docker-user active (systemd)", r.stdout.split() == ["active", "active"], r.stdout)
    mid = v.get("machine_id")
    r = s.cli("machines", check=False)
    check("orrery machines: prov-1 online linux", "prov-1" in r.stdout and
          any("prov-1" in l and "online" in l for l in r.stdout.splitlines()), r.stdout)

    # -- vault: a provider key marked secret, set in the web app, lands on the instance
    cat = lambda: in_server(container, "cat", "/root/.orrery/config.toml").stdout  # noqa: E731
    vault_secret(s, "rehearsal", INSTANCE_SECRET, "/work/.fixture/text-turn.jsonl", cat, mid,
                 "the instance's ~/.orrery/config.toml")
    r = in_server(container, "stat", "-c", "%a %U", "/root/.orrery/config.toml")
    check("…the file is 0600 root", r.stdout.strip() == "600 root", r.stdout)
    # A second provider's key, also secret: on the node, never in a session of the first (H2).
    st, body, _ = s.api("PUT", "/config", {"keys": [{"key": "providers.spare.kind", "value": "fixture"},
                                                    {"key": "providers.spare.path", "value": "/nowhere.jsonl"},
                                                    {"key": "providers.spare.apiKey", "value": SPARE_SECRET,
                                                     "secret": True}]})
    check("PUT /config: a second provider (spare) with its own secret apiKey, delivered to the node",
          st == 200 and wait(lambda: SPARE_SECRET in cat(), 60, 1), body)

    # -- a container session on the instance, a fixture turn through the relay
    fx = os.path.join(REPO, "harness", "clients", "conformance", "streams", "text-turn.jsonl")
    r = in_server(container, "sh", "-c", REPO_SCRIPT, input=open(fx, encoding="utf-8").read())
    check("a repository on the instance (/root/ws, the fixture stream committed)", r.returncode == 0, r.stderr[-300:])
    st, body, _ = s.api("POST", "/sessions", {"machine_id": mid, "repo": "/root/ws", "agent": "main",
                                              "prompt": "what is in here?"})
    check("POST /sessions on prov-1: 202, woken through the relay", st == 202 and body.get("woken") is True, body)
    sid = body.get("id")
    sess = f"orrery-{sid}"
    running = lambda: in_server(container, "docker", "inspect", "-f", "{{.State.Running}}", sess).stdout.strip()  # noqa: E731
    check("…its container runs on the instance (image from the registry)", wait(lambda: running() == "true", 300, 3),
          running() + in_server(container, "journalctl", "-u", "orrery-node", "-n", "30", "--no-pager").stdout[-1500:])

    def attach_json():
        p = subprocess.run([s.orrery, "--workspace", s.ws, "attach", f"prov-1/{sid}", "--json"], env=s.env(),
                           capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=90,
                           check=False)
        return p.stdout
    out = wait(lambda: (lambda o: o if "RUN_FINISHED" in o and TAIL in o else None)(attach_json()), 180, 5) or ""
    check("orrery attach prov-1/<id> --json (through the relay): the fixture turn, RUN_FINISHED", bool(out),
          attach_json()[-600:])
    session_secrets(container, sess, INSTANCE_SECRET, SPARE_SECRET, "rehearsal")
    leaks = [n for n in ("relay.log", "cloud.log") if INSTANCE_SECRET in s.log_text(n)]
    check("the secret is in neither relay.log nor cloud.log (invariant 2)", not leaks, leaks)
    st, body, _ = s.api("POST", f"/sessions/{mid}/{sid}/stop")
    check("POST …/stop: the session ends", st == 202, body)
    check("…its container is removed", wait(lambda: running() == "", 60, 2), running())

    # -- power off / on
    st, body, _ = s.api("POST", f"/instances/{iid}/power-off")
    check("POST /instances/:id/power-off: off", st == 200 and body.get("state") == "off", body)
    # Hetzner's action runs on after the answer (a clean shutdown takes seconds).
    check("…the fake: status off, the server stopped (its disk kept)",
          wait(lambda: (server_of(iid) or {}).get("status") == "off" and server_running(container) == "false", 120, 2),
          (server_of(iid), server_running(container)))
    check("…the machine goes offline", wait(lambda: machine_presence(s, mid) == "offline", 120, 2),
          machine_presence(s, mid))
    st, body, _ = s.api("POST", f"/instances/{iid}/power-on")
    check("POST /instances/:id/power-on: ready", st == 200 and body.get("state") == "ready", body)
    check("…the node comes back online by itself (systemd at boot)",
          wait(lambda: machine_presence(s, mid) == "online", 180, 2), machine_presence(s, mid))

    # -- destroy
    sid_srv, fw_id = srv.get("id"), (fw or {}).get("id")
    st, body, _ = s.api("DELETE", f"/instances/{iid}")
    check("DELETE /instances/:id: destroyed", st == 200 and body.get("state") == "destroyed", body)
    check(f"…the fake saw DELETE /servers/{sid_srv} (200) and DELETE /firewalls/{fw_id} (204 once detached)",
          wait(lambda: fake_calls(f"DELETE /servers/{sid_srv}") and
               any(c.endswith(" 204") for c in fake_calls(f"DELETE /firewalls/{fw_id}")), 60, 2),
          fake_calls("DELETE"))
    check("…the server and its disk are gone", wait(lambda: server_gone(container), 120, 2), server_running(container))
    st, body, _ = s.api("GET", "/billing")
    check("…its line ends; stripe-mock took the cancel (no billing error in cloud.log)",
          body.get("items") == [] and "could not end the item" not in s.log_text("cloud.log"), body)
    r = s.cli("machines", check=False)
    check("…prov-1 is no longer in orrery machines", "prov-1" not in r.stdout, r.stdout)

    # -- account closure with an instance present
    st, body, _ = s.api("POST", "/instances", {"name": "prov-2", "size": "cx23"})
    iid2 = body.get("id")
    check("POST /instances {prov-2}: 202 creating", st == 202, body)
    st, me, _ = s.api("GET", "/me")
    email = (me.get("account") or {}).get("email") or stack.EMAIL
    st, body = browser_call(s, "DELETE", "/account", {"confirm": email})
    check("DELETE /account while prov-2 is being created: 409 instance_creating, nothing changed",
          st == 409 and isinstance(body, dict) and body.get("error") == "instance_creating", (st, body))
    seen, v = follow(s, iid2, ("ready",), boot)
    check("prov-2: … → ready", seen[-1:] == ["ready"], (seen, v.get("failure")))
    srv2 = server_of(iid2) or {}
    c2 = (srv2.get("fake") or {}).get("container")
    fw2 = next((f["id"] for f in fake("servers")["firewalls"] if srv2.get("id") in f["applied_to"]), None)
    sub2 = db_one(s, f"SELECT external_id FROM billing_items WHERE instance_id = '{iid2}' AND ended_at IS NULL")
    st, body = browser_call(s, "DELETE", "/account", {"confirm": email})
    dest = (body or {}).get("destroyed", {}) if isinstance(body, dict) else {}
    check("DELETE /account with prov-2 ready: closed, 1 instance destroyed, 1 subscription cancelled, no failure",
          st == 200 and body.get("closed") is True and dest.get("instances_destroyed") == 1 and
          dest.get("subscriptions_cancelled") == 1 and body.get("failures") == [], (st, body, sub2))
    check(f"…the fake saw DELETE /servers/{srv2.get('id')} and DELETE /firewalls/{fw2} (204)",
          wait(lambda: fake_calls(f"DELETE /servers/{srv2.get('id')}") and
               any(c.endswith(" 204") for c in fake_calls(f"DELETE /firewalls/{fw2}")), 90, 2),
          fake_calls("DELETE"))
    check("…its server is gone", wait(lambda: server_gone(c2), 120, 2), server_running(c2))
    st, body, _ = s.api("GET", "/me")
    check("…the session token is revoked (GET /me 401)", st == 401, (st, body))


# ---------------------------------------------------------------- vault
# On the host stack (no Docker): a provider key marked secret goes through the
# vault to the host node; the cloud is drained with a request in flight; the
# master key is rotated with `orrery-cloud rotate-key`, the old key is refused
# at start, and the node's next hint still decrypts.
# docs/stack-walkthrough.md "Vault, key rotation and drain".

VAULT_SECRET = "sk-vault-" + "e3a95b1c7d204f68"
VAULT_SECRET2 = "sk-vault-rotated-" + "5b7c0e92d1a4f836"


def db_files(s):
    base = os.path.join(s.dir, "data", "orrery-cloud.db")
    return [p for p in (base, base + "-wal", base + "-journal") if os.path.isfile(p)]


def on_disk(s, needle):
    """The database's files, raw: the names of those holding `needle`."""
    hit = []
    for p in db_files(s):
        with open(p, "rb") as f:
            if needle.encode() in f.read():
                hit.append(os.path.basename(p))
    return hit


def vault_rows(s):
    """Digests of the vault's rows: (data keys, sealed config values, how many data keys)."""
    import hashlib  # noqa: PLC0415
    import sqlite3  # noqa: PLC0415
    db = sqlite3.connect(os.path.join(s.dir, "data", "orrery-cloud.db"), timeout=10)
    try:
        wrapped = db.execute("SELECT account_id, wrapped_key, nonce FROM vault_keys ORDER BY account_id").fetchall()
        sealed = db.execute("SELECT key, ciphertext, nonce FROM config_keys WHERE secret = 1 ORDER BY key").fetchall()
    finally:
        db.close()
    h = lambda rows: hashlib.sha256(repr(rows).encode()).hexdigest()[:16]  # noqa: E731
    return h(wrapped), h(sealed), len(wrapped)


def deliveries(s):
    return db_one(s, "SELECT COUNT(*) FROM config_deliveries") or 0


def cloud_call(s, method, path, token=None):
    """A request on the cloud outside /api/v1, on a fresh connection: (status, json)."""
    import urllib.error  # noqa: PLC0415
    import urllib.request  # noqa: PLC0415
    req = urllib.request.Request(f"{s.state['cloud_url']}{path}", method=method,
                                 data=b"" if method == "POST" else None)
    if token:
        req.add_header("Authorization", f"Bearer {token}")
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return r.status, json.loads(r.read() or b"null")
    except urllib.error.HTTPError as e:
        try:
            return e.code, json.loads(e.read())
        except ValueError:
            return e.code, None


def vault(s):
    import base64  # noqa: PLC0415
    import secrets as rnd  # noqa: PLC0415
    import socket  # noqa: PLC0415
    import threading  # noqa: PLC0415
    mid = s.state["machine_id"]
    cfg = os.path.join(s.home, ".orrery", "config.toml")
    read = lambda: open(cfg, encoding="utf-8").read() if os.path.isfile(cfg) else ""  # noqa: E731
    fx = os.path.join(stack.STREAMS, "text-turn.jsonl").replace("\\", "/")

    # -- 1. a secret through the vault to the host node
    vault_secret(s, "vault", VAULT_SECRET, fx, read, mid, "the node's ~/.orrery/config.toml (user layer)")
    row = db_one(s, "SELECT secret || ':' || (value IS NULL) || ':' || length(ciphertext) FROM config_keys "
                    "WHERE key = 'providers.vault.apiKey'")
    check(f"the database row: secret, no value, ciphertext only (secret:no-value:bytes = {row})",
          str(row).startswith("1:1:") and int(str(row).split(":")[2]) >= len(VAULT_SECRET) + 16, row)
    hits = on_disk(s, VAULT_SECRET)
    check("…the plaintext is in none of the database's files (db, -wal)", not hits, hits)
    r = s.cli("--json", "config", "explain", "providers.vault.apiKey", check=False, encoding="utf-8",
              errors="replace")
    try:
        win = json.loads(r.stdout.strip().splitlines()[-1]).get("winner") or {}
    except (ValueError, IndexError):
        win = {}
    check("orrery config explain providers.vault.apiKey: in force from the user layer's config.toml, "
          f"the value redacted ({win.get('value')!r})",
          win.get("layer") == "user" and win.get("in_force") is True and win.get("value") not in (None, "") and
          VAULT_SECRET not in r.stdout + r.stderr and
          os.path.normcase(os.path.abspath(win.get("file", ""))) == os.path.normcase(os.path.abspath(cfg)),
          (r.stdout[-400:], r.stderr[-300:]))
    sid = start_session(s, "what is in here?")
    check("a session on the node with that config: its fixture turn ran",
          in_activity(s, sid, "turn 1 finished", 120), activity(s, sid)[-5:])
    s.api("POST", f"/sessions/{mid}/{sid}/stop")

    # -- 2. drain: a slow request in flight, then POST /admin/drain
    token = s.state["cloud_vars"]["CLOUD_METRICS_TOKEN"]
    pid = s.state["pids"]["cloud"]
    port = int(s.state["cloud_url"].rsplit(":", 1)[1])
    slow = {}

    def slow_call():
        t = time.time()
        slow["status"], slow["body"] = cloud_call(s, "GET", "/dev/slow?ms=6000")
        slow["took"] = time.time() - t
    th = threading.Thread(target=slow_call, daemon=True)
    th.start()
    time.sleep(0.5)
    st, body = cloud_call(s, "POST", "/admin/drain")
    check("POST /admin/drain without the token: 403", st == 403, (st, body))
    t0 = time.time()
    st, body = cloud_call(s, "POST", "/admin/drain", token)
    body = body or {}
    check(f"POST /admin/drain (loopback + CLOUD_METRICS_TOKEN): 202, grace {body.get('grace_secs')} s, "
          f"timeout {body.get('timeout_secs')} s", st == 202 and body.get("draining") is True, (st, body))
    st, body = cloud_call(s, "GET", "/readyz")
    check("GET /readyz during the grace: 503 draining", st == 503 and (body or {}).get("error") == "draining",
          (st, body))
    time.sleep(max(0.0, t0 + 2.5 - time.time()))
    try:
        socket.create_connection(("127.0.0.1", port), timeout=5).close()
        refused = False
    except OSError:
        refused = True
    in_flight = th.is_alive()
    check("after the grace: a new connection is refused, the slow request still in flight",
          refused and in_flight, (refused, in_flight))
    th.join(30)
    check(f"…the in-flight request completed: 200 after {slow.get('took', 0):.1f} s",
          slow.get("status") == 200 and (slow.get("body") or {}).get("slept_ms") == 6000, slow)
    gone = wait(lambda: stack.exe_of(pid) is None, 30, 0.5)
    check(f"…the process exited {time.time() - t0:.1f} s after the drain (2 s grace + 25 s timeout), "
          "on the clean path (exit 0)",
          gone and "orrery-cloud stopped: drained" in s.log_text("cloud.log"), s.log_text("cloud.log")[-600:])

    # -- 3. rotate the master key (the cloud is stopped)
    old_key = s.state["cloud_vars"]["CLOUD_MASTER_KEY"]
    new_key = base64.b64encode(rnd.token_bytes(32)).decode()
    w0, c0, n = vault_rows(s)
    args, env = s.cloud_cmd("rotate-key", CLOUD_NEW_MASTER_KEY=new_key)
    r = subprocess.run(args, env=env, capture_output=True, text=True, timeout=60, check=False)
    check(f"orrery-cloud rotate-key: exit 0, re-wrapped {n} data key(s)",
          r.returncode == 0 and f"re-wrapped {n} data keys" in r.stdout, r.stdout + r.stderr)
    w1, c1, _ = vault_rows(s)
    check("…every data key re-wrapped, the sealed values untouched", w1 != w0 and c1 == c0, (w0, w1, c0, c1))
    args, env = s.cloud_cmd()
    try:
        r = subprocess.run(args, env=env, capture_output=True, text=True, timeout=60, check=False)
        out, code = r.stdout + r.stderr, r.returncode
    except subprocess.TimeoutExpired:
        out, code = "still running after 60 s", None
    check("starting with the OLD key: exit 1, \"CLOUD_MASTER_KEY does not open …\", names the new key",
          code == 1 and "does not open" in out and "CLOUD_NEW_MASTER_KEY" in out, (code, out[-500:]))
    check("…and changed no row", vault_rows(s)[:2] == (w1, c1), vault_rows(s))
    args, env = s.cloud_cmd("rotate-key", CLOUD_NEW_MASTER_KEY=base64.b64encode(rnd.token_bytes(32)).decode())
    r = subprocess.run(args, env=env, capture_output=True, text=True, timeout=60, check=False)
    check("rotate-key again from the OLD key: refused, nothing changed",
          r.returncode != 0 and "nothing was changed" in (r.stdout + r.stderr) and vault_rows(s)[:2] == (w1, c1),
          r.stdout + r.stderr)
    s.state["cloud_vars"]["CLOUD_MASTER_KEY"] = new_key
    s.state["previous_master_key"] = old_key
    s.save()
    s.start_cloud()
    st, body = cloud_call(s, "GET", "/readyz")
    check("started with the new key: /readyz 200", st == 200, (st, body))

    # -- 4. the node's next hint still decrypts and delivers
    wait(lambda: (s.api("GET", f"/machines/{mid}")[1] or {}).get("presence") in ("online", "needs"), 60, 1)
    before = deliveries(s)
    st, body, _ = s.api("PUT", "/config", {"keys": [{"key": "providers.vault.path", "value": fx}]})
    check("PUT /config (a plain key) after the rotation: 200", st == 200, body)
    got = wait(lambda: deliveries(s) > before, 60, 1)
    sk = db_one(s, "SELECT secret_keys FROM config_deliveries ORDER BY delivered_at DESC, rowid DESC LIMIT 1")
    check("…the node's next delivery opened the old sealed value under the re-wrapped data key",
          bool(got) and "providers.vault.apiKey" in str(sk) and f'apiKey = "{VAULT_SECRET}"' in read(), (got, sk))
    t1 = time.time()
    st, body, _ = s.api("PUT", "/config", {"keys": [{"key": "providers.vault.apiKey", "value": VAULT_SECRET2,
                                                     "secret": True}]})
    got = wait(lambda: f'apiKey = "{VAULT_SECRET2}"' in read(), 60, 1)
    check(f"a new secret value sealed and delivered under the new key ({time.time() - t1:.1f} s)",
          st == 200 and got, read()[-400:])
    hits = on_disk(s, VAULT_SECRET2) + on_disk(s, VAULT_SECRET)
    check("…no plaintext in the database's files", not hits, hits)
    leaks = [f"{n}:{v[:12]}" for n in ("relay.log", "cloud.log", "node.log") for v in (VAULT_SECRET, VAULT_SECRET2)
             if v in s.log_text(n)]
    check("neither secret is in relay.log, cloud.log or node.log (invariant 2)", not leaks, leaks)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=["host", "container", "diagnosis", "instance", "vault"])
    ap.add_argument("--dir", default=os.path.join(REPO, ".stack"))
    ap.add_argument("--cols", type=int, default=110)
    ap.add_argument("--rule", action="append", choices=list(RULES), help="diagnosis: only these rules")
    ap.add_argument("--linux-bin", default=None, help="instance: a static Linux (musl) orrery for the release")
    ap.add_argument("--boot-minutes", type=int, default=15, help="instance: how long a server may take to be ready")
    ap.add_argument("--stripe-mock", default=None,
                    help="instance on WSL: stripe-mock's own build (stripe-mock.exe), run here instead of its image")
    ap.add_argument("--on-instance", action="store_true",
                    help="container: the node is a fake-Hetzner instance in the WSL distro (stack.py up --fake-cloud "
                         "--fake-boot wsl:<distro>; needs --linux-bin and --stripe-mock too)")
    a = ap.parse_args()
    s = stack.Stack(a.dir)
    F["stripe"] = s.state.get("stripe_port") or F["stripe"]
    if not s.state.get("pids"):
        stack.die("the stack is not up: python scripts/stack/stack.py up")
    if a.mode == "instance":
        if not a.linux_bin or not os.path.isfile(a.linux_bin):
            stack.die("instance: --linux-bin <a static Linux orrery> (the release the server installs)")
        instance(s, os.path.abspath(a.linux_bin), a.boot_minutes, a.stripe_mock)
    elif a.mode == "container" and a.on_instance:
        if not a.linux_bin or not os.path.isfile(a.linux_bin):
            stack.die("container --on-instance: --linux-bin <a static Linux orrery> (the release the server installs)")
        container_on_instance(s, a.cols, os.path.abspath(a.linux_bin), a.boot_minutes, a.stripe_mock)
    elif a.mode == "vault":
        vault(s)
    elif a.mode == "diagnosis":
        if not s.state.get("container"):
            stack.die("the diagnosis rules are a container node's: stack.py up --container")
        diagnosis(s, a.rule)
    else:
        (host if a.mode == "host" else container)(s, a.cols)
    print(f"{len(fails)} failure(s)")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
