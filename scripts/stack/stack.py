"""The whole Orrery platform on this machine, for development.

    python scripts/stack/stack.py up [--container] [--tls] [--no-build]
    python scripts/stack/stack.py status
    python scripts/stack/stack.py instance [--size cx22] [--install-url URL]
    python scripts/stack/stack.py down

`up` starts, each as its own process with its own copy of the binary:

  orrery-cloud   CLOUD_DEV=1, a file database under <dir>/data, a random
                 CLOUD_MASTER_KEY and CLOUD_METRICS_TOKEN (in <dir>/state.json)
  orrery-relay   on localhost, RELAY_TOKEN shared with the cloud
  orrery node    a host node, HOME=<dir>/home (never yours), joined to the
                 cloud with a device code that this script approves through
                 the API, run with the fixture provider (no paid call)

then signs you in: it prints a fresh magic link (open it, you are signed in to
the API; the web app is `pnpm -C cloud/web dev:stack`), and signs the stack's
own terminal in (`orrery login`, approved the same way), so

    $env:HOME = "<dir>/home"; $env:USERPROFILE = "<dir>/home"
    <dir>/bin/orrery-stack machines | sessions | attach <machine>/<session>

work at once. `--container` also writes `[node] sessions = "container"` with
the glibc stand-in image (harness/core/crates/orrery-cli/tests/docker-node)
and a Linux `orrery` (`--linux-bin`, or built in Docker into the volume
`orrery-stack-target`).

`--set section.key=value` writes keys into the node's config.toml (e.g.
`--set session.memory=256m --set permissions.shell=allow`, not `[node]`, which
`--container` writes), and `--node-env NAME=VALUE` gives the node a test knob
(`ORRERY_NODE_STATS_SECS`, `ORRERY_NODE_DISK_SECS`, `ORRERY_NODE_STALL_SECS`);
both also on `restart-node`, which the node needs to read a changed key.

`--tls` has the relay serve TLS itself (`RELAY_TLS_CERT` / `RELAY_TLS_KEY`)
with a dev CA and certificate from `orrery-relay gen-dev-cert` (<dir>/tls),
and has the node and the terminal trust that CA through the configuration key
`[cloud] tls_ca` in <dir>/home/.orrery/config.toml, and the cloud through
`CLOUD_TLS_CA` (its `/hint` calls): every relay URL is then `https://` / `wss://`.

`--fake-cloud` puts instances on the in-process fake Hetzner (and billing on
stripe-mock, `--stripe-port`); `--fake-boot wsl:<distro>` boots its servers as
systemd-nspawn machines inside that THROWAWAY WSL distro instead of Docker
containers (docs/stack-walkthrough.md "Instance rehearsal on WSL").

`--real-hetzner --public-url https://<public name>` puts instances on the
real Hetzner API (HETZNER_TOKEN read from the environment only), billing on
stripe-mock, the user data naming the public cloud and relay URLs (both must
be public and answer from here); `--dry-run` runs the same guards on the
in-process fake Hetzner with no boot and no token (`walkthrough.py instance
--real-hetzner`, docs/go-live.md B3).

`instance` (on a stack that is up) mints a cloud instance's one-time join as
`POST /instances` would, with no provider, and renders the instance's
cloud-init user data into <dir>/instance (`--size`, `--install-url`,
`--image`, `--instance-host` = the name a container reaches this machine by):
docs/stack-walkthrough.md "Instance join on Ubuntu".

Every PID is written to <dir>/state.json; `down` stops those PIDs only, after
checking each one still runs one of <dir>/bin's copies (never by name: the
CLI's image name is the installed Orrery app's too), and removes the Docker
containers the node labelled `orrery.stack=<dir name>`.

Standard library only. Ports: --cloud-port 8787, --relay-port 8790 (a busy
one is replaced by a free one, and said).
"""
import argparse
import base64
import hashlib
import json
import os
import re
import secrets
import shutil
import socket
import ssl
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
STREAMS = os.path.join(REPO, "harness", "clients", "conformance", "streams")
STANDIN_DIR = os.path.join(REPO, "harness", "core", "crates", "orrery-cli", "tests", "docker-node")
STANDIN = "orrery-stack:standin"
EXE = ".exe" if os.name == "nt" else ""
RELAY_TOKEN = "dev-relay-token"
EMAIL = "dev@orrery.local"
MAGIC = re.compile(r"(https?://[^\s\"']+/api/v1/auth/magic/verify\?token=[A-Za-z0-9_\-]+)")
LABEL = "orrery.stack"
# `up --fake-cloud`: where the stand-ins listen (walkthrough.py instance starts them).
FAKE = {"hetzner": 8933, "stripe": 12111, "registry": 5055, "release": 8871,
        "boot_image": "orrery-ubu-cloudinit:24.04", "webhook_secret": "whsec_rehearsal"}
# `--fake-boot wsl:<distro>`: the gateway address every server reaches the
# registry, the release and (forwarded) the cloud and the relay by
# (cloud/server/src/fake_hetzner_wsl.sh).
WSL_GW = "10.77.255.1"
WSL_SCRIPT = os.path.join(REPO, "cloud", "server", "src", "fake_hetzner_wsl.sh")
WSL_SCRIPT_PATH = "/usr/local/lib/orrery-fakehz/fakehz.sh"


def wsl_distro(boot):
    """`wsl:<distro>` -> the distro, else None."""
    return boot.split(":", 1)[1] if boot and boot.startswith("wsl:") else None


def wsl_script(distro, *args, input=None, timeout=600, check=False):
    """`fake_hetzner_wsl.sh <args>` as root in the throwaway distro (installed
    first, as the fake Hetzner installs it; `--exec`: no shell mangles a path)."""
    with open(WSL_SCRIPT, "rb") as f:
        body = f.read().replace(b"\r", b"")
    subprocess.run(["wsl.exe", "-d", distro, "-u", "root", "--exec", "sh", "-c",
                    f"mkdir -p {os.path.dirname(WSL_SCRIPT_PATH)} && cat > {WSL_SCRIPT_PATH}"],
                   input=body, capture_output=True, check=True, timeout=60)
    r = subprocess.run(["wsl.exe", "-d", distro, "-u", "root", "--exec", "bash", WSL_SCRIPT_PATH, *args],
                       input=input, capture_output=True, text=True, encoding="utf-8", errors="replace",
                       timeout=timeout, check=False)
    if check and r.returncode != 0:
        die(f"wsl {distro} {' '.join(args[:2])} failed: {(r.stderr + r.stdout)[-600:]}")
    return r


# ------------------------------------------------------------------ helpers

def say(msg):
    print(msg, flush=True)


def die(msg):
    print(f"stack: {msg}", file=sys.stderr, flush=True)
    sys.exit(1)


def target_dir():
    if os.environ.get("CARGO_TARGET_DIR"):
        return os.environ["CARGO_TARGET_DIR"]
    r = subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps"], cwd=REPO,
                       capture_output=True, text=True, check=False)
    if r.returncode != 0:
        die(f"cargo metadata failed: {r.stderr[-400:]}")
    return json.loads(r.stdout)["target_directory"]


def port_free(port):
    s = socket.socket()
    try:
        s.bind(("127.0.0.1", port))
        return True
    except OSError:
        return False
    finally:
        s.close()


