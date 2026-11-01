"""A live handoff and a requester-scoped picker, in real terminals (ConPTY),
at 80 and 40 columns (platform decisions 0014 §9 and 0016, harness decision
0058): the real `orrery-cloud` (CLOUD_DEV, a fresh file database), the real
`orrery-relay`, and two `orrery node run` processes, `alpha` and `beta`, each
with its own home, joined by device codes approved through Cloud's API and
run with the fixture provider.

Per width, a session started on alpha from Cloud's API, with work in
progress (a changed file and an untracked one):

1. `orrery attach alpha/<s>` runs a turn, then `/handoff`: the machine
   picker lists beta, the untracked files are asked about, each step is a
   line, the source says "Moved to beta by … at …", and the TUI follows to
   beta with the transcript drawn once. The next prompt runs on beta, whose
   worktree has the change and the untracked file.
2. A second TUI on the same session: the first opens `/model`, the second
   draws "<client> is choosing…" read-only and its keys answer nothing; the
   first picks and both show the change.
3. `orrery handoff <s> --to alpha --json` moves it back.

    pip install pywinpty pyte
    cargo xtask dev-extensions --shipped
    cargo build -p orrery-cli -p orrery-cloud -p orrery-relay
    python harness/core/crates/orrery-cli/tests/conpty/handoff_live.py \
        --bin <orrery.exe> --cloud-bin <orrery-cloud.exe> --relay-bin <orrery-relay.exe>

No paid API, nothing beyond loopback. The binaries are copied first and
only the copies run; every process is stopped by its own PID, never by image
name. Exit code = number of failures.
"""
import argparse
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

from bare_orrery import STREAMS, TAIL, Tui

RELAY_TOKEN = "handoff-live-relay-token"
EMAIL = "handoff-live@example.com"
MAGIC = re.compile(r"/api/v1/auth/magic/verify\?token=([A-Za-z0-9_\-]+)")
TURN = os.path.join(STREAMS, "text-turn.jsonl")
# The source's steps, as the flow draws them; it polls every 500 ms, so a
# quick one can pass unseen and the check asks for most, not all.
STEPS = ("asking alpha", "syncing the log", "snapshot:", "uploading", "to claim it", "checking out the workspace")


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


def http(method, url, body=None, token=None, form=None, cookie=None):
    data, ctype = None, None
    if body is not None:
        data, ctype = json.dumps(body).encode(), "application/json"
    if form is not None:
        data, ctype = urllib.parse.urlencode(form).encode(), "application/x-www-form-urlencoded"
    req = urllib.request.Request(url, data=data, method=method)
    if ctype:
        req.add_header("Content-Type", ctype)
    if token:
        req.add_header("Authorization", f"Bearer {token}")
    if cookie:
        req.add_header("Cookie", cookie)
    try:
        with urllib.request.build_opener(NoRedirect).open(req, timeout=15) as r:
            raw, st, h = r.read(), r.status, r.headers
    except urllib.error.HTTPError as e:
        raw, st, h = e.read(), e.code, e.headers
    try:
        return st, json.loads(raw) if raw else None, h
    except ValueError:
        return st, raw.decode(errors="replace"), h


def cookie_of(headers, name):
    m = re.search(name + r"=([^;]+)", " ".join(headers.get_all("Set-Cookie") or []))
    return m.group(1) if m else None


class Live:
    """The stack: every process it starts, by PID, and their logs."""

    def __init__(self, out, work, bins):
        # Homes and repositories live under `work`, kept short: a node's
        # worktree path nests the home, and git refuses one past MAX_PATH.
        self.out, self.work, self.bin = out, work, os.path.join(out, "bin")
        os.makedirs(self.bin, exist_ok=True)
        self.exe = {}
        for key, src in bins.items():
            dst = os.path.join(self.bin, os.path.basename(src).replace("orrery.exe", "orrery-live.exe"))
            shutil.copy2(src, dst)
            self.exe[key] = dst
        self.procs, self.logs = [], os.path.join(out, "logs")
        os.makedirs(self.logs, exist_ok=True)

    def spawn(self, args, env, name):
        log = open(os.path.join(self.logs, name + ".log"), "ab")
        p = subprocess.Popen(args, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                             creationflags=0x00000200 if os.name == "nt" else 0)
        self.procs.append(p.pid)
        return p

    def log(self, name):
        p = os.path.join(self.logs, name + ".log")
        if not os.path.isfile(p):
            return ""
        with open(p, encoding="utf-8", errors="replace") as f:
            return f.read()

    def stop(self, pid):
        """Stop `pid` only if it still runs one of the copies in our bin."""
        r = subprocess.run(["powershell", "-NoProfile", "-Command",
                            f"(Get-Process -Id {int(pid)} -ErrorAction SilentlyContinue).Path"],
                           capture_output=True, text=True, check=False)
        path = r.stdout.strip()
        if path and os.path.normcase(os.path.dirname(path)) == os.path.normcase(os.path.abspath(self.bin)):
            subprocess.run(["powershell", "-NoProfile", "-Command", f"Stop-Process -Id {int(pid)} -Force"],
                           capture_output=True, check=False)

    def stop_all(self):
        for pid in reversed(self.procs):
            self.stop(pid)


