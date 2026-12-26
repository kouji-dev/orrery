"""A Linux machine joined to the relay on this computer (plan 57 S1 and S2, decision 0161): the second computer
is a Docker container set up as a machine somewhere else.

The network, as another computer would have it:
- the container is on a Docker network of its own, with its own address and host name; it shares no file and no
  loopback with this computer (checked: this computer's ports do not answer on the container's `127.0.0.1`);
- it reaches the cloud and the relay by a name (`orrery-relay.localhost`), over that network and out through
  Docker's gateway, as a machine reaches a relay on the internet. Here the name is this computer (a `.localhost`
  name is loopback on Windows, so the two servers stay on loopback and no firewall is asked); in the container it
  is mapped to this computer's address (`--add-host <name>:host-gateway`);
- the relay speaks TLS with a certificate for that name, signed by a development authority the container is told
  to trust (`[cloud] tls_ca`), as a relay with a real certificate would be trusted without it.

Checks:
- the container's address, the name's address there, and no answer on its loopback;
- it joins by device code, approved on this computer; its node dials the relay;
- `orrery machines` here lists it `online`, `os` linux, beside this computer's own node;
- `--bridge` (plan 57 S2): `orrery node --stdio --machine` opens a terminal on it through the relay: `uname` says
  Linux and `hostname` says the container's; `orrery node status --json` there says `joined`.

    pip install pywinpty pyte
    python harness/core/crates/orrery-cli/tests/conpty/relay_docker.py [--linux-bin path] [--bridge] [--keep]

Needs Docker, and `orrery`, `orrery-cloud`, `orrery-relay` built with the staged extensions (`cargo xtask
dev-extensions --shipped --no-install`, `cargo build -p orrery-cloud -p orrery-relay`). The container, its network
and the stack are removed at the end. Each check prints PASS / FAIL; the exit code is the number of failures.

Limits: one computer, so no real network, router or firewall is crossed; the cloud itself is plain http (only
the relay has TLS in this stack); Linux, not macOS.
"""
import argparse
import base64
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from linux_orrery import REPO, linux_orrery  # noqa: E402

STACK = os.path.join(REPO, "scripts", "stack", "stack.py")
NAME = "orrery-relay.localhost"
IMAGE = "orrery-relay-test"
DOCKERFILE = """FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates git openssh-server && rm -rf /var/lib/apt/lists/* \\
 && useradd -m -s /bin/bash dev && mkdir -p /run/sshd /home/dev/.ssh && chmod 700 /home/dev/.ssh && chown -R dev:dev /home/dev/.ssh \\
 && printf 'PasswordAuthentication no\\nPermitRootLogin no\\n' >> /etc/ssh/sshd_config
COPY orrery /usr/local/bin/orrery
RUN chmod 755 /usr/local/bin/orrery
WORKDIR /home/dev
EXPOSE 22
CMD ["/usr/sbin/sshd", "-D", "-e"]
"""


def run(args, **kw):
    return subprocess.run(args, capture_output=True, text=True, encoding="utf-8", errors="replace", **kw)


def stack(*args, check=True):
    r = run([sys.executable, STACK, *args])
    if check and r.returncode != 0:
        sys.exit(f"stack.py {' '.join(args)} failed:\n{(r.stdout + r.stderr)[-1500:]}")
    return r


class Stack:
    """The cloud, the relay (TLS, named `NAME`) and this computer's node, on loopback, in `dir`."""

    def __init__(self, dir):
        self.dir = dir
        stack("up", "--no-build", "--tls", "--advertise", NAME, "--dir", dir)
        with open(os.path.join(dir, "state.json"), encoding="utf-8") as f:
            self.state = json.load(f)
        self.cloud, self.relay, self.ca = self.state["cloud_url"], self.state["relay_url"], self.state["tls_ca"]
        self.ports = self.cloud.rsplit(":", 1)[1], self.relay.rsplit(":", 1)[1]
        self.home = os.path.join(dir, "home")
        self.orrery = os.path.join(dir, "bin", "orrery-stack.exe")

    def env(self):
        return dict(os.environ, HOME=self.home, USERPROFILE=self.home, ProgramData=os.path.join(self.home, "ProgramData"),
                    NO_COLOR="1", ORRERY_NO_AUTOSTART="1")

    def cli(self, *args, **kw):
        return run([self.orrery, "--workspace", os.path.join(self.dir, "ws"), *args], env=self.env(), **kw)

    def machines(self):
        try:
            return json.loads(self.cli("machines", "--json").stdout)
        except ValueError:
            return {}

    def down(self):
        stack("down", "--dir", self.dir, check=False)


