#!/usr/bin/env python3
"""Private auth server for Veloren: any nickname + one shared server password.

Speaks the veloren-auth HTTP API (gitlab.com/veloren/auth), so the OFFICIAL client (Airshipper/Voxygen)
and the OFFICIAL server image work unchanged:
  POST /generate_token   {"username", "password": net_prehash(pw)} -> {"token": {"unique": u64}}   (client)
  POST /verify           {"token": {"unique": u64}}                -> {"uuid"}                     (game server)
  POST /uuid_to_username {"uuid"}                                  -> {"username"}                 (game server)
  POST /username_to_uuid {"username"}                              -> {"uuid"}                     (admin add)
  POST /register                                                   -> 403 (no registration needed)
  GET  /health, /ping

Rules:
  * any name of 3..32 chars [A-Za-z0-9_-] + the shared password -> login (no registration, no whitelist);
  * names listed as admins can log in ONLY with their personal password (shared password refused);
  * reserved names (admin, owner, server, ...) that are not admin accounts cannot be used at all;
  * UUID = uuid5(fixed namespace, lowercase(name)) -> stable forever, case-insensitive
    ("Kamil" and "kamil" are the same player, displayed with the casing of the first login);
  * secrets: /data/secrets.json (scrypt of the client prehash, per-entry random salt; never the password),
    reloaded automatically when the file changes (password change without restart);
  * rate limits on /generate_token: attempts per IP; failures per IP, per /24 (/64) subnet, per nickname
    (so cycling nicknames does not help); a global failure budget switches to lockdown mode in which only
    IPs that logged in successfully before (last 30 days) may try; per IP on the other endpoints;
  * tokens: random u64, single-use, valid 120 s.

CLI (inside the container): serve | set-shared | add-admin NAME | remove-admin NAME | list | prehash | selftest
Passwords are read from stdin, never from argv/env.
"""
import argparse
import getpass
import hashlib
import hmac
import ipaddress
import json
import os
import secrets
import sys
import threading
import time
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

DATA = os.environ.get("AUTH_DATA", "/data")
SECRETS = os.path.join(DATA, "secrets.json")
USERS = os.path.join(DATA, "users.json")
NAMESPACE = uuid.UUID("6f1d3c2a-9b7e-5c41-8a0d-7e2b4f6a1c33")  # fixed forever: changing it changes every UUID
TRUSTED = os.path.join(DATA, "trusted_ips.json")
TOKEN_TTL = 120
TRUST_DAYS = 30
GLOBAL_FAILS = int(os.environ.get("AUTH_GLOBAL_FAILS", "50"))  # override only for tests
DEFAULT_RESERVED = ["admin", "administrator", "moderator", "mod", "owner", "server", "root", "system",
                    "veloren", "support", "staff", "gm", "console"]
MAX_BODY = 5 * 1024
LEGAL = set("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-")

# ---------- net_prehash (must equal veloren auth common::net_prehash) ----------
FX_SEED = 0x517CC1B727220A95
M64 = (1 << 64) - 1


def _fx_word(h, w):
    return ((((h << 5) | (h >> 59)) & M64) ^ w) * FX_SEED & M64


def fxhash64_str(s):
    """fxhash 0.2.1 hash64(&str): write(bytes) + write_u8(0xff) (Rust's Hash for str)."""
    h, b = 0, s.encode("utf-8")
    while len(b) >= 8:
        h = _fx_word(h, int.from_bytes(b[:8], "little"))
        b = b[8:]
    if len(b) >= 4:
        h = _fx_word(h, int.from_bytes(b[:4], "little"))
        b = b[4:]
    for byte in b:
        h = _fx_word(h, byte)
    return _fx_word(h, 0xFF)


def net_prehash(password):
    from argon2.low_level import Type, hash_secret_raw
    salt = fxhash64_str(password).to_bytes(8, "little")
    raw = hash_secret_raw(password.encode("utf-8"), salt, time_cost=3, memory_cost=4096,
                          parallelism=1, hash_len=32, type=Type.I, version=19)
    return raw.hex()


VECTORS = {  # produced by the real Rust code (fxhash 0.2.1, rust-argon2 2.0.0) on 2026-11-29
    "test": "3fe513797590c2250930a3b63ea256227fcb966a89400f08285fc359f91f3892",
    "Пароль-123": "cfce125d6df0670da3a148cb3aa84b336f77338d9120df879991e76c84ead5d3",
    "correct horse battery staple": "cca6fd34abd407a57b3d3ef12a232676b1a22c1ad768eaa3213ca4794ae2b617",
    "a": "75e13318033a785f1b24318f3a7a7a507483dad7cd77b42c524f9b9c4f7d668f",
}


# ---------- storage ----------
def _read_json(path, default):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        return default


