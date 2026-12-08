#!/usr/bin/env python3
"""Tests of authd.py: a real server on a loopback port with its own data directory.

    python3 test_authd.py          (needs argon2-cffi; run at image build time by the Dockerfile)
"""
import atexit
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import unittest
import urllib.error
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = tempfile.mkdtemp(prefix="authd-test-")
atexit.register(shutil.rmtree, DATA, ignore_errors=True)
os.environ["AUTH_DATA"] = DATA
sys.path.insert(0, HERE)
import authd  # noqa: E402

PW = {"alice": authd.net_prehash("alice-password"), "other": authd.net_prehash("something else"),
      "shared": authd.net_prehash("the shared one"), "admin": authd.net_prehash("admin password 123")}


def post(path, body):
    req = urllib.request.Request(URL + path, data=json.dumps(body).encode(), method="POST",
                                 headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=10) as r:
            return r.status, r.read().decode()
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode()


def get(path):
    try:
        with urllib.request.urlopen(URL + path, timeout=10) as r:
            return r.status
    except urllib.error.HTTPError as e:
        return e.code


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def cli(*args, stdin=""):
    env = dict(os.environ, AUTH_DATA=DATA, AUTH_MODE=authd.MODE)
    return subprocess.run([sys.executable, "-I", os.path.join(HERE, "authd.py"), *args], input=stdin, env=env,
                          capture_output=True, text=True, timeout=60)


server = authd.ThreadingHTTPServer(("127.0.0.1", 0), authd.Handler)
server.daemon_threads = True
threading.Thread(target=server.serve_forever, daemon=True).start()
URL = f"http://127.0.0.1:{server.server_address[1]}"


class Base(unittest.TestCase):
    mode = "accounts"

    def setUp(self):
        authd.MODE = self.mode
        authd.LIMIT = authd.Limiter()
        for f in (authd.ACCOUNTS, authd.USERS, authd.SECRETS):
            if os.path.exists(f):
                os.remove(f)
        authd._write_json(authd.SECRETS, {"shared": authd.make_entry(PW["shared"]),
                                          "admins": {"boss": authd.make_entry(PW["admin"])}})

    def register(self, name, pw="alice"):
        return post("/register", {"username": name, "password": PW[pw]})

    def login(self, name, pw="alice"):
        return post("/generate_token", {"username": name, "password": PW[pw]})


