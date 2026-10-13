"""Upgrade, RELAY_TOKEN rotation and backup -> restore, on host binaries, the
way a systemd self-host runs them (no Docker): docs/operations.md §4-§6,
docs/stack-walkthrough.md "Upgrade and RELAY_TOKEN drill on host binaries".

    git worktree add <scratch>/old <old commit>
    (cd <scratch>/old && CARGO_TARGET_DIR=<scratch>/target-old cargo build -p orrery-cli -p orrery-relay -p orrery-cloud)
    cargo build -p orrery-cli -p orrery-relay -p orrery-cloud            # HEAD
    python scripts/stack/drill.py --old-bin <scratch>/target-old/debug [--dir .stack-drill]
    python scripts/stack/stack.py down --dir .stack-drill

1. upgrade: cloud, relay and node on the OLD binaries; sign in, join, a
   session with a fixture turn, a vault secret. Stop cloud + relay (the node
   keeps running), start HEAD's on the same database and environment:
   migrations apply, the node reconnects with its token, the old session is
   listed and attachable, the secret still decrypts and delivers, a new
   session runs a turn, /readyz 200. Then the node: `node down`, swap the
   binary, `node up`; it comes back without a join. Then once more on HEAD
   (the next upgrade): a host session with a turn survives `node down` +
   `node up` hibernated, on the node and in the cloud; attaching resumes it
   with its turn in the history, and a new message runs.
2. RELAY_TOKEN rotation: a new token on cloud and relay, both restarted;
   presence and hints work; the old token is refused on /hint, /revoke and
   the cloud's /relay/verify.
3. backup -> restore: SQLite's online backup of the live database, restored
   into a fresh directory, HEAD's cloud started on it: account, machine,
   terminal token and vault secret are there.

Each step prints PASS / FAIL; the exit code is the number of failures. The
stack's PIDs are in <dir>/state.json for `stack.py down`. Fixture provider only.
"""
import argparse
import base64
import json
import os
import re
import secrets
import shutil
import sqlite3
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import stack  # noqa: E402
import walkthrough as wt  # noqa: E402
from walkthrough import check, wait  # noqa: E402

EXE = stack.EXE
SECRET = "sk-drill-" + "7c41e0a95b3d2f86"
STREAM = os.path.join(stack.STREAMS, "text-turn.jsonl")
BINS = (("orrery", "orrery-stack"), ("orrery-relay", "orrery-relay-stack"), ("orrery-cloud", "orrery-cloud-stack"))


def copy_bin(src_dir, name, dst):
    shutil.copy2(os.path.join(src_dir, name + EXE), dst)


def version(path):
    r = subprocess.run([path, "--version"], capture_output=True, text=True, check=False)
    return (r.stdout or r.stderr).strip().splitlines()[0] if (r.stdout or r.stderr).strip() else "?"


def sign_in(s):
    """A web session on either version: HEAD binds the magic link to the
    browser that asked (an `orrery_signin` cookie, a form POST); the old cloud
    verified on GET."""
    before = len(stack.MAGIC.findall(s.log_text("cloud.log")))
    st, _, headers = s.api("POST", "/auth/magic/start", {"email": stack.EMAIL}, token="-")
    if st != 202:
        stack.die(f"magic link: HTTP {st}")
    m = re.search(r"orrery_signin=([^;]+)", " ".join(headers.get_all("Set-Cookie") or []))
    link = wait(lambda: (lambda l: l[-1] if len(l) > before else None)(stack.MAGIC.findall(s.log_text("cloud.log"))),
                15, 0.2)
    if not link:
        stack.die("the cloud logged no sign-in link")
    if m:
        cookie = f"orrery_signin={m.group(1)}"
        token = urllib.parse.parse_qs(urllib.parse.urlsplit(link).query)["token"][0]
        req = urllib.request.Request(link.split("?", 1)[0], method="POST",
                                     data=urllib.parse.urlencode({"token": token}).encode())
        req.add_header("Content-Type", "application/x-www-form-urlencoded")
        req.add_header("Cookie", cookie)
        try:
            with urllib.request.build_opener(stack.NoRedirect).open(req, timeout=15) as r:
                headers = r.headers
        except urllib.error.HTTPError as e:
            headers = e.headers
    else:
        _, _, headers = stack.http("GET", link, follow=False)
    m = re.search(r"orrery_session=([^;]+)", " ".join(headers.get_all("Set-Cookie") or []))
    if not m:
        stack.die("sign-in gave no session cookie")
    s.state["web_token"] = m.group(1)
    s.save()


