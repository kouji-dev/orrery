#!/usr/bin/env python3
"""Write the unsigned index (schema 2) from entries/ and revoked.toml to stdout.

    build_index.py [--days 90] > index.toml
    orrery registry sign --index index.toml --key <key file>

`orrery registry sign` re-renders the document and signs every entry and then
the whole text. Standard library only.
"""
import datetime
import json
import pathlib
import sys
import tomllib

root = pathlib.Path(__file__).resolve().parent.parent
days = int(sys.argv[sys.argv.index("--days") + 1]) if "--days" in sys.argv else 90


def string(value):
    # A JSON string is a valid TOML basic string.
    return json.dumps(value, ensure_ascii=False)


def semver_key(text):
    return tuple(int(x) for x in text.split("-")[0].split("+")[0].split("."))


now = datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0)
out = [
    "schema = 2",
    f"issued = {string(now.strftime('%Y-%m-%dT%H:%M:%SZ'))}",
    f"expires = {string((now + datetime.timedelta(days=days)).strftime('%Y-%m-%dT%H:%M:%SZ'))}",
    "",
]

entries = []
for file in (root / "entries").glob("*/*.toml"):
    entries += tomllib.loads(file.read_text(encoding="utf-8")).get("extension", [])
entries.sort(key=lambda e: (e["id"], semver_key(e["version"])))

for e in entries:
    out += ["[[extension]]", f"id = {string(e['id'])}", f"version = {string(e['version'])}",
            f"sha256 = {string(e['sha256'])}", 'sig = ""',
            "requires = [" + ", ".join(string(r) for r in e.get("requires", [])) + "]"]
    if e.get("author"):
        out.append(f"author = {string(e['author'])}")
    out += ["", "[extension.source]"]
    out += [f"{k} = {string(v)}" for k, v in sorted(e["source"].items())]
    out.append("")

revoked = root / "revoked.toml"
for r in tomllib.loads(revoked.read_text(encoding="utf-8")).get("revoked", []) if revoked.exists() else []:
    out += ["[[revoked]]", f"id = {string(r['id'])}", f"version = {string(r['version'])}",
            f"reason = {string(r['reason'])}", ""]

sys.stdout.write("\n".join(out))
