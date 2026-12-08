#!/usr/bin/env python3
"""Private login server of Veldria (a Veloren fork).

Speaks the veloren-auth HTTP API (gitlab.com/veloren/auth), so the game client and the game server
work unchanged:
  POST /register         {"username", "password": net_prehash(pw)} -> 201 {"uuid"}             (client, accounts mode)
  POST /generate_token   {"username", "password": net_prehash(pw)} -> {"token": {"unique": u64}}   (client)
  POST /verify           {"token": {"unique": u64}}                -> {"uuid"}                     (game server)
  POST /uuid_to_username {"uuid"}                                  -> {"username"}                 (game server)
  POST /username_to_uuid {"username"}                              -> {"uuid"}                     (admin add)
  GET  /health, /ping

Two modes (environment AUTH_MODE):
  * accounts: every player has an own account, nickname + personal password. The game client creates
    it (/register); no e-mail, no confirmation, no recovery. A nickname belongs to whoever created it
    first; the shared password is not used. Lost password: an admin sets a new one (CLI passwd).
  * shared (default, the 0.1.0 scheme): any free nickname + one shared server password.
In both modes:
  * nicknames are 3..32 chars [A-Za-z0-9_-], case-insensitive ("Kamil" and "kamil" are one player);
  * names listed as admins log in ONLY with their personal password;
  * reserved names (admin, owner, server, ...) that are not admin accounts cannot be used at all;
  * UUID = uuid5(fixed namespace, lowercase(name)) -> stable forever, so characters stay bound to the
    nickname (also across the switch from shared to accounts mode);
  * the client never sends the password, only net_prehash(password) (argon2i, done by the client);
    the server stores scrypt(prehash, per-entry random salt), never the prehash itself;
  * secrets: /data/secrets.json (shared password, admins, reserved names), /data/accounts.json
    (accounts), both reloaded when the file changes; the CLI and the server lock accounts.json while
    they change it;
  * rate limits on /generate_token: attempts per IP; failures per IP, per /24 (/64) subnet, per nickname
    (so cycling nicknames does not help); a global failure budget switches to lockdown mode in which only
    IPs that logged in successfully before (last 30 days) may try; on /register: attempts per IP, new
    accounts per IP, per subnet and overall; per IP on the other endpoints;
  * tokens: random u64, single-use, valid 120 s.

CLI (inside the container): serve | set-shared | remove-shared | add-admin NAME | remove-admin NAME |
passwd NAME | delete NAME | list | forget NAME | reserve NAME | unreserve NAME | prehash | selftest
(remove-shared: accounts mode only; deletes the shared password, so it cannot come back into use)
Passwords are read from stdin, never from argv/env.
"""
import argparse
import contextlib
import fcntl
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
ACCOUNTS = os.path.join(DATA, "accounts.json")
ACCOUNTS_LOCK = os.path.join(DATA, "accounts.lock")
MODE = os.environ.get("AUTH_MODE", "shared")
if MODE not in ("shared", "accounts"):
    sys.exit(f"AUTH_MODE must be 'shared' or 'accounts', not {MODE!r}")
NAMESPACE = uuid.UUID("6f1d3c2a-9b7e-5c41-8a0d-7e2b4f6a1c33")  # fixed forever: changing it changes every UUID
TRUSTED = os.path.join(DATA, "trusted_ips.json")
TOKEN_TTL = 120
TRUST_DAYS = 30
GLOBAL_FAILS = int(os.environ.get("AUTH_GLOBAL_FAILS", "50"))  # override only for tests
# New accounts per hour: per IP, per /24 (/64) subnet, overall (then registration pauses for 30 min;
# logins go on). A test server whose testers share one address may raise the first.
NEW_PER_IP = int(os.environ.get("AUTH_NEW_ACCOUNTS_PER_IP", "5"))
NEW_PER_NET = int(os.environ.get("AUTH_NEW_ACCOUNTS_PER_NET", "20"))
NEW_TOTAL = int(os.environ.get("AUTH_NEW_ACCOUNTS_TOTAL", "60"))
# Players choose passwords of at least 8 characters; the client checks it (the server sees only the
# prehash). Passwords that admins type in the CLI are checked here.
PLAYER_MIN_LEN = 8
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


# Each scrypt call takes 16 MiB: at most two at a time, whatever the number of requests.
KDF_SLOTS = threading.BoundedSemaphore(2)


def kdf(prehash_hex, salt_hex):
    with KDF_SLOTS:
        return hashlib.scrypt(prehash_hex.encode(), salt=bytes.fromhex(salt_hex), n=2 ** 14, r=8, p=1,
                              dklen=32).hex()