def start_relay(s):
    relay_port = int(s.state["relay_url"].rsplit(":", 1)[1])
    p = stack.spawn([os.path.join(s.bin, "orrery-relay-stack" + EXE), "--listen", f"127.0.0.1:{relay_port}",
                     "--cloud", s.state["cloud_url"]],
                    dict(os.environ, RELAY_TOKEN=s.state["relay_token"], RUST_LOG="orrery_relay=debug,info",
                         NO_COLOR="1"),
                    os.path.join(s.logs, "relay.log"))
    s.state["pids"]["relay"] = p.pid
    s.save()
    stack.wait_http(f"{s.state['relay_url']}/info")


def stop(s, name):
    pid = (s.state.get("pids") or {}).get(name)
    if pid:
        out = stack.stop_pid(pid, s.bin)
        wait(lambda: stack.exe_of(pid) is None, 15, 0.2)
        return out
    return "not running"


def presence(s):
    st, body, _ = s.api("GET", f"/machines/{s.state['machine_id']}")
    return body.get("presence") if st == 200 and isinstance(body, dict) else None


def online(s, seconds=60):
    return wait(lambda: presence(s) in ("online", "needs"), seconds, 0.5)


def db(s, sql, path=None):
    c = sqlite3.connect(path or os.path.join(s.dir, "data", "orrery-cloud.db"), timeout=10)
    try:
        return c.execute(sql).fetchall()
    finally:
        c.close()


def node_tokens(s, path=None):
    return db(s, "SELECT id, revoked_at IS NULL FROM tokens WHERE scope = 'node' AND machine_id = "
                 f"'{s.state['machine_id']}' ORDER BY id", path)


def machines(s):
    st, body, _ = s.api("GET", "/machines")
    return body.get("machines", []) if st == 200 and isinstance(body, dict) else []


def cfg_text(s):
    p = os.path.join(s.home, ".orrery", "config.toml")
    return open(p, encoding="utf-8").read() if os.path.isfile(p) else ""


def deliveries(s):
    return (db(s, "SELECT COUNT(*) FROM config_deliveries") or [[0]])[0][0]


def hint_now(s, what):
    """A plain key changed in the web app: the relay's hint brings the node its
    whole config again, the sealed secret opened by the cloud."""
    before = deliveries(s)
    stamp = f"drill-{time.time_ns()}"
    st, body, _ = s.api("PUT", "/config", {"keys": [{"key": "providers.drill.path", "value": STREAM.replace("\\", "/")},
                                                    {"key": "providers.drill.model", "value": stamp}]})
    got = st == 200 and wait(lambda: deliveries(s) > before and stamp in cfg_text(s), 60, 0.5)
    sk = db(s, "SELECT secret_keys FROM config_deliveries ORDER BY delivered_at DESC, rowid DESC LIMIT 1")
    check(f"{what}: a key set in the web app reaches the node by the hint, its delivery lists the secret and the "
          "node's config holds the decrypted value",
          bool(got) and "providers.drill.apiKey" in str(sk) and f'apiKey = "{SECRET}"' in cfg_text(s),
          (st, body, sk, cfg_text(s)[-300:]))


def session_turn(s, label):
    sid = wt.start_session(s, "what is in here?")
    ran = wait(lambda: (wt.node_session(s, sid) or {}).get("state") == "done", 60)
    check(f"{label}: its fixture turn ran on the node (state done)", ran, wt.node_session(s, sid))
    row = wait(lambda: (lambda r: r if r and r.get("state") == "done" else None)(wt.session_row(s, sid)), 30)
    check(f"{label}: the cloud lists it `done`", row is not None, wt.session_row(s, sid))
    return sid


def attachable(s, sid, cli, label):
    """`attach <machine>/<session> --json` with nothing to send replays the
    session's history through the relay."""
    try:
        p = subprocess.run([cli, "--workspace", s.ws, "attach", f"stack-node/{sid}", "--json"], env=s.env(),
                           capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=60, check=False)
        code, out, err = p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired as e:
        code, out, err = None, (e.stdout or b"").decode(errors="replace"), "still attached after 60 s"
    ev = [json.loads(x) for x in out.splitlines() if x.strip().startswith("{")]
    check(f"{label}: `orrery attach stack-node/<old session> --json` replays it ({len(ev)} events, exit {code})",
          code == 0 and len(ev) > 0, (code, out[-300:], err[-300:]))


