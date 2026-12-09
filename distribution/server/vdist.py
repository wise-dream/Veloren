#!/usr/bin/env python3
"""vdist: publishes client releases of the fork on this server and keeps the site up to date.

    vdist sync                 import new GitHub releases, advance their state, re-render the site
    vdist list                 releases known to this server and their state
    vdist withdraw VERSION     roll back: hide a release; for stable ones the server follows
    vdist restore VERSION      undo a withdraw
    vdist retry VERSION        try the server deploy of a stable release again after a failure
    vdist import TAG           (re)import one release, e.g. after it was pruned
    vdist verify [VERSION]     re-check sizes and SHA-256 of the published files
    vdist render               rebuild index.html, manifest.json and the updater API from state
    vdist status               probe the game server and write status.json

Release life cycle (state/releases.json):
  experimental:  imported -> live
  stable:        imported -> pending_server -> live          (server runs the release commit)
                                           \\-> server_failed  (deploy failed; previous stays live)
  any:           live -> withdrawn -> (restore) ...;  old ones are pruned (files deleted)

A release is imported only when it is a published (non-draft) GitHub release whose release.json
lists every required platform, whose files match release.json and SHA256SUMS in size and SHA-256,
whose zips pass a full CRC test with a BUILD_INFO.json matching the release, and whose tag points
to the commit release.json names. Files are downloaded into staging/ and moved into the public
tree with one rename, so the site never links to a partial release.

The game server follows the newest live-or-pending stable release: vdist writes its commit to
state/server_target and /opt/veloren/scripts/deploy.sh (veloren-cd.service) deploys it.
Docs: distribution/README.md in the repository.
"""
import argparse
import contextlib
import datetime as dt
import fcntl
import hashlib
import html
import json
import os
import re
import shutil
import ssl
import subprocess
import sys
import tempfile
import time
import urllib.request
import zipfile

DIST = os.environ.get("VDIST_ROOT", "/opt/veloren/dist")
PUBLIC = os.path.join(DIST, "public")
STATE_DIR = os.path.join(DIST, "state")
STAGING = os.path.join(DIST, "staging")
SITE_SRC = os.path.join(DIST, "site")
CONF = os.path.join(DIST, "release.env")
RELEASES = os.path.join(STATE_DIR, "releases.json")
SERVER_TARGET = os.path.join(STATE_DIR, "server_target")
DEPLOY_STATE = os.environ.get("VDIST_DEPLOY_STATE", "/opt/veloren/state")
PROBE = "/opt/veloren/scripts/probe.py"
GAME_HOST, GAME_PORT = "95.216.13.167", 14004
AUTH_HEALTH = "https://95-216-13-167.sslip.io:14010/health"  # public name: also checks the cert
# Test world and its own login server (distribution/server/test-server): status-test.json
TEST_PORT = 14104
TEST_AUTH_HEALTH = "https://veloren.wise-dream.site:14110/health"
GH_REPO = os.environ.get("VDIST_GH_REPO", "wise-dream/veloren")
KEEP = {"stable": 5, "experimental": 3}
DOWNLOADS_URL = "/downloads"
MONTHS = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа",
          "сентября", "октября", "ноября", "декабря"]


# --- helpers ---------------------------------------------------------------------------------

def log(msg):
    print(f"{dt.datetime.now(dt.timezone.utc):%Y-%m-%dT%H:%M:%SZ} {msg}", flush=True)


def die(msg):
    log(f"error: {msg}")
    sys.exit(1)


def now_iso():
    return dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def conf():
    values = {}
    with open(CONF) as f:
        for line in f:
            m = re.match(r'^([A-Z_]+)="?(.*?)"?\s*$', line)
            if m:
                values[m.group(1)] = m.group(2)
    return values


def tag_re(prefix):
    return re.compile(r"^" + re.escape(prefix) +
                      r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z][0-9A-Za-z.-]*))?$")