class AccountsMode(Base):
    def test_register_then_login(self):
        code, body = self.register("Alice")
        self.assertEqual(code, 201)
        self.assertEqual(json.loads(body)["uuid"], authd.player_uuid("alice"))
        code, body = self.login("alice")  # nicknames are case-insensitive
        self.assertEqual(code, 200)
        token = json.loads(body)["token"]
        code, body = post("/verify", {"token": token})
        self.assertEqual((code, json.loads(body)["uuid"]), (200, authd.player_uuid("Alice")))
        self.assertEqual(post("/verify", {"token": token})[0], 401, "tokens are single-use")

    def test_nickname_taken(self):
        self.assertEqual(self.register("Alice")[0], 201)
        code, body = self.register("ALICE", "other")
        self.assertEqual(code, 409)
        self.assertIn("taken", body)
        self.assertEqual(self.login("alice", "other")[0], 401, "the second registration did not change the password")
        self.assertEqual(self.login("alice")[0], 200)

    def test_wrong_password(self):
        self.register("Alice")
        code, body = self.login("Alice", "other")
        self.assertEqual((code, body), (401, "Wrong password."))

    def test_no_account(self):
        code, body = self.login("Nobody")
        self.assertEqual(code, 404)
        self.assertIn("No account", body)

    def test_shared_password_is_not_accepted(self):
        self.assertEqual(self.login("Somebody", "shared")[0], 404)
        self.register("Alice")
        self.assertEqual(self.login("Alice", "shared")[0], 401)

    def test_reserved_and_admin_names(self):
        code, body = self.register("Admin")
        self.assertEqual(code, 403)
        self.assertIn("reserved", body)
        self.assertEqual(self.register("boss")[0], 409, "an admin's name is taken")
        self.assertEqual(self.login("boss", "admin")[0], 200, "admins log in with their own password")

    def test_invalid_input(self):
        self.assertEqual(self.register("ab")[0], 400)
        self.assertEqual(self.register("bad name")[0], 400)
        self.assertEqual(self.register("Кирилл")[0], 400)
        self.assertEqual(post("/register", {"username": "Alice", "password": "plain text"})[0], 400)
        self.assertEqual(post("/register", {"username": "Alice", "password": PW["alice"].upper()})[0], 400)
        self.assertFalse(os.path.exists(authd.ACCOUNTS))

    def test_storage_keeps_no_prehash(self):
        self.register("Alice")
        self.register("Bob")
        raw = read(authd.ACCOUNTS)
        self.assertNotIn(PW["alice"], raw)
        accounts = json.loads(raw)
        self.assertEqual(set(accounts), {"alice", "bob"})
        self.assertEqual(accounts["alice"]["display"], "Alice")
        self.assertNotEqual(accounts["alice"]["salt"], accounts["bob"]["salt"])
        self.assertNotEqual(accounts["alice"]["hash"], accounts["bob"]["hash"], "same password, different salts")
        self.assertEqual(os.stat(authd.ACCOUNTS).st_mode & 0o777, 0o600)

    def test_new_accounts_per_ip(self):
        for i in range(authd.NEW_PER_IP):
            self.assertEqual(self.register(f"player{i}")[0], 201)
        code, body = self.register("onemore")
        self.assertEqual(code, 429)
        self.assertIn("Try again in", body)
        self.assertEqual(self.login("player0")[0], 200, "logins go on")

    def test_attempts_per_ip(self):
        for _ in range(20):
            self.register("Admin")
        self.assertEqual(self.register("fresh")[0], 429)

    def test_same_name_at_once(self):
        results = []
        threads = [threading.Thread(target=lambda: results.append(self.register("Race")[0])) for _ in range(4)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual(sorted(results), [201, 409, 409, 409])

    def test_remove_shared_password(self):
        r = cli("remove-shared")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("removed", r.stdout)
        self.assertNotIn("shared", authd._read_json(authd.SECRETS, {}))
        self.assertIn("boss", authd._read_json(authd.SECRETS, {})["admins"], "admins stay")
        self.assertIn("shared password: NOT SET", cli("list").stdout)
        self.assertEqual(self.login("Somebody", "shared")[0], 404)
        self.assertEqual(self.register("Alice")[0], 201)
        self.assertEqual(self.login("Alice")[0], 200, "accounts work without it")

    def test_health_without_shared_password(self):
        authd._write_json(authd.SECRETS, {})
        self.assertEqual(get("/health"), 200)

    def test_cli_passwd_and_delete(self):
        self.register("Alice")
        r = cli("passwd", "Alice", stdin="a new password\n")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("changed", r.stdout)
        self.assertEqual(self.login("Alice")[0], 401, "the server sees the change without a restart")
        self.assertEqual(post("/generate_token", {"username": "alice",
                                                  "password": authd.net_prehash("a new password")})[0], 200)
        self.assertEqual(cli("passwd", "Alice", stdin="short\n").returncode, 1)
        r = cli("passwd", "Carol", stdin="carol's password\n")
        self.assertIn("created", r.stdout)
        self.assertEqual(json.loads(read(authd.ACCOUNTS))["carol"]["display"], "Carol")
        r = cli("delete", "alice")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(self.login("Alice")[0], 404)
        self.assertEqual(self.register("Alice", "other")[0], 201, "a deleted nickname is free again")
        self.assertEqual(cli("delete", "nobody").returncode, 1)
        self.assertIn("accounts: 2", cli("list").stdout)


class Direct:
    """Runs the handler's logic as if a request came from any address: over HTTP every test request
    comes from 127.0.0.1."""

    def reply(self, code, obj=None, text=None):
        return code, text or ""


def login_from(ip, name, pw="alice"):
    return authd.Handler.generate_token(Direct(), ip, {"username": name, "password": PW[pw]})


class BruteForce(Base):
    """Guessing passwords: the limits of generate_token (docs/design/ACCOUNTS.md)."""

    def setUp(self):
        super().setUp()
        self.assertEqual(self.register("Alice")[0], 201)

    def test_failures_block_the_address(self):
        codes = [login_from("203.0.113.5", "Alice", "other")[0] for _ in range(6)]
        self.assertEqual(codes, [401] * 6)
        code, body = login_from("203.0.113.5", "Alice")
        self.assertEqual(code, 429, "even the right password waits out the block")
        self.assertIn("from your IP", body)
        self.assertEqual(login_from("198.51.100.7", "Alice")[0], 200, "other addresses are not blocked")

    def test_failures_block_the_network(self):
        self.assertEqual(self.register("Bob")[0], 201)
        for host in range(1, 17):           # 16 wrong passwords from one /24, 8 per nickname
            login_from(f"203.0.113.{host}", "Alice" if host % 2 else "Bob", "other")
        code, body = login_from("203.0.113.200", "Alice")
        self.assertEqual(code, 429)
        self.assertIn("network", body)

    def test_failures_block_the_nickname_from_any_address(self):
        for i in range(11):                  # one attempt from each of 11 networks
            self.assertEqual(login_from(f"10.{i}.0.1", "Alice", "other")[0], 401)
        code, body = login_from("192.0.2.1", "Alice")
        self.assertEqual(code, 429)
        self.assertIn("for this nickname", body)
        self.assertEqual(login_from("192.0.2.1", "Bob")[0], 404, "other names are not blocked")

    def test_global_lockdown_lets_known_addresses_in(self):
        self.assertEqual(login_from("192.0.2.10", "Alice")[0], 200)   # known address from now on
        saved, authd.GLOBAL_FAILS = authd.GLOBAL_FAILS, 5
        try:
            # Wrong passwords from all over the place. Only those count: probing names that have
            # no account counts per address (test_failures_block_the_address)
            for i in range(6):
                login_from(f"10.{i}.0.1", "Alice", "other")
            code, body = login_from("192.0.2.99", "Alice")
            self.assertEqual(code, 429)
            self.assertIn("temporarily refusing", body)
            self.assertEqual(login_from("192.0.2.10", "Alice")[0], 200)
        finally:
            authd.GLOBAL_FAILS = saved

    def test_log_has_no_passwords(self):
        import contextlib
        import io
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            self.register("Carol", "other")
            self.login("Carol", "other")
            self.login("Carol")
            code, body = self.login("Carol", "other")
            token = str(json.loads(body)["token"]["unique"])
            post("/verify", {"token": json.loads(body)["token"]})
        text = out.getvalue()
        self.assertIn("login OK", text, "the log was captured")
        for secret in ("something else", "alice-password", PW["other"], PW["alice"], token):
            self.assertNotIn(secret, text)


class SharedMode(Base):
    mode = "shared"

    def test_shared_password_cannot_be_removed(self):
        r = cli("remove-shared")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("shared", authd._read_json(authd.SECRETS, {}))

    def test_register_is_refused(self):
        code, body = self.register("Alice")
        self.assertEqual(code, 403)
        self.assertIn("not used", body)

    def test_shared_password(self):
        self.assertEqual(self.login("Anyone", "shared")[0], 200)
        code, body = self.login("Anyone", "other")
        self.assertEqual((code, body), (401, "Wrong server password."))
        self.assertEqual(self.login("boss", "shared")[0], 401, "admins never with the shared password")

    def test_accounts_file_is_ignored(self):
        authd._write_json(authd.ACCOUNTS, {"alice": authd.make_entry(PW["alice"])})
        self.assertEqual(self.login("alice")[0], 401)


if __name__ == "__main__":
    unittest.main(verbosity=2)
