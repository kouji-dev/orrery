"""Machines over real SSH (plan 53 F1, decision 0146 §5): a Linux machine in a Docker container, reached with ssh.

The remote is a container from `debian:bookworm-slim` running `sshd`, with a Linux `orrery` built in Docker (the
recipe `scripts/stack/stack.py` uses) and a throwaway key made for this run; its port is published on 127.0.0.1
only. Nothing on this computer or in the person's ~/.ssh changes: the key, the known-hosts file and the ssh config
live in a sandbox home.

Checks:
- `orrery machine add` reaches the container over ssh and records it in config-ade.toml;
- `ssh <machine> orrery node --stdio` (what the ADE runs) answers the hello, opens a terminal on the remote, and
  its output is the remote's (`uname -s` says Linux);
- `orrery --ade` lists the machine as connected on the Machines screen.

    pip install pywinpty pyte
    python harness/core/crates/orrery-cli/tests/conpty/ade_ssh.py --bin <target>/debug/orrery.exe [--linux-bin path]

The container is removed at the end. Each check prints PASS / FAIL; the exit code is the number of failures.
"""
import argparse
import base64
import os
import shutil
import subprocess
import sys
import tempfile
import time

from bare_orrery import Tui
from ade import ESC, LEADER, Stdio, tidy

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", "..", "..", ".."))
IMAGE = "orrery-ade-ssh-test"
PORT = "2222"
DOCKERFILE = """FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends openssh-server ca-certificates && rm -rf /var/lib/apt/lists/* \\
 && useradd -m -s /bin/bash dev && mkdir -p /run/sshd /home/dev/.ssh && chmod 700 /home/dev/.ssh
COPY orrery /usr/local/bin/orrery
COPY key.pub /home/dev/.ssh/authorized_keys
RUN chmod 755 /usr/local/bin/orrery && chown -R dev:dev /home/dev/.ssh && chmod 600 /home/dev/.ssh/authorized_keys \\
 && printf 'PasswordAuthentication no\\nPermitRootLogin no\\n' >> /etc/ssh/sshd_config
EXPOSE 22
CMD ["/usr/sbin/sshd", "-D", "-e"]
"""


SHIM = r"""
// The test's ssh: the real one, with the sandbox's config (Windows' ssh reads ~/.ssh from the account's
// profile, not from USERPROFILE, so the sandbox would otherwise use the person's own ~/.ssh).
fn main() {
    let config = std::env::var("ORRERY_TEST_SSH_CONFIG").expect("ORRERY_TEST_SSH_CONFIG");
    let real = std::env::var("ORRERY_TEST_SSH_REAL").expect("ORRERY_TEST_SSH_REAL");
    let status = std::process::Command::new(real)
        .arg("-F")
        .arg(config)
        .args(std::env::args_os().skip(1))
        .status()
        .expect("the real ssh runs");
    std::process::exit(status.code().unwrap_or(1));
}
"""


