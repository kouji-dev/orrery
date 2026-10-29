"""`orrery attach <url>` on a node that holds no session, through ConPTY
(readiness entry 121; harness/docs/running-locally.md section 12).

A real `orrery node run` (fixture provider), its first session ended over
`/control`, then:

  -p / --json   refused, exit 2, the forms that work (`?session=new` first)
  A             the picker (no session, `new` offered); Enter starts one;
                a fixture turn is drawn
  B             a second terminal attaches to the same URL: the node now
                holds a session, so it joins it (no picker) and its turn is
                drawn in A too
  C             on an empty node again, `q` leaves with exit 0

    pip install pywinpty pyte
    python .claude/skills/manual-testing/scripts/attach_picker.py <orrery.exe> [cols]

Each check prints PASS / FAIL; the exit code is the number of failures. The
binary is copied first; every process this starts is stopped by its own
handle.
"""
import json, os, shutil, subprocess, sys, tempfile, time, urllib.request
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from sub_agents import Tui
REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", ".."))
STREAMS = os.path.join(REPO, "harness", "clients", "conformance", "streams")
TAIL = "three crates: proto, provider and kernel."
BIN = sys.argv[1]
COLS = int(sys.argv[2]) if len(sys.argv) > 2 else 80
sys.stdout.reconfigure(encoding="utf-8")
out = tempfile.mkdtemp(prefix=f"orrery-pick{COLS}-")
exe = os.path.join(out, "orrery-pickcheck.exe"); shutil.copy2(BIN, exe)
home, ws = os.path.join(out, "home"), os.path.join(out, "ws")
for d in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws): os.makedirs(d, exist_ok=True)
shutil.copytree(os.path.join(os.path.dirname(BIN), "extensions"), os.path.join(home, ".orrery", "extensions"), dirs_exist_ok=True)  # ours live in the home's .orrery/extensions (decision 0069)
env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"), COMPUTERNAME="pick-check", COLUMNS=str(COLS))
for k in ("ORRERY_ENDPOINT", "ORRERY_NODE_TOKEN"): env.pop(k, None)
run = lambda *a: subprocess.run([exe, "--workspace", ws, *a], env=env, capture_output=True, text=True, check=False)
run("trust", "grant", ws)
fails = []
def check(label, ok, detail=""):
    print(f"{'PASS' if ok else 'FAIL'}  {label}" + (f"\n    {detail}" if not ok and detail else "")); 
    if not ok: fails.append(label)
def control(http, body):
    req = urllib.request.Request(http + "/control", data=json.dumps(body).encode(), headers={"content-type": "application/json"})
    return json.loads(urllib.request.urlopen(req, timeout=10).read() or b"{}")
args = [exe, "--workspace", ws, "--state-dir", os.path.join(ws, ".orrery")]
for _ in range(6): args += ["--provider", "fixture:" + os.path.join(STREAMS, "text-turn.jsonl")]
node = subprocess.Popen(args + ["node", "run"], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=open(os.path.join(out, "node.log"), "a"))
print("node pid", node.pid)
pipe_ep = node.stdout.readline().decode().strip(); http = node.stdout.readline().decode().strip()
print("endpoints", pipe_ep, http)
log = open(os.path.join(out, "screens.txt"), "w", encoding="utf-8")
tuis = []
def dump(name, t):
    log.write(f"=== {name} @ {time.time()-t.t0:.1f}s\n{t.text()}\n"); log.flush()
try:
    lst = control(http, {"t": "sessions.list", "id": "l1"})
    for s in lst.get("sessions", []):
        print("end", s["id"], control(http, {"t": "sessions.end", "id": "e1", "session": s["id"]}))
    lst = control(http, {"t": "sessions.list", "id": "l2"})
    check("node holds no session", lst.get("sessions") == [], lst)
    p = run("attach", http, "-p", "hello")
    check("-p refuses, exit 2", p.returncode == 2 and "holds no session" in p.stderr and "session=new" in p.stderr, (p.returncode, p.stderr[-600:]))
    print("--- -p stderr:\n" + p.stderr)
    j = run("--json", "attach", http)
    body = json.loads(j.stdout.strip().splitlines()[0]) if j.stdout.strip() else {}
    check("--json refuses, exit 2, one JSON object", j.returncode == 2 and body.get("reason") == "no_session", (j.returncode, j.stdout, j.stderr[-300:]))
    print("--- --json stdout:\n" + j.stdout)
    A = Tui([exe, "--workspace", ws, "attach", http], env, COLS, 30, log); tuis.append(A)
    check("A: picker drawn (holds no session, new offered)", A.wait_until(lambda: "attach to [new]" in A.text(), 20), A.text())
    dump("A picker", A); print("--- A picker:\n" + "\n".join(l for l in A.lines() if l))
    A.proc.write("\r")
    check("A: Enter starts a session, TUI drawn", A.wait_until(lambda: "attach to [new]" not in A.text() and len(A.text().strip()) > 40, 20), A.text())
    A.pump(1.5); dump("A tui", A)
    lst = control(http, {"t": "sessions.list", "id": "l3"})
    check("node now lists one session", len(lst.get("sessions", [])) == 1, lst)
    A.proc.write("what is in here?"); A.pump(0.5); A.proc.write("\r")
    flat = lambda t: " ".join(t.text().split())  # noqa: E731  (the reply wraps at 40 columns)
    check("A: fixture turn drawn", A.wait_until(lambda: TAIL in flat(A), 30), A.text()[-800:])
    dump("A turn", A)
    B = Tui([exe, "--workspace", ws, "attach", http], env, COLS, 30, log); tuis.append(B)
    B.wait_until(lambda: len(B.text().strip()) > 40, 20); B.pump(2); dump("B first", B)
    print("--- B first screen:\n" + "\n".join(l for l in B.lines() if l))
    if "attach to [new]" in B.text():
        print("B shows picker"); B.proc.write("1\r"); B.pump(3)
    B.proc.write("and now?"); B.pump(0.5); B.proc.write("\r")
    check("B: joined A's session, its turn drawn in A and B", B.wait_until(lambda: B.text().count("three crates") >= 1, 30) and A.wait_until(lambda: "and now?" in A.text(), 15), (B.text()[-600:], A.text()[-600:]))
    lst = control(http, {"t": "sessions.list", "id": "l4"})
    check("still one session (B joined, did not create)", len(lst.get("sessions", [])) == 1, lst)
    dump("A end", A); dump("B end", B)
    # Raw stream: count full clears during the picker to see flicker
    raw = "".join(x if isinstance(x, str) else x.decode("utf-8", "replace") for x in A.raw)
    print("A raw clears (\x1b[2J):", raw.count("\x1b[2J"))
    # q leaves
    lst = control(http, {"t": "sessions.end", "id": "e2", "session": lst["sessions"][0]["id"]})
    C = Tui([exe, "--workspace", ws, "attach", http], env, COLS, 30, log); tuis.append(C)
    C.wait_until(lambda: "attach to [new]" in C.text(), 20)
    C.proc.write("q\r"); time.sleep(2); C.pump(0.5)
    check("C: q leaves with exit 0", not C.proc.isalive() and C.proc.exitstatus == 0, (C.proc.isalive(), getattr(C.proc, "exitstatus", None), C.text()))
finally:
    for t in tuis:
        try: t.proc.terminate(force=True)
        except Exception: pass
    if node.poll() is None: node.kill(); node.wait()
    log.close()
print(f"{len(fails)} failure(s); screens in {out}")
sys.exit(len(fails))
