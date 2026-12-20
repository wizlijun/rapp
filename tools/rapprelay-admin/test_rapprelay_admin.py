"""Tests for rapprelay-admin (spec 2026-12-03 relay multi-user §21 "CLI（M2）").

    python3 -m unittest discover -s tools/rapprelay-admin

The flow tests run a real relay (rust/target/debug/rapp-relay, built by cargo) through
"rapp-relay api" instead of ssh, a fake Google on 127.0.0.1, node with the activation page's
crypto to activate, and the relay's probe example as a device. Each of those it cannot find skips
the tests that need it.
"""

import base64
import contextlib
import email
import hashlib
import importlib.machinery
import importlib.util
import io
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.parse
import urllib.request
from email import policy
from http.server import BaseHTTPRequestHandler, HTTPServer
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
VECTORS = os.path.join(ROOT, "rust", "relay", "api", "samples", "vectors.json")
RELAY_BIN = os.environ.get("RAPP_RELAY_BIN") or os.path.join(ROOT, "rust", "target", "debug", "rapp-relay")
PROBE_BIN = os.environ.get("RAPP_PROBE_BIN") or os.path.join(ROOT, "rust", "target", "debug", "examples", "probe")
CRYPTO = os.path.join(ROOT, "website", "activate-crypto.mjs")


def find_node():
    for c in [os.environ.get("NODE"), shutil.which("node"), os.path.expanduser("~/.local/node/bin/node")]:
        if c and os.path.exists(c):
            return c
    return None


NODE = find_node()


def load_cli():
    loader = importlib.machinery.SourceFileLoader("rapprelay_admin", os.path.join(HERE, "rapprelay-admin"))
    spec = importlib.util.spec_from_loader("rapprelay_admin", loader)
    mod = importlib.util.module_from_spec(spec)
    loader.exec_module(mod)
    return mod


cli = load_cli()


class Vectors(unittest.TestCase):
    def setUp(self):
        with open(VECTORS) as f:
            self.v = json.load(f)

    def test_user_ids(self):
        self.assertGreaterEqual(len(self.v["user_id"]), 6)
        for t in self.v["user_id"]:
            self.assertEqual(cli.normalize_email(t["email"]), t["normalized"])
            self.assertEqual(cli.user_id(bytes.fromhex(t["relay_fp"]), t["email"]), t["user_id"])

    def test_activation_codes(self):
        for t in self.v["activation"]:
            code = bytes.fromhex(t["code"])
            self.assertEqual(cli.b32(code), t["code_b32"])
            self.assertEqual(cli.from_code(code), (t["id"], t["seal"]))

    def test_same_email_any_case_or_spaces_is_one_id(self):
        fp = bytes(range(32))
        self.assertEqual(cli.user_id(fp, " A@B.C\t"), cli.user_id(fp, "a@b.c"))
        self.assertNotEqual(cli.user_id(fp, "a@b.c"), cli.user_id(bytes(32), "a@b.c"))

    def test_link_keeps_the_code_after_the_hash(self):
        code, fp = bytes(range(32)), bytes(range(32, 64))
        link = cli.activation_link("https://rapphub.com/activate", "relay.example.com:22026", fp, code)
        page, frag = link.split("#")
        self.assertEqual(page, "https://rapphub.com/activate?relay=relay.example.com:22026")
        self.assertEqual(frag, cli.b32(code) + "." + cli.b32(fp[:16]))
        self.assertEqual((len(cli.b32(code)), len(cli.b32(fp[:16]))), (52, 26))