def make_entry(prehash_hex):
    salt = secrets.token_hex(16)
    return {"salt": salt, "hash": kdf(prehash_hex, salt), "set": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}


def check_entry(entry, prehash_hex):
    return bool(entry) and hmac.compare_digest(kdf(prehash_hex, entry["salt"]), entry["hash"])


def name_ok(name):
    return isinstance(name, str) and 3 <= len(name) <= 32 and all(c in LEGAL for c in name)


def prehash_ok(pw):
    return isinstance(pw, str) and len(pw) == 64 and all(c in "0123456789abcdef" for c in pw)


def now_iso():
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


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


@contextlib.contextmanager
def accounts_locked():
    """Exclusive lock of accounts.json between the server and CLI commands (another process)."""
    with open(ACCOUNTS_LOCK, "a") as f:
        fcntl.flock(f, fcntl.LOCK_EX)
        try:
            yield
        finally:
            fcntl.flock(f, fcntl.LOCK_UN)


class Accounts:
    """Player accounts: {lowercase name: {"display", "salt", "hash", "set", "created"}}."""

    def __init__(self):
        self.lock = threading.Lock()
        self._mtime = None
        self.data = {}

    def _stamp(self):
        try:
            return os.stat(ACCOUNTS).st_mtime_ns
        except FileNotFoundError:
            return None

    def get(self, lname):
        with self.lock:
            m = self._stamp()
            if m != self._mtime:
                self.data = _read_json(ACCOUNTS, {})
                self._mtime = m
            return self.data.get(lname)

    def modify(self, change):
        """change(accounts) on the current file under the lock; written back unless it returns False."""
        with self.lock, accounts_locked():
            data = _read_json(ACCOUNTS, {})
            result = change(data)
            if result is not False:
                _write_json(ACCOUNTS, data)
            self.data, self._mtime = data, self._stamp()
            return result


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
ACCOUNT = Accounts()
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
            ok = MODE == "accounts" or bool(STORE.sec().get("shared"))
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
        if path not in ("/generate_token", "/register") and not is_internal(ip):
            if LIMIT.blocked_for("api:" + ip) or LIMIT.hit("api:" + ip, 120, 60, 300):
                return self.reply(429, text="Too many requests, try again later.")
        try:
            if path == "/generate_token":
                return self.generate_token(ip, data)
            if path == "/register":
                return self.register(ip, data)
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
        if not prehash_ok(pw):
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
        elif MODE == "accounts":
            account = ACCOUNT.get(lname)
            if account is None:
                # Counts as a failure of the IP (no free probing of names), not of the name
                LIMIT.hit("fail-ip:" + ip, 5, 600, 900)
                log(f"login FAIL no account name={name!r} ip={ip}")
                return self.reply(404, text="No account with this nickname. Create one first.")
            good, kind = check_entry(account, pw), "account"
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
            msg = {"admin": "Wrong password for this admin account.", "account": "Wrong password.",
                   "player": "Wrong server password."}[kind]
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

    def register(self, ip, data):
        """A new account: the nickname is free (no account, not an admin, not reserved) -> 201."""
        if MODE != "accounts":
            return self.reply(403, text="Accounts are not used on this server: log in with the server password.")
        name, pw = data.get("username"), data.get("password")
        net = subnet_of(ip)
        for key, what in (("reg-try:" + ip, "Too many attempts to create an account"),
                          ("reg-ip:" + ip, "Too many new accounts from your IP"),
                          ("reg-net:" + net, "Too many new accounts from your network"),
                          ("reg-all", "Too many new accounts right now")):
            left = LIMIT.blocked_for(key)
            if left:
                log(f"register BLOCKED ({key.split(':')[0]}) ip={ip} name={name!r} {left}s left")
                return self.reply(429, text=f"{what}. Try again in {left // 60 + 1} min.")
        if LIMIT.hit("reg-try:" + ip, 20, 600, 900):      # any attempt: max 20 per 10 min per IP
            return self.reply(429, text="Too many attempts to create an account. Try again in 15 min.")
        if not name_ok(name):
            return self.reply(400, text="Nickname must be 3-32 characters: letters A-Z, digits, '_' or '-'.")
        if not prehash_ok(pw):
            return self.reply(400, text="Malformed password hash.")
        lname = name.lower()
        sec = STORE.sec()
        if lname not in sec.get("admins", {}) and lname in sec.get("reserved", DEFAULT_RESERVED):
            log(f"register REFUSED reserved name={name!r} ip={ip}")
            return self.reply(403, text="This nickname is reserved. Please choose another one.")
        taken = "This nickname is already taken. Choose another one or log in."
        if lname in sec.get("admins", {}) or ACCOUNT.get(lname) is not None:
            log(f"register REFUSED taken name={name!r} ip={ip}")
            return self.reply(409, text=taken)
        entry = make_entry(pw)  # the slow part, outside the lock
        entry.update(display=name, created=entry["set"])

        def add(accounts):
            if lname in accounts:
                return False
            accounts[lname] = entry
            return True

        if not ACCOUNT.modify(add):
            log(f"register REFUSED taken name={name!r} ip={ip}")
            return self.reply(409, text=taken)
        # hit() blocks once a count goes over its limit: "- 1" refuses the account after the last allowed one
        LIMIT.hit("reg-ip:" + ip, NEW_PER_IP - 1, 3600, 3600)
        LIMIT.hit("reg-net:" + net, NEW_PER_NET - 1, 3600, 3600)
        if LIMIT.hit("reg-all", NEW_TOTAL - 1, 3600, 1800):
            log("REGISTRATION PAUSED: too many new accounts in the last hour")
        log(f"register OK name={name!r} uuid={player_uuid(name)} ip={ip}")
        return self.reply(201, {"uuid": player_uuid(name)})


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
    ap.add_argument("cmd", choices=["serve", "set-shared", "remove-shared", "add-admin", "remove-admin", "passwd",
                                    "delete", "list", "prehash", "selftest", "forget", "reserve", "unreserve"])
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
        log(f"mode: {MODE}" + (" (own account per player)" if MODE == "accounts" else " (shared server password)"))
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

    if a.cmd == "passwd":  # new password for a player account (creates it if missing): lost passwords
        if not name_ok(a.name):
            sys.exit("name must be 3-32 chars [A-Za-z0-9_-]")
        entry = make_entry(net_prehash(read_password(f"New password for '{a.name}' (min {PLAYER_MIN_LEN} chars): ",
                                                     min_len=PLAYER_MIN_LEN)))

        def setpw(accounts):
            old = accounts.get(a.name.lower())
            entry["display"] = old["display"] if old else a.name
            entry["created"] = old["created"] if old else entry["set"]
            accounts[a.name.lower()] = entry
            return "changed" if old else "created"

        print(f"account '{a.name}': password {ACCOUNT.modify(setpw)} (active immediately; tell the player privately)")
        if MODE != "accounts":
            print("note: AUTH_MODE is not 'accounts', so this server does not use player accounts yet")
        return
    if a.cmd == "delete":
        removed = ACCOUNT.modify(lambda accounts: accounts.pop((a.name or "").lower(), None) or False)
        if not removed:
            sys.exit(f"no account '{a.name}'")
        print(f"account '{removed['display']}' deleted: the nickname is free again. Its characters stay bound to the "
              "nickname: whoever creates it next gets them (remove them in the game first, or reserve the name).")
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
    elif a.cmd == "remove-shared":  # after the switch to accounts: the shared password goes for good
        if MODE != "accounts":
            sys.exit("AUTH_MODE is not 'accounts': players still log in with the shared password, keep it")
        removed = sec.pop("shared", None) is not None
        _write_json(SECRETS, sec)
        print("shared password removed (active immediately)" if removed else "no shared password was set")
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
        print(f"mode: {MODE}")
        print(f"shared password: {'set ' + sec['shared']['set'] if sec.get('shared') else 'NOT SET'}"
              + (" (not used in accounts mode)" if MODE == "accounts" else ""))
        print("reserved names:", ", ".join(sec.get("reserved", DEFAULT_RESERVED)))
        for k, v in sorted(sec["admins"].items()):
            print(f"admin: {v.get('display', k):32s} uuid {player_uuid(k)}  password set {v['set']}")
        accounts = _read_json(ACCOUNTS, {})
        print(f"accounts: {len(accounts)}")
        for k, v in sorted(accounts.items(), key=lambda x: x[1].get("created", "")):
            print(f"  {v.get('display', k):32s} uuid {player_uuid(k)}  created {v.get('created')}  password set {v['set']}")
        users = _read_json(USERS, {})
        print(f"known players: {len(users)}")
        for u, r in sorted(users.items(), key=lambda x: x[1].get("last_login", "")):
            print(f"  {r['name']:32s} {u}  last login {r.get('last_login')}")


if __name__ == "__main__":
    main()