def readyz(s):
    try:
        with urllib.request.urlopen(f"{s.state['cloud_url']}/readyz", timeout=5) as r:
            return r.status
    except urllib.error.HTTPError as e:
        return e.code
    except OSError:
        return None


def relay_call(s, path, token, body):
    st, out, _ = stack.http("POST", f"{s.state['relay_url']}{path}", body, token)
    return st, out


def node_up(s, node_before, mid, label):
    """`orrery node up` on the stack's node, as install.sh does after a swap."""
    t0 = time.time()
    p = subprocess.run([s.orrery, "--workspace", s.ws, "--state-dir", os.path.join(s.dir, "state"),
                        "--provider", "fixture:" + STREAM, "node", "up"],
                       env=s.env(RUST_LOG="orrery=info,orrery_cli=info,orrery_relay=info"), capture_output=True,
                       encoding="utf-8", text=True, timeout=60, check=False)
    pid = node_pid(s)
    if pid:
        s.state["pids"]["node"] = pid
        s.save()
    check(f"`orrery node up` ({label}): {p.stderr.strip().splitlines()[0] if p.stderr.strip() else p.returncode}",
          p.returncode == 0 and pid and pid != node_before, p.stdout + p.stderr)
    check(f"…online again with no join and no new machine ({time.time() - t0:.1f} s)",
          online(s) and len(machines(s)) == 1 and machines(s)[0]["id"] == mid, (presence(s), machines(s)))
    live = [t for t, alive in node_tokens(s) if alive]
    check("…still one live node token for the machine", len(live) == 1, node_tokens(s))


def node_pid(s):
    p = os.path.join(s.home, ".orrery", "node", "node.json")
    try:
        with open(p) as f:
            return json.load(f).get("pid")
    except (OSError, ValueError):
        return None


# ------------------------------------------------------------------ 1 upgrade

def old_stack(s, a):
    for d in ("data", "home", "ws", "origin.git", "logs", "state"):
        stack.rmtree(os.path.join(s.dir, d))
    for d in (s.bin, s.logs, os.path.join(s.dir, "data"), os.path.join(s.home, ".orrery"),
              os.path.join(s.home, "ProgramData")):
        os.makedirs(d, exist_ok=True)
    for src, dst in BINS:
        copy_bin(a.old_bin, src, os.path.join(s.bin, dst + EXE))
    copy_bin(a.head_bin, "orrery", os.path.join(s.bin, "orrery-head" + EXE))
    cloud_port, relay_port = stack.free_port(a.cloud_port), stack.free_port(a.relay_port)
    s.state = {"dir": s.dir, "cloud_url": f"http://127.0.0.1:{cloud_port}",
               "relay_url": f"http://127.0.0.1:{relay_port}", "pids": {}, "streams": [STREAM],
               "relay_token": base64.b64encode(secrets.token_bytes(32)).decode()}
    # What a systemd unit's EnvironmentFile holds: a real master key, not the dev one.
    s.state["cloud_vars"] = dict(CLOUD_DEV="1", CLOUD_BIND=f"127.0.0.1:{cloud_port}", CLOUD_BASE_URL=s.state["cloud_url"],
                                 CLOUD_DATABASE_URL=os.path.join(s.dir, "data", "orrery-cloud.db"),
                                 CLOUD_MASTER_KEY=base64.b64encode(secrets.token_bytes(32)).decode(),
                                 CLOUD_METRICS_TOKEN="drill-" + secrets.token_hex(12),
                                 RELAY_TOKEN=s.state["relay_token"], CLOUD_RELAY_URL=f"ws://127.0.0.1:{relay_port}",
                                 CLOUD_RELAY_HTTP_URL=s.state["relay_url"], CLOUD_RATE_LIMIT="1000",
                                 RUST_LOG="orrery_cloud=info,info", NO_COLOR="1")
    s.save()
    print(f"old binaries: {version(s.orrery)} / {version(os.path.join(s.bin, 'orrery-cloud-stack' + EXE))}")
    s.start_cloud()
    start_relay(s)
    sign_in(s)
    s.repo()
    s.cli("trust", "grant", s.ws, check=False)
    code, joined = s.approve_pairing(["node", "join", s.state["relay_url"], "--cloud", s.state["cloud_url"],
                                      "--name", "stack-node"], "node join")
    s.state["machine_id"] = joined.get("machine_id")
    s.approve_pairing(["login", s.state["relay_url"], "--cloud", s.state["cloud_url"], "--name", "drill terminal"],
                      "login")
    s.save()
    s.start_node()
    check("OLD stack: node joined and online", online(s), presence(s))


