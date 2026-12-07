#!/usr/bin/env python3
"""Writes release.json and SHA256SUMS for a set of packaged archives.

    release_json.py --tag wd-v0.1.0 --dir out/ [--changelog distribution/CHANGELOG.md]

release.json is the release's own manifest; the server (distribution/server/vdist.py) verifies
every archive against it before publishing, and builds the site's manifest.json from it.
Fails when a required platform (REQUIRED_PLATFORMS in distribution/release.env) is missing or
when a stable release has no section in the changelog.
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import zipfile
from datetime import datetime, timezone

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = subprocess.check_output(["git", "-C", HERE, "rev-parse", "--show-toplevel"], text=True).strip()


def release_env():
    env = {}
    with open(os.path.join(ROOT, "distribution", "release.env")) as f:
        for line in f:
            m = re.match(r'^([A-Z_]+)="?(.*?)"?\s*$', line)
            if m:
                env[m.group(1)] = m.group(2)
    return env


def version_info(tag):
    out = subprocess.check_output([os.path.join(HERE, "version.sh"), tag], text=True)
    return dict(line.split("=", 1) for line in out.splitlines() if "=" in line)


def changelog_notes(path, version, channel):
    """Body of the '## <version>' section; experimental builds may fall back to '## Unreleased'."""
    if not os.path.exists(path):
        return None
    sections, current = {}, None
    with open(path, encoding="utf-8") as f:
        for line in f:
            m = re.match(r"^## +(\S+)", line)
            if m:
                current = m.group(1)
                sections[current] = []
            elif current is not None:
                sections[current].append(line)
    body = sections.get(version)
    if body is None and channel != "stable":
        body = sections.get("Unreleased")
    if body is None:
        return None
    text = "".join(body).strip()
    return text or None


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--tag", required=True)
    ap.add_argument("--dir", required=True, help="directory with the packaged zips")
    ap.add_argument("--changelog", default=os.path.join(ROOT, "distribution", "CHANGELOG.md"))
    args = ap.parse_args()

    env = release_env()
    v = version_info(args.tag)
    required = env["REQUIRED_PLATFORMS"].split()
    prefix = f'{v["archive_prefix"]}-{v["version"]}-'

    files = []
    for name in sorted(os.listdir(args.dir)):
        if not (name.startswith(prefix) and name.endswith(".zip")):
            continue
        platform = name[len(prefix):-len(".zip")]
        path = os.path.join(args.dir, name)
        with zipfile.ZipFile(path) as z:
            info = json.loads(z.read("BUILD_INFO.json"))
        if info["commit"] != v["commit"] or info["platform"] != platform or info["version"] != v["version"]:
            sys.exit(f"{name}: BUILD_INFO.json does not match the release ({info['commit']}, {info['platform']})")
        os_, arch = platform.split("-", 1)
        files.append({
            "platform": platform,
            "os": os_,
            "arch": arch,
            "name": name,
            "size": os.path.getsize(path),
            "sha256": sha256(path),
            "rustc": info.get("rustc"),
        })

    missing = [p for p in required if p not in {f["platform"] for f in files}]
    if missing:
        sys.exit(f"missing required platforms: {', '.join(missing)}")

    notes = changelog_notes(args.changelog, v["version"], v["channel"])
    if notes is None and v["channel"] == "stable":
        sys.exit(f"{args.changelog} has no '## {v['version']}' section: write the release notes first")

    commit_time = datetime.fromtimestamp(int(v["commit_time"]), timezone.utc)
    release = {
        "schema": 1,
        "project": env["PROJECT_NAME"],
        "version": v["version"],
        "tag": v["tag"],
        "channel": v["channel"],
        "commit": v["commit"],
        "commit_time": commit_time.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "veloren_git_version": v["veloren_git_version"],
        "release_time": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "source": f'{env["SOURCE_REPO"]}/tree/{v["tag"]}',
        "notes": notes or "",
        "files": files,
    }
    if os.environ.get("GITHUB_RUN_ID"):
        release["ci_run"] = "{}/{}/actions/runs/{}".format(
            os.environ.get("GITHUB_SERVER_URL", "https://github.com"),
            os.environ["GITHUB_REPOSITORY"], os.environ["GITHUB_RUN_ID"])

    with open(os.path.join(args.dir, "release.json"), "w") as f:
        json.dump(release, f, indent=2, ensure_ascii=False)
        f.write("\n")
    with open(os.path.join(args.dir, "SHA256SUMS"), "w") as f:
        for item in files:
            f.write(f'{item["sha256"]}  {item["name"]}\n')
    with open(os.path.join(args.dir, "release-notes.md"), "w") as f:
        f.write((notes or "Экспериментальная сборка.") + "\n\n")
        f.write(f'Коммит: `{v["commit"]}`  \nSHA-256:\n\n```\n')
        for item in files:
            f.write(f'{item["sha256"]}  {item["name"]}\n')
        f.write("```\n")
    print(json.dumps(release, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
