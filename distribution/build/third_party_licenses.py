#!/usr/bin/env python3
"""Collect the licenses of everything compiled into the game binary: THIRD-PARTY-LICENSES.txt.

Veloren itself is GPL-3.0 (LICENSE). The binary also contains ~600 third-party crates under MIT,
Apache-2.0, BSD, Zlib, ... and C/C++ code bundled by some of them (shaderc: glslang, SPIRV-Tools).
Most of these licenses require their copyright and license notice to accompany binary copies, so
every archive ships this file. Run it where the build ran (it reads the cargo registry sources):

  third_party_licenses.py --target x86_64-unknown-linux-gnu --features "$CLIENT_FEATURES" --out FILE

Fails if a crate's license is unknown, so a new dependency cannot slip in unnoticed.
"""
import argparse
import collections
import hashlib
import json
import os
import re
import subprocess
import sys

PACKAGE = "veloren-voxygen"
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|notice|copyright|unlicense|authors)([-_.].*)?$", re.I)
# Bundled C/C++ sources inside some crates carry their own license files a level or two deeper.
NESTED_DIRS = 3
MIT_TEXT = """MIT License (standard text, for the components above that name MIT)

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES
OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def run(*cmd, cwd=None):
    return subprocess.run(cmd, check=True, capture_output=True, text=True, cwd=cwd).stdout


def license_files(pkg_dir, license_file_field):
    found = []
    if license_file_field:
        p = os.path.join(pkg_dir, license_file_field)
        if os.path.isfile(p):
            found.append(p)
    for root, dirs, files in os.walk(pkg_dir):
        depth = os.path.relpath(root, pkg_dir).count(os.sep) + (root != pkg_dir)
        dirs[:] = sorted(d for d in dirs if not d.startswith(".") and d not in ("target", "tests", "benches", "examples"))
        if depth >= NESTED_DIRS:
            dirs[:] = []
        for f in sorted(files):
            if LICENSE_FILE.match(f) and not f.endswith((".rs", ".py", ".c", ".h", ".cpp", ".json", ".yml", ".toml")):
                p = os.path.join(root, f)
                if p not in found and os.path.getsize(p) < 200_000:
                    found.append(p)
    return found


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--target", required=True)
    ap.add_argument("--features", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--manifest-dir", default=".")
    a = ap.parse_args()

    # Exactly the crates linked into the game for this target and these features.
    tree = run("cargo", "tree", "--locked", "-p", PACKAGE, "--no-default-features", "--features", a.features,
               "--target", a.target, "-e", "normal", "--prefix", "none", "--format", "{p}", cwd=a.manifest_dir)
    wanted = set()
    for line in tree.splitlines():
        m = re.match(r"^(\S+) v(\S+)", line.strip())
        if m:
            wanted.add((m.group(1), m.group(2)))

    meta = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", a.target,
                          cwd=a.manifest_dir))
    members = set(meta["workspace_members"])
    pkgs = []
    for p in meta["packages"]:
        if (p["name"], p["version"]) not in wanted or p["id"] in members:
            continue
        pkgs.append(p)
    pkgs.sort(key=lambda p: (p["name"].lower(), p["version"]))

    # Git dependencies (Veloren's own auth crates) may have no license metadata: use the license
    # file at the root of their repository checkout, and name the license from its first line.
    for p in pkgs:
        if p.get("license") or p.get("license_file") or not (p.get("source") or "").startswith("git+"):
            continue
        d = os.path.dirname(p["manifest_path"])
        while d != os.path.dirname(d) and not os.path.exists(os.path.join(d, ".cargo-ok")):
            d = os.path.dirname(d)
        for f in ("LICENSE", "LICENSE.md", "COPYING"):
            if os.path.isfile(os.path.join(d, f)):
                first = open(os.path.join(d, f), encoding="utf-8", errors="replace").read().strip().splitlines()[0]
                p["license"] = "GPL-3.0" if "GNU GENERAL PUBLIC LICENSE" in first.upper() else first.strip()
                p["license_file"] = os.path.relpath(os.path.join(d, f), os.path.dirname(p["manifest_path"]))
                break

    unknown = [f'{p["name"]} {p["version"]}' for p in pkgs if not (p.get("license") or p.get("license_file"))]
    if unknown:
        sys.exit("no license metadata: " + ", ".join(unknown))

    texts = collections.OrderedDict()      # sha -> (text, [crates])
    missing = []
    for p in pkgs:
        pdir = os.path.dirname(p["manifest_path"])
        files = license_files(pdir, p.get("license_file"))
        label = f'{p["name"]} {p["version"]}'
        if not files:
            missing.append(p)
            continue
        for f in files:
            with open(f, encoding="utf-8", errors="replace") as fh:
                text = fh.read().strip()
            rel = os.path.relpath(f, pdir)
            h = hashlib.sha256(text.encode()).hexdigest()
            texts.setdefault(h, [text, []])[1].append(f"{label} ({rel})")

    by_license = collections.Counter(p.get("license") or "see license file" for p in pkgs)
    out = []
    out.append("Third-party software in this build of the game")
    out.append("=" * 47)
    out.append("")
    out.append("The game (Veloren and this fork) is licensed under the GNU GPL v3, see LICENSE.")
    out.append(f"The program also contains the following {len(pkgs)} third-party components (target {a.target}).")
    out.append("Their licenses and copyright notices follow. Assets (models, sounds, fonts, music) and their")
    out.append("authors are listed in assets/credits.ron and in the game under Credits.")
    out.append("")
    out.append("Licenses by count:")
    for lic, n in by_license.most_common():
        out.append(f"  {n:4d}  {lic}")
    out.append("")
    out.append("Components:")
    for p in pkgs:
        src = p.get("repository") or p.get("homepage") or ""
        out.append(f'  {p["name"]} {p["version"]}  [{p.get("license") or "license file"}]  {src}'.rstrip())
    if missing:
        out.append("")
        out.append("Components whose package ships no license file. They are licensed under the license named in")
        out.append("their metadata; the standard texts of those licenses (MIT below, Apache-2.0, BSD, Zlib, ...")
        out.append("as used by other components in this file) apply, with copyright held by the authors named:")
        for p in missing:
            authors = ", ".join(a.split(" <")[0] for a in p.get("authors") or []) or "the authors"
            out.append(f'  {p["name"]} {p["version"]}  [{p.get("license")}]  Copyright (c) {authors}  '
                       f'{p.get("repository") or ""}'.rstrip())
        out.append("")
        out.append(MIT_TEXT)
    out.append("")
    for text, crates in texts.values():
        out.append("-" * 100)
        out.append("Used by: " + ", ".join(crates))
        out.append("")
        out.append(text)
        out.append("")
    with open(a.out, "w", encoding="utf-8") as f:
        f.write("\n".join(out) + "\n")
    print(f"{a.out}: {len(pkgs)} components, {len(texts)} distinct license texts, "
          f"{len(missing)} without a license file", file=sys.stderr)


if __name__ == "__main__":
    main()