def upgrade(s, a):
    old_stack(s, a)
    mid = s.state["machine_id"]
    migs = [r[0] for r in db(s, "SELECT name FROM _migrations ORDER BY name")]
    check(f"OLD cloud: migrations up to 0003 only ({', '.join(m[:4] for m in migs)})",
          not any(m.startswith(("0004", "0005", "0006", "0007", "0008")) for m in migs), migs)
    old_sid = session_turn(s, "OLD: a session")
    keys = [{"key": "providers.drill.kind", "value": "fixture"},
            {"key": "providers.drill.path", "value": STREAM.replace("\\", "/")},
            {"key": "providers.drill.apiKey", "value": SECRET, "secret": True}]
    st, body, _ = s.api("PUT", "/config", {"keys": keys})
    got = st == 200 and wait(lambda: f'apiKey = "{SECRET}"' in cfg_text(s), 60, 0.5)
    check("OLD: a vault secret set in the web app reaches the node decrypted", bool(got), (st, body))
    tokens_before = node_tokens(s)
    node_before = node_pid(s)

    # -- the cloud and the relay: stop (the node stays), swap, start on the same database and env
    cloud_log_mark = len(s.log_text("cloud.log"))
    for name in ("cloud", "relay"):
        print(f"  {name}: {stop(s, name)}")
    for src, dst in BINS[1:]:
        copy_bin(a.head_bin, src, os.path.join(s.bin, dst + EXE))
    t0 = time.time()
    s.start_cloud()
    start_relay(s)
    log = s.log_text("cloud.log")[cloud_log_mark:]
    migs = [r[0] for r in db(s, "SELECT name FROM _migrations ORDER BY name")]
    names = ("0004_node_auth", "0005_signin_binding", "0006_account_closing", "0007_pair_source",
             "0008_session_hibernated")
    want = [m for m in names if any(x.startswith(m) for x in migs)]
    check(f"HEAD cloud on the old database: migrations 0004-0008 applied at start ({len(want)}/{len(names)})",
          len(want) == len(names), migs)
    check("/readyz 200", readyz(s) == 200, readyz(s))
    check("the old web session still works (/me 200)", s.api("GET", "/me")[0] == 200)
    check(f"the node (old binary, same pid) reconnected without a join ({time.time() - t0:.1f} s after the start)",
          online(s) and node_pid(s) == node_before and len(machines(s)) == 1,
          (presence(s), node_pid(s), node_before, machines(s)))
    tokens_after = node_tokens(s)
    live = [t for t, alive in tokens_after if alive]
    check(f"…its node token still works: {len(live)} live node token(s), the same as before the upgrade "
          f"(0004 revokes duplicates only)", live == [t for t, alive in tokens_before if alive] and len(live) == 1,
          (tokens_before, tokens_after))
    legacy = "warning" in log.lower() and "nonce" in log.lower()
    print(f"  (cloud log: pre-nonce node sign-in warning {'seen' if legacy else 'not seen'}; "
          "the node kept its token, so it did not sign in again)")
    rows = [x["id"] for x in (s.api("GET", "/sessions")[1] or {}).get("sessions", [])]
    check("the old session is listed (GET /sessions)", old_sid in rows, rows)
    r = s.cli("sessions", check=False)
    check("…and by the old terminal (`orrery sessions`)", r.returncode == 0 and old_sid[:8] in r.stdout,
          r.stdout + r.stderr)
    attachable(s, old_sid, s.orrery, "old CLI")
    attachable(s, old_sid, os.path.join(s.bin, "orrery-head" + EXE), "HEAD CLI, same login")
    hint_now(s, "after the cloud upgrade")
    session_turn(s, "HEAD cloud, old node: a new session")

    # -- the node: down, swap, up (what install.sh + `node down && node up` do)
    r = s.cli("node", "down", check=False)
    gone = wait(lambda: stack.exe_of(node_before) is None, 20, 0.2)
    check(f"`orrery node down` (old binary): {r.stderr.strip().splitlines()[-1] if r.stderr.strip() else r.returncode}",
          r.returncode == 0 and gone, r.stdout + r.stderr)
    copy_bin(a.head_bin, "orrery", s.orrery)
    print(f"  node binary now {version(s.orrery)}")
    node_up(s, node_before, mid, "HEAD binary")
    hint_now(s, "after the node upgrade")
    # The old binary kept no record of its host sessions, so the one it held ended with its
    # `node down` and the cloud dropped its row on the next heartbeat. From HEAD on, a node
    # writes them down and brings them back hibernated (below).
    rows = [x["id"] for x in (s.api("GET", "/sessions")[1] or {}).get("sessions", [])]
    check("the old session ended with the OLD node's `node down` (it kept no ledger) and left the cloud's list",
          old_sid not in rows and wt.node_session(s, old_sid) is None, rows)
    sid = session_turn(s, "HEAD everywhere: a new session")

    # -- the next upgrade (HEAD -> HEAD): the host session survives down + up, hibernated
    node_before = node_pid(s)
    r = s.cli("node", "down", check=False)
    gone = wait(lambda: stack.exe_of(node_before) is None, 20, 0.2)
    check("`orrery node down` (HEAD binary)", r.returncode == 0 and gone, r.stdout + r.stderr)
    ledger = os.path.join(s.home, ".orrery", "node", "host-sessions.json")
    try:
        with open(ledger, encoding="utf-8") as f:
            rows = json.load(f)
    except (OSError, ValueError):
        rows = []
    row = next((x for x in rows if x.get("id") == sid), None)
    check("…the session is written down hibernated (~/.orrery/node/host-sessions.json)",
          bool(row) and isinstance(row.get("hibernated_at"), int) and row.get("ran") is True, rows)
    node_up(s, node_before, mid, "HEAD again")
    held = wait(lambda: (wt.node_session(s, sid) or {}).get("state") == "hibernated", 30)
    check("the host session is back after the restart, `hibernated` on the node (`node status`)", held,
          wt.node_session(s, sid))
    row = wait(lambda: (lambda r: r if r and r.get("state") == "hibernated" else None)(wt.session_row(s, sid)), 60)
    check("…and `hibernated` in the cloud's list, not lost", row is not None, wt.session_row(s, sid))
    seen = wt.history(s, sid)
    text = json.dumps(seen)
    check(f"attaching through the relay resumes it, its earlier turn in the history ({len(seen)} events)",
          "three crates" in text and '"resumed"' in text, text[-600:])
    ev, raw = wt.turn(s, sid, "and now?", 60)
    ran = wait(lambda: (wt.node_session(s, sid) or {}).get("state") == "done", 60)
    check("…and a new message runs on it (state done)",
          ran and any(e.get("type") == "RUN_FINISHED" for e in ev), (wt.node_session(s, sid), raw[-400:]))