class Inputs(unittest.TestCase):
    def test_emails(self):
        self.assertEqual(cli.check_email("  Alice@Example.COM "), "alice@example.com")
        self.assertEqual(cli.check_email(" Bob@Corp.com "), "bob@corp.com")
        self.assertEqual(cli.check_email("a.b+tag@mail.example.co"), "a.b+tag@mail.example.co")
        for bad in ["", "a", "a@", "@b", "a@@b", "a@b@c", "a b@c", "a@b.c\r\nBcc: x@y", "ä@b.c", "a@b\tc", "a@b\x00"]:
            with self.assertRaises(cli.Fail, msg=repr(bad)):
                cli.check_email(bad)
        # Punctuation around or inside an address would open a second user for the same mailbox.
        for bad in [
            "bob@corp.com,",
            "<bob@corp.com>",
            "bob@corp.com;eve@x.com",
            "bob(x)@corp.com",
            "bob:1@corp.com",
            "bob@corp",
            "bob@-corp.com",
            "bob@corp..com",
            "bob@" + "a." * 125 + "com",
        ]:
            with self.subTest(bad), self.assertRaises(cli.Fail):
                cli.check_email(bad)

    def test_trial_emails_follow_the_cases_shared_with_the_site(self):
        with open(os.path.join(ROOT, "website", "trial-email-cases.json")) as f:
            cases = json.load(f)
        for given, want in cases["ok"]:
            self.assertEqual(cli.check_email(given), want)
        for bad in cases["bad"]:
            with self.subTest(bad), self.assertRaises(cli.Fail):
                cli.check_email(bad)

    def test_trial_list_is_checked_line_by_line(self):
        text = (
            "2026-12-11T09:30:00.000Z bob@example.com\n"
            "2026-12-11T09:31:00.000Z Amy@Example.org\n"
            "2026-12-11T09:32:00.000Z bob@example.com\n"
            "garbage\n"
            "2026-12-11T09:33:00.000Z a@b.c\r\nBcc: x@y.z\n"
            "\n"
            "2026-12-11T09:34:00.000Z eve@example.com extra\n"
        )
        rows, bad = cli.parse_trial(text)
        # A line broken in two: the first half is a plain address; the second has no time.
        self.assertEqual(rows, [("2026-12-11T09:30:00.000Z", "bob@example.com"), ("2026-12-11T09:31:00.000Z", "amy@example.org"), ("2026-12-11T09:33:00.000Z", "a@b.c")])
        self.assertEqual(bad, 3)

    def test_ssh_and_container(self):
        self.assertEqual(cli.check_ssh("ops@relay.example.com"), "ops@relay.example.com")
        self.assertEqual(cli.check_ssh("root@[2001:db8::1]"), "root@[2001:db8::1]")
        for bad in ["", "-oProxyCommand=sh", "a b", "a;b", "a$(x)", "a\x60x\x60", "a|b", "a'b"]:
            with self.assertRaises(cli.Fail, msg=repr(bad)):
                cli.check_ssh(bad)
        self.assertEqual(cli.check_container("rapp-relay_1.x"), "rapp-relay_1.x")
        for bad in ["", "-it", "a b", "a;rm", "a/b", "a:b", "$(x)"]:
            with self.assertRaises(cli.Fail, msg=repr(bad)):
                cli.check_container(bad)

    def test_ssh_command_is_one_argument_each(self):
        argv = cli.relay_argv({"ssh": "ops@h", "container": "c"})
        self.assertEqual(argv, ["ssh", "--", "ops@h", "docker", "exec", "-i", "c", "rapp-relay", "api"])

    def test_endpoints(self):
        for ok in ["relay.example.com:22026", "1.2.3.4:1", "[2001:db8::1]:22026"]:
            self.assertEqual(cli.check_endpoint(ok), ok)
        for bad in ["relay.example.com", "a:0", "a:65536", "a b:1", ":22026", "a:x"]:
            with self.assertRaises(cli.Fail, msg=repr(bad)):
                cli.check_endpoint(bad)


class Mails(unittest.TestCase):
    LINK = "https://rapphub.com/activate?relay=relay.example.com:22026#abc.def"

    EN_ACTIVATION = (
        "Hi,\n\nAn admin set up rApp relay access for you. Open the link below within 24 hours to create your key:\n\n"
        "{link}\n\nThe link works once. Open it and click \"Generate my key\". The page shows your relay address and key.\n"
        "Then open rApp on each of your devices, go to 设备 → 本机 (Devices → This device), and enter them.\n\n"
        "If the link does not open, has expired, or says it was already used, contact the admin.\n"
    )
    ZH_ACTIVATION = (
        "你好，\n\n管理员为你开通了 rApp。请在 24 小时内打开下面的链接，生成你的 key：\n\n"
        "{link}\n\n这个链接只能用一次。打开后点「生成我的 key」，页面会显示接入点和 key，\n"
        "在你的每台设备上打开 rApp：设备 → 本机，填进去即可。\n\n"
        "如果链接打不开、已过期，或者提示已经用过，请联系管理员。\n"
    )

    def test_activation_mail(self):
        subject, text = cli.activation_mail(self.LINK, 24)
        self.assertEqual(subject, "Your rApp relay access is ready · 开通你的 rApp")
        self.assertEqual(
            text,
            self.EN_ACTIVATION.format(link=self.LINK) + "\n——— 中文 ———\n\n" + self.ZH_ACTIVATION.format(link=self.LINK),
        )

    def test_reset_mail(self):
        when = cli.datetime(2026, 12, 3, 10, 21, tzinfo=cli.timezone.utc)
        subject, text = cli.reset_mail(self.LINK, 24, when)
        self.assertEqual(subject, "Your rApp key was reset · 你的 rApp key 已重置")
        self.assertEqual(
            text,
            "Hi,\n\nAn admin reset your rApp key. Your old key stopped working at 2026-12-03 10:21 UTC.\n"
            "Your devices will show 「中继换了 key」 (the relay key changed).\n\n"
            "Open the link below within 24 hours to create a new key:\n\n"
            + self.LINK
            + "\n\nThen on each device, tap 「输入新 key」 (Enter new key) and enter the new key.\n\n"
            "If you did not ask for this reset, contact the admin.\n"
            "\n——— 中文 ———\n\n"
            "你好，\n\n管理员重置了你的 rApp key。之前的 key 已于 2026-12-03 10:21 UTC 失效，\n"
            "你的设备会提示「中继换了 key」。\n\n请在 24 小时内打开下面的链接，生成新的 key：\n\n"
            + self.LINK
            + "\n\n然后在每台设备上点「输入新 key」，填入新 key。\n\n如果这次重置不是你要求的，请联系管理员。\n",
        )

    def test_mails_put_english_first(self):
        when = cli.datetime(2026, 12, 3, 10, 21, tzinfo=cli.timezone.utc)
        for subject, text in [cli.activation_mail(self.LINK, 24), cli.reset_mail(self.LINK, 24, when)]:
            self.assertTrue(subject.startswith("Your rApp "), subject)
            self.assertTrue(text.startswith("Hi,"), text[:20])
            self.assertLess(text.index("Hi,"), text.index("你好"))
            self.assertEqual(text.count(self.LINK), 2)

    def test_no_mail_carries_a_key(self):
        now = cli.datetime.now(cli.timezone.utc)
        for subject, text in [cli.activation_mail(self.LINK, 24), cli.reset_mail(self.LINK, 24, now), cli.test_mail()]:
            self.assertNotRegex(subject + text, r"rapp[a-z2-7]{52}")