def ssh_shim(dir):
    """`ssh.exe` in `dir`: the real ssh with the sandbox's `-F` config. Built with rustc, no dependency."""
    os.makedirs(dir, exist_ok=True)
    src = os.path.join(dir, "ssh_shim.rs")
    with open(src, "w", newline="\n") as f:
        f.write(SHIM)
    r = subprocess.run(["rustc", "-O", "-o", os.path.join(dir, "ssh.exe"), src], capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit(f"building the ssh shim failed: {r.stderr[-600:]}")
    return dir


def linux_orrery(out):
    """A Linux `orrery`, built in Docker with the repo's own recipe (volumes kept between runs)."""
    os.makedirs(out, exist_ok=True)
    r = subprocess.run(["docker", "run", "--rm", "-v", f"{REPO}:/src:ro", "-v", "orrery-stack-cargo:/usr/local/cargo/registry",
                        "-v", "orrery-stack-target:/target", "-v", f"{out}:/out", "-e", "CARGO_TARGET_DIR=/target",
                        "-w", "/src", "rust:1.97-bookworm", "sh", "-c",
                        "cargo build -p orrery-cli --bin orrery -j 4 && cp /target/debug/orrery /out/orrery"],
                       check=False, env=dict(os.environ, MSYS_NO_PATHCONV="1"))
    if r.returncode != 0:
        sys.exit("the Linux build in Docker failed")
    return os.path.join(out, "orrery")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True, help="the built orrery.exe; orrery-app.exe must sit beside it")
    ap.add_argument("--linux-bin", help="a Linux orrery already built (skips the Docker build)")
    args = ap.parse_args()
    fails = []

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  ssh: {label}")
        if not ok:
            fails.append(label)
            if detail:
                print("      " + str(detail).replace("\n", "\n      ")[:2500])

    out = tempfile.mkdtemp(prefix="orrery-ade-ssh-")
    bindir = os.path.join(out, "bin")
    os.makedirs(bindir)
    src = os.path.dirname(os.path.abspath(args.bin))
    for name in ("orrery.exe", "orrery-app.exe"):
        shutil.copy2(os.path.join(src, name), bindir)
    exe = os.path.join(bindir, "orrery.exe")
    home, ws = os.path.join(out, "home"), os.path.join(out, "ws")
    sshdir = os.path.join(home, ".ssh")
    for p in (os.path.join(home, ".orrery"), os.path.join(home, "ProgramData"), ws, sshdir):
        os.makedirs(p)

    # The remote: a throwaway key, the image, the container on 127.0.0.1 only.
    ctx = os.path.join(out, "image")
    os.makedirs(ctx)
    key = os.path.join(sshdir, "id_ed25519")
    subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "orrery-ade-ssh-test", "-f", key], check=True)
    # OpenSSH for Windows refuses a private key others can read.
    subprocess.run(["icacls", key, "/inheritance:r", "/grant:r", f"{os.environ.get('USERNAME', '')}:F"], capture_output=True)
    shutil.copy2(key + ".pub", os.path.join(ctx, "key.pub"))
    shutil.copy2(args.linux_bin or linux_orrery(os.path.join(out, "linux")), os.path.join(ctx, "orrery"))
    with open(os.path.join(ctx, "Dockerfile"), "w", newline="\n") as f:
        f.write(DOCKERFILE)
    r = subprocess.run(["docker", "build", "-q", "-t", IMAGE, ctx], capture_output=True, text=True)
    check("the remote's image builds", r.returncode == 0, r.stderr[-800:])
    container = f"orrery-ade-ssh-{os.getpid()}"
    r = subprocess.run(["docker", "run", "-d", "--rm", "--name", container, "-p", f"127.0.0.1:{PORT}:22", IMAGE],
                       capture_output=True, text=True)
    check("the remote runs sshd", r.returncode == 0, r.stderr[-400:])
    with open(os.path.join(sshdir, "config"), "w", newline="\n") as f:
        f.write(f"Host ade-remote\n  HostName 127.0.0.1\n  Port {PORT}\n  User dev\n  IdentityFile {key}\n"
                f"  IdentitiesOnly yes\n  StrictHostKeyChecking accept-new\n"
                f"  UserKnownHostsFile {os.path.join(sshdir, 'known_hosts')}\n  ConnectTimeout 10\n")
    real_ssh = shutil.which("ssh")
    shim = ssh_shim(os.path.join(out, "shim"))
    env = dict(os.environ, HOME=home, USERPROFILE=home, ProgramData=os.path.join(home, "ProgramData"),
               PATH=shim + os.pathsep + os.environ.get("PATH", ""),
               ORRERY_TEST_SSH_CONFIG=os.path.join(sshdir, "config"), ORRERY_TEST_SSH_REAL=real_ssh,
               # The old ADE's database is looked for under APPDATA (decision 0159): never a person's.
               APPDATA=os.path.join(home, "AppData", "Roaming"))
    os.makedirs(env["APPDATA"], exist_ok=True)
    for var in ("ORRERY_ENDPOINT", "ORRERY_HOME", "ORRERY_NODE", "ORRERY_WORKSPACE", "NO_COLOR"):
        env.pop(var, None)
    try:
        for _ in range(30):
            if subprocess.run([os.path.join(shim, "ssh.exe"), "ade-remote", "true"], env=env,
                              capture_output=True).returncode == 0:
                break
            time.sleep(1)
        run = lambda *a: subprocess.run([exe, *a], env=env, capture_output=True, text=True, cwd=ws, check=False)

        added = run("machine", "add", "remote", "ade-remote")
        check("orrery machine add reaches it over ssh", added.returncode == 0, added.stdout[-400:] + added.stderr[-600:])
        cfg = os.path.join(home, ".orrery", "config-ade.toml")
        text = open(cfg, encoding="utf-8").read() if os.path.exists(cfg) else ""
        check("config-ade.toml records it", "[machines.remote]" in text and "ade-remote" in text, text)

        # What the ADE runs for a machine: `ssh <addr> orrery node --stdio`, the same wire as the local node.
        c = Stdio.__new__(Stdio)
        c.proc = subprocess.Popen([os.path.join(shim, "ssh.exe"), "ade-remote", "orrery", "node", "--stdio"],
                                  env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        import queue
        import threading
        c.lines = queue.Queue()
        threading.Thread(target=c._read, daemon=True).start()
        c.send({"format": "json", "protocol": "1.0", "client": "ade-ssh-test"})
        c.ack = c.next(lambda m: "protocol" in m or "refused" in m, 40)
        check("the remote node answers the hello over ssh", c.ack is not None and "refused" not in (c.ack or {}), str(c.ack))
        opened = c.ask({"t": "terminal.open", "id": "o1", "command": "sh", "args": ["-c", "uname -s; hostname"],
                        "cwd": "/home/dev", "cols": 80, "rows": 24, "name": "uname"})
        tid = ((opened or {}).get("value") or {}).get("terminal")
        check("a terminal opens on the remote", bool(tid), str(opened))
        c.send({"t": "terminal.attach", "id": "a1", "terminal": tid})
        seen, end = b"", time.time() + 20
        while time.time() < end and b"Linux" not in seen:
            m = c.next(lambda m: m.get("terminal") == tid and m.get("t") == "terminal.output", 1)
            if m:
                seen += base64.b64decode(m["data"])
        check("its output is the remote's (uname says Linux)", b"Linux" in seen, seen[-300:])
        c.close()

        tui = Tui([exe, "--ade"], dict(env, COLUMNS="120"), 120, 30, cwd=ws)
        try:
            tui.wait_for("Start an agent", 60)
            tui.proc.write(ESC)  # past the first-run question
            tui.pump(0.5)
            tui.proc.write(LEADER + "m")
            check("the Machines screen lists it", tui.wait_for("remote", 30), tui.text())
            check("as connected", tui.wait_for("connected", 40), tui.text())
        finally:
            try:
                tui.proc.terminate(force=True)
            except Exception:
                pass
            run("node", "down")
    finally:
        subprocess.run(["docker", "rm", "-f", container], capture_output=True)
    print(f"\n{len(fails)} failed")
    tidy(out, fails)
    sys.exit(len(fails))


if __name__ == "__main__":
    main()