# ------------------------------------------------------------------ 2 RELAY_TOKEN

def rotate_relay_token(s):
    old = s.state["relay_token"]
    new = base64.b64encode(secrets.token_bytes(32)).decode()
    for name in ("cloud", "relay"):
        stop(s, name)
    t0 = time.time()
    s.state["relay_token"] = new
    s.state["cloud_vars"]["RELAY_TOKEN"] = new
    s.save()
    s.start_cloud()
    start_relay(s)
    check(f"RELAY_TOKEN rotated, cloud and relay restarted: the node is online again ({time.time() - t0:.1f} s, "
          "presence through the new token)", online(s), presence(s))
    hint_now(s, "after the rotation")
    mid = s.state["machine_id"]
    st, body = relay_call(s, "/hint", old, {"machine_id": mid})
    check(f"the relay refuses the OLD token on /hint ({st})", st == 401, body)
    st, body = relay_call(s, "/revoke", old, {"machine_id": mid})
    check(f"…and on /revoke ({st}); nothing closed", st == 401 and online(s, 5), body)
    st, body = relay_call(s, "/hint", new, {"machine_id": mid})
    check(f"the NEW token on /hint: {st} {body}", st == 200 and (body or {}).get("sent") is True, body)
    st, body, _ = stack.http("POST", f"{s.state['cloud_url']}/api/v1/relay/verify", {"token": "x"}, old)
    check(f"the cloud refuses the OLD token on /api/v1/relay/verify ({st})", st in (401, 403), body)
    r = s.cli("machines", check=False)
    check("`orrery machines`: stack-node online", r.returncode == 0 and "online" in r.stdout, r.stdout + r.stderr)