class Machine:
    def __init__(self, live, name):
        self.live, self.name = live, name
        self.home = os.path.join(live.work, name, "h")
        self.ws = os.path.join(live.work, name, "ws")
        for p in (os.path.join(self.home, ".orrery"), os.path.join(self.home, "ProgramData"), self.ws):
            os.makedirs(p, exist_ok=True)
        with open(os.path.join(self.ws, "Cargo.toml"), "w") as f:
            f.write('[package]\nname = "x"\n')

    def env(self, **extra):
        e = dict(os.environ, HOME=self.home, USERPROFILE=self.home, ProgramData=os.path.join(self.home, "ProgramData"),
                 COMPUTERNAME=self.name, HOSTNAME=self.name, ORRERY_NO_AUTOSTART="1")
        for k in ("ORRERY_ENDPOINT", "ORRERY_TOKEN", "ORRERY_NODE_TOKEN", "ORRERY_CLOUD_TOKEN", "INVOCATION_ID", "NO_COLOR"):
            e.pop(k, None)
        e.update(extra)
        return e

    def cli(self, *args, timeout=180):
        try:
            return subprocess.run([self.live.exe["orrery"], "--workspace", self.ws, *args], env=self.env(NO_COLOR="1"),
                                  capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout)
        except subprocess.TimeoutExpired as e:
            # subprocess.run has killed it already (its own handle): a hang is a failure, not a crash.
            return subprocess.CompletedProcess(e.cmd, -1, str(e.stdout or ""), f"timed out after {timeout} s")

    def pair(self, verb, relay, cloud, web):
        p = subprocess.Popen([self.live.exe["orrery"], "--workspace", self.ws, "--json", *verb, relay, "--cloud", cloud],
                             env=self.env(NO_COLOR="1"), stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.live.procs.append(p.pid)
        first = p.stdout.readline()
        try:
            code = json.loads(first)["user_code"]
        except (ValueError, KeyError):
            p.kill()
            raise SystemExit(f"{self.name} {verb}: no device code ({first!r}; {p.stderr.read()[-400:]})")
        st, body, _ = http("POST", f"{cloud}/api/v1/pair/approve", {"user_code": code}, token=web)
        if st >= 300:
            p.kill()
            raise SystemExit(f"{self.name} {verb}: approve answered {st} {body}")
        _, err = p.communicate(timeout=60)
        if p.returncode != 0:
            raise SystemExit(f"{self.name} {verb} failed ({p.returncode}): {err[-600:]}")

    def run_node(self, turns):
        args = [self.live.exe["orrery"], "--workspace", self.ws, "--state-dir", os.path.join(self.ws, ".orrery")]
        for _ in range(turns):
            args += ["--provider", "fixture:" + TURN]
        return self.live.spawn(args + ["node", "run"], self.env(NO_COLOR="1", RUST_LOG="warn,orrery=info"), "node-" + self.name)

    def worktree(self, session, seconds=30):
        end = time.time() + seconds
        while time.time() < end:
            r = self.cli("node", "status", "--json")
            try:
                rows = json.loads(r.stdout).get("sessions") or []
            except ValueError:
                rows = []
            for s in rows:
                if s.get("id") == session and (s.get("repo") or {}).get("workspace"):
                    return s["repo"]["workspace"]
            time.sleep(0.25)
        return None


def git(d, *args):
    r = subprocess.run(["git", "-C", d, "-c", "user.name=t", "-c", "user.email=t@e", *args],
                       capture_output=True, text=True, check=False)
    if r.returncode:
        raise SystemExit(f"git {args}: {r.stderr}")
    return r.stdout.strip()


def flat(tui):
    return "".join(l.strip() for l in tui.screen.display).replace(" ", "")


def count(tui, needle):
    return flat(tui).count(needle.replace(" ", ""))


class Api:
    def __init__(self, cloud, web):
        self.cloud, self.web = cloud, web

    def get(self, path):
        return http("GET", f"{self.cloud}/api/v1{path}", token=self.web)[1]

    def post(self, path, body):
        st, b, _ = http("POST", f"{self.cloud}/api/v1{path}", body, token=self.web)
        return st, b

    def online(self, name, seconds=40):
        end = time.time() + seconds
        while time.time() < end:
            for m in (self.get("/machines") or {}).get("machines", []):
                if m["name"] == name and m["presence"] == "online":
                    return m["id"]
            time.sleep(0.25)
        raise SystemExit(f"{name} never came online")

    def turns(self, session):
        out, after = [], ""
        while True:
            page = self.get(f"/sessions/{session}/log?limit=1000{after}") or {}
            out += [json.dumps(e["body"]["payload"]) for e in page.get("entries", []) if e["kind"] == "turn"]
            n = page.get("next")
            if not n:
                return out
            after = f"&after={n['epoch']},{n['seq']}"

    def wait_turns(self, session, pred, seconds=60):
        end = time.time() + seconds
        while time.time() < end:
            t = self.turns(session)
            if pred(t):
                return t
            time.sleep(0.3)
        return self.turns(session)


def scenario(live, api, alpha, beta, ids, cols, fails):
    d = os.path.join(live.out, f"c{cols}")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d, exist_ok=True)

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  {cols} cols  {label}", flush=True)
        if not ok:
            fails.append(f"{cols}: {label}")
            if detail:
                print(detail)
        return ok

    def shot(tui, name):
        with open(os.path.join(d, name + ".txt"), "w", encoding="utf-8") as f:
            f.write(tui.text())

    # A repository with a first commit, and a session on alpha on it.
    repo = os.path.join(live.work, f"repo{cols}")
    os.makedirs(repo)
    git(repo, "init", "-q", "-b", "main")
    with open(os.path.join(repo, "README.md"), "w") as f:
        f.write("# live\n")
    with open(os.path.join(repo, "lib.rs"), "w") as f:
        f.write("pub fn one() {}\n")
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "-m", "first")
    st, started = api.post("/sessions", {"machine_id": ids["alpha"], "repo": repo, "agent": "default",
                                         "prompt": "what is in Cargo.toml?"})
    if not check("Cloud starts a session on alpha", st == 202, f"{st} {started}"):
        return
    sid = started["id"]
    if not check("its first turn reaches Cloud", TAIL in "".join(api.wait_turns(sid, lambda t: TAIL in "".join(t))),
                 live.log("node-alpha")[-2000:]):
        return
    wt = alpha.worktree(sid)
    if not check("alpha lists the session's worktree", wt is not None):
        return
    with open(os.path.join(wt, "lib.rs"), "w") as f:
        f.write("pub fn one() {}\npub fn two() {}\n")
    with open(os.path.join(wt, "notes.md"), "w") as f:
        f.write("half done\n")

    env = alpha.env(COLUMNS=str(cols))
    attach = [live.exe["orrery"], "--workspace", alpha.ws, "attach"]
    rows = 60
    t1 = Tui(attach + [f"alpha/{sid}"], env, cols, rows)
    live.procs.append(t1.proc.pid)
    t2 = None
    try:
        # 1. A turn on alpha, then /handoff.
        check("TUI 1 attaches on alpha with the history", t1.wait_for("what is in Cargo.toml?", 40) and t1.wait_for(TAIL, 10), t1.text())
        t1.pump(1)
        t1.proc.write("what is in here?")
        t1.pump(0.5)
        t1.proc.write("\r")
        end = time.time() + 40
        while time.time() < end and count(t1, TAIL) < 2:
            t1.pump(0.3)
        check("a turn runs on alpha", count(t1, TAIL) >= 2, t1.text())
        before = len(api.wait_turns(sid, lambda t: "what is in here?" in "".join(t) and "".join(t).count(TAIL) >= 2))
        t1.pump(1)
        t1.proc.write("/handoff")
        t1.pump(0.7)
        t1.proc.write("\r")
        check("the machine picker lists beta", t1.wait_for("Move this session to", 20) and t1.wait_for("beta · online", 5), t1.text())
        shot(t1, "1-picker")
        t1.proc.write("\r")
        check("the untracked file is asked about", t1.wait_for("notes.md", 20) and t1.wait_for("Move them too", 5), t1.text())
        shot(t1, "2-untracked")
        t1.proc.write("\r")
        moved = t1.wait_for("Moved to beta by", 90)
        shot(t1, "3-moved")
        check("the source says Moved to beta by … at …", moved and bool(re.search(r"Movedtobetaby\S+at\d\d:\d\dUTC", flat(t1))), t1.text())
        check("progress lines were drawn", sum(w.replace(" ", "") in flat(t1) for w in STEPS) >= 3,
              t1.text())
        check("TUI 1 follows to beta", t1.wait_for("attached on beta", 30), t1.text())
        t1.pump(3)
        shot(t1, "4-followed")
        for prompt in ("what is in Cargo.toml?", "what is in here?"):
            check(f"`{prompt}` drawn once", count(t1, prompt) == 1, t1.text())
        check("the answers drawn once each", count(t1, TAIL) == 2, t1.text())
        bwt = beta.worktree(sid)
        if check("beta lists the session's worktree", bwt is not None):
            def read(p):
                try:
                    with open(os.path.join(bwt, p), encoding="utf-8") as f:
                        return f.read().replace("\r\n", "\n")
                except OSError:
                    return None
            check("beta's worktree has the uncommitted change", read("lib.rs") == "pub fn one() {}\npub fn two() {}\n", str(read("lib.rs")))
            check("beta's worktree has the untracked file", read("notes.md") == "half done\n", str(read("notes.md")))
        t1.proc.write("and now?")
        t1.pump(0.5)
        t1.proc.write("\r")
        end = time.time() + 40
        while time.time() < end and count(t1, TAIL) < 3:
            t1.pump(0.3)
        check("the next prompt runs (on beta)", count(t1, TAIL) >= 3, t1.text())
        after = api.wait_turns(sid, lambda t: len(t) >= before + 2)
        check("its turn reaches Cloud from beta", len(after) >= before + 2 and "and now?" in "".join(after), str(after[-3:]))
        shot(t1, "5-on-beta")

        # 2. A second TUI on the same session. `/model` in a build with no
        # provider compiled in (the fixture is not a configured provider) asks
        # nothing: it says so, on both screens. The requester rule is then
        # driven with `/mcp`, the default build's picker that changes nothing
        # when answered "done".
        t2 = Tui(attach + [f"beta/{sid}"], env, cols, rows)
        live.procs.append(t2.proc.pid)
        check("TUI 2 attaches on beta", t2.wait_for("and now?", 40), t2.text())
        t2.pump(1)
        t1.proc.write("/model")
        t1.pump(0.7)
        t1.proc.write("\r")
        if t1.wait_for("Which model?", 15):
            print(f"NOTE  {cols} cols  /model opened a picker: answering it with Esc", flush=True)
            t1.proc.write("\x1b")
        else:
            check("/model with no provider built in says so, on both screens",
                  t1.wait_for("no model providers", 5) and t2.wait_for("no model providers", 10), t1.text() + "\n----\n" + t2.text())
        shot(t1, "6-model-asker")
        shot(t2, "6-model-other")
        t1.pump(1)
        t1.proc.write("/mcp")
        t1.pump(0.7)
        t1.proc.write("\r")
        check("TUI 1 opens the /mcp picker", t1.wait_for("add a server", 20), t1.text())
        ok = t2.wait_for("ratatui is choosing", 20)
        shot(t1, "7-picker-asker")
        shot(t2, "7-picker-other")
        check("TUI 2 shows `ratatui is choosing…` read-only", ok, t2.text())
        if not check("TUI 2 is still up", t2.proc.isalive(), t2.text()):
            return
        t2.proc.write("\x1b[A")
        t2.pump(0.3)
        t2.proc.write("\r")
        t2.pump(2)
        check("TUI 2's keys answer nothing", "✓MCPservers" not in flat(t1) and t1.wait_for("add a server", 2) and t2.wait_for("is choosing", 2),
              t1.text() + "\n----\n" + t2.text())
        t1.proc.write("\r")
        check("TUI 1 picks: it shows the answer", t1.wait_for("✓ MCP servers done", 20), t1.text())
        check("TUI 2 shows it settled", t2.wait_for("✓ MCP servers done", 20) and "ischoosing" not in flat(t2), t2.text())
        shot(t1, "8-picked-asker")
        shot(t2, "8-picked-other")

        # 3. Non-interactive: back to alpha.
        r = alpha.cli("handoff", sid, "--to", "alpha", "--include-untracked", "--json")
        last = (r.stdout.strip().splitlines() or [""])[-1]
        try:
            state = json.loads(last).get("state")
        except ValueError:
            state = None
        check("`orrery handoff --to alpha --json` moves it back", r.returncode == 0 and state == "done",
              f"{r.returncode}\n{r.stdout[-1500:]}\n{r.stderr[-1500:]}")
        check("alpha lists it again", alpha.worktree(sid) == wt, str(alpha.worktree(sid)))
        check("TUI 1 follows back to alpha", t1.wait_for("attached on alpha", 30), t1.text())
        shot(t1, "9-back")
        shot(t2, "9-back-other")
    finally:
        for t in (t1, t2):
            if t is None:
                continue
            try:
                t.proc.terminate(force=True)
            except Exception:
                pass


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--cloud-bin", required=True)
    ap.add_argument("--relay-bin", required=True)
    ap.add_argument("--out", default=None, help="the copied binaries, logs and screens")
    a = ap.parse_args()
    global BIN
    BIN = a.bin
    out = os.path.abspath(a.out or tempfile.mkdtemp(prefix="orrery-handoff-live-"))
    for sub in ("logs", "c80", "c40"):
        shutil.rmtree(os.path.join(out, sub), ignore_errors=True)
    os.makedirs(out, exist_ok=True)
    work = tempfile.mkdtemp(prefix="ohl-")
    live = Live(out, work, {"orrery": a.bin, "cloud": a.cloud_bin, "relay": a.relay_bin})
    fails = []
    try:
        cp, rp = free_port(), free_port()
        cloud, relay = f"http://127.0.0.1:{cp}", f"http://127.0.0.1:{rp}"
        live.spawn([live.exe["cloud"]], dict(os.environ, CLOUD_DEV="1", CLOUD_BIND=f"127.0.0.1:{cp}", CLOUD_BASE_URL=cloud,
                                             CLOUD_DATABASE_URL=os.path.join(work, "cloud.db"), RELAY_TOKEN=RELAY_TOKEN,
                                             CLOUD_RELAY_URL=f"ws://127.0.0.1:{rp}", CLOUD_RELAY_HTTP_URL=relay,
                                             CLOUD_RATE_LIMIT="1000", RUST_LOG="orrery_cloud=info,info", NO_COLOR="1"), "cloud")
        live.spawn([live.exe["relay"], "--listen", f"127.0.0.1:{rp}", "--cloud", cloud, "--relay-token", RELAY_TOKEN],
                   dict(os.environ, RUST_LOG="orrery_relay=info", NO_COLOR="1"), "relay")
        for url in (f"{cloud}/healthz", f"{relay}/info"):
            end = time.time() + 30
            while time.time() < end:
                try:
                    with urllib.request.urlopen(url, timeout=2) as r:
                        if r.status < 300:
                            break
                except Exception:
                    time.sleep(0.2)
            else:
                raise SystemExit(f"{url} never answered")
        # Sign in by magic link (the dev mailer logs it).
        st, _, h = http("POST", f"{cloud}/api/v1/auth/magic/start", {"email": EMAIL})
        browser = cookie_of(h, "orrery_signin")
        end, token = time.time() + 20, None
        while time.time() < end and not token:
            m = MAGIC.findall(live.log("cloud"))
            token = m[-1] if m else None
            time.sleep(0.2)
        st, _, h = http("POST", f"{cloud}/api/v1/auth/magic/verify", form={"token": token}, cookie=f"orrery_signin={browser}")
        web = cookie_of(h, "orrery_session")
        if not web:
            raise SystemExit(f"no web session ({st})")
        api = Api(cloud, web)
        alpha, beta = Machine(live, "alpha"), Machine(live, "beta")
        alpha.pair(["node", "join"], relay, cloud, web)
        beta.pair(["node", "join"], relay, cloud, web)
        alpha.pair(["login"], relay, cloud, web)
        staged = os.path.join(os.path.dirname(BIN), "extensions")
        for ext in sorted(os.listdir(staged)):
            subprocess.run([live.exe["orrery"], "install", os.path.join(staged, ext), "--yes"], env=alpha.env(), capture_output=True, check=False)
        subprocess.run([live.exe["orrery"], "trust", "grant", alpha.ws], env=alpha.env(), capture_output=True, check=False)
        alpha.run_node(16)
        beta.run_node(16)
        ids = {"alpha": api.online("alpha"), "beta": api.online("beta")}
        for cols in (80, 40):
            scenario(live, api, alpha, beta, ids, cols, fails)
    finally:
        live.stop_all()
    print(f"{len(fails)} failure(s); screens and logs in {out}; homes in {work}")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