def _write_json(path, obj):
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(obj, f, ensure_ascii=False, indent=1, sort_keys=True)
    os.chmod(tmp, 0o600)
    os.replace(tmp, path)


def kdf(prehash_hex, salt_hex):
    return hashlib.scrypt(prehash_hex.encode(), salt=bytes.fromhex(salt_hex), n=2 ** 14, r=8, p=1, dklen=32).hex()


def make_entry(prehash_hex):
    salt = secrets.token_hex(16)
    return {"salt": salt, "hash": kdf(prehash_hex, salt), "set": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}


def check_entry(entry, prehash_hex):
    return bool(entry) and hmac.compare_digest(kdf(prehash_hex, entry["salt"]), entry["hash"])


def name_ok(name):
    return isinstance(name, str) and 3 <= len(name) <= 32 and all(c in LEGAL for c in name)


def player_uuid(name):
    return str(uuid.uuid5(NAMESPACE, name.lower()))


class Store:
    def __init__(self):
        self.lock = threading.Lock()
        self._mtime = None
        self.secrets = {}
        self.users = _read_json(USERS, {})
        self.trusted = _read_json(TRUSTED, {})

    def is_trusted(self, ip):
        return self.trusted.get(ip, 0) > time.time() - TRUST_DAYS * 86400

    def trust(self, ip):
        with self.lock:
            now = time.time()
            self.trusted = {k: v for k, v in self.trusted.items() if v > now - TRUST_DAYS * 86400}
            self.trusted[ip] = now
            _write_json(TRUSTED, self.trusted)

    def sec(self):
        try:
            m = os.stat(SECRETS).st_mtime_ns
        except FileNotFoundError:
            m = None
        if m != self._mtime:
            self.secrets = _read_json(SECRETS, {})
            self._mtime = m
            log(f"secrets loaded: shared={'yes' if self.secrets.get('shared') else 'NO'} admins={len(self.secrets.get('admins', {}))}")
        return self.secrets

    def seen(self, name):
        u = player_uuid(name)
        with self.lock:
            rec = self.users.get(u)
            now = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
            if rec is None:
                rec = self.users[u] = {"name": name, "first_login": now}
            rec["last_login"] = now
            _write_json(USERS, self.users)
            return u, rec["name"]


# ---------- rate limiting ----------
class Limiter:
    """Sliding-window counters + temporary blocks, in memory."""

    def __init__(self):
        self.lock = threading.Lock()
        self.events = {}
        self.blocked = {}

    def blocked_for(self, key):
        with self.lock:
            until = self.blocked.get(key, 0)
            return max(0, int(until - time.time()))

    def hit(self, key, limit, window, block):
        """Record an event; returns True if the key is now over the limit (and blocks it)."""
        now = time.time()
        with self.lock:
            q = [t for t in self.events.get(key, []) if t > now - window]
            q.append(now)
            self.events[key] = q
            if len(q) > limit:
                self.blocked[key] = now + block
                return True
            return False

    def clear(self, key):
        with self.lock:
            self.events.pop(key, None)


STORE = Store()
LIMIT = Limiter()
TOKENS = {}
TOKENS_LOCK = threading.Lock()


def log(msg):
    print(time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), msg, flush=True)


def subnet_of(ip):
    try:
        a = ipaddress.ip_address(ip)
    except ValueError:
        return ip
    return str(ipaddress.ip_network(f"{ip}/{24 if a.version == 4 else 64}", strict=False))


def is_internal(ip):
    try:
        a = ipaddress.ip_address(ip)
    except ValueError:
        return False
    return a.is_loopback or a in ipaddress.ip_network("172.16.0.0/12")


