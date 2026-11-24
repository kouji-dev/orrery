"""The ADE with one machine over SSH and another through the relay, at once (plan 57 S4, decision 0161).

Three computers, two of them Docker containers set up as machines somewhere else (`relay_docker.py` says how the
network is made: a network of their own, their own addresses and host names, the relay reached by name over TLS):
- this computer: the cloud, the relay, its own node, and `orrery --ade`;
- `ssh-box`: a Linux machine reached over real SSH (sshd, a throwaway key), not joined to the relay;
- `linux-box`: a Linux machine joined to the relay; it also runs sshd, to prove SSH to it is refused.

Before the ADE opens, an agent is started on each remote machine by that machine's own node (a terminal that
prints its host name and waits), as an ADE or a person there would have started it.

Checks:
- the Machines screen lists the three machines with their routes: `local`, `ssh`, `relay <the relay's name>`, the
  two remote ones connected;
- the agent started on each remote machine shows in the ADE as a tab, and its screen says that machine's name;
- `x` on the relayed machine removes nothing and says whose it is;
- rule 2: `orrery machine add` over SSH to the joined machine is refused with the reason and the fix;
- rule 3: an SSH entry written by hand for the joined machine is shown unused, with the command that removes it,
  and the machine is still listed once as relayed.

    pip install pywinpty pyte
    python harness/core/crates/orrery-cli/tests/conpty/ade_machines.py --bin <target>/debug/orrery.exe [--linux-bin path]

Needs Docker and the builds `relay_docker.py` names, plus `orrery-app.exe` beside `--bin`. Everything is removed at
the end. Each check prints PASS / FAIL; the exit code is the number of failures.

Limits: one computer (no real network, router or firewall), Linux not macOS, and the ADE on this computer only.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ade import ESC, LEADER  # noqa: E402
from ade_ssh import linux_orrery, ssh_shim  # noqa: E402
from bare_orrery import Tui  # noqa: E402
from relay_docker import NAME, Box, Net, Stack, image, online, run  # noqa: E402

SSH_PORT, RELAYED_SSH_PORT = "2231", "2232"


def start_agent(cmd, env, name, script):
    """A terminal named `name` on the machine `cmd` connects to (one stdio connection to its node), running
    `script`; it stays in that node after this connection closes. Its id, or None and what was said."""
    p = subprocess.Popen(cmd, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                         text=True, encoding="utf-8", errors="replace")
    said, tid = "", None
    try:
        for m in ({"format": "json", "protocol": "1.0", "client": "ade-machines-test"},
                  {"t": "terminal.open", "id": "o1", "command": "sh", "args": ["-c", script], "cwd": "/home/dev",
                   "cols": 80, "rows": 24, "name": name}):
            p.stdin.write(json.dumps(m) + "\n")
            p.stdin.flush()
        end = time.time() + 40
        while time.time() < end and tid is None:
            line = p.stdout.readline()
            if not line:
                break
            said += line
            try:
                m = json.loads(line)
            except ValueError:
                continue
            if m.get("t") == "reply" and m.get("reqId") == "o1":
                tid = (m.get("value") or {}).get("terminal") or False
    finally:
        try:
            p.stdin.close()
            p.wait(timeout=8)
        except Exception:
            p.kill()
    return tid or None, said[-600:] + p.stderr.read()[-500:]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True, help="the built orrery.exe; orrery-app.exe must sit beside it")
    ap.add_argument("--linux-bin", help="a Linux orrery already built (skips the Docker build)")
    args = ap.parse_args()
    fails = []

    def check(label, ok, detail=""):
        print(f"{'PASS' if ok else 'FAIL'}  machines: {label}")
        if not ok:
            fails.append(label)
            if detail:
                print("      " + str(detail).replace("\n", "\n      ")[:3000])

    out = tempfile.mkdtemp(prefix="orrery-ade-machines-")
    st = net = ssh_box = relayed = tui = None
    try:
        image(args.linux_bin or linux_orrery(os.path.join(out, "linux")), out)
        st = Stack(os.path.join(out, "stack"))
        # The ADE's own program beside the stack's `orrery`, as an install has it.
        shutil.copy2(os.path.join(os.path.dirname(os.path.abspath(args.bin)), "orrery-app.exe"), os.path.join(st.dir, "bin"))
        net = Net()
        ssh_box = Box(st, net, "ssh-box", ssh_port=SSH_PORT)
        relayed = Box(st, net, "linux-box", ssh_port=RELAYED_SSH_PORT)

        # A throwaway key both containers accept; the sandbox's own ssh config (nothing of the person's ~/.ssh).
        sshdir = os.path.join(st.home, ".ssh")
        os.makedirs(sshdir, exist_ok=True)
        key = os.path.join(sshdir, "id_ed25519")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "orrery-ade-machines-test", "-f", key], check=True)
        subprocess.run(["icacls", key, "/inheritance:r", "/grant:r", f"{os.environ.get('USERNAME', '')}:F"], capture_output=True)
        for box in (ssh_box, relayed):
            run(["docker", "cp", key + ".pub", f"{box.container}:/home/dev/.ssh/authorized_keys"])
            box.root("sh", "-c", "chown dev:dev /home/dev/.ssh/authorized_keys && chmod 600 /home/dev/.ssh/authorized_keys")
        with open(os.path.join(sshdir, "config"), "w", newline="\n") as f:
            for host, port in (("ssh-box", SSH_PORT), ("linux-box-ssh", RELAYED_SSH_PORT)):
                f.write(f"Host {host}\n  HostName 127.0.0.1\n  Port {port}\n  User dev\n  IdentityFile {key}\n"
                        f"  IdentitiesOnly yes\n  StrictHostKeyChecking accept-new\n"
                        f"  UserKnownHostsFile {os.path.join(sshdir, 'known_hosts')}\n  ConnectTimeout 10\n")
        shim = ssh_shim(os.path.join(out, "shim"))
        env = dict(st.env(), PATH=shim + os.pathsep + os.environ.get("PATH", ""),
                   ORRERY_TEST_SSH_CONFIG=os.path.join(sshdir, "config"), ORRERY_TEST_SSH_REAL=shutil.which("ssh"),
                   APPDATA=os.path.join(st.home, "AppData", "Roaming"))
        os.makedirs(env["APPDATA"], exist_ok=True)
        ws = os.path.join(st.dir, "ws")
        cli = lambda *a: run([st.orrery, "--workspace", ws, *a], env=env)

        joined, err = relayed.join()
        check("linux-box joins the relay", bool(joined and joined.get("machine_id")), err)
        relayed.node_up()
        row = online(st, "linux-box")
        check("and is online", bool(row) and row.get("presence") == "online", row)

        added = cli("machine", "add", "ssh-box", "ssh-box")
        check("ssh-box is added over SSH", added.returncode == 0, (added.stdout + added.stderr)[-600:])

        # Rule 2: the joined machine, over SSH.
        refused = cli("machine", "add", "linux-box-ssh", "linux-box-ssh")
        said = refused.stdout + refused.stderr
        check("adding the joined machine over SSH is refused", refused.returncode != 0 and "relay" in said, said[-700:])
        check("with the two ways out (sign in here, or leave there)", "orrery login" in said and "orrery node leave" in said, said[-700:])
        listed = cli("machine", "list", "--json").stdout
        check("and it is not saved", "linux-box-ssh" not in listed, listed)

        # An agent on each machine, started by that machine's own node.
        tid, said = start_agent([os.path.join(shim, "ssh.exe"), "ssh-box", "orrery", "node", "--stdio"], env, "ssh-agent",
                                "echo on-$(hostname)-by-ssh; sleep 900")
        check("an agent runs on ssh-box", bool(tid), said)
        tid, said = start_agent([st.orrery, "node", "--stdio", "--machine", "linux-box"], env, "relay-agent",
                                "echo on-$(hostname)-by-relay; sleep 900")
        check("an agent runs on linux-box (started through the relay)", bool(tid), said)

        # Rule 3: an SSH entry for the joined machine, written by hand (the check cannot be skipped another way).
        with open(os.path.join(st.home, ".orrery", "config-ade.toml"), "a", encoding="utf-8", newline="\n") as f:
            f.write('\n[machines.linux-box]\nssh = "linux-box-ssh"\n')

        tui = Tui([st.orrery, "--workspace", ws, "--ade"], dict(env, COLUMNS="140", COLORTERM="truecolor"), 140, 34, cwd=ws)

        def until(what, seconds):
            end = time.time() + seconds
            while time.time() < end:
                if what():
                    return True
                tui.pump(0.4)
            return False

        line = lambda *words: next((l for l in tui.screen.display if all(w in l for w in words)), None)
        check("the agent on ssh-box is a tab in the ADE", until(lambda: line("ssh-agent", "@ssh-box"), 90), tui.text())
        check("the agent on linux-box is a tab in the ADE", until(lambda: line("relay-agent", "@linux-box"), 60), tui.text())
        seen = []
        for n in "123456":
            tui.proc.write(LEADER + n)
            tui.pump(1.5)
            seen.append(tui.text())
        both = "\n".join(seen)
        check("the SSH tab shows that machine's screen", "on-ssh-box-by-ssh" in both, both[-2500:])
        check("the relay tab shows that machine's screen", "on-linux-box-by-relay" in both, both[-2500:])
        check("a tab's header names its route", "(ssh)" in both and "(relay)" in both, both[-2500:])

        tui.proc.write(LEADER + "m")
        check("Machines lists this computer as local", until(lambda: line("this computer", "local"), 30), tui.text())
        check("ssh-box over ssh, connected", until(lambda: line("ssh-box", "ssh ssh-box", "connected"), 30), tui.text())
        check("linux-box through the relay, connected", until(lambda: line("linux-box", f"relay {NAME}", "connected"), 30), tui.text())
        check("the SSH entry for linux-box is unused", until(lambda: line("ssh linux-box-ssh", "unused"), 20), tui.text())
        check("with the command that removes it", line("orrery machine remove linux-box") is not None, tui.text())
        check("the joined machine is listed once as relayed", sum(f"relay {NAME}" in l for l in tui.screen.display) == 1, tui.text())
        # x on the relayed row: nothing is removed, and it says whose it is.
        for _ in range(8):
            row = line("linux-box", f"relay {NAME}")
            if row and row.lstrip().startswith(("▌", ">")):
                break
            tui.proc.write("\x1b[B")
            tui.pump(0.5)
        tui.proc.write("x")
        check("x on the relayed machine says it is the relay's", until(lambda: line("is the relay's") is not None, 10), tui.text())
        check("and it stays listed", line("linux-box", f"relay {NAME}") is not None, tui.text())
        tui.proc.write(ESC)
    finally:
        if tui:
            try:
                tui.proc.terminate(force=True)
            except Exception:
                pass
        for box in (ssh_box, relayed):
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