def lan_problem(a):
    """Why `--lan <address>` cannot be used, or None: it must be an address of this computer."""
    if a.advertise:
        return "--lan and --advertise: one of the two (an address others reach, or a name that is this computer here)"
    if a.container or a.fake_cloud or a.real_hetzner:
        return "--lan goes with the host node only: leave --container, --fake-cloud and --real-hetzner out"
    probe = socket.socket()
    try:
        probe.bind((a.lan, 0))
    except OSError as e:
        return (f"--lan {a.lan}: not an address of this computer ({e}). Use the IPv4 address `ipconfig` "
                "(Windows) or `ipconfig getifaddr en0` (macOS) shows for your network")
    finally:
        probe.close()
    if a.lan.startswith("127.") or a.lan in ("localhost", "0.0.0.0"):
        return f"--lan {a.lan}: another computer cannot reach that; use this computer's address on the network"
    return None


def advertise_problem(a):
    """Why `--advertise <name>` cannot be used, or None: the name must be this computer, here."""
    if a.container or a.fake_cloud or a.real_hetzner:
        return "--advertise goes with the host node only: leave --container, --fake-cloud and --real-hetzner out"
    try:
        addresses = {i[4][0] for i in socket.getaddrinfo(a.advertise, None)}
    except OSError as e:
        return (f"--advertise {a.advertise}: this computer does not resolve it ({e}). A name ending in `.localhost` "
                "resolves to this computer without any setup, e.g. orrery-relay.localhost")
    if not all(x.startswith("127.") or x == "::1" for x in addresses):
        return (f"--advertise {a.advertise}: here it is {', '.join(sorted(addresses))}, not this computer's loopback, "
                "where the two servers listen. Use a `.localhost` name, or --lan <address> to listen on the network")
    return None


def free_port(preferred):
    if port_free(preferred):
        return preferred
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    p = s.getsockname()[1]
    s.close()
    say(f"  port {preferred} is busy; using {p}")
    return p


def public_url_problem(url, schemes=("https",)):
    """Why a real Hetzner VM could not reach `url`, or None. A VM on the
    internet reaches only a public name or address: loopback, private,
    link-local, CGNAT and `.local`/`.internal` names are refused, and so is a
    name that does not resolve or resolves to any such address."""
    import ipaddress  # noqa: PLC0415
    try:
        u = urllib.parse.urlsplit(url or "")
    except ValueError as e:
        return f"`{url}` is not a URL ({e})"
    if u.scheme not in schemes or not u.hostname:
        return f"`{url}`: write {' or '.join(s + '://' for s in schemes)}<public host>"
    host = u.hostname.lower().rstrip(".")
    if host == "localhost" or host.endswith((".localhost", ".local", ".internal", ".lan", ".home.arpa")):
        return f"`{host}` is a local name: a Hetzner VM cannot reach it"
    try:
        addrs = {ipaddress.ip_address(host)}
    except ValueError:
        try:
            addrs = {ipaddress.ip_address(i[4][0].split("%")[0])
                     for i in socket.getaddrinfo(host, u.port or 443, proto=socket.IPPROTO_TCP)}
        except OSError as e:
            return f"`{host}` does not resolve here ({e}): a public DNS name is needed"
    bad = sorted(str(a) for a in addrs if not a.is_global)
    if bad:
        return (f"`{host}` is {', '.join(bad)}, a loopback or private address: a Hetzner VM cannot reach it. "
                "Point a public name at this stack (a tunnel or a reverse proxy on a public server)")
    return None


def http(method, url, body=None, token=None, follow=True, cookie=None):
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(url, data=data, method=method)
    if data is not None:
        req.add_header("Content-Type", "application/json")
    if token:
        req.add_header("Authorization", f"Bearer {token}")
    if cookie:
        req.add_header("Cookie", cookie)
    opener = urllib.request.build_opener() if follow else urllib.request.build_opener(NoRedirect)
    try:
        with opener.open(req, timeout=15) as r:
            raw = r.read()
            return r.status, (json.loads(raw) if raw and raw[:1] in b"[{" else raw.decode()), r.headers
    except urllib.error.HTTPError as e:
        raw = e.read()
        try:
            return e.code, json.loads(raw), e.headers
        except ValueError:
            return e.code, raw.decode(errors="replace"), e.headers


def rmtree(path):
    """Remove a tree, read-only files too (git's objects on Windows); a
    half-removed `.git` would make git find the repository above it."""
    def writable(func, p, _exc):
        os.chmod(p, 0o700)
        func(p)
    if os.path.exists(path):
        shutil.rmtree(path, onexc=writable) if sys.version_info >= (3, 12) else shutil.rmtree(path, onerror=writable)
    if os.path.exists(path):
        die(f"could not remove {path}; is something still using it?")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


def wait_http(url, seconds=60, cafile=None):
    end = time.time() + seconds
    ctx = ssl.create_default_context(cafile=cafile) if cafile else None
    while time.time() < end:
        try:
            with urllib.request.urlopen(url, timeout=2, context=ctx) as r:
                if r.status < 300:
                    return
        except Exception:
            pass
        time.sleep(0.25)
    die(f"{url} did not come up in {seconds}s")


def spawn(args, env, log_path, cwd=REPO):
    """A process of its own, outliving this script; its output to `log_path`."""
    log = open(log_path, "ab")
    kw = {}
    if os.name == "nt":
        kw["creationflags"] = 0x00000008 | 0x00000200  # DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    else:
        kw["start_new_session"] = True
    return subprocess.Popen(args, env=env, cwd=cwd, stdin=subprocess.DEVNULL, stdout=log,
                            stderr=subprocess.STDOUT, **kw)


def exe_of(pid):
    """The executable path of a running PID, or None."""
    if os.name == "nt":
        r = subprocess.run(["powershell", "-NoProfile", "-Command",
                            f"(Get-Process -Id {int(pid)} -ErrorAction SilentlyContinue).Path"],
                           capture_output=True, text=True, check=False)
        return r.stdout.strip() or None
    try:
        return os.readlink(f"/proc/{int(pid)}/exe")
    except OSError:
        r = subprocess.run(["ps", "-o", "comm=", "-p", str(pid)], capture_output=True, text=True, check=False)
        return r.stdout.strip() or None


def stop_pid(pid, bin_dir):
    path = exe_of(pid)
    if not path:
        return "gone"
    if os.path.normcase(os.path.dirname(os.path.abspath(path))) != os.path.normcase(os.path.abspath(bin_dir)):
        return f"left alone (pid {pid} now runs {path})"
    if os.name == "nt":
        subprocess.run(["taskkill", "/PID", str(int(pid)), "/T", "/F"], capture_output=True, check=False)
    else:
        try:
            os.kill(int(pid), 15)
        except OSError:
            pass
    return "stopped"


# ------------------------------------------------------------------ the stack