class Handler(BaseHTTPRequestHandler):
    server_version = "veloren-private-auth/1"
    sys_version = ""

    def log_message(self, fmt, *args):  # silence default access log (no secrets anyway)
        pass

    def reply(self, code, obj=None, text=None):
        body = (json.dumps(obj) if obj is not None else (text or "")).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json" if obj is not None else "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path in ("/health", "/ping", "/"):
            ok = bool(STORE.sec().get("shared"))
            return self.reply(200 if ok else 503, text="ok" if ok else "shared password not set")
        self.reply(404, text="not found")

    def do_POST(self):
        ip = self.client_address[0]
        try:
            n = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            n = -1
        if n < 0 or n > MAX_BODY:
            return self.reply(413, text="request too large")
        try:
            data = json.loads(self.rfile.read(n) or b"{}")
            if not isinstance(data, dict):
                raise ValueError
        except ValueError:
            return self.reply(400, text="invalid JSON")
        path = self.path.rstrip("/")
        if path != "/generate_token" and not is_internal(ip):
            if LIMIT.blocked_for("api:" + ip) or LIMIT.hit("api:" + ip, 120, 60, 300):
                return self.reply(429, text="Too many requests, try again later.")
        try:
            if path == "/generate_token":
                return self.generate_token(ip, data)
            if path == "/verify":
                tok = data.get("token", {})
                unique = tok.get("unique") if isinstance(tok, dict) else None
                with TOKENS_LOCK:
                    rec = TOKENS.pop(unique, None) if isinstance(unique, int) else None
                if not rec or rec[2] < time.time():
                    return self.reply(401, text="Invalid or expired token.")
                return self.reply(200, {"uuid": rec[0]})
            if path == "/uuid_to_username":
                rec = STORE.users.get(str(data.get("uuid", "")))
                return self.reply(200, {"username": rec["name"]}) if rec else self.reply(400, text="That user does not exist.")
            if path == "/username_to_uuid":
                name = data.get("username")
                if not name_ok(name):
                    return self.reply(400, text="Invalid username.")
                return self.reply(200, {"uuid": player_uuid(name)})
            if path == "/register":
                return self.reply(403, text="Registration is not needed: use any nickname and the server password.")
        except Exception as e:  # noqa: BLE001
            log(f"error {path} from {ip}: {type(e).__name__}")
            return self.reply(500, text="internal error")
        self.reply(404, text="not found")

    def generate_token(self, ip, data):
        name, pw = data.get("username"), data.get("password")
        net = subnet_of(ip)
        for key, what in (("ip:" + ip, "IP"), ("fail-ip:" + ip, "IP"), ("fail-net:" + net, "network")):
            left = LIMIT.blocked_for(key)
            if left:
                log(f"login BLOCKED ({what}) ip={ip} name={name!r} {left}s left")
                return self.reply(429, text=f"Too many login attempts from your {what}. Try again in {left // 60 + 1} min.")
        if LIMIT.blocked_for("global") and not STORE.is_trusted(ip):
            log(f"login BLOCKED (lockdown) ip={ip} name={name!r}")
            return self.reply(429, text="The server is temporarily refusing new logins (too many failed attempts). Try again later.")
        if LIMIT.hit("ip:" + ip, 10, 60, 120):          # any attempt: max 10 per minute per IP
            return self.reply(429, text="Too many login attempts. Try again in 2 min.")
        if not name_ok(name):
            return self.reply(400, text="Nickname must be 3-32 characters: letters A-Z, digits, '_' or '-'.")
        if not (isinstance(pw, str) and len(pw) == 64 and all(c in "0123456789abcdef" for c in pw)):
            return self.reply(400, text="Malformed password hash.")
        lname = name.lower()
        left = LIMIT.blocked_for("name:" + lname)
        if left:
            log(f"login BLOCKED (nickname) name={name!r} ip={ip} {left}s left")
            return self.reply(429, text=f"Too many failed logins for this nickname. Try again in {left // 60 + 1} min.")
        sec = STORE.sec()
        admins = sec.get("admins", {})
        if lname in admins:
            good, kind = check_entry(admins[lname], pw), "admin"
        elif lname in sec.get("reserved", DEFAULT_RESERVED):
            log(f"login REFUSED reserved name={name!r} ip={ip}")
            return self.reply(403, text="This nickname is reserved. Please choose another one.")
        else:
            good, kind = check_entry(sec.get("shared"), pw), "player"
        if not good:
            # failures are counted per IP, per subnet, per nickname and globally,
            # so trying many different nicknames does not bypass the limits
            LIMIT.hit("fail-ip:" + ip, 5, 600, 900)               # >5 wrong / 10 min per IP     -> 15 min
            LIMIT.hit("fail-net:" + net, 15, 600, 1800)           # >15 wrong / 10 min per /24   -> 30 min
            LIMIT.hit("name:" + lname, 3 if kind == "admin" else 10, 900, 1800)
            if LIMIT.hit("global", GLOBAL_FAILS, 600, 1800):      # >50 wrong / 10 min overall -> lockdown 30 min
                log("LOCKDOWN: global failure budget exceeded, only previously successful IPs may log in")
            log(f"login FAIL {kind} name={name!r} ip={ip}")
            msg = "Wrong password for this admin account." if kind == "admin" else "Wrong server password."
            return self.reply(401, text=msg)
        u, display = STORE.seen(name)
        if not is_internal(ip):          # docker-proxy/hairpin sources are never "trusted" for lockdown mode
            STORE.trust(ip)
        token = secrets.randbits(64)
        with TOKENS_LOCK:
            now = time.time()
            for k in [k for k, v in TOKENS.items() if v[2] < now]:
                del TOKENS[k]
            TOKENS[token] = (u, display, now + TOKEN_TTL)
        LIMIT.clear("fail-ip:" + ip)
        log(f"login OK {kind} name={display!r} uuid={u} ip={ip}")
        return self.reply(200, {"token": {"unique": token}})


