#!/usr/bin/env python3
"""Re-check one entries/<id>/<version>.toml from a pull request (standard library only).

    check_entry.py <entry-file> <orrery-binary> <pr-author> <comment.md>

Downloads the published artifact again, has `orrery publish --dry-run --json`
re-run the conformance test and re-compute the tree sha256, checks the author,
and appends the grant diff against the previous version to <comment.md>.
Exits 1 when anything does not match.
"""
import io
import json
import pathlib
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import urllib.request


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "orrery-registry-ci"})
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read()


def artifact_url(source, version):
    name = source.get("name", "")
    if source.get("kind") == "npm":
        meta = json.loads(fetch(f"https://registry.npmjs.org/{name.replace('/', '%2F')}/{version}"))
        return meta["dist"]["tarball"]
    if source.get("kind") == "crates-io":
        return f"https://static.crates.io/crates/{name}/{name}-{version}.crate"
    raise ValueError(f"source kind {source.get('kind')!r}: the public index takes npm and crates-io")


def unpack(data, into):
    """Regular files only, the archive's top directory dropped, nothing outside `into`."""
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
        for member in tar.getmembers():
            if not member.isfile():
                continue
            parts = pathlib.PurePosixPath(member.name).parts[1:]
            if not parts:
                continue
            if ".." in parts or member.name.startswith("/"):
                raise ValueError(f"{member.name} leaves the package")
            dest = into.joinpath(*parts)
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(tar.extractfile(member).read())


def semver_key(text):
    core = text.split("-")[0].split("+")[0]
    return tuple(int(x) for x in core.split("."))


def main(entry_file, orrery, pr_author, comment):
    path = pathlib.Path(entry_file)
    problems, lines = [], []
    doc = tomllib.loads(path.read_text(encoding="utf-8"))
    entries = doc.get("extension", [])
    if len(entries) != 1:
        problems.append("one `[[extension]]` per file")
        entries = entries[:1] or [{}]
    entry = entries[0]
    eid, version = entry.get("id", "?"), entry.get("version", "?")
    lines.append(f"### `{eid}` {version}")

    if path.parts[-3:] != ("entries", eid, f"{version}.toml"):
        problems.append(f"the file must be `entries/{eid}/{version}.toml`")
    if entry.get("sig", "") != "":
        problems.append("`sig` must be empty: the index is signed on merge")

    # The name belongs to whoever verified it first.
    if entry.get("author") != pr_author:
        problems.append(f"`author` is {entry.get('author')!r}, the pull request is from {pr_author!r}")
    previous = None
    for other in sorted(path.parent.glob("*.toml")):
        if other == path:
            continue
        theirs = tomllib.loads(other.read_text(encoding="utf-8"))["extension"][0]
        if theirs.get("author") != entry.get("author"):
            problems.append(f"`{eid}` belongs to {theirs.get('author')!r} ({other.name})")
        if semver_key(theirs["version"]) < semver_key(version) and (
            previous is None or semver_key(theirs["version"]) > semver_key(previous["version"])
        ):
            previous = theirs

    # The artifact again, through the same hash and conformance `orrery install` trusts.
    try:
        with tempfile.TemporaryDirectory() as tmp:
            package = pathlib.Path(tmp) / "package"
            unpack(fetch(artifact_url(entry.get("source", {}), version)), package)
            run = subprocess.run(
                [orrery, "--json", "publish", str(package), "--dry-run"],
                capture_output=True, text=True, timeout=600,
            )
            if run.returncode != 0:
                problems.append(f"`orrery publish --dry-run` failed:\n```\n{run.stderr.strip()[-2000:]}\n```")
            else:
                fresh = json.loads(run.stdout)["entry"]
                for key in ("id", "version", "source", "sha256"):
                    if fresh.get(key) != entry.get(key):
                        problems.append(f"`{key}`: the entry says {entry.get(key)!r}, the artifact is {fresh.get(key)!r}")
                if sorted(fresh.get("requires", [])) != sorted(entry.get("requires", [])):
                    problems.append("`requires` does not match the published manifest")
    except Exception as error:  # noqa: BLE001 - every failure is a finding
        problems.append(f"could not re-check the artifact: {error}")

    wanted = set(entry.get("requires", []))
    before = set(previous.get("requires", [])) if previous else set()
    lines.append(f"Grants vs {previous['version'] if previous else 'nothing (first version)'}:")
    for grant in sorted(wanted | before):
        mark = "**NEW**" if grant not in before else ("removed" if grant not in wanted else "unchanged")
        lines.append(f"- `{grant}` {mark}")
    if not wanted | before:
        lines.append("- none")
    lines += [f"- :x: {p}" for p in problems] or ["- :white_check_mark: sha256, conformance and author re-checked"]

    with open(comment, "a", encoding="utf-8") as out:
        out.write("\n".join(lines) + "\n\n")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:5]))