class Stack:
    def __init__(self, d):
        self.dir = os.path.abspath(d)
        self.bin = os.path.join(self.dir, "bin")
        self.home = os.path.join(self.dir, "home")
        self.logs = os.path.join(self.dir, "logs")
        self.ws = os.path.join(self.dir, "ws")
        self.state_file = os.path.join(self.dir, "state.json")
        self.state = {}
        if os.path.isfile(self.state_file):
            with open(self.state_file, encoding="utf-8") as f:
                self.state = json.load(f)

    def save(self):
        os.makedirs(self.dir, exist_ok=True)
        with open(self.state_file, "w", encoding="utf-8") as f:
            json.dump(self.state, f, indent=2)
        try:
            os.chmod(self.state_file, 0o600)
        except OSError:
            pass

    @property
    def orrery(self):
        return os.path.join(self.bin, "orrery-stack" + EXE)

    def env(self, **extra):
        e = dict(os.environ, HOME=self.home, USERPROFILE=self.home,
                 ProgramData=os.path.join(self.home, "ProgramData"), COMPUTERNAME="stack-node",
                 # `node join` starts the node and registers it at login unless told not to: the registration is
                 # the person's account's (a scheduled task on Windows), not this home's, and `up` starts the node
                 # itself. Without this the stack left a logon task behind and its own `node run` found a node.
                 HOSTNAME="stack-node", NO_COLOR="1", ORRERY_NO_AUTOSTART="1")
        for k in ("ORRERY_ENDPOINT", "ORRERY_NODE_TOKEN", "ORRERY_TOKEN", "ORRERY_CLOUD_TOKEN"):
            e.pop(k, None)
        e.update(extra)
        return e

    def cli(self, *args, check=True, **kw):
        r = subprocess.run([self.orrery, "--workspace", self.ws, *args], env=self.env(), capture_output=True,
                           text=True, check=False, **kw)
        if check and r.returncode != 0:
            die(f"orrery {' '.join(args)} failed ({r.returncode}):\n{r.stderr[-800:]}")
        return r

    def api(self, method, path, body=None, token=None):
        return http(method, f"{self.state['cloud_url']}/api/v1{path}", body, token or self.state.get("web_token"))

    def log_text(self, name):
        p = os.path.join(self.logs, name)
        if not os.path.isfile(p):
            return ""
        with open(p, encoding="utf-8", errors="replace") as f:
            return f.read()

    def magic_link(self, seen=0):
        """Ask for a sign-in mail; the dev mailer logs the link. Returns the link and
        the `orrery_signin` cookie it is bound to (it works only with that cookie)."""
        before = len(MAGIC.findall(self.log_text("cloud.log")))
        st, _, headers = self.api("POST", "/auth/magic/start", {"email": EMAIL}, token="-")
        if st != 202:
            die(f"magic link: HTTP {st}")
        m = re.search(r"orrery_signin=([^;]+)", " ".join(headers.get_all("Set-Cookie") or []))
        if not m:
            die("magic link: the cloud set no orrery_signin cookie")
        end = time.time() + 15
        while time.time() < end:
            links = MAGIC.findall(self.log_text("cloud.log"))
            if len(links) > before:
                return links[-1], f"orrery_signin={m.group(1)}"
            time.sleep(0.2)
        die("the cloud did not log a sign-in link (is CLOUD_DEV=1?)")

    def sign_in(self):
        """A web session for this script: a magic link opened (a page with a
        "Sign in" button), its form posted, the session cookie kept as a bearer."""
        link, cookie = self.magic_link()
        public = (self.state.get("real_hetzner") or {}).get("public_url")
        if public and link.startswith(public):
            # CLOUD_BASE_URL is the public name the VM uses; this script talks to the cloud directly.
            link = self.state["cloud_url"] + link[len(public):]
        st, page, _ = http("GET", link, follow=False, cookie=cookie)
        if st != 200 or 'action="/api/v1/auth/magic/verify"' not in str(page):
            die(f"magic link page gave {st}: {str(page)[:200]}")
        token = urllib.parse.parse_qs(urllib.parse.urlsplit(link).query)["token"][0]
        req = urllib.request.Request(link.split("?", 1)[0], method="POST",
                                     data=urllib.parse.urlencode({"token": token}).encode())
        req.add_header("Content-Type", "application/x-www-form-urlencoded")
        req.add_header("Cookie", cookie)
        try:
            with urllib.request.build_opener(NoRedirect).open(req, timeout=15) as r:
                st, headers = r.status, r.headers
        except urllib.error.HTTPError as e:
            st, headers = e.code, e.headers
        cookie = " ".join(headers.get_all("Set-Cookie") or [])
        m = re.search(r"orrery_session=([^;]+)", cookie)
        if not m:
            die(f"magic link verify gave {st} and no session cookie")
        self.state["web_token"] = m.group(1)
        self.save()

    def enrolment(self, cloud_url):
        """The node home's `cloud.json` when it is valid for this Cloud, else None."""
        try:
            with open(os.path.join(self.home, ".orrery", "node", "cloud.json"), encoding="utf-8") as f:
                v = json.load(f)
        except (OSError, ValueError):
            return None
        if not isinstance(v, dict) or not v.get("cloud_url") or not v.get("machine_id"):
            return None
        return v if v["cloud_url"].rstrip("/") == cloud_url.rstrip("/") else None

    def approve_pairing(self, args, what):
        """Run `orrery <args> --json`, read its user code, approve it through the API, wait."""
        p = subprocess.Popen([self.orrery, "--workspace", self.ws, "--json", *args], env=self.env(),
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        first = p.stdout.readline()
        try:
            code = json.loads(first)["user_code"]
        except (ValueError, KeyError):
            p.kill()
            die(f"{what}: no device code ({first!r}; {p.stderr.read()[-400:]})")
        st, body, _ = self.api("GET", f"/pair/code/{code}")
        if st != 200:
            p.kill()
            die(f"{what}: /pair/code answered {st} {body}")
        st, body, _ = self.api("POST", "/pair/approve", {"user_code": code})
        if st >= 300:
            p.kill()
            die(f"{what}: approve answered {st} {body}")
        try:
            out, err = p.communicate(timeout=60)
        except subprocess.TimeoutExpired:
            p.kill()
            die(f"{what}: still waiting a minute after approval")
        if p.returncode != 0:
            die(f"{what} failed ({p.returncode}): {err[-600:]}")
        rest = [json.loads(l) for l in out.splitlines() if l.strip().startswith("{")]
        return code, (rest[-1] if rest else {})

    def approve(self, code):
        """Approve a device code another computer printed (`orrery node join`, `orrery login`), as the web app's
        Approve does, with this script's own session."""
        if not self.state.get("cloud_url") or not self.state.get("web_token"):
            die("no stack is up here: run `up` first (with --lan <this computer's address> for another computer)")
        if not code:
            die("approve which code? python scripts/stack/stack.py approve <CODE>")
        st, body, _ = self.api("GET", f"/pair/code/{code}")
        if st != 200:
            die(f"the cloud does not know the code {code} (HTTP {st} {body}): it expires after a few minutes, "
                "run the command on the other computer again")
        st, body, _ = self.api("POST", "/pair/approve", {"user_code": code})
        if st >= 300:
            die(f"approve answered {st} {body}")
        say(f"approved {code}: {body if body else 'ok'}")

    # -------------------------------------------------------------- up

    def up(self, a):
        if a.real_hetzner:
            self.real_guard(a)  # before anything is built or started
        if a.lan:
            why = lan_problem(a)
            if why:
                die(why)
        elif a.advertise:
            why = advertise_problem(a)
            if why:
                die(why)
        if self.state.get("pids"):
            alive = [p for p in self.state["pids"].values() if exe_of(p)]
            if alive:
                die(f"the stack in {self.dir} is up (pids {alive}); `down` first")
        if not a.keep:
            # A fresh stack: a machine joined twice would be two `stack-node`s.
            for d in ("data", "home", "ws", "origin.git", "logs", "state", "workspaces"):
                rmtree(os.path.join(self.dir, d))
        for d in (self.bin, self.logs, os.path.join(self.dir, "data"), os.path.join(self.home, ".orrery"),
                  os.path.join(self.home, "ProgramData")):
            os.makedirs(d, exist_ok=True)
        target = target_dir()
        if not a.no_build:
            say("building orrery, orrery-relay, orrery-cloud ...")
            r = subprocess.run(["cargo", "build", "-p", "orrery-cli", "-p", "orrery-relay", "-p", "orrery-cloud"],
                               cwd=REPO, check=False)
            if r.returncode != 0:
                die("cargo build failed")
            r = subprocess.run(["cargo", "xtask", "dev-extensions", "--shipped", "--no-install"], cwd=REPO, check=False)
            if r.returncode != 0:
                die("cargo xtask dev-extensions failed")
        for src, dst in (("orrery", "orrery-stack"), ("orrery-relay", "orrery-relay-stack"),
                         ("orrery-cloud", "orrery-cloud-stack")):
            shutil.copy2(os.path.join(target, "debug", src + EXE), os.path.join(self.bin, dst + EXE))
        # Decision 0069: the node's extensions live in its home's .orrery/extensions;
        # each staged id is replaced, anything else installed there is kept.
        staged = os.path.join(target, "debug", "extensions")
        if not os.path.isdir(staged):
            die(f"no staged extensions at {staged}: run `cargo xtask dev-extensions --shipped --no-install`")
        installed = os.path.join(self.home, ".orrery", "extensions")
        for ext in os.listdir(staged):
            rmtree(os.path.join(installed, ext))
            shutil.copytree(os.path.join(staged, ext), os.path.join(installed, ext))

        cloud_port = free_port(a.cloud_port)
        relay_port = free_port(a.relay_port)
        # `--lan <address>`: another computer on this network reaches the cloud and the relay at that address;
        # both then listen on every interface. Without it nothing listens off this machine.
        # `--advertise <name>`: a name that is this computer here (a `*.localhost` name resolves to loopback) and that
        # another machine maps to this computer's address (a container: `--add-host <name>:host-gateway`). The two
        # servers stay on loopback; every URL a client is told carries the name, as a real relay's would.
        host, bind = (a.lan, "0.0.0.0") if a.lan else (a.advertise or "127.0.0.1", "127.0.0.1")
        cloud_url = f"http://{host}:{cloud_port}"
        scheme = "https" if a.tls else "http"
        relay_url = f"{scheme}://{host}:{relay_port}"
        tls_dir = os.path.join(self.dir, "tls")
        tls_args, ca = [], None
        if a.tls:
            # The certificate names what clients dial: the advertised name or address, beside this machine's own.
            names = ",".join(dict.fromkeys([host, "localhost", "127.0.0.1"]))
            r = subprocess.run([os.path.join(self.bin, "orrery-relay-stack" + EXE), "gen-dev-cert", "--out", tls_dir,
                                "--host", names], capture_output=True, text=True, check=False)
            if r.returncode != 0:
                die(f"orrery-relay gen-dev-cert failed: {r.stderr[-400:]}")
            ca = os.path.join(tls_dir, "ca.pem")
            tls_args = ["--tls-cert", os.path.join(tls_dir, "cert.pem"), "--tls-key", os.path.join(tls_dir, "key.pem")]
            # The node and the terminal trust the dev CA through the key, not a variable (decision 0003).
            with open(os.path.join(self.home, ".orrery", "config.toml"), "a", encoding="utf-8") as f:
                f.write(f'\n[cloud]\ntls_ca = "{ca.replace(chr(92), "/")}"\n')
            say(f"tls           dev CA {ca} (cloud.tls_ca in {self.home}/.orrery/config.toml)")
        # `--keep` keeps the database, so it keeps the key that opens its vault too.
        kept = (self.state.get("cloud_vars") or {}) if a.keep else {}
        self.state = {"dir": self.dir, "cloud_url": cloud_url, "relay_url": relay_url, "pids": {},
                      "container": a.container, "tls_ca": ca,
                      "streams": [os.path.abspath(x) for x in a.stream] if a.stream else None,
                      "node_env": dict(kv.split("=", 1) for kv in (a.node_env or []))}
        self.save()

        say(f"orrery-cloud  {cloud_url}")
        # A real master key (not the dev one) and a metrics token: the vault
        # walkthrough rotates the key and drains the server (walkthrough.py vault).
        cloud_vars = dict(CLOUD_DEV="1", CLOUD_BIND=f"{bind}:{cloud_port}",
                          CLOUD_BASE_URL=a.web_url or cloud_url,
                          CLOUD_DATABASE_URL=os.path.join(self.dir, "data", "orrery-cloud.db"),
                          CLOUD_MASTER_KEY=kept.get("CLOUD_MASTER_KEY") or base64.b64encode(secrets.token_bytes(32)).decode(),
                          CLOUD_METRICS_TOKEN=kept.get("CLOUD_METRICS_TOKEN") or "stack-" + secrets.token_hex(12),
                          RELAY_TOKEN=RELAY_TOKEN,
                          CLOUD_RELAY_URL=f"{'wss' if a.tls else 'ws'}://{host}:{relay_port}",
                          CLOUD_RELAY_HTTP_URL=relay_url, CLOUD_RATE_LIMIT="1000",
                          RUST_LOG="orrery_cloud=info,info", NO_COLOR="1")
        if ca:
            # The cloud calls the relay's `/hint` over TLS too: it trusts the dev CA the same way.
            cloud_vars["CLOUD_TLS_CA"] = ca
        self.state["fake_boot"] = a.fake_boot if a.fake_cloud else None
        if a.fake_cloud:
            FAKE["stripe"] = a.stripe_port
            self.state["stripe_port"] = a.stripe_port
        if a.fake_cloud:
            cloud_vars.update(self.fake_cloud_env(a.fake_boot))
        if a.real_hetzner:
            cloud_vars.update(self.real_hetzner_env(a))
        # `--cloud-env`: e.g. CLOUD_PROVIDER=fake-hetzner, STRIPE_API_BASE (walkthrough.py instance).
        cloud_vars.update(dict(kv.split("=", 1) for kv in (a.cloud_env or [])))
        self.state["cloud_env"] = a.cloud_env or []
        self.state["cloud_vars"] = cloud_vars
        self.start_cloud()

        say(f"orrery-relay  {relay_url}")
        relay = spawn([os.path.join(self.bin, "orrery-relay-stack" + EXE), "--listen", f"{bind}:{relay_port}",
                       "--cloud", cloud_url, "--relay-token", RELAY_TOKEN, *tls_args],
                      dict(os.environ, RUST_LOG="orrery_relay=debug,info", NO_COLOR="1"),
                      os.path.join(self.logs, "relay.log"))
        self.state["pids"]["relay"] = relay.pid
        self.save()
        wait_http(f"{relay_url}/info", cafile=ca)
        rh = self.state.get("real_hetzner") or {}
        if rh and not rh["dry_run"]:
            self.check_public(rh)

        self.sign_in()
        say(f"signed in as {EMAIL} (the script's own web session)")

        # The node's home and repository.
        self.repo()
        self.cli("install", "ratatui", check=False)
        self.cli("trust", "grant", self.ws, check=False)
        if a.container:
            self.container_config(a)
        if a.set:
            self.set_keys(dict(kv.split("=", 1) for kv in a.set))
        enrolled = self.enrolment(cloud_url) if a.keep else None
        if enrolled:
            # `--keep` keeps the database and the home, so the machine is still there (decision 0025).
            self.state["machine_id"] = enrolled.get("machine_id") or self.state.get("machine_id")
            say(f"node already joined (kept home): machine {self.state['machine_id']}")
        else:
            code, joined = self.approve_pairing(["node", "join", relay_url, "--cloud", cloud_url, "--name", "stack-node"],
                                                "node join")
            self.state["machine_id"] = joined.get("machine_id")
            say(f"node joined: code {code} approved through the API, machine {self.state['machine_id']}")
        code, _ = self.approve_pairing(["login", relay_url, "--cloud", cloud_url, "--name", "stack terminal"], "login")
        say(f"terminal signed in: code {code} approved through the API")

        self.start_node(a)
        end = time.time() + 40
        presence = None
        while time.time() < end:
            st, body, _ = self.api("GET", f"/machines/{self.state['machine_id']}")
            presence = body.get("presence") if isinstance(body, dict) else None
            if presence in ("online", "needs"):
                break
            time.sleep(0.5)
        say(f"machine presence: {presence}")
        # A magic link works only in the browser that asked for it (security
        # review M3), so the person asks from the sign-in page; the dev mailer
        # logs the link to cloud.log.
        say("")
        say(f"  SIGN IN -> {a.web_url or self.state['cloud_url']}/sign-in  (email {EMAIL}; the link is logged to {os.path.join(self.logs, 'cloud.log')})")
        say("")
        say(f"  orrery    {self.orrery}   (HOME={self.home})")
        say(f"  logs      {self.logs}")
        say(f"  down      python scripts/stack/stack.py down --dir {self.dir}")
        if a.lan:
            say("")
            say(f"  ON THE OTHER COMPUTER (same network), with `orrery` installed:")
            say(f"    orrery node join {relay_url} --cloud {cloud_url} --name <a name>")
            say(f"  it prints a code; approve it here:")
            say(f"    python scripts/stack/stack.py approve <CODE> --dir {self.dir}")
            say(f"  the join then starts the node there and registers it at login (`--no-autostart` skips both;")
            say(f"  `orrery node down --uninstall` undoes it). Here: {self.orrery} machines")
            say(f"  If it cannot connect, this computer's firewall is closed for the two ports. As administrator:")
            say(f'    netsh advfirewall firewall add rule name="orrery stack" dir=in action=allow protocol=TCP '
                f"localport={cloud_port},{relay_port} profile=private")
            say(f"  While it is up, anyone on this network reaches this development cloud (no TLS, sign-in links in a")
            say(f"  log): a network you trust only, and `down` when done.")

    def cloud_cmd(self, *args, **overrides):
        """`orrery-cloud-stack <args>` with the stack's environment (and overrides)."""
        env = dict(os.environ, **(self.state.get("cloud_vars") or {}))
        rh = self.state.get("real_hetzner") or {}
        if not rh or rh.get("dry_run"):
            # A real token reaches the cloud only through `up --real-hetzner` (no dry run):
            # a HETZNER_TOKEN left in the shell must never turn a dev stack into real servers.
            env.pop("HETZNER_TOKEN", None)
        env.update(overrides)
        return [os.path.join(self.bin, "orrery-cloud-stack" + EXE), *args], env

    def start_cloud(self, **overrides):
        """Start orrery-cloud (again) with the stack's environment; `overrides`
        replace variables for this start only (e.g. CLOUD_MASTER_KEY)."""
        args, env = self.cloud_cmd(**overrides)
        cloud = spawn(args, env, os.path.join(self.logs, "cloud.log"))
        self.state["pids"]["cloud"] = cloud.pid
        self.save()
        wait_http(f"{self.state['cloud_url']}/healthz")
        return cloud

    def repo(self):
        """The node's workspace: a git repository with a bare `origin`."""
        if os.path.isfile(os.path.join(self.ws, ".git", "HEAD")):
            return
        rmtree(self.ws)
        origin = os.path.join(self.dir, "origin.git")
        os.makedirs(self.ws, exist_ok=True)
        git = lambda *args, cwd=self.ws: subprocess.run(["git", *args], cwd=cwd, capture_output=True,  # noqa: E731
                                                         text=True, check=True)
        git("init", "-q", "--bare", "-b", "main", origin, cwd=self.dir)
        git("init", "-q", "-b", "main")
        git("config", "user.email", "stack@orrery.local")
        git("config", "user.name", "Stack")
        with open(os.path.join(self.ws, "README.md"), "w") as f:
            f.write("# stack workspace\n")
        git("add", ".")
        git("commit", "-q", "-m", "first")
        git("remote", "add", "origin", origin)
        git("push", "-q", "origin", "main")

    def linux_bin(self, a):
        if a.linux_bin:
            return os.path.abspath(a.linux_bin)
        out = os.path.join(self.dir, "linux")
        os.makedirs(out, exist_ok=True)
        say("building a Linux orrery in Docker (rust:1.97-bookworm, volume orrery-stack-target) ...")
        r = subprocess.run(["docker", "run", "--rm", "-v", f"{REPO}:/src:ro", "-v", "orrery-stack-cargo:/usr/local/cargo/registry",
                            "-v", "orrery-stack-target:/target", "-v", f"{out}:/out", "-e", "CARGO_TARGET_DIR=/target",
                            "-w", "/src", "rust:1.97-bookworm", "sh", "-c",
                            "cargo xtask dev-extensions --shipped --no-install && cp /target/debug/orrery /out/orrery && cp -R /target/debug/extensions /out/"],
                           check=False, env=dict(os.environ, MSYS_NO_PATHCONV="1"))
        if r.returncode != 0:
            die("the Linux build failed")
        return os.path.join(out, "orrery")

    def container_config(self, a):
        r = subprocess.run(["docker", "build", "-q", "-t", STANDIN, STANDIN_DIR], capture_output=True, text=True, check=False)
        if r.returncode != 0:
            die(f"building the stand-in image failed: {r.stderr[-400:]}")
        toml = lambda p: p.replace("\\", "/")  # noqa: E731
        cfg = os.path.join(self.home, ".orrery", "config.toml")
        with open(cfg, "a", encoding="utf-8") as f:
            f.write(f'\n[node]\nsessions = "container"\nimage = "{STANDIN}"\n'
                    f'orrery_binary = "{toml(self.linux_bin(a))}"\nidle_minutes = {a.idle_minutes}\n'
                    f'workspaces = "{toml(os.path.join(self.dir, "workspaces"))}"\n')
        say(f"container node: image {STANDIN}, idle_minutes {a.idle_minutes}")

    def fake_cloud_env(self, boot="docker"):
        """`--fake-cloud`: instances on the fake Hetzner booting each server's
        user data under real cloud-init, billing on stripe-mock, the universal
        image and the release from local stand-ins. The ports are fixed;
        `walkthrough.py instance` starts what listens on them.

        `--fake-boot docker` (default): each server is a systemd + cloud-init
        container on Docker Desktop, reaching this machine as
        host.docker.internal. `--fake-boot wsl:<distro>`: each server is a
        systemd-nspawn machine of Ubuntu's cloud image inside that THROWAWAY
        distro, reaching this machine through the distro's gateway
        (fake_hetzner_wsl.sh), the release over https as the landing site."""
        fake = os.path.join(self.dir, "fake-hetzner")
        os.makedirs(fake, exist_ok=True)
        distro = wsl_distro(boot)
        host = WSL_GW if distro else "host.docker.internal"
        daemon = os.path.join(fake, "daemon.json")
        with open(daemon, "w", newline=chr(10)) as f:
            # The stand-in registry is plain HTTP; ghcr.io (the real image) is TLS.
            json.dump({"insecure-registries": [f"{host}:{FAKE['registry']}"]}, f)
        say(f"fake cloud    Hetzner 127.0.0.1:{FAKE['hetzner']} (boots "
            f"{'nspawn machines in WSL ' + distro if distro else FAKE['boot_image']}), "
            f"stripe-mock :{FAKE['stripe']}, registry {host}:{FAKE['registry']}, release {host}:{FAKE['release']}")
        env = {
            "CLOUD_PROVIDER": "fake-hetzner", "FAKE_HETZNER_BIND": f"127.0.0.1:{FAKE['hetzner']}",
            "FAKE_HETZNER_BOOT": boot if distro else f"docker:{FAKE['boot_image']}", "FAKE_HETZNER_DIR": fake,
            "FAKE_HETZNER_HOST_ALIAS": host, "FAKE_HETZNER_DOCKER_CONFIG": daemon,
            "FAKE_HETZNER_CREATE_DELAY_MS": "8000",
            # install.sh takes plain http only from loopback: the WSL gateway serves https.
            "CLOUD_INSTALL_URL": (f"https://{host}:{FAKE['release']}/install.sh" if distro
                                  else f"http://{host}:{FAKE['release']}/install.sh"),
            "CLOUD_IMAGE": f"{host}:{FAKE['registry']}/orrery-standin:1",
            "STRIPE_SECRET_KEY": "sk_test_123", "STRIPE_API_BASE": f"http://127.0.0.1:{FAKE['stripe']}",
            "STRIPE_WEBHOOK_SECRET": FAKE["webhook_secret"], "STRIPE_PRICES": "cx23=price_1,cx33=price_2,cx43=price_3",
        }
        if not distro:
            env["FAKE_HETZNER_LABEL"] = f"{LABEL}={os.path.basename(self.dir)}"
        return env

    @staticmethod
    def real_guard(a):
        """`up --real-hetzner`: refuse before anything is built or started.
        A real run needs HETZNER_TOKEN in the environment (never an argument,
        never printed, never written to state.json) and public URLs a Hetzner
        VM can reach: the cloud (`--public-url https://…`) and the relay
        (`--public-relay-url wss://…`, default `<public-url>/relay` as compose's
        Caddy serves it). `--dry-run` checks the same URLs but runs on the
        in-process fake Hetzner without booting anything, and needs no token."""
        if a.fake_cloud:
            die("--real-hetzner and --fake-cloud exclude each other (--real-hetzner --dry-run is the fake rehearsal)")
        if not a.dry_run and not os.environ.get("HETZNER_TOKEN", "").strip():
            die("--real-hetzner: HETZNER_TOKEN is not set. Export a read/write API token of the Hetzner Cloud project "
                "(console -> Security -> API tokens) in this shell; it is read from the environment only")
        if not a.public_url:
            die("--real-hetzner: --public-url https://<public name of this stack's cloud> is required: the VM "
                "fetches its join from it (a tunnel or a reverse proxy to --cloud-port)")
        public = a.public_url.rstrip("/")
        relay = (a.public_relay_url or re.sub(r"^https", "wss", public) + "/relay").rstrip("/")
        for what, url, schemes in (("--public-url", public, ("https",)),
                                   ("--public-relay-url", relay, ("wss", "https"))):
            why = public_url_problem(url, schemes)
            if why:
                die(f"{what} refused: {why}")
        return {"public_url": public, "public_relay_url": re.sub(r"^https", "wss", relay), "dry_run": a.dry_run}

    def real_hetzner_env(self, a):
        """The cloud's variables for a real Hetzner run (or its dry run):
        user data names the public URLs; billing on stripe-mock (B4 is the real
        Stripe's own run); the published harness and universal image."""
        rh = self.real_guard(a)
        self.state["real_hetzner"] = rh
        FAKE["stripe"] = a.stripe_port
        self.state["stripe_port"] = a.stripe_port
        env = {"CLOUD_BASE_URL": rh["public_url"], "CLOUD_RELAY_URL": rh["public_relay_url"]}
        if rh["dry_run"]:
            # The fake Hetzner with no boot backend: a server is `running` at once and nothing joins.
            fake = os.path.join(self.dir, "fake-hetzner")
            os.makedirs(fake, exist_ok=True)
            env.update({"CLOUD_PROVIDER": "fake-hetzner", "FAKE_HETZNER_BIND": f"127.0.0.1:{FAKE['hetzner']}",
                        "FAKE_HETZNER_DIR": fake})
            say(f"real Hetzner  DRY RUN: the fake Hetzner 127.0.0.1:{FAKE['hetzner']} (no boot), no token used; "
                f"public {rh['public_url']} / {rh['public_relay_url']} (checked, not served)")
        else:
            env.update({"CLOUD_PROVIDER": "hetzner", "STRIPE_SECRET_KEY": "sk_test_123",
                        "STRIPE_API_BASE": f"http://127.0.0.1:{FAKE['stripe']}",
                        "STRIPE_WEBHOOK_SECRET": FAKE["webhook_secret"],
                        "STRIPE_PRICES": "cx23=price_1,cx33=price_2,cx43=price_3"})
            say(f"real Hetzner  api.hetzner.cloud (HETZNER_TOKEN from the environment), billing on stripe-mock "
                f":{FAKE['stripe']}; the VM reaches {rh['public_url']} and {rh['public_relay_url']}")
        return env

    def check_public(self, rh):
        """The public URLs answer as this stack's cloud and relay (checked from
        here; a VM on the internet sees the same names)."""
        def get(url):
            try:
                return http("GET", url)[0]
            except OSError as e:
                return f"nothing ({e})"
        st = get(f"{rh['public_url']}/healthz")
        if st != 200:
            die(f"{rh['public_url']}/healthz answered {st}: route the public name to 127.0.0.1:"
                f"{urllib.parse.urlsplit(self.state['cloud_url']).port} first (`stack.py down`, then up again)")
        info = re.sub(r"^ws", "http", rh["public_relay_url"]) + "/info"
        st = get(info)
        if st != 200:
            die(f"{info} answered {st}: route the relay's public name to 127.0.0.1:"
                f"{urllib.parse.urlsplit(self.state['relay_url']).port} first")
        say(f"public        {rh['public_url']} and {rh['public_relay_url']} answer")

    SET_MARK = "# --- stack.py --set (rewritten on each call) ---"

    def set_keys(self, keys):
        """Write `section.key = value` keys into the node's config.toml, in one
        block at its end that each call replaces (the `[node]` table is
        `container_config`'s). A whole number or a bool is written bare, a
        list `[a, b]` as is, anything else as a string. The node reads them
        when it (re)starts: `restart-node` after a change."""
        cfg = os.path.join(self.home, ".orrery", "config.toml")
        text = open(cfg, encoding="utf-8").read() if os.path.isfile(cfg) else ""
        text = text.split("\n" + self.SET_MARK)[0].rstrip("\n") + "\n"
        tables = {}
        for k, v in keys.items():
            section, _, key = k.rpartition(".")
            if not section or section == "node":
                die(f"--set {k}: write section.key, and not a [node] key (stack.py writes that table)")
            bare = re.fullmatch(r"-?\d+|true|false|\[.*\]", v)
            tables.setdefault(section, []).append(f"{key} = {v if bare else json.dumps(v)}")
        if tables:
            text += "\n" + self.SET_MARK + "\n"
            for section, lines in tables.items():
                text += f"[{section}]\n" + "\n".join(lines) + "\n"
        with open(cfg, "w", encoding="utf-8") as f:
            f.write(text)
        self.state["set"] = keys
        self.save()
        if keys:
            say("config keys   " + ", ".join(f"{k} = {v}" for k, v in keys.items()))

    def node_args(self):
        streams = self.state.get("streams") or [os.path.join(STREAMS, "text-turn.jsonl")]
        args = [self.orrery, "--workspace", self.ws, "--state-dir", os.path.join(self.dir, "state")]
        for s in streams:
            args += ["--provider", "fixture:" + s]
        return args + ["node", "run"]

    def start_node(self, a=None):
        extra = {"ORRERY_NODE_LABEL": f"{LABEL}={os.path.basename(self.dir)}",
                 "RUST_LOG": "orrery=info,orrery_cli=info,orrery_relay=info"}
        if a is not None and getattr(a, "idle_secs", None):
            extra["ORRERY_NODE_IDLE_SECS"] = str(a.idle_secs)
            self.state["idle_secs"] = a.idle_secs
        elif self.state.get("idle_secs"):
            extra["ORRERY_NODE_IDLE_SECS"] = str(self.state["idle_secs"])
        extra.update(self.state.get("node_env") or {})
        node = spawn(self.node_args(), self.env(**extra), os.path.join(self.logs, "node.log"), cwd=self.ws)
        self.state["pids"]["node"] = node.pid
        self.save()
        end = time.time() + 30
        node_file = os.path.join(self.home, ".orrery", "node", "node.json")
        while time.time() < end:
            if os.path.isfile(node_file):
                with open(node_file) as f:
                    try:
                        if json.load(f).get("pid") == node.pid:
                            say(f"orrery node   pid {node.pid}")
                            return
                    except ValueError:
                        pass
            if node.poll() is not None:
                die(f"the node exited ({node.returncode}); see {self.logs}/node.log")
            time.sleep(0.2)
        die("the node did not write its node.json in 30s")

    # -------------------------------------------------------------- down

    def down(self):
        for name, pid in (self.state.get("pids") or {}).items():
            say(f"{name:<6} pid {pid}: {stop_pid(pid, self.bin)}")
        distro = wsl_distro(self.state.get("fake_boot"))
        if distro:
            r = wsl_script(distro, "delete-all", timeout=300)
            say(f"wsl {distro}: {r.stdout.strip() or r.stderr.strip()[-300:]}")
        if self.state.get("container") or (self.state.get("fake_boot") and not distro):
            self.docker_down()
        self.state["pids"] = {}
        self.save()

    def docker_down(self):
        """The containers, volumes and networks this stack labelled (each call
        bounded: a hung engine must not hang `down`)."""
        def docker(*args):
            try:
                return subprocess.run(["docker", *args], capture_output=True, text=True, check=False,
                                      timeout=30).stdout.split()
            except subprocess.TimeoutExpired:
                say(f"docker {args[0]}: no answer in 30 s (is the engine up?); left as is")
                return None
        tag = f"label={LABEL}={os.path.basename(self.dir)}"
        ids = docker("ps", "-aq", "--filter", tag)
        if ids is None:
            return
        # A fake Hetzner server's disk is two named volumes (`<name>-docker`, `<name>-containerd`).
        disks = docker("ps", "-a", "--filter", tag, "--filter", "label=orrery.fake-hetzner.server",
                       "--format", "{{.Names}}") or []
        for i in ids:
            docker("rm", "-f", "-v", i)
        for n in disks:
            docker("volume", "rm", f"{n}-docker", f"{n}-containerd")
        nets = docker("network", "ls", "-q", "--filter", tag) or []
        for n in nets:
            docker("network", "rm", n)
        if ids or nets:
            say(f"docker: removed {len(ids)} container(s), {len(nets)} network(s)")

    # -------------------------------------------------------------- instance

    def instance(self, a):
        """A cloud instance's one-time join, minted the way `POST /instances`
        mints it (an `instances` row in state `installing` holding the token's
        sha256), but with no provider: the machine is whatever boots the user
        data. Writes <out>/join.env and <out>/params.json (the
        `CloudInitParams` the cloud would render), then renders
        <out>/user-data through `orrery_cloud::provider::cloud_init` (an
        ignored test in `cloud/server/tests/production.rs`)."""
        if not self.state.get("web_token"):
            die(f"no stack in {self.dir}: `up` first")
        st, me, _ = self.api("GET", "/me")
        if st != 200:
            die(f"/me answered {st} {me}")
        account = me["account"]["id"]
        host = a.instance_host
        cloud_url = re.sub(r"//127\.0\.0\.1:", f"//{host}:", self.state["cloud_url"])
        relay = re.sub(r"^http", "ws", self.state["relay_url"])
        relay_url = re.sub(r"//127\.0\.0\.1:", f"//{host}:", relay)
        token = "ocj_" + base64.urlsafe_b64encode(secrets.token_bytes(32)).decode().rstrip("=")
        iid = str(uuid.uuid4())
        name = a.instance_name
        import sqlite3  # noqa: PLC0415 (only this command needs it)
        db = sqlite3.connect(os.path.join(self.dir, "data", "orrery-cloud.db"), timeout=10)
        with db:
            db.execute("UPDATE instances SET state = 'destroyed', join_token_hash = NULL "
                       "WHERE account_id = ? AND name = ? AND state != 'destroyed'", (account, name))
            db.execute("INSERT INTO instances (id, account_id, name, size, region, provider, state, join_token_hash,"
                       " provider_cents, fee_cents, currency, created_at) VALUES (?, ?, ?, ?, 'local', 'local',"
                       " 'installing', ?, 0, 0, 'EUR', ?)",
                       (iid, account, name, a.size, hashlib.sha256(token.encode()).hexdigest(), int(time.time())))
            db.execute("INSERT INTO instance_steps (instance_id, seq, state, detail, at) VALUES (?, 1, 'installing',"
                       " 'stack.py instance: user data written for a local boot', ?)", (iid, int(time.time())))
        db.close()
        out = os.path.abspath(a.out or os.path.join(self.dir, "instance"))
        os.makedirs(out, exist_ok=True)
        with open(os.path.join(out, "join.env"), "w", newline="\n") as f:
            f.write(f"ORRERY_CLOUD_URL={cloud_url}\nORRERY_RELAY_URL={relay_url}\n"
                    f"ORRERY_INSTANCE_ID={iid}\nORRERY_JOIN_TOKEN={token}\n")
        params = {"instance_id": iid, "cloud_url": cloud_url, "relay_url": relay_url, "join_token": token,
                  "install_url": a.install_url, "image": a.image, "ssh_keys": [], "size": a.size}
        params_file = os.path.join(out, "params.json")
        with open(params_file, "w") as f:
            json.dump(params, f, indent=2)
        self.state["instance"] = {"id": iid, "name": name, "out": out}
        self.save()
        say(f"instance {name} {iid}: state installing, one-time token in {out}/join.env")
        r = subprocess.run(["cargo", "test", "-q", "-p", "orrery-cloud", "--test", "production",
                            "cloud_init_user_data_for_a_local_boot", "--", "--ignored", "--exact"],
                           cwd=REPO, env=dict(os.environ, ORRERY_CLOUD_INIT_PARAMS=params_file),
                           capture_output=True, text=True, check=False)
        if r.returncode != 0:
            die(f"rendering the user data failed:\n{(r.stdout + r.stderr)[-1200:]}")
        say(f"user data     {out}/user-data (orrery_cloud::provider::cloud_init, size {a.size})")

    def status(self):
        for name, pid in (self.state.get("pids") or {}).items():
            say(f"{name:<6} pid {pid}: {'running' if exe_of(pid) else 'gone'}")
        if self.state.get("cloud_url") and self.state.get("web_token"):
            try:
                st, body, _ = self.api("GET", "/machines")
            except OSError:
                say(f"cloud {self.state['cloud_url']}: not answering")
                return
            for m in (body or {}).get("machines", []) if isinstance(body, dict) else []:
                say(f"machine {m['name']} {m['id']} {m['presence']}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("cmd", choices=["up", "down", "status", "restart-node", "instance", "approve"])
    ap.add_argument("code", nargs="?", default=None, help="approve: the device code the other computer printed")
    ap.add_argument("--advertise", default=None, metavar="NAME",
                    help="up: the name clients are told for the cloud and the relay, when it is this computer here "
                         "(e.g. orrery-relay.localhost) and another machine maps it to this computer")
    ap.add_argument("--lan", default=None, metavar="ADDRESS",
                    help="up: this computer's address on your network; the cloud and the relay then listen for "
                         "other computers (plain http: a network you trust only)")
    ap.add_argument("--dir", default=os.path.join(REPO, ".stack"))
    ap.add_argument("--cloud-port", type=int, default=8787)
    ap.add_argument("--relay-port", type=int, default=8790)
    ap.add_argument("--web-url", default=None, help="CLOUD_BASE_URL when the web app proxies the API")
    ap.add_argument("--no-build", action="store_true")
    ap.add_argument("--keep", action="store_true", help="keep the database, home and repository of the last run")
    ap.add_argument("--container", action="store_true")
    ap.add_argument("--tls", action="store_true",
                    help="the relay serves TLS itself with a dev CA (orrery-relay gen-dev-cert); node and CLI trust it via cloud.tls_ca")
    ap.add_argument("--linux-bin", default=None)
    ap.add_argument("--idle-minutes", type=int, default=1)
    ap.add_argument("--idle-secs", type=int, default=None, help="ORRERY_NODE_IDLE_SECS (tests' knob)")
    ap.add_argument("--stream", action="append", default=None,
                    help="fixture streams for the node, one per pass (default: text-turn)")
    ap.add_argument("--set", action="append", default=None, metavar="SECTION.KEY=VALUE",
                    help="a config.toml key for the node, e.g. session.memory=256m (repeatable)")
    ap.add_argument("--fake-cloud", action="store_true",
                    help="up: instances on a fake Hetzner that boots the user data in a container, billing on stripe-mock")
    ap.add_argument("--stripe-port", type=int, default=FAKE["stripe"],
                    help="up --fake-cloud: where stripe-mock listens (walkthrough.py instance starts it)")
    ap.add_argument("--fake-boot", default="docker", metavar="docker|wsl:<distro>",
                    help="up --fake-cloud: servers as containers on Docker (default), or as systemd-nspawn machines "
                         "inside a THROWAWAY WSL distro (wsl:orrery-rehearsal; docs/stack-walkthrough.md "
                         "\"Instance rehearsal on WSL\")")
    ap.add_argument("--real-hetzner", action="store_true",
                    help="up: instances on the real Hetzner API (HETZNER_TOKEN from the environment), billing on "
                         "stripe-mock; needs --public-url (docs/go-live.md B3)")
    ap.add_argument("--public-url", default=None,
                    help="up --real-hetzner: the https:// public name routed to this stack's cloud (the VM's view)")
    ap.add_argument("--public-relay-url", default=None,
                    help="up --real-hetzner: the wss:// public name of the relay (default <public-url>/relay)")
    ap.add_argument("--dry-run", action="store_true",
                    help="up --real-hetzner: the same guards, on the fake Hetzner without a boot; no token, nothing spent")
    ap.add_argument("--cloud-env", action="append", default=None, metavar="NAME=VALUE",
                    help="up: an environment variable for orrery-cloud, e.g. CLOUD_PROVIDER=fake-hetzner (repeatable)")
    ap.add_argument("--node-env", action="append", default=None, metavar="NAME=VALUE",
                    help="an environment variable for the node, e.g. ORRERY_NODE_STATS_SECS=3 (tests' knobs)")
    ap.add_argument("--instance-name", default="stack-instance", help="instance: its name")
    ap.add_argument("--instance-host", default="host.docker.internal",
                    help="instance: the host name the instance reaches this stack by")
    ap.add_argument("--size", default="cx22", help="instance: the size id (picks the [node] limits)")
    ap.add_argument("--install-url", default="https://getorrery.dev/install.sh", help="instance: CLOUD_INSTALL_URL")
    ap.add_argument("--image", default="ghcr.io/kouji-dev/orrery-universal:latest", help="instance: CLOUD_IMAGE")
    ap.add_argument("--out", default=None, help="instance: where join.env, params.json, user-data go")
    a = ap.parse_args()
    if a.fake_boot != "docker" and not wsl_distro(a.fake_boot):
        die(f"--fake-boot {a.fake_boot}: write docker or wsl:<distro> (a throwaway one, e.g. wsl:orrery-rehearsal)")
    s = Stack(a.dir)
    if a.cmd == "up":
        s.up(a)
    elif a.cmd == "down":
        s.down()
    elif a.cmd == "approve":
        s.approve(a.code)
    elif a.cmd == "instance":
        s.instance(a)
    elif a.cmd == "restart-node":
        pid = (s.state.get("pids") or {}).get("node")
        if pid:
            say(f"node pid {pid}: {stop_pid(pid, s.bin)}")
            time.sleep(1)
        if a.stream:
            s.state["streams"] = [os.path.abspath(x) for x in a.stream]
        if a.node_env:
            s.state["node_env"] = dict(kv.split("=", 1) for kv in a.node_env)
        if a.set is not None:
            s.set_keys(dict(kv.split("=", 1) for kv in a.set))
        s.start_node(a)
    else:
        s.status()


if __name__ == "__main__":
    main()