def image(linux_bin, out):
    ctx = os.path.join(out, "image")
    os.makedirs(ctx, exist_ok=True)
    shutil.copy2(linux_bin, os.path.join(ctx, "orrery"))
    with open(os.path.join(ctx, "Dockerfile"), "w", newline="\n") as f:
        f.write(DOCKERFILE)
    r = run(["docker", "build", "-q", "-t", IMAGE, ctx])
    if r.returncode != 0:
        sys.exit(f"the container's image did not build: {r.stderr[-800:]}")


class Net:
    """A Docker network of its own: the other computer's network."""

    def __init__(self):
        self.name = f"orrery-test-net-{os.getpid()}"
        r = run(["docker", "network", "create", "--driver", "bridge", self.name])
        if r.returncode != 0:
            sys.exit(f"the network was not made: {r.stderr[-400:]}")

    def remove(self):
        run(["docker", "network", "rm", self.name])


class Box:
    """A Linux container on `net`: its own address and host name; `NAME` is this computer, reached over the network.
    `ssh_port`: its sshd published on this computer's loopback (plan 57 S4)."""

    def __init__(self, st, net, name, ssh_port=None):
        self.st, self.name = st, name
        self.container = f"orrery-{name}-{os.getpid()}"
        publish = ["-p", f"127.0.0.1:{ssh_port}:22"] if ssh_port else []
        r = run(["docker", "run", "-d", "--rm", "--name", self.container, "--hostname", name, "--network", net.name,
                 "--add-host", f"{NAME}:host-gateway", *publish, IMAGE])
        if r.returncode != 0:
            sys.exit(f"the container did not start: {r.stderr[-400:]}")
        time.sleep(1.5)
        # The relay's development authority, trusted through the key (decision 0003), as the stack's own home does.
        run(["docker", "cp", st.ca, f"{self.container}:/home/dev/ca.pem"])
        self.root("sh", "-c", "chown dev:dev /home/dev/ca.pem")
        self.sh("sh", "-c", "mkdir -p ~/.orrery && printf '[cloud]\\ntls_ca = \"/home/dev/ca.pem\"\\n' >> ~/.orrery/config.toml")

    def sh(self, *args, detach=False, **kw):
        return run(["docker", "exec", *(["-d"] if detach else []), "-u", "dev", self.container, *args], **kw)

    def root(self, *args):
        return run(["docker", "exec", self.container, *args])

    def network(self):
        """Its address, what `NAME` is there, whether `NAME` answers on the relay's port, and whether its own
        loopback does (it must not: nothing of this computer is on the container's `127.0.0.1`)."""
        port = self.st.ports[1]
        probe = lambda host: self.sh("bash", "-c", f"exec 3<>/dev/tcp/{host}/{port}", timeout=15).returncode == 0
        return {"address": self.sh("hostname", "-i").stdout.strip(),
                "name": self.sh("sh", "-c", f"getent hosts {NAME} | cut -d' ' -f1").stdout.strip(),
                "reaches_relay": probe(NAME), "loopback_answers": probe("127.0.0.1")}

    def join(self):
        """`orrery node join` in the container, its code approved on this computer. The join's last JSON line."""
        p = subprocess.Popen(["docker", "exec", "-u", "dev", self.container, "orrery", "--json", "node", "join",
                              f"https://{NAME}:{self.st.ports[1]}", "--cloud", f"http://{NAME}:{self.st.ports[0]}",
                              "--name", self.name, "--no-autostart"],
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8", errors="replace")
        first = p.stdout.readline()
        try:
            code = json.loads(first)["user_code"]
        except (ValueError, KeyError):
            p.kill()
            return None, f"no device code: {first!r} {p.stderr.read()[-600:]}"
        approved = stack("approve", code, "--dir", self.st.dir, check=False)
        if approved.returncode != 0:
            p.kill()
            return None, f"approve failed: {(approved.stdout + approved.stderr)[-400:]}"
        try:
            out, err = p.communicate(timeout=60)
        except subprocess.TimeoutExpired:
            p.kill()
            return None, "still waiting a minute after the approval"
        rows = [json.loads(l) for l in out.splitlines() if l.strip().startswith("{")]
        return (rows[-1] if rows else {}), err[-600:]

    def node_up(self):
        return self.sh("orrery", "node", "up")

    def remove(self):
        run(["docker", "rm", "-f", self.container])


def online(st, name, seconds=40):
    """The machine's row once the cloud says `online`, else its last row (or None)."""
    row, end = None, time.time() + seconds
    while time.time() < end:
        row = next((m for m in st.machines().get("machines", []) if m.get("name") == name), None)
        if row and row.get("presence") == "online":
            return row
        time.sleep(1)
    return row


def bridged(st, machine, script="uname -s; hostname"):
    """What `sh -c <script>` prints in a terminal opened on `machine` through the relay (`orrery node --stdio
    --machine`, the connection the desktop app makes), and what the bridge said, for a failure."""
    p = subprocess.Popen([st.orrery, "node", "--stdio", "--machine", machine], env=st.env(), stdin=subprocess.PIPE,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8", errors="replace")

    def send(m):
        p.stdin.write(json.dumps(m) + "\n")
        p.stdin.flush()

    seen, said, done = "", "", False
    try:
        # As the desktop app's own client says hello (ade.py `Stdio`).
        send({"format": "json", "protocol": "1.0", "client": "relay-test"})
        send({"t": "terminal.open", "id": "o1", "command": "sh", "args": ["-c", script], "cwd": "/home/dev",
              "cols": 80, "rows": 24, "name": "probe"})
        end = time.time() + 30
        while time.time() < end and not done:
            line = p.stdout.readline()
            if not line:
                break
            said += line
            try:
                m = json.loads(line)
            except ValueError:
                continue
            if m.get("t") == "reply" and m.get("reqId") == "o1":
                tid = (m.get("value") or {}).get("terminal")
                if not tid:
                    break
                send({"t": "terminal.attach", "id": "a1", "terminal": tid})
            if m.get("t") == "terminal.output":
                seen += base64.b64decode(m.get("data", "")).decode("utf-8", "replace")
            done = m.get("t") == "terminal.exit"
    finally:
        try:
            p.stdin.close()
            p.wait(timeout=5)
        except Exception:
            p.kill()
    return seen, said[-900:] + p.stderr.read()[-600:]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--linux-bin", help="a Linux orrery already built (skips the Docker build)")
    ap.add_argument("--bridge", action="store_true", help="also open a terminal there through the relay (plan 57 S2)")
    ap.add_argument("--keep", action="store_true", help="leave the stack and the container up to look at")
    args = ap.parse_args()
    fails = []

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  relay: {label}")
        if not ok:
            fails.append(label)
            if detail:
                print("      " + str(detail).replace("\n", "\n      ")[:2500])

    out = tempfile.mkdtemp(prefix="orrery-relay-docker-")
    st = box = net = None
    try:
        image(args.linux_bin or linux_orrery(os.path.join(out, "linux")), out)
        st = Stack(os.path.join(out, "stack"))
        check("the cloud, the relay (TLS) and this computer's node are up",
              st.relay.startswith("https://" + NAME) and any(m.get("presence") == "online" for m in st.machines().get("machines", [])),
              f"{st.relay} {st.machines()}")
        net = Net()
        box = Box(st, net, "linux-box")
        n = box.network()
        print(f"      the container: address {n['address']}, {NAME} there is {n['name']}")
        check("the container has an address of its own", bool(n["address"]) and not n["address"].startswith("127."), n)
        check("the relay's name is another machine there, not its loopback", bool(n["name"]) and not n["name"].startswith("127."), n)
        check("it reaches the relay by that name", n["reaches_relay"], n)
        check("nothing of this computer answers on its loopback", not n["loopback_answers"], n)
        joined, err = box.join()
        check("it joins by device code over TLS, approved here", bool(joined and joined.get("machine_id")), err)
        up = box.node_up()
        check("its node starts", up.returncode == 0, (up.stdout + up.stderr)[-600:])
        row = online(st, "linux-box")
        check("orrery machines lists it online", bool(row) and row.get("presence") == "online", row or st.machines())
        check("as a Linux machine", bool(row) and str(row.get("os", "")).lower() == "linux", row)
        check("beside this computer's node", sum(m.get("presence") == "online" for m in st.machines().get("machines", [])) >= 2,
              st.machines())
        if args.bridge:
            all_ = st.machines()
            check("machines --json names the relay and marks this computer",
                  all_.get("relay") == NAME and sum(bool(m.get("this")) for m in all_.get("machines", [])) == 1, all_)
            seen, said = bridged(st, "linux-box")
            check("a terminal opened through the relay says Linux", "Linux" in seen, said)
            check("and runs on the container (its host name)", "linux-box" in seen, seen + said)
            status = box.sh("orrery", "--json", "node", "status")
            try:
                joined_as = json.loads(status.stdout).get("joined") or {}
            except ValueError:
                joined_as = {}
            check("node status there says it is joined, and to which relay", NAME in str(joined_as.get("relay", "")),
                  status.stdout[-400:] + status.stderr[-300:])
            unknown = run([st.orrery, "node", "--stdio", "--machine", "no-such-box"], env=st.env(), input="")
            check("an unknown machine is refused with the fix", unknown.returncode != 0 and "orrery machines" in unknown.stderr,
                  unknown.stderr[-400:])
    finally:
        if args.keep:
            print(f"kept: stack {st.dir if st else '-'}, container {box.container if box else '-'}")
        else:
            if box:
                box.remove()
            if net:
                net.remove()
            if st:
                st.down()
            shutil.rmtree(out, ignore_errors=True)
    print(f"\n{len(fails)} failed")
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