def read_password(prompt, confirm=True, min_len=12):
    if sys.stdin.isatty():
        p1 = getpass.getpass(prompt)
        if confirm and getpass.getpass("Repeat: ") != p1:
            sys.exit("passwords do not match")
    else:
        p1 = sys.stdin.readline().rstrip("\n")
    if len(p1) < min_len:
        sys.exit(f"password must be at least {min_len} characters")
    return p1


def main():
    ap = argparse.ArgumentParser(description="Veloren private auth server")
    ap.add_argument("cmd", choices=["serve", "set-shared", "add-admin", "remove-admin", "list", "prehash", "selftest",
                                    "forget", "reserve", "unreserve"])
    ap.add_argument("name", nargs="?")
    ap.add_argument("--port", type=int, default=14010)
    a = ap.parse_args()

    if a.cmd == "selftest":
        for pw, expected in VECTORS.items():
            got = net_prehash(pw)
            if got != expected:
                sys.exit(f"SELFTEST FAILED for {pw!r}: {got} != {expected}")
        print(f"selftest OK: {len(VECTORS)} net_prehash vectors match the official Rust implementation")
        return
    if a.cmd == "prehash":  # for tests: prints what the official client sends for a password read from stdin
        print(net_prehash(sys.stdin.readline().rstrip("\n")))
        return
    if a.cmd == "serve":
        STORE.sec()
        srv = ThreadingHTTPServer(("0.0.0.0", a.port), Handler)
        srv.daemon_threads = True
        cert, key = "/tls/fullchain.pem", "/tls/privkey.pem"
        if os.path.exists(cert) and os.path.exists(key):
            # The official authc client refuses plain http ("insecure auth scheme"): HTTPS is mandatory.
            import ssl
            ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            ctx.minimum_version = ssl.TLSVersion.TLSv1_2
            ctx.load_cert_chain(cert, key)
            srv.socket = ctx.wrap_socket(srv.socket, server_side=True)
            log(f"listening on :{a.port} (HTTPS)")
        else:
            log(f"listening on :{a.port} (plain HTTP: NOT usable by the official client, TLS cert missing in /tls)")
        srv.serve_forever()
        return

    sec = _read_json(SECRETS, {})
    sec.setdefault("admins", {})
    if a.cmd == "set-shared":
        pw = read_password("New shared server password: ", min_len=1)
        sec["shared"] = make_entry(net_prehash(pw))
        _write_json(SECRETS, sec)
        print("shared password updated (active immediately)")
        if len(pw) < 8:
            print("WARNING: short shared password; brute force is slowed only by the rate limits")
    elif a.cmd == "add-admin":
        if not name_ok(a.name):
            sys.exit("admin name must be 3-32 chars [A-Za-z0-9_-]")
        sec["admins"][a.name.lower()] = make_entry(net_prehash(read_password(f"Personal password for admin '{a.name}' (min 12 chars): ")))
        sec["admins"][a.name.lower()]["display"] = a.name
        _write_json(SECRETS, sec)
        print(f"admin account '{a.name}' protected (uuid {player_uuid(a.name)}); the shared password no longer works for it")
    elif a.cmd == "remove-admin":
        if sec["admins"].pop((a.name or "").lower(), None) is None:
            sys.exit(f"no admin account '{a.name}'")
        _write_json(SECRETS, sec)
        print(f"admin account '{a.name}' removed: this name now logs in with the shared password")
    elif a.cmd == "forget":  # drop a player from users.json (e.g. test accounts); UUID would be the same again
        users = _read_json(USERS, {})
        hit = [u for u, r in users.items() if r["name"].lower() == (a.name or "").lower()]
        for u in hit:
            del users[u]
        _write_json(USERS, users)
        print(f"forgot {len(hit)} entr{'y' if len(hit) == 1 else 'ies'} for '{a.name}'")
    elif a.cmd in ("reserve", "unreserve"):
        res = set(sec.get("reserved", DEFAULT_RESERVED))
        (res.add if a.cmd == "reserve" else res.discard)((a.name or "").lower())
        sec["reserved"] = sorted(res)
        _write_json(SECRETS, sec)
        print("reserved names:", ", ".join(sec["reserved"]))
    elif a.cmd == "list":
        print(f"shared password: {'set ' + sec['shared']['set'] if sec.get('shared') else 'NOT SET'}")
        print("reserved names:", ", ".join(sec.get("reserved", DEFAULT_RESERVED)))
        for k, v in sorted(sec["admins"].items()):
            print(f"admin: {v.get('display', k):32s} uuid {player_uuid(k)}  password set {v['set']}")
        users = _read_json(USERS, {})
        print(f"known players: {len(users)}")
        for u, r in sorted(users.items(), key=lambda x: x[1].get("last_login", "")):
            print(f"  {r['name']:32s} {u}  last login {r.get('last_login')}")


if __name__ == "__main__":
    main()