def semver_key(version):
    """Sort key for MAJOR.MINOR.PATCH[-PRE] following semver precedence."""
    m = re.match(r"^(\d+)\.(\d+)\.(\d+)(?:-(.+))?$", version)
    if not m:
        return ((0, 0, 0), 0, ())
    core = tuple(int(x) for x in m.groups()[:3])
    if m.group(4) is None:
        return (core, 1, ())
    pre = tuple((0, int(p), "") if p.isdigit() else (1, 0, p) for p in m.group(4).split("."))
    return (core, 0, pre)


def atomic_write(path, data, mode=0o644):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=os.path.dirname(path), prefix=".tmp-")
    with os.fdopen(fd, "wb") as f:
        f.write(data if isinstance(data, bytes) else data.encode())
    os.chmod(tmp, mode)
    os.replace(tmp, path)


def write_json(path, obj):
    atomic_write(path, json.dumps(obj, indent=2, ensure_ascii=False) + "\n")


def read_json(path, default):
    try:
        with open(path) as f:
            return json.load(f)
    except FileNotFoundError:
        return default


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while chunk := f.read(1 << 20):
            h.update(chunk)
    return h.hexdigest()


@contextlib.contextmanager
def locked():
    os.makedirs(STATE_DIR, exist_ok=True)
    with open(os.path.join(STATE_DIR, "vdist.lock"), "w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            log("another vdist run holds the lock, skipping")
            sys.exit(0)
        yield


def gh_api(path):
    """GitHub REST call: through the gh CLI if it is logged in (higher rate limit), else anonymous
    (enough for public releases: ~30 calls an hour)."""
    try:
        out = subprocess.run(["gh", "api", "-H", "Accept: application/vnd.github+json", path],
                             check=True, capture_output=True, text=True, timeout=60).stdout
        return json.loads(out)
    except (FileNotFoundError, subprocess.CalledProcessError, subprocess.TimeoutExpired) as e:
        if isinstance(e, subprocess.CalledProcessError) and "Not Found" in (e.stderr or ""):
            raise
        req = urllib.request.Request(f"https://api.github.com/{path}",
                                     headers={"Accept": "application/vnd.github+json", "User-Agent": "vdist"})
        with urllib.request.urlopen(req, timeout=60) as resp:
            return json.load(resp)


def download(url, dest, size=None):
    """curl with resume and retries; returns nothing, raises on failure."""
    cmd = ["curl", "-fsSL", "--retry", "5", "--retry-delay", "3", "--retry-all-errors",
           "--connect-timeout", "20", "-C", "-", "-o", dest, url]
    for attempt in range(3):
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode == 0 and (size is None or os.path.getsize(dest) == size):
            return
        log(f"download attempt {attempt + 1} of {os.path.basename(dest)} failed: {r.stderr.strip()[:200]}")
        if size is not None and os.path.exists(dest) and os.path.getsize(dest) > size:
            os.unlink(dest)
        time.sleep(5)
    raise RuntimeError(f"could not download {url}")


def tag_commit(tag):
    out = subprocess.run(["git", "ls-remote", f"https://github.com/{GH_REPO}.git",
                          f"refs/tags/{tag}", f"refs/tags/{tag}^{{}}"],
                         check=True, capture_output=True, text=True, timeout=60).stdout
    refs = dict(reversed(line.split("\t")) for line in out.splitlines() if "\t" in line)
    return refs.get(f"refs/tags/{tag}^{{}}") or refs.get(f"refs/tags/{tag}")


def human_size(n):
    return f"{n / 1048576:.0f} МБ" if n < 1 << 30 else f"{n / (1 << 30):.2f} ГБ".replace(".", ",")


def ru_date(iso):
    d = dt.datetime.strptime(iso[:10], "%Y-%m-%d")
    return f"{d.day} {MONTHS[d.month - 1]} {d.year}"


def deploy_state(name):
    try:
        with open(os.path.join(DEPLOY_STATE, name)) as f:
            return f.read().strip()
    except FileNotFoundError:
        return ""


# --- state ----------------------------------------------------------------------------------

def load_state():
    return read_json(RELEASES, {"schema": 1, "releases": {}})


def save_state(state):
    write_json(RELEASES, state)


def by_channel(state, channel, statuses):
    rels = [r for r in state["releases"].values() if r["channel"] == channel and r["status"] in statuses]
    return sorted(rels, key=lambda r: semver_key(r["version"]), reverse=True)


def latest(state, channel):
    rels = by_channel(state, channel, {"live"})
    return rels[0] if rels else None


# --- import ---------------------------------------------------------------------------------

def validate_release_json(rel, tag, cfg):
    required = cfg["REQUIRED_PLATFORMS"].split()
    m = tag_re(cfg["TAG_PREFIX"]).match(tag)
    if not m:
        raise ValueError(f"tag {tag} does not match {cfg['TAG_PREFIX']}MAJOR.MINOR.PATCH[-SUFFIX]")
    if rel.get("schema") != 1 or rel.get("tag") != tag:
        raise ValueError("release.json schema/tag mismatch")
    if rel.get("version") != tag[len(cfg["TAG_PREFIX"]):]:
        raise ValueError("release.json version does not match the tag")
    expected_channel = "experimental" if m.group(4) else "stable"
    if rel.get("channel") != expected_channel:
        raise ValueError(f"release.json channel {rel.get('channel')} != {expected_channel}")
    if not re.fullmatch(r"[0-9a-f]{40}", rel.get("commit", "")):
        raise ValueError("release.json has no commit")
    names = set()
    for f in rel["files"]:
        if not re.fullmatch(r"[A-Za-z0-9._-]+\.zip", f["name"]) or f["name"] in names:
            raise ValueError(f"bad file name {f['name']!r}")
        if not re.fullmatch(r"[0-9a-f]{64}", f["sha256"]) or not isinstance(f["size"], int):
            raise ValueError(f"bad checksum/size for {f['name']}")
        names.add(f["name"])
    missing = set(required) - {f["platform"] for f in rel["files"]}
    if missing:
        raise ValueError(f"missing required platforms: {', '.join(sorted(missing))}")


def check_zip(path, rel, platform):
    with zipfile.ZipFile(path) as z:
        bad = z.testzip()
        if bad:
            raise ValueError(f"{os.path.basename(path)}: CRC error in {bad}")
        info = json.loads(z.read("BUILD_INFO.json"))
        names = set(z.namelist())
        unpacked = sum(i.file_size for i in z.infolist())
    exe = "veloren-voxygen.exe" if platform.startswith("windows") else "veloren-voxygen"
    if exe not in names or "assets/common/" not in names or "LICENSE" not in names:
        raise ValueError(f"{os.path.basename(path)}: incomplete archive")
    if (info.get("commit"), info.get("version"), info.get("platform")) != (rel["commit"], rel["version"], platform):
        raise ValueError(f"{os.path.basename(path)}: BUILD_INFO.json does not match release.json")
    return unpacked


def import_release(gh_rel, cfg, state):
    tag = gh_rel["tag_name"]
    assets = {a["name"]: a for a in gh_rel["assets"]}
    for name in ("release.json", "SHA256SUMS"):
        if name not in assets:
            raise ValueError(f"{name} is not attached to the release")
    os.makedirs(STAGING, exist_ok=True)
    work = tempfile.mkdtemp(dir=STAGING, prefix=f"{tag}.")
    try:
        download(assets["release.json"]["browser_download_url"], os.path.join(work, "release.json"))
        download(assets["SHA256SUMS"]["browser_download_url"], os.path.join(work, "SHA256SUMS"))
        rel = read_json(os.path.join(work, "release.json"), None)
        validate_release_json(rel, tag, cfg)

        sums = {}
        with open(os.path.join(work, "SHA256SUMS")) as f:
            for line in f:
                digest, name = line.split()
                sums[name.lstrip("*")] = digest
        commit = tag_commit(tag)
        if commit != rel["commit"]:
            raise ValueError(f"tag {tag} points to {commit}, release.json says {rel['commit']}")

        for f in rel["files"]:
            a = assets.get(f["name"])
            if a is None or a["size"] != f["size"]:
                raise ValueError(f"{f['name']}: asset missing or size differs from release.json")
            if sums.get(f["name"]) != f["sha256"]:
                raise ValueError(f"{f['name']}: SHA256SUMS and release.json disagree")
            dest = os.path.join(work, f["name"])
            log(f"{tag}: downloading {f['name']} ({human_size(f['size'])})")
            download(a["browser_download_url"], dest, f["size"])
            digest = sha256_file(dest)
            if digest != f["sha256"]:
                raise ValueError(f"{f['name']}: SHA-256 {digest} != {f['sha256']}")
            f["unpacked_size"] = check_zip(dest, rel, f["platform"])
            log(f"{tag}: {f['name']} verified (size, SHA-256, CRC of every entry, BUILD_INFO)")

        for name in os.listdir(work):
            os.chmod(os.path.join(work, name), 0o644)
        os.chmod(work, 0o755)
        final = os.path.join(PUBLIC, "downloads", rel["version"])
        os.makedirs(os.path.dirname(final), exist_ok=True)
        if os.path.exists(final):
            old = final + f".replaced-{int(time.time())}"
            os.rename(final, old)
            shutil.rmtree(old)
        os.rename(work, final)  # same filesystem: the release appears complete or not at all
    except BaseException:
        shutil.rmtree(work, ignore_errors=True)
        raise

    state["releases"][rel["version"]] = {
        "version": rel["version"],
        "tag": tag,
        "channel": rel["channel"],
        "commit": rel["commit"],
        "commit_time": rel["commit_time"],
        "release_time": rel["release_time"],
        "imported_at": now_iso(),
        "notes": rel.get("notes", ""),
        "source": rel["source"],
        "github_release": gh_rel["html_url"],
        "files": rel["files"],
        "status": "pending_server" if rel["channel"] == "stable" else "live",
        "history": [f"{now_iso()} imported"],
    }
    log(f"{tag}: imported as {state['releases'][rel['version']]['status']}")


def set_status(r, status, why):
    if r["status"] != status:
        r["history"].append(f"{now_iso()} {r['status']} -> {status}: {why}")
        r["status"] = status
        log(f"{r['tag']}: {status} ({why})")


def advance_server(state):
    """Point the game server at the newest stable release and promote it once it runs it."""
    deployed, failed = deploy_state("deployed_sha"), deploy_state("failed_sha")
    candidates = by_channel(state, "stable", {"pending_server", "live"})
    for r in candidates:
        if r["status"] == "pending_server" and r["commit"] == failed and r["commit"] != deployed:
            set_status(r, "server_failed", "deploy.sh could not build/start the server (see /opt/veloren/logs)")
    candidates = by_channel(state, "stable", {"pending_server", "live"})
    if not candidates:
        return
    target = candidates[0]
    current = ""
    with contextlib.suppress(FileNotFoundError):
        current = open(SERVER_TARGET).read().strip()
    if current != target["commit"]:
        atomic_write(SERVER_TARGET, target["commit"] + "\n")
        log(f"server target -> {target['tag']} ({target['commit'][:12]})")
    if target["status"] == "pending_server" and deployed == target["commit"]:
        set_status(target, "live", "game server runs this commit")
        for r in candidates[1:]:
            if r["status"] == "pending_server":
                set_status(r, "live", f"superseded by {target['version']}")


def prune(state):
    changed = False
    for channel, keep in KEEP.items():
        rels = by_channel(state, channel, {"live", "withdrawn", "server_failed", "pending_server"})
        current = latest(state, channel)
        for r in rels[keep:]:
            if current and r["version"] == current["version"]:
                continue
            if r["status"] == "pending_server":
                continue
            shutil.rmtree(os.path.join(PUBLIC, "downloads", r["version"]), ignore_errors=True)
            set_status(r, "pruned", f"keeping the newest {keep} {channel} releases")
            changed = True
    return changed


def cmd_sync(args):
    cfg = conf()
    with locked():
        state = load_state()
        rx = tag_re(cfg["TAG_PREFIX"])
        gh_error = None
        try:
            gh_releases = gh_api(f"repos/{GH_REPO}/releases?per_page=50")
        except Exception as e:  # GitHub unreachable: keep serving and following the server
            gh_error, gh_releases = e, []
            log(f"cannot list GitHub releases: {e}")
        for gh_rel in sorted(gh_releases, key=lambda r: r.get("published_at") or ""):
            tag = gh_rel["tag_name"]
            if gh_rel["draft"] or not rx.match(tag):
                continue
            version = tag[len(cfg["TAG_PREFIX"]):]
            if version in state["releases"]:
                continue
            failed = state.setdefault("failed_imports", {})
            if failed.get(tag, {}).get("attempts", 0) >= 3 and not args.retry_failed:
                continue
            try:
                import_release(gh_rel, cfg, state)
                failed.pop(tag, None)
            except Exception as e:
                entry = failed.setdefault(tag, {"attempts": 0})
                entry["attempts"] += 1
                entry["last_error"] = str(e)[:500]
                entry["last_attempt"] = now_iso()
                log(f"{tag}: NOT imported (attempt {entry['attempts']}): {e}")
            save_state(state)
        advance_server(state)
        prune(state)
        save_state(state)
        render(state, cfg)
    if gh_error:
        sys.exit(1)


def cmd_import(args):
    cfg = conf()
    with locked():
        state = load_state()
        gh_rel = gh_api(f"repos/{GH_REPO}/releases/tags/{args.tag}")
        if gh_rel["draft"]:
            die("release is still a draft")
        version = args.tag[len(cfg["TAG_PREFIX"]):]
        old = state["releases"].pop(version, None)
        try:
            import_release(gh_rel, cfg, state)
        except Exception as e:
            if old:
                state["releases"][version] = old
            die(f"{args.tag}: {e}")
        if old:
            state["releases"][version]["history"] = old["history"] + state["releases"][version]["history"]
        advance_server(state)
        save_state(state)
        render(state, cfg)


def find(state, version):
    r = state["releases"].get(version.removeprefix(conf()["TAG_PREFIX"]))
    if not r:
        die(f"unknown release {version}; see `vdist list`")
    return r


def cmd_withdraw(args):
    with locked():
        state = load_state()
        r = find(state, args.version)
        if r["status"] not in ("live", "pending_server", "server_failed"):
            die(f"{r['tag']} is {r['status']}")
        set_status(r, "withdrawn", args.reason or "withdrawn by an admin")
        advance_server(state)
        save_state(state)
        render(state, conf())
        if r["channel"] == "stable":
            nxt = latest(state, "stable")
            log(f"stable is now {nxt['tag'] if nxt else 'empty'}; the game server follows within a minute "
                f"(journalctl -u veloren-cd -f)")


def cmd_restore(args):
    with locked():
        state = load_state()
        r = find(state, args.version)
        if r["status"] != "withdrawn":
            die(f"{r['tag']} is {r['status']}, not withdrawn")
        if not os.path.isdir(os.path.join(PUBLIC, "downloads", r["version"])):
            die("files are gone (pruned?); use `vdist import TAG`")
        set_status(r, "pending_server" if r["channel"] == "stable" else "live", "restored by an admin")
        advance_server(state)
        save_state(state)
        render(state, conf())


def cmd_retry(args):
    with locked():
        state = load_state()
        r = find(state, args.version)
        if r["status"] != "server_failed":
            die(f"{r['tag']} is {r['status']}, not server_failed")
        if deploy_state("failed_sha") == r["commit"]:
            os.unlink(os.path.join(DEPLOY_STATE, "failed_sha"))
        set_status(r, "pending_server", "server deploy retried by an admin")
        advance_server(state)
        save_state(state)
        render(state, conf())


def cmd_verify(args):
    state = load_state()
    rels = [find(state, args.version)] if args.version else \
        [r for r in state["releases"].values() if r["status"] in ("live", "pending_server", "withdrawn")]
    bad = 0
    for r in rels:
        for f in r["files"]:
            path = os.path.join(PUBLIC, "downloads", r["version"], f["name"])
            ok = os.path.exists(path) and os.path.getsize(path) == f["size"] and sha256_file(path) == f["sha256"]
            print(f"{'OK  ' if ok else 'FAIL'} {r['version']:<20} {f['name']}")
            bad += not ok
    sys.exit(1 if bad else 0)


def cmd_list(args):
    state = load_state()
    rels = sorted(state["releases"].values(), key=lambda r: (r["channel"], semver_key(r["version"])), reverse=True)
    tgt = ""
    with contextlib.suppress(FileNotFoundError):
        tgt = open(SERVER_TARGET).read().strip()
    print(f"game server: running {deploy_state('deployed_sha')[:12] or '?'}, target {tgt[:12] or '-'}")
    for ch in ("stable", "experimental"):
        lt = latest(state, ch)
        print(f"latest {ch}: {lt['tag'] if lt else '-'}")
    print()
    print(f"{'TAG':<24} {'CHANNEL':<13} {'STATUS':<15} {'COMMIT':<13} RELEASED")
    for r in rels:
        print(f"{r['tag']:<24} {r['channel']:<13} {r['status']:<15} {r['commit'][:12]:<13} {r['release_time']}")
    for tag, f in state.get("failed_imports", {}).items():
        print(f"{tag:<24} {'?':<13} {'import_failed':<15} {'':<13} {f['last_attempt']}  {f['last_error'][:80]}")


# --- status ---------------------------------------------------------------------------------

def probe_server(port=GAME_PORT, auth_health=AUTH_HEALTH):
    st = {"checked_at": now_iso(), "online": False}
    # A second try before "offline": the login screen shows this status to players, and one
    # handshake that was not answered in time (seen once in hours, under load) is not an outage
    for attempt in range(2):
        try:
            out = subprocess.run([sys.executable, "-I", PROBE, GAME_HOST, str(port), "--json", "--timeout", "8"],
                                 capture_output=True, text=True, timeout=20)
            if out.returncode == 0:
                info = json.loads(out.stdout)
                st.pop("error", None)
                st.update(online=True, name=info.get("name"), git_hash=info.get("git_hash"),
                          git_date=info.get("git_date"), network_version=info.get("network_version"),
                          address=GAME_HOST if port == GAME_PORT else f"{GAME_HOST}:{port}")
                break
            st["error"] = (out.stderr or out.stdout).strip()[-200:]
        except Exception as e:
            st["error"] = str(e)[:200]
    try:
        with urllib.request.urlopen(auth_health, timeout=5, context=ssl.create_default_context()) as resp:
            st["auth_online"] = resp.status == 200
    except Exception:
        st["auth_online"] = False
    return st


def cmd_status(args):
    st = probe_server()
    state = load_state()
    stable = latest(state, "stable")
    st["stable_version"] = stable["version"] if stable else None
    st["matches_stable"] = bool(stable and st.get("git_hash") and stable["commit"].startswith(st["git_hash"]))
    prev = read_json(os.path.join(PUBLIC, "status.json"), {})
    write_json(os.path.join(PUBLIC, "status.json"), st)
    keys = ("online", "git_hash", "auth_online", "matches_stable")
    # The login screen of the client shows the test world's status too (no stable version there)
    test = probe_server(TEST_PORT, TEST_AUTH_HEALTH)
    test["stable_version"] = st["stable_version"]
    test["matches_stable"] = bool(stable and test.get("git_hash") and stable["commit"].startswith(test["git_hash"]))
    write_json(os.path.join(PUBLIC, "status-test.json"), test)
    if any(prev.get(k) != st.get(k) for k in keys):
        log(f"server status changed: " + ", ".join(f"{k}={st.get(k)}" for k in keys))
        with contextlib.suppress(BlockingIOError, OSError):
            with open(os.path.join(STATE_DIR, "vdist.lock"), "w") as lock:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                render(state, conf())


# --- rendering --------------------------------------------------------------------------------

def md_inline(text):
    text = html.escape(text, quote=False)
    text = re.sub(r"`([^`]+)`", r"<code>\1</code>", text)
    text = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", text)
    text = re.sub(r"\[([^\]]+)\]\((https?://[^)\s]+)\)",
                  lambda m: f'<a href="{html.escape(m.group(2))}">{m.group(1)}</a>', text)
    return text


def md_to_html(md):
    """Tiny Markdown subset for release notes: paragraphs and '-' lists (with continuation lines)."""
    out, para, items = [], [], []

    def flush():
        if para:
            out.append(f"<p>{md_inline(' '.join(para))}</p>")
            para.clear()
        if items:
            out.append("<ul>" + "".join(f"<li>{md_inline(i)}</li>" for i in items) + "</ul>")
            items.clear()

    for line in md.splitlines():
        s = line.strip()
        if not s:
            flush()
        elif s.startswith(("- ", "* ")):
            if para:
                flush()
            items.append(s[2:])
        elif items and line.startswith("  "):
            items[-1] += " " + s
        else:
            if items:
                flush()
            para.append(s)
    flush()
    return "\n".join(out)


def public_release(r, base):
    d = os.path.join(DOWNLOADS_URL, r["version"])
    return {
        "version": r["version"],
        "tag": r["tag"],
        "channel": r["channel"],
        "status": r["status"],
        "commit": r["commit"],
        "commit_time": r["commit_time"],
        "release_time": r["release_time"],
        "notes": r["notes"],
        "source": r["source"],
        "checksums_url": base + f"{d}/SHA256SUMS",
        "files": [{**{k: f.get(k) for k in ("platform", "os", "arch", "name", "size", "sha256", "unpacked_size")},
                   "url": base + f"{d}/{f['name']}"} for f in r["files"]],
    }


def write_update_api(state):
    """Static copy of the Airshipper download-server API (see README: auto-update)."""
    api = os.path.join(PUBLIC, "update")
    for stale in os.listdir(PUBLIC):
        if stale.startswith(".update-"):
            shutil.rmtree(os.path.join(PUBLIC, stale), ignore_errors=True)
    tmp = tempfile.mkdtemp(dir=PUBLIC, prefix=".update-")
    channels = {}
    for ch in ("stable", "experimental"):
        r = latest(state, ch)
        if not r:
            continue
        for f in r["files"]:
            os_, arch = f["platform"].split("-", 1)
            channels.setdefault((os_, arch), []).append(ch)
            vdir = os.path.join(tmp, "version", os_, arch)
            ldir = os.path.join(tmp, "latest", os_, arch)
            os.makedirs(vdir, exist_ok=True)
            os.makedirs(ldir, exist_ok=True)
            with open(os.path.join(vdir, ch), "w") as fh:
                fh.write(r["tag"])
            # nginx serves the zip through the symlink (Range requests work, so the updater can
            # read just the central directory and fetch only changed files).
            os.symlink(f"../../../../downloads/{r['version']}/{f['name']}", os.path.join(ldir, ch))
    for (os_, arch), chans in channels.items():
        os.makedirs(os.path.join(tmp, "channels", os_), exist_ok=True)
        with open(os.path.join(tmp, "channels", os_, arch), "w") as fh:
            json.dump(chans, fh)
    os.makedirs(os.path.join(tmp, "api"), exist_ok=True)
    with open(os.path.join(tmp, "api", "version"), "w") as fh:
        json.dump({"version": 1}, fh)
    with open(os.path.join(tmp, "announcement"), "w") as fh:
        json.dump({"message": None, "last_change": "2026-12-07T00:00:00Z"}, fh)
    for root, dirs, files in os.walk(tmp):
        os.chmod(root, 0o755)
        for name in files:
            if not os.path.islink(os.path.join(root, name)):
                os.chmod(os.path.join(root, name), 0o644)
    old = api + ".old"
    shutil.rmtree(old, ignore_errors=True)
    if os.path.exists(api):
        os.rename(api, old)
    os.rename(tmp, api)
    shutil.rmtree(old, ignore_errors=True)


def publish_static():
    """Copy site/static to public/static with content-hashed names; returns {name: url}."""
    src = os.path.join(SITE_SRC, "static")
    dst = os.path.join(PUBLIC, "static")
    os.makedirs(dst, exist_ok=True)
    urls, keep = {}, set()
    for root, _, files in os.walk(src):
        for name in sorted(files):
            path = os.path.join(root, name)
            rel = os.path.relpath(path, src)
            stem, ext = os.path.splitext(rel)
            hashed = f"{stem}.{sha256_file(path)[:10]}{ext}"
            target = os.path.join(dst, hashed)
            if not os.path.exists(target):
                os.makedirs(os.path.dirname(target), exist_ok=True)
                shutil.copyfile(path, target + ".tmp")
                os.chmod(target + ".tmp", 0o644)
                os.replace(target + ".tmp", target)
            urls[rel] = f"/static/{hashed}"
            keep.add(os.path.normpath(target))
    # Drop old versions after a day (pages cached by browsers may still reference them).
    for root, _, files in os.walk(dst):
        for name in files:
            path = os.path.normpath(os.path.join(root, name))
            if path not in keep and time.time() - os.path.getmtime(path) > 86400:
                os.unlink(path)
    return urls


def render(state, cfg):
    site_cfg = read_json(os.path.join(SITE_SRC, "site.json"), {})
    base = site_cfg.get("base_url", "").rstrip("/")
    rels = [r for r in state["releases"].values() if r["status"] == "live"]
    rels.sort(key=lambda r: semver_key(r["version"]), reverse=True)
    manifest = {
        "schema": 1,
        "project": cfg["PROJECT_NAME"],
        "generated_at": now_iso(),
        "channels": {ch: {"latest": (latest(state, ch) or {}).get("version")} for ch in ("stable", "experimental")},
        "releases": [public_release(r, base) for r in rels],
    }
    write_json(os.path.join(PUBLIC, "manifest.json"), manifest)
    write_update_api(state)
    if os.path.exists(os.path.join(SITE_SRC, "index.html")):
        import importlib.util
        spec = importlib.util.spec_from_file_location("site_render", os.path.join(SITE_SRC, "render.py"))
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        static = publish_static()
        status = read_json(os.path.join(PUBLIC, "status.json"), {})
        page = mod.render_page(
            template=open(os.path.join(SITE_SRC, "index.html"), encoding="utf-8").read(),
            manifest=manifest, status=status, static=static, site=site_cfg,
            helpers={"md_to_html": md_to_html, "human_size": human_size, "ru_date": ru_date},
        )
        atomic_write(os.path.join(PUBLIC, "index.html"), page)
        for extra in ("robots.txt", "favicon.ico"):
            p = os.path.join(SITE_SRC, extra)
            if os.path.exists(p):
                shutil.copyfile(p, os.path.join(PUBLIC, extra))
    log(f"rendered site: stable={manifest['channels']['stable']['latest']} "
        f"experimental={manifest['channels']['experimental']['latest']}")


def cmd_render(args):
    with locked():
        render(load_state(), conf())


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("sync")
    p.add_argument("--retry-failed", action="store_true", help="retry imports that failed 3 times")
    p.set_defaults(fn=cmd_sync)
    sub.add_parser("list").set_defaults(fn=cmd_list)
    p = sub.add_parser("withdraw", aliases=["rollback"])
    p.add_argument("version")
    p.add_argument("--reason")
    p.set_defaults(fn=cmd_withdraw)
    p = sub.add_parser("restore")
    p.add_argument("version")
    p.set_defaults(fn=cmd_restore)
    p = sub.add_parser("retry")
    p.add_argument("version")
    p.set_defaults(fn=cmd_retry)
    p = sub.add_parser("import")
    p.add_argument("tag")
    p.set_defaults(fn=cmd_import)
    p = sub.add_parser("verify")
    p.add_argument("version", nargs="?")
    p.set_defaults(fn=cmd_verify)
    sub.add_parser("render").set_defaults(fn=cmd_render)
    sub.add_parser("status").set_defaults(fn=cmd_status)
    args = ap.parse_args()
    os.umask(0o022)
    args.fn(args)


if __name__ == "__main__":
    main()
