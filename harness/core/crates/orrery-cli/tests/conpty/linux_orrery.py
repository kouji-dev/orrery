"""Helpers the Docker relay test (`relay_docker.py`) imports: the repo root and a Linux `orrery` built in Docker.

The SSH machine scenario that drove `orrery --ade` is gone with the terminal ADE; the
Docker relay test does not need it.
"""
import os
import subprocess
import sys

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", "..", "..", ".."))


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