# ---------------------------------------------------------------- a fake Google


class FakeGoogle:
    """Token endpoint (PKCE checked), Gmail send and delete, revoke."""

    def __init__(self):
        self.challenges = {}
        self.refresh = set()
        self.access = set()
        self.sent = []
        self.deleted = []
        self.fail_send = False
        self.fail_delete = False
        self.drop_delete = None  # the bytes sent before the connection goes away
        self.scope = " ".join(cli.SCOPES)
        self.logins = 0
        self.events = []
        fake = self

        class H(BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def _reply(self, status, body=None):
                data = json.dumps(body).encode() if body is not None else b""
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def _form(self):
                n = int(self.headers.get("Content-Length") or 0)
                return {k: v[0] for k, v in urllib.parse.parse_qs(self.rfile.read(n).decode()).items()}

            def _bearer(self):
                return (self.headers.get("Authorization") or "")[len("Bearer "):] in fake.access

            def do_POST(self):
                if self.path == "/token":
                    f = self._form()
                    if f.get("grant_type") == "authorization_code":
                        want = fake.challenges.pop(f.get("code"), None)
                        got = base64.urlsafe_b64encode(hashlib.sha256(f.get("code_verifier", "").encode()).digest()).decode().rstrip("=")
                        if want is None or want != got:
                            return self._reply(400, {"error": "invalid_grant"})
                        rt, at = "rt-%d" % len(fake.refresh), "at-%d" % len(fake.access)
                        fake.refresh.add(rt)
                        fake.access.add(at)
                        return self._reply(200, {"refresh_token": rt, "access_token": at, "scope": fake.scope})
                    if f.get("grant_type") == "refresh_token":
                        if f.get("refresh_token") not in fake.refresh:
                            return self._reply(400, {"error": "invalid_grant"})
                        at = "at-%d" % (len(fake.access) + 100)
                        fake.access.add(at)
                        return self._reply(200, {"access_token": at})
                    return self._reply(400, {"error": "unsupported_grant_type"})
                if self.path == "/revoke":
                    fake.refresh.discard(self._form().get("token"))
                    return self._reply(200, {})
                if self.path == "/gmail/messages/send":
                    if not self._bearer():
                        return self._reply(401, {"error": {"message": "auth"}})
                    if fake.fail_send:
                        return self._reply(500, {"error": {"message": "backend error"}})
                    body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                    mid = "m%d" % len(fake.sent)
                    fake.sent.append((mid, base64.urlsafe_b64decode(body["raw"] + "=" * (-len(body["raw"]) % 4))))
                    fake.events.append("send")
                    return self._reply(200, {"id": mid})
                self._reply(404, {})

            def do_DELETE(self):
                if self.path.startswith("/gmail/messages/") and self._bearer():
                    if fake.fail_delete:
                        return self._reply(500, {})
                    if fake.drop_delete is not None:
                        self.wfile.write(fake.drop_delete)
                        self.close_connection = True
                        return
                    fake.deleted.append(self.path.rsplit("/", 1)[1])
                    return self._reply(204)
                self._reply(404, {})

        self.server = HTTPServer(("127.0.0.1", 0), H)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        base = "http://127.0.0.1:%d" % self.server.server_address[1]
        self.endpoints = {"auth": base + "/auth", "token": base + "/token", "revoke": base + "/revoke", "gmail": base + "/gmail"}

    def browser(self, url):
        """What the admin's browser does: Google's page, "allow", the redirect to the CLI."""
        q = {k: v[0] for k, v in urllib.parse.parse_qs(urllib.parse.urlsplit(url).query).items()}
        assert q["code_challenge_method"] == "S256" and q["access_type"] == "offline"
        assert q["redirect_uri"].startswith("http://127.0.0.1:")
        assert set(q["scope"].split()) == set(cli.SCOPES)
        code = "code-%d" % self.logins
        self.logins += 1
        self.events.append("login")
        self.challenges[code] = q["code_challenge"]

        def go():
            time.sleep(0.05)
            # Something else first (a favicon): ignored, the server keeps waiting.
            try:
                urllib.request.urlopen(q["redirect_uri"] + "/favicon.ico", timeout=5)
            except Exception:
                pass
            urllib.request.urlopen(q["redirect_uri"] + "/?" + urllib.parse.urlencode({"code": code, "state": q["state"]}), timeout=5).read()

        threading.Thread(target=go, daemon=True).start()

    def mails(self):
        out = []
        for _, raw in self.sent:
            m = email.message_from_bytes(raw, policy=policy.default)
            out.append({"to": m["To"], "subject": m["Subject"], "text": m.get_content()})
        return out

    def close(self):
        self.server.shutdown()
        self.server.server_close()


# ---------------------------------------------------------------- a local relay


class LocalRelay:
    def __init__(self):
        self.dir = tempfile.mkdtemp(prefix="rapprelay-admin-test-")
        env = dict(os.environ, RAPP_RELAY_LISTEN="127.0.0.1:0", RAPP_RELAY_TCP="127.0.0.1:0")
        self.p = subprocess.Popen([RELAY_BIN, "--data", self.dir], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.command = [RELAY_BIN, "--data", self.dir, "api"]
        until = time.time() + 20
        while time.time() < until:
            if os.path.exists(os.path.join(self.dir, "admin.sock")):
                try:
                    self.info = self.api({"cmd": "info"})
                    if self.info.get("ok"):
                        return
                except Exception:
                    pass
            time.sleep(0.1)
        raise RuntimeError("relay did not start")

    def api(self, *reqs):
        data = "".join(json.dumps(r) + "\n" for r in reqs).encode()
        out = subprocess.run(self.command, input=data, stdout=subprocess.PIPE, check=True, timeout=20).stdout
        replies = [json.loads(l) for l in out.splitlines()]
        return replies[0] if len(reqs) == 1 else replies

    def activate(self, link):
        """What the activation page and its Worker do with a link: a new key, its hash sealed to
        the relay's activation entry. (reply, key)"""
        frag = link.split("#", 1)[1]
        code_b32, fp_b32 = frag.split(".")
        script = (
            "import * as c from %s;\n"
            "const [code, fp16] = process.argv.slice(1).map(c.b32decode);\n"
            "const { id, seal } = await c.fromCode(code);\n"
            "const { key, keyHash } = await c.makeKey(fp16, crypto.getRandomValues(new Uint8Array(16)));\n"
            "const box = await c.sealBox(seal, id, keyHash, crypto.getRandomValues(new Uint8Array(12)));\n"
            "console.log(JSON.stringify({ id, box, key }));\n"
        ) % json.dumps("file://" + CRYPTO)
        out = subprocess.run([NODE, "--input-type=module", "-e", script, code_b32, fp_b32], stdout=subprocess.PIPE, check=True, timeout=20).stdout
        v = json.loads(out)
        host, _, port = self.info["tcp"].rpartition(":")
        with socket.create_connection((host, int(port)), timeout=5) as s:
            s.sendall((json.dumps({"op": "activate", "id": v["id"], "box": v["box"]}) + "\n").encode())
            reply = s.makefile("rb").readline()
        return json.loads(reply), v["key"]

    def device(self, key, id_dir):
        """The probe example, enrolled with key and connected: (process, first line)."""
        p = subprocess.Popen(
            [PROBE_BIN, self.info["listen"], key, "--wait", "--id", id_dir], stdout=subprocess.PIPE, stderr=subprocess.PIPE
        )
        line = p.stdout.readline().decode()
        return p, line

    def close(self):
        self.p.terminate()
        try:
            self.p.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.p.kill()
        shutil.rmtree(self.dir, ignore_errors=True)


HAVE_RELAY = os.path.exists(RELAY_BIN)


@unittest.skipUnless(HAVE_RELAY, "no rapp-relay binary (cargo build -p rapp-relay)")
class Flow(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="rapprelay-admin-home-")
        os.environ["RAPPRELAY_ADMIN_HOME"] = self.home
        self.google = FakeGoogle()
        self.relay = LocalRelay()
        self._saved = (dict(cli.GOOGLE), cli.open_browser, cli.ask, cli.LOGIN_WAIT)
        cli.GOOGLE.update(self.google.endpoints)
        cli.open_browser = self.google.browser
        self.answers = []
        self.prompts = []

        def ask(prompt):
            self.prompts.append(prompt)
            return self.answers.pop(0)

        cli.ask = ask

    def tearDown(self):
        g, cli.open_browser, cli.ask, cli.LOGIN_WAIT = self._saved
        cli.GOOGLE.clear()
        cli.GOOGLE.update(g)
        os.environ.pop("RAPPRELAY_ADMIN_RELAY_COMMAND", None)
        os.environ.pop("RAPPRELAY_ADMIN_HOME", None)
        self.relay.close()
        self.google.close()
        shutil.rmtree(self.home, ignore_errors=True)

    def run_cli(self, *args, answers=()):
        self.answers = list(answers)
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = cli.main(list(args))
        self.assertEqual(self.answers, [], "unused answers")
        return code, out.getvalue() + err.getvalue()

    def configure(self):
        cli._write(
            "config.json",
            {
                "relay": {"command": self.relay.command, "endpoint": self.relay.info["tcp"]},
                "activate_url": "https://rapphub.com/activate",
                "gmail": {"client_id": "cid", "client_secret": "csecret", "from": "it@example.com"},
            },
        )
        code, out = self.run_cli("gmail", "login")
        self.assertEqual(code, 0, out)

    def uid(self, email):
        return cli.user_id(bytes.fromhex(self.relay.info["fp"]), email)

    def state(self, email):
        return self.relay.api({"cmd": "tenant_get", "tenant": self.uid(email)})

    def last_link(self):
        text = self.google.mails()[-1]["text"]
        return re.search(r"https://rapphub\.com/activate\?relay=\S+", text).group(0)

    def test_setup_then_add_activate_resend_reset(self):
        os.environ["RAPPRELAY_ADMIN_RELAY_COMMAND"] = json.dumps(self.relay.command)
        code, out = self.run_cli("setup", answers=[self.relay.info["tcp"], "cid", "csecret", "IT@example.com", "y"])
        self.assertEqual(code, 0, out)
        self.assertIn("能连上", out)
        self.assertEqual(self.google.mails()[0]["to"], "it@example.com")
        self.assertEqual(self.google.deleted, ["m0"])
        cfg = cli.load_config()
        cfg["relay"]["command"] = self.relay.command
        cli._write("config.json", cfg)
        os.environ.pop("RAPPRELAY_ADMIN_RELAY_COMMAND")

        # add: a new user, the mail, the copy deleted.
        code, out = self.run_cli("add", "Alice@Example.com ")
        self.assertEqual(code, 0, out)
        self.assertIn("已给 alice@example.com 发出激活信（用户 id %s…），24 小时内有效。发件箱未留底。" % self.uid("alice@example.com")[:8], out)
        self.assertEqual(self.state("alice@example.com")["state"], "pending")
        mail = self.google.mails()[-1]
        self.assertEqual((mail["to"], mail["subject"]), ("alice@example.com", cli.activation_mail("", 24)[0]))
        self.assertEqual(self.google.deleted[-1], self.google.sent[-1][0])
        first = self.last_link()
        self.assertTrue(first.startswith("https://rapphub.com/activate?relay=" + self.relay.info["tcp"] + "#"))

        # add again, not activated: y/N, N keeps the link.
        code, out = self.run_cli("add", "alice@example.com", answers=[""])
        self.assertIn("已经开通过，但还没激活", out)
        self.assertEqual(len(self.google.sent), 2)
        # y: a new link, the old one is dead.
        code, out = self.run_cli("add", "alice@example.com", answers=["y"])
        self.assertEqual(code, 0, out)
        second = self.last_link()
        self.assertNotEqual(first, second)
        if not NODE:
            return
        reply, _ = self.relay.activate(first)
        self.assertEqual(reply, {"ok": False, "error": "invalid"})
        reply, key = self.relay.activate(second)
        self.assertTrue(reply["ok"], reply)
        self.assertEqual(self.state("alice@example.com")["state"], "active")

        # A device in with that key.
        if not os.path.exists(PROBE_BIN):
            return
        id_dir = tempfile.mkdtemp(dir=self.home)
        dev, line = self.relay.device(key, id_dir)
        self.assertIn("enrolled", line)
        try:
            until = time.time() + 5
            while self.state("alice@example.com")["online"] != 1 and time.time() < until:
                time.sleep(0.05)
            # add again, activated: the warning; Enter cancels and nothing changes.
            code, out = self.run_cli("add", "alice@example.com", answers=[""])
            self.assertIn("已经是用户了（1 台设备，1 台在线）", out)
            self.assertIn("已取消", out)
            self.assertEqual(self.state("alice@example.com")["state"], "active")
            self.assertIsNone(dev.poll())
            # Typing the email resets: the device is cut off with code 4.
            code, out = self.run_cli("add", "alice@example.com", answers=["ALICE@example.com"])
            self.assertEqual(code, 0, out)
            self.assertIn("已重置 alice@example.com：断开 1 台设备，新的激活信已发出，24 小时内有效。发件箱未留底。", out)
            tail = dev.communicate(timeout=10)[0].decode()
            self.assertIn('"closed":4', tail)
        finally:
            if dev.poll() is None:
                dev.kill()
        self.assertEqual(self.google.mails()[-1]["subject"], cli.reset_mail("", 24, cli.datetime.now(cli.timezone.utc))[0])
        # The old key: key changed.
        again = subprocess.run([PROBE_BIN, self.relay.info["listen"], key, "--id", id_dir], stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=20)
        self.assertIn(b"key changed", again.stderr)
        # The new link brings the same device back.
        reply, key2 = self.relay.activate(self.last_link())
        self.assertTrue(reply["ok"], reply)
        back = subprocess.run([PROBE_BIN, self.relay.info["listen"], key2, "--id", id_dir], stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=20)
        self.assertIn(b"enrolled", back.stdout)

        # Nothing about the users is kept here.
        self.assertEqual(sorted(os.listdir(self.home)), sorted(["config.json", "gmail.json", os.path.basename(id_dir)]))
        for name in ("config.json", "gmail.json"):
            with open(os.path.join(self.home, name)) as f:
                text = f.read()
            for secret in ["alice@example.com", self.uid("alice@example.com"), first.split("#")[1], second.split("#")[1], key, key2]:
                self.assertNotIn(secret, text)
            self.assertEqual(os.stat(os.path.join(self.home, name)).st_mode & 0o777, 0o600)
        self.assertEqual(os.stat(self.home).st_mode & 0o777, 0o700)

    def test_reset_of_an_unknown_email_creates_nothing(self):
        self.configure()
        code, out = self.run_cli("reset", "nobody@example.com")
        self.assertEqual(code, 1)
        self.assertIn("没有这个用户", out)
        self.assertEqual(self.state("nobody@example.com"), {"ok": True, "state": "none"})
        self.assertEqual(self.google.sent, [])

    def test_a_malformed_email_is_refused_before_the_relay_is_asked(self):
        self.configure()
        asked = os.path.join(self.home, "asked")
        cfg = cli.load_config()
        cfg["relay"]["command"] = [sys.executable, "-c", "import sys; open(sys.argv[1], 'w').close()", asked]
        cli._write("config.json", cfg)
        for args in [("add", "bob@corp.com,"), ("reset", "bob@corp.com,"), ("hash", "<bob@corp.com>")]:
            with self.subTest(args):
                code, out = self.run_cli(*args)
                self.assertEqual(code, 1)
                self.assertIn("邮箱格式不对", out)
                self.assertNotIn("没有这个用户", out)
                self.assertFalse(os.path.exists(asked), "the relay was asked")

    def test_a_mail_that_fails_rolls_the_new_user_back(self):
        self.configure()
        self.google.fail_send = True
        code, out = self.run_cli("add", "bob@example.com")
        self.assertEqual(code, 1)
        self.assertIn("已经撤销这次开通", out)
        self.assertEqual(self.state("bob@example.com")["state"], "none")
        self.google.fail_send = False
        code, out = self.run_cli("add", "bob@example.com")
        self.assertEqual(code, 0, out)

    @unittest.skipUnless(NODE, "no node")
    def test_dead_credentials_are_renewed_before_the_relay_changes(self):
        self.configure()
        self.assertEqual(self.run_cli("add", "carol@example.com")[0], 0)
        self.relay.activate(self.last_link())
        # The refresh token stops working (revoked, or 7 days in testing).
        self.google.refresh.clear()
        self.google.access.clear()
        self.google.events.clear()
        code, out = self.run_cli("reset", "carol@example.com", "--yes", "carol@example.com")
        self.assertEqual(code, 0, out)
        self.assertIn("Gmail 授权已失效", out)
        self.assertEqual(self.google.events, ["login", "send"])
        # Login fails: the relay is left as it was.
        self.relay.activate(self.last_link())
        self.google.refresh.clear()
        self.google.access.clear()
        cli.open_browser = lambda url: None
        cli.LOGIN_WAIT = 1
        code, out = self.run_cli("reset", "carol@example.com", "--yes", "carol@example.com")
        self.assertEqual(code, 1)
        self.assertIn("Gmail 授权没有完成", out)
        self.assertEqual(self.state("carol@example.com")["state"], "active")

    def test_a_copy_that_cannot_be_deleted_is_a_loud_warning(self):
        self.configure()
        self.google.fail_delete = True
        code, out = self.run_cli("add", "dave@example.com")
        self.assertEqual(code, 0, out)
        self.assertIn("「已发送」里还留着这封信", out)
        self.assertNotIn("发件箱未留底", out)

    def test_a_copy_delete_that_drops_the_connection_keeps_the_user(self):
        self.configure()
        cut = {
            "no reply": b"",
            "cut reply": b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{",
            "cut error": b"HTTP/1.1 500 Oops\r\nContent-Length: 100\r\n\r\n{",
        }
        for n, (name, raw) in enumerate(cut.items()):
            with self.subTest(name):
                self.google.drop_delete = raw
                email = "gina%d@example.com" % n
                code, out = self.run_cli("add", email)
                self.assertEqual(code, 0, out)
                self.assertEqual(self.state(email)["state"], "pending")
                self.assertIn(cli.SENT_COPY_LEFT, out)
                self.assertNotIn("发件箱未留底", out)
                self.assertEqual(self.google.mails()[-1]["to"], email)

    def login_after(self, first):
        """gmail login where first(redirect uri, state) runs before the browser comes back (False:
        it never does): (exit code, output, seconds)."""

        def browser(url):
            q = {k: v[0] for k, v in urllib.parse.parse_qs(urllib.parse.urlsplit(url).query).items()}

            def go():
                if first(q["redirect_uri"], q["state"]) is not False:
                    self.google.browser(url)

            threading.Thread(target=go, daemon=True).start()

        cli.open_browser = browser
        cli.LOGIN_WAIT = 10
        t0 = time.monotonic()
        code, out = self.run_cli("gmail", "login")
        return code, out, time.monotonic() - t0

    def test_login_ignores_a_callback_with_the_wrong_state(self):
        self.configure()
        statuses = []

        def first(redirect, state):
            for query in [{"state": "wrong", "code": "x"}, {"state": "wrong", "error": "x"}, {"state": "é", "code": "x"}, {"code": "x"}, {}]:
                try:
                    with urllib.request.urlopen(redirect + "/?" + urllib.parse.urlencode(query), timeout=5) as r:
                        statuses.append(r.status)
                except urllib.error.HTTPError as e:
                    statuses.append(e.code)
                except OSError as e:
                    statuses.append(type(e).__name__)

        code, out, _ = self.login_after(first)
        self.assertEqual(code, 0, out)
        self.assertEqual(statuses, [400] * 5)

    def test_login_survives_a_silent_connection(self):
        self.configure()

        def first(redirect, state):
            s = socket.create_connection(("127.0.0.1", urllib.parse.urlsplit(redirect).port))
            # Without a read timeout only this ends the wait, so a failure is slow and not a hang.
            t = threading.Timer(3, s.close)
            t.daemon = True
            t.start()

        with mock.patch.object(cli, "CALLBACK_READ_TIMEOUT", 0.2):
            code, out, took = self.login_after(first)
        self.assertEqual(code, 0, out)
        self.assertLess(took, 2)

    def test_login_error_text_is_cleaned(self):
        self.configure()

        def answer(error):
            def first(redirect, state):
                urllib.request.urlopen(redirect + "/?" + urllib.parse.urlencode({"state": state, "error": error}), timeout=5).read()
                return False

            return first

        said = "错误：Gmail 授权没有完成：%s\n"
        code, out, _ = self.login_after(answer("access_denied"))
        self.assertEqual((code, out), (1, said % "access_denied"))
        code, out, _ = self.login_after(answer("a.b-c_1\r\n\x1b[31m中 " + "x" * 200))
        self.assertEqual((code, out), (1, said % ("a.b-c_131m" + "x" * 54)))
        code, out, took = self.login_after(answer("\x1b\n"))
        self.assertEqual((code, out), (1, said % "Google 没有说明原因"))
        self.assertLess(took, 5)

    def trial_site(self, text, key="k" * 40):
        """A stand-in for the site's /api/trial/file: the text for the right key, 401 otherwise."""

        class H(BaseHTTPRequestHandler):
            def do_GET(h):
                # As Cloudflare does in front of the real site.
                if (h.headers.get("User-Agent") or "").startswith("Python-urllib"):
                    h.send_response(403)
                    h.end_headers()
                    return
                if h.headers.get("Authorization") != "Bearer " + key:
                    h.send_response(401)
                    h.end_headers()
                    return
                body = text.encode()
                h.send_response(200)
                h.send_header("Content-Type", "text/plain; charset=utf-8")
                h.send_header("Content-Length", str(len(body)))
                h.end_headers()
                h.wfile.write(body)

            def log_message(h, *a):
                pass

        srv = HTTPServer(("127.0.0.1", 0), H)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.server_close)
        self.addCleanup(srv.shutdown)
        saved = cli.TRIAL_URL
        cli.TRIAL_URL = "http://127.0.0.1:%d/api/trial/file" % srv.server_address[1]
        self.addCleanup(setattr, cli, "TRIAL_URL", saved)
        typed = []
        saved_secret = cli.ask_secret
        cli.ask_secret = lambda prompt: typed.pop(0)
        self.addCleanup(setattr, cli, "ask_secret", saved_secret)
        return typed

    def test_queue_lists_the_requests_and_opens_the_ones_said_yes_to(self):
        self.configure()
        code, out = self.run_cli("add", "old@example.com")
        self.assertEqual(code, 0, out)
        sent = len(self.google.sent)
        typed = self.trial_site(
            "2026-12-11T09:30:00.000Z old@example.com\n"
            "2026-12-11T09:31:00.000Z bob@example.com\n"
            "2026-12-11T09:32:00.000Z bad line here\n"
            "2026-12-11T09:33:00.000Z amy@example.org\n"
            "2026-12-11T09:34:00.000Z Bob@Example.com\n"
            "2026-12-11T09:35:00.000Z cat@example.net\n"
        )
        typed.append("\x1b[200~" + "k" * 40 + "\x1b[201~\n")  # pasted into a terminal
        code, out = self.run_cli("queue", answers=["y", "", "q"])
        self.assertEqual(code, 0, out)
        self.assertIn("申请清单：4 个邮箱。另有 1 行格式不对，已跳过。", out)
        self.assertIn("old@example.com  已发激活信，未激活", out)
        self.assertIn("未开通 3 个", out)
        self.assertEqual([p.split("？")[0] for p in self.prompts[-3:]], ["开通 bob@example.com（2026-12-11 09:31 申请）", "开通 amy@example.org（2026-12-11 09:33 申请）", "开通 cat@example.net（2026-12-11 09:35 申请）"])
        self.assertEqual(self.state("bob@example.com")["state"], "pending")
        self.assertEqual(self.state("amy@example.org")["state"], "none")
        self.assertEqual(self.state("cat@example.net")["state"], "none")
        self.assertEqual(len(self.google.sent), sent + 1)
        self.assertEqual(self.google.mails()[-1]["to"], "bob@example.com")
        self.assertIn("这次开通了 1 个", out)
        # Nothing about the list or the key is kept on this computer.
        for name in os.listdir(self.home):
            with open(os.path.join(self.home, name), "rb") as f:
                data = f.read()
            self.assertNotIn(b"amy@example.org", data, name)
            self.assertNotIn(b"k" * 40, data, name)

    def test_queue_with_a_wrong_key_reads_nothing(self):
        self.configure()
        typed = self.trial_site("2026-12-11T09:30:00.000Z bob@example.com\n")
        typed.append("wrong")
        code, out = self.run_cli("queue")
        self.assertEqual(code, 1)
        self.assertIn("Admin Key 不对", out)
        self.assertNotIn("bob@example.com", out)
        typed.append("  ")
        code, out = self.run_cli("queue")
        self.assertEqual(code, 1)
        self.assertIn("没有输入 Admin Key", out)

    def test_hash_prints_the_user_id(self):
        self.configure()
        code, out = self.run_cli("hash", " Eve@Example.com")
        self.assertEqual((code, out.strip()), (0, self.uid("eve@example.com")))

    def test_logout_revokes_and_deletes(self):
        self.configure()
        self.assertEqual(len(self.google.refresh), 1)
        code, out = self.run_cli("gmail", "logout")
        self.assertEqual(code, 0, out)
        self.assertEqual(self.google.refresh, set())
        self.assertFalse(os.path.exists(os.path.join(self.home, "gmail.json")))

    def test_an_old_relay_is_refused(self):
        self.configure()
        old = os.path.join(self.home, "old-relay.py")
        with open(old, "w") as f:
            f.write("import sys, json\nfor l in sys.stdin:\n    print(json.dumps({'ok': True, 'fp': '00' * 32}), flush=True)\n")
        cfg = cli.load_config()
        cfg["relay"]["command"] = [sys.executable, old]
        cli._write("config.json", cfg)
        code, out = self.run_cli("add", "frank@example.com")
        self.assertEqual(code, 1)
        self.assertIn("relay 太旧", out)


if __name__ == "__main__":
    unittest.main()