# ------------------------------------------------------------------ 3 backup -> restore

def backup_restore(s):
    live = os.path.join(s.dir, "data", "orrery-cloud.db")
    out = os.path.join(s.dir, "backups", f"orrery-cloud-{time.strftime('%Y%m%dT%H%M%SZ', time.gmtime())}.db")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    # SQLite's online backup API, what `sqlite3 <db> ".backup '<file>'"` runs, while the server writes.
    src, dst = sqlite3.connect(live, timeout=10), sqlite3.connect(out)
    with dst:
        src.backup(dst)
    src.close()
    dst.close()
    ok = db(s, "PRAGMA integrity_check", out)
    check(f"online backup of the live database: pragma integrity_check {ok[0][0]}", ok == [("ok",)], ok)
    fresh = os.path.join(s.dir, "restored")
    stack.rmtree(fresh)
    os.makedirs(fresh)
    shutil.copy2(out, os.path.join(fresh, "orrery-cloud.db"))
    stop(s, "cloud")
    s.state["cloud_vars"]["CLOUD_DATABASE_URL"] = os.path.join(fresh, "orrery-cloud.db")
    s.save()
    s.start_cloud()
    check("HEAD cloud on the restored copy: /readyz 200", readyz(s) == 200, readyz(s))
    st, me, _ = s.api("GET", "/me")
    check(f"the account is there (/me 200, {((me or {}).get('account') or {}).get('email', '?') if st == 200 else st})",
          st == 200, me)
    check("the machine is there and online again", online(s) and len(machines(s)) == 1, machines(s))
    r = s.cli("machines", check=False)
    check("the terminal's token still works (`orrery machines`)", r.returncode == 0 and "stack-node" in r.stdout,
          r.stdout + r.stderr)

    def deliveries_restored():
        return (db(s, "SELECT COUNT(*) FROM config_deliveries", os.path.join(fresh, "orrery-cloud.db")) or [[0]])[0][0]
    before = deliveries_restored()
    stamp = f"drill-{time.time_ns()}"
    st, _, _ = s.api("PUT", "/config", {"keys": [{"key": "providers.drill.model", "value": stamp}]})
    got = wait(lambda: deliveries_restored() > before and stamp in cfg_text(s), 60, 0.5)
    check("the vault secret decrypts from the restored copy and is delivered on the next hint",
          bool(got) and f'apiKey = "{SECRET}"' in cfg_text(s), cfg_text(s)[-300:])
    session_turn(s, "restored: a new session")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--old-bin", required=True, help="the old commit's target/debug (orrery, orrery-relay, orrery-cloud)")
    ap.add_argument("--head-bin", default=None, help="HEAD's target/debug (default: this checkout's cargo target)")
    ap.add_argument("--dir", default=os.path.join(stack.REPO, ".stack-drill"))
    ap.add_argument("--cloud-port", type=int, default=8797)
    ap.add_argument("--relay-port", type=int, default=8798)
    a = ap.parse_args()
    a.head_bin = a.head_bin or os.path.join(stack.target_dir(), "debug")
    s = stack.Stack(a.dir)
    if any(stack.exe_of(p) for p in (s.state.get("pids") or {}).values()):
        stack.die(f"a stack in {s.dir} is up: python scripts/stack/stack.py down --dir {s.dir}")
    print("== 1 upgrade old -> HEAD")
    upgrade(s, a)
    print("== 2 RELAY_TOKEN rotation")
    rotate_relay_token(s)
    print("== 3 backup -> restore")
    backup_restore(s)
    leaks = [n for n in ("relay.log", "cloud.log", "node.log") if SECRET in s.log_text(n)]
    check("the secret is in no log", not leaks, leaks)
    print(f"{len(wt.fails)} failure(s)")
    sys.exit(len(wt.fails))


if __name__ == "__main__":
    main()
