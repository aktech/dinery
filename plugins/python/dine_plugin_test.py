"""Tests for the Python credential plug-in SDK and the example Redis plug-in.

Run from anywhere: python3 -I plugins/python/dine_plugin_test.py

The tests play dined over an in-process SOCK_SEQPACKET socket pair. The
Redis tests need a real redis-server: DINE_TEST_REDIS_SERVER names the
binary, else redis-server is looked up on PATH.
"""

import json
import os
import secrets
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest

# Leave no __pycache__ in the plug-in's folder.
sys.dont_write_bytecode = True
# -I leaves the script's own folder off sys.path, so add it.
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import dine_plugin  # noqa: E402

MAX = 65536


def send(sock, msg, fds=()):
    """Sends one message the way dined does, with fds as SCM_RIGHTS."""
    socket.send_fds(sock, [json.dumps(msg).encode()], list(fds))


def recv(sock, timeout=5):
    """Reads one message from the plug-in, failing on fds it should not send."""
    sock.settimeout(timeout)
    data, fds, _, _ = socket.recv_fds(sock, MAX + 1, 4)
    for fd in fds:
        os.close(fd)
    if not data:
        return None
    return json.loads(data)


def start_msg(placeholder="dine-plugin-test"):
    return {
        "type": "start",
        "credential": "cache",
        "sandbox": "dine-x",
        "placeholder": placeholder,
        "fields": {"host": "127.0.0.1"},
        "secrets": {"password": "s3cret"},
    }


class Handshake(unittest.TestCase):
    def setUp(self):
        self.dined, self.mine = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        self.addCleanup(self.dined.close)
        self.addCleanup(self.mine.close)
        # A plug-in that waits for more than dined sent fails instead of hanging.
        self.mine.settimeout(5)

    def test_hello_is_answered_and_start_returned(self):
        send(self.dined, {"type": "hello", "versions": [1], "capabilities": ["dial"]})
        send(self.dined, start_msg())
        plugin, start = dine_plugin.connect(self.mine)
        self.assertEqual(
            recv(self.dined), {"type": "hello", "version": 1, "capabilities": ["dial"]}
        )
        self.assertEqual(start.credential, "cache")
        self.assertEqual(start.sandbox, "dine-x")
        self.assertEqual(start.placeholder, "dine-plugin-test")
        self.assertEqual(start.fields, {"host": "127.0.0.1"})
        self.assertEqual(start.secrets, {"password": "s3cret"})

    def test_a_hello_without_version_1_is_refused(self):
        send(self.dined, {"type": "hello", "versions": [2], "capabilities": ["dial"]})
        with self.assertRaises(dine_plugin.PluginError):
            dine_plugin.connect(self.mine)
        msg = recv(self.dined)
        self.assertEqual(msg["type"], "fatal")
        self.assertIn("version", msg["message"])

    def test_dial_is_only_asked_for_when_offered(self):
        send(self.dined, {"type": "hello", "versions": [1, 2], "capabilities": []})
        send(self.dined, start_msg())
        dine_plugin.connect(self.mine)
        self.assertEqual(recv(self.dined)["capabilities"], [])

    def test_fds_on_handshake_packets_are_closed(self):
        a, b = socket.socketpair()
        self.addCleanup(b.close)
        send(self.dined, {"type": "hello", "versions": [1], "capabilities": []}, [a.fileno()])
        a.close()
        send(self.dined, start_msg())
        dine_plugin.connect(self.mine)
        b.settimeout(5)
        # Our copy is closed, so b sees EOF only once the plug-in closed its copy.
        self.assertEqual(b.recv(1), b"")

    def test_a_packet_over_the_limit_is_refused(self):
        # Trailing spaces keep it valid JSON even when cut at the limit.
        hello = json.dumps({"type": "hello", "versions": [1], "capabilities": []})
        self.dined.send(hello.encode() + b" " * MAX)
        with self.assertRaises(dine_plugin.PluginError):
            dine_plugin.connect(self.mine)

    def test_placeholder_ok_compares_exactly(self):
        self.assertTrue(dine_plugin.placeholder_ok(b"dine-plugin-1", "dine-plugin-1"))
        self.assertFalse(dine_plugin.placeholder_ok(b"dine-plugin-2", "dine-plugin-1"))
        self.assertFalse(dine_plugin.placeholder_ok(b"dine-plugin-", "dine-plugin-1"))
        self.assertFalse(dine_plugin.placeholder_ok(b"", "dine-plugin-1"))


class Serving(unittest.TestCase):
    """dined's side after the handshake: ready, conn, shutdown."""

    def setUp(self):
        self.dined, mine = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        self.addCleanup(self.dined.close)
        self.addCleanup(mine.close)
        send(self.dined, {"type": "hello", "versions": [1], "capabilities": ["dial"]})
        send(self.dined, start_msg())
        self.plugin, self.start = dine_plugin.connect(mine)
        recv(self.dined)  # hello

    def serve(self, handler):
        """Runs plugin.serve(handler) in a thread; returns the thread."""
        t = threading.Thread(target=self.plugin.serve, args=(handler,), daemon=True)
        t.start()
        self.assertEqual(recv(self.dined), {"type": "ready"})
        return t

    def hand_conn(self, conn):
        """Hands the plug-in a client connection; returns the client's end."""
        client, theirs = socket.socketpair()
        send(self.dined, {"type": "conn", "conn": conn}, [theirs.fileno()])
        theirs.close()
        client.settimeout(5)
        self.addCleanup(client.close)
        return client

    def test_each_conn_runs_the_handler_and_shutdown_stops(self):
        def handler(session):
            line = session.client.recv(100)
            session.client.sendall(b"%d:%s" % (session.conn, line))

        t = self.serve(handler)
        client = self.hand_conn(7)
        client.sendall(b"hi")
        self.assertEqual(client.recv(100), b"7:hi")
        # The SDK closes the client and reports the end when the handler returns.
        self.assertEqual(client.recv(100), b"")
        end = recv(self.dined)
        self.assertEqual((end["type"], end["conn"]), ("end", 7))
        send(self.dined, {"type": "shutdown", "reason": "sandbox stopped"})
        t.join(5)
        self.assertFalse(t.is_alive())

    def test_eof_from_dined_stops(self):
        t = self.serve(lambda s: None)
        self.dined.shutdown(socket.SHUT_RDWR)
        t.join(5)
        self.assertFalse(t.is_alive())

    def test_a_handler_error_ends_the_session_without_its_message(self):
        def handler(session):
            raise RuntimeError("s3cret leaked in an exception")

        self.serve(handler)
        self.hand_conn(3)
        end = recv(self.dined)
        self.assertEqual((end["type"], end["conn"]), ("end", 3))
        self.assertNotIn("s3cret", end["reason"])

    def test_a_conn_keeps_one_fd_and_closes_the_rest(self):
        got = []
        self.serve(lambda session: got.append(session.conn))
        client, theirs = socket.socketpair()
        extra, extra_theirs = socket.socketpair()
        self.addCleanup(client.close)
        self.addCleanup(extra.close)
        send(self.dined, {"type": "conn", "conn": 8}, [theirs.fileno(), extra_theirs.fileno()])
        theirs.close()
        extra_theirs.close()
        self.assertEqual(recv(self.dined)["conn"], 8)
        self.assertEqual(got, [8])
        extra.settimeout(5)
        self.assertEqual(extra.recv(1), b"")

    def test_an_fd_on_a_failed_dial_is_closed(self):
        errors = []

        def handler(session):
            try:
                session.dial("cache.example.com", 6379)
            except dine_plugin.DialError as e:
                errors.append(e)

        self.serve(handler)
        self.hand_conn(9)
        dial = recv(self.dined)
        stray, theirs = socket.socketpair()
        self.addCleanup(stray.close)
        send(self.dined, {"type": "dialed", "dial": dial["dial"], "error": "refused"}, [theirs.fileno()])
        theirs.close()
        self.assertEqual(recv(self.dined)["type"], "end")
        self.assertEqual(len(errors), 1)
        stray.settimeout(5)
        self.assertEqual(stray.recv(1), b"")

    def test_fatal_tells_dined_why_in_one_line(self):
        self.plugin.fatal("no host\nin the credential")
        self.assertEqual(
            recv(self.dined), {"type": "fatal", "message": "no host in the credential"}
        )

    def test_dial_returns_the_socket_dined_connected(self):
        def handler(session):
            up = session.dial("cache.example.com", 6379)
            up.sendall(b"via upstream")
            up.close()

        self.serve(handler)
        self.hand_conn(4)
        dial = recv(self.dined)
        self.assertEqual(
            {k: dial[k] for k in ("type", "conn", "host", "port")},
            {"type": "dial", "conn": 4, "host": "cache.example.com", "port": 6379},
        )
        upstream, theirs = socket.socketpair()
        self.addCleanup(upstream.close)
        send(self.dined, {"type": "dialed", "dial": dial["dial"]}, [theirs.fileno()])
        theirs.close()
        upstream.settimeout(5)
        self.assertEqual(upstream.recv(100), b"via upstream")

    def test_a_dial_error_raises_in_the_handler(self):
        errors = []

        def handler(session):
            try:
                session.dial("cache.example.com", 6379)
            except dine_plugin.DialError as e:
                errors.append(str(e))

        self.serve(handler)
        self.hand_conn(5)
        dial = recv(self.dined)
        send(self.dined, {"type": "dialed", "dial": dial["dial"], "error": "not an upstream"})
        self.assertEqual(recv(self.dined)["type"], "end")
        self.assertEqual(len(errors), 1)
        self.assertIn("not an upstream", errors[0])

    def test_shutdown_wakes_a_waiting_dial(self):
        errors = []

        def handler(session):
            try:
                session.dial("cache.example.com", 6379)
            except dine_plugin.DialError as e:
                errors.append(e)

        t = self.serve(handler)
        self.hand_conn(6)
        recv(self.dined)  # the dial, never answered
        send(self.dined, {"type": "shutdown", "reason": "bye"})
        t.join(5)
        self.assertFalse(t.is_alive())
        for _ in range(50):
            if errors:
                break
            threading.Event().wait(0.1)
        self.assertEqual(len(errors), 1)


PLUGIN = os.path.join(HERE, "redis_plugin.py")


def redis_server_binary():
    path = os.environ.get("DINE_TEST_REDIS_SERVER") or shutil.which("redis-server")
    if not path or not os.access(path, os.X_OK):
        raise RuntimeError(
            "these tests need a real redis-server: set DINE_TEST_REDIS_SERVER to "
            "its path or put redis-server on PATH"
        )
    return path


class RedisServer:
    """A throwaway redis-server on a free loopback port, with a password for
    the default user and an ACL user alice."""

    def __init__(self):
        self.dir = tempfile.mkdtemp(prefix="dine-redis-test-")
        self.default_password = secrets.token_hex(16)
        self.alice_password = secrets.token_hex(16)
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            self.port = s.getsockname()[1]
        self.proc = subprocess.Popen(
            [
                redis_server_binary(),
                "--port", str(self.port),
                "--bind", "127.0.0.1",
                "--save", "",
                "--appendonly", "no",
                "--dir", self.dir,
                "--requirepass", self.default_password,
                "--user", "alice", "on", ">" + self.alice_password, "~*", "&*", "+@all",
            ],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        deadline = time.monotonic() + 10
        while True:
            try:
                socket.create_connection(("127.0.0.1", self.port), 1).close()
                return
            except OSError:
                if self.proc.poll() is not None or time.monotonic() > deadline:
                    self.stop()
                    raise RuntimeError("redis-server did not start on %d" % self.port)
                time.sleep(0.05)

    def stop(self):
        self.proc.kill()
        self.proc.wait()
        shutil.rmtree(self.dir, ignore_errors=True)


class Client:
    """A minimal RESP client over the socket dined hands the plug-in.

    Keeps every byte it received in `seen`."""

    def __init__(self, sock):
        self.sock = sock
        self.sock.settimeout(5)
        self.buf = b""
        self.seen = b""

    def send(self, *args):
        out = b"*%d\r\n" % len(args)
        for a in args:
            a = a if isinstance(a, bytes) else str(a).encode()
            out += b"$%d\r\n%s\r\n" % (len(a), a)
        self.sock.sendall(out)

    def cmd(self, *args):
        self.send(*args)
        return self.reply()

    def _fill(self):
        data = self.sock.recv(65536)
        if not data:
            raise EOFError("the plug-in closed the connection")
        self.seen += data
        self.buf += data

    def _line(self):
        while b"\r\n" not in self.buf:
            self._fill()
        line, self.buf = self.buf.split(b"\r\n", 1)
        return line

    def reply(self):
        """One reply: str for +, ("err", str) for -, int, bytes, list."""
        line = self._line()
        kind, rest = line[:1], line[1:]
        if kind == b"+":
            return rest.decode()
        if kind == b"-":
            return ("err", rest.decode())
        if kind == b":":
            return int(rest)
        if kind == b"$":
            n = int(rest)
            if n < 0:
                return None
            while len(self.buf) < n + 2:
                self._fill()
            data, self.buf = self.buf[:n], self.buf[n + 2:]
            return data
        if kind == b"*":
            return [self.reply() for _ in range(int(rest))]
        raise AssertionError("not a RESP reply: %r" % line)

    def closed(self):
        """Whether the plug-in closed the connection (after any replies)."""
        try:
            while True:
                self._fill()
        except EOFError:
            return True
        except socket.timeout:
            return False


class Dined:
    """Plays dined for one run of the example plug-in as a real process.

    The plug-in gets the socket on fd 3 and the environment dined sets.
    dined's side answers dials by connecting to the test redis-server.
    """

    def __init__(self, test, redis, fields, password, placeholder="dine-plugin-ok"):
        self.test = test
        self.redis = redis
        self.placeholder = placeholder
        self.ends = []
        self.dials = []
        self.ended = threading.Condition()
        self.sock, theirs = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        fd = theirs.fileno()

        def at_fd_3():
            if fd == 3:
                os.set_inheritable(3, True)
            else:
                os.dup2(fd, 3)

        self.stderr = tempfile.TemporaryFile()
        self.proc = subprocess.Popen(
            [PLUGIN],
            cwd=tempfile.gettempdir(),
            env={"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"},
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=self.stderr,
            close_fds=False,
            preexec_fn=at_fd_3,
        )
        theirs.close()
        test.addCleanup(self.kill)
        send(self.sock, {"type": "hello", "versions": [1], "capabilities": ["dial"]})
        hello = recv(self.sock)
        test.assertEqual(hello, {"type": "hello", "version": 1, "capabilities": ["dial"]})
        send(
            self.sock,
            {
                "type": "start",
                "credential": "cache",
                "sandbox": "dine-test",
                "placeholder": placeholder,
                "fields": fields,
                "secrets": {"password": password},
            },
        )
        test.assertEqual(recv(self.sock), {"type": "ready"})
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()
        self.next_conn = 1

    def _read(self):
        while True:
            try:
                msg = recv(self.sock, timeout=None)
            except OSError:
                return
            if msg is None:
                return
            if msg["type"] == "dial":
                self.dials.append((msg["host"], msg["port"]))
                if (msg["host"], msg["port"]) == ("127.0.0.1", self.redis.port):
                    up = socket.create_connection(("127.0.0.1", self.redis.port))
                    send(self.sock, {"type": "dialed", "dial": msg["dial"]}, [up.fileno()])
                    up.close()
                else:
                    send(self.sock, {"type": "dialed", "dial": msg["dial"], "error": "not an upstream"})
            elif msg["type"] in ("end", "fatal"):
                with self.ended:
                    self.ends.append(msg)
                    self.ended.notify_all()

    def connect(self):
        """A client connection from the sandbox, handed to the plug-in."""
        client, theirs = socket.socketpair()
        send(self.sock, {"type": "conn", "conn": self.next_conn}, [theirs.fileno()])
        self.next_conn += 1
        theirs.close()
        self.test.addCleanup(client.close)
        return Client(client)

    def wait_end(self, conn, timeout=5):
        with self.ended:
            self.ended.wait_for(
                lambda: any(e.get("conn") == conn for e in self.ends), timeout
            )
            return next((e for e in self.ends if e.get("conn") == conn), None)

    def shutdown(self):
        send(self.sock, {"type": "shutdown", "reason": "sandbox stopped"})
        return self.proc.wait(5)

    def kill(self):
        if self.proc.poll() is None:
            self.proc.kill()
            self.proc.wait()
        self.sock.close()
        # Show what the plug-in printed, to explain a failure.
        self.stderr.seek(0)
        out = self.stderr.read()
        if out:
            sys.stderr.write("plug-in stderr:\n%s\n" % out.decode(errors="replace"))
        self.stderr.close()


class RedisPlugin(unittest.TestCase):
    """The example plug-in, end to end against a real redis-server."""

    @classmethod
    def setUpClass(cls):
        cls.redis = RedisServer()

    @classmethod
    def tearDownClass(cls):
        cls.redis.stop()

    def run_plugin(self, user="alice", password=None):
        fields = {"host": "127.0.0.1", "port": str(self.redis.port)}
        if user is not None:
            fields["user"] = user
        if password is None:
            password = self.redis.alice_password if user else self.redis.default_password
        self.password = password
        return Dined(self, self.redis, fields, password)

    def assert_no_secret(self, client):
        for pw in (self.redis.alice_password, self.redis.default_password):
            self.assertNotIn(pw.encode(), client.seen)

    def test_the_placeholder_logs_in_as_the_credentials_user(self):
        dined = self.run_plugin()
        c = dined.connect()
        self.assertEqual(c.cmd("AUTH", "agent", "dine-plugin-ok"), "OK")
        self.assertEqual(c.cmd("ACL", "WHOAMI"), b"alice")
        self.assertEqual(c.cmd("SET", "k", "v"), "OK")
        self.assertEqual(c.cmd("GET", "k"), b"v")
        self.assertEqual(dined.dials, [("127.0.0.1", self.redis.port)])
        self.assert_no_secret(c)

    def test_without_a_user_it_logs_in_as_default(self):
        dined = self.run_plugin(user=None)
        c = dined.connect()
        self.assertEqual(c.cmd("AUTH", "dine-plugin-ok"), "OK")
        self.assertEqual(c.cmd("ACL", "WHOAMI"), b"default")
        self.assert_no_secret(c)

    def test_a_wrong_placeholder_is_refused_and_ends_the_session(self):
        dined = self.run_plugin()
        c = dined.connect()
        self.assertEqual(
            c.cmd("AUTH", "agent", self.redis.alice_password),
            ("err", "WRONGPASS invalid username-password pair or user is disabled."),
        )
        self.assertTrue(c.closed())
        self.assertEqual(dined.wait_end(1)["reason"], "wrong placeholder")
        self.assertEqual(dined.dials, [])

    def test_before_login_only_auth_ping_and_quit_work(self):
        dined = self.run_plugin()
        c = dined.connect()
        self.assertEqual(c.cmd("PING"), "PONG")
        self.assertEqual(c.cmd("GET", "k"), ("err", "NOAUTH Authentication required."))
        self.assertEqual(c.cmd("QUIT"), "OK")
        self.assertTrue(c.closed())
        self.assertEqual(dined.dials, [])

    def test_config_is_refused_and_ends_the_session(self):
        dined = self.run_plugin()
        c = dined.connect()
        c.cmd("AUTH", "dine-plugin-ok")
        # Sent together: the server's answer to SET still comes first.
        c.send("SET", "k2", "v2")
        c.send("CONFIG", "GET", "requirepass")
        c.send("GET", "k2")
        self.assertEqual(c.reply(), "OK")
        self.assertEqual(
            c.reply(),
            ("err", "ERR dine: CONFIG is not allowed through dine's redis plug-in"),
        )
        self.assertTrue(c.closed())
        self.assertEqual(dined.wait_end(1)["reason"], "refused CONFIG")
        self.assert_no_secret(c)

    def test_commands_that_change_the_login_are_refused(self):
        dined = self.run_plugin()
        for cmd in (
            ["AUTH", "default", "x"],
            ["HELLO", "3"],
            ["SELECT", "1"],
            ["ACL", "SETUSER", "bob", "on"],
            ["acl", "getuser", "alice"],
            ["MONITOR"],
        ):
            c = dined.connect()
            c.cmd("AUTH", "dine-plugin-ok")
            reply = c.cmd(*cmd)
            self.assertEqual(reply[0], "err", cmd)
            self.assertIn("is not allowed through dine's redis plug-in", reply[1])
            self.assertTrue(c.closed(), cmd)
            self.assert_no_secret(c)

    def assert_refused(self, dined, cmd, name):
        """Logs in, sends cmd and checks the plug-in refused it by name and
        ended the session."""
        c = dined.connect()
        c.cmd("AUTH", "dine-plugin-ok")
        self.assertEqual(
            c.cmd(*cmd),
            ("err", "ERR dine: %s is not allowed through dine's redis plug-in" % name),
            cmd,
        )
        self.assertTrue(c.closed(), cmd)
        self.assertEqual(dined.wait_end(dined.next_conn - 1)["reason"], "refused %s" % name)

    def test_a_script_cannot_reach_another_database(self):
        admin = Client(socket.create_connection(("127.0.0.1", self.redis.port)))
        self.addCleanup(admin.sock.close)
        self.assertEqual(admin.cmd("AUTH", self.redis.default_password), "OK")
        self.assertEqual(admin.cmd("SELECT", "5"), "OK")
        self.assertEqual(admin.cmd("SET", "elsewhere", "secret-value"), "OK")
        script = "redis.call('SELECT', 5); return redis.call('GET', 'elsewhere')"
        dined = self.run_plugin()
        c = dined.connect()
        c.cmd("AUTH", "dine-plugin-ok")
        reply = c.cmd("EVAL", script, "0")
        self.assertNotIn(b"secret-value", c.seen, reply)
        self.assert_refused(dined, ["EVAL", script, "0"], "EVAL")

    def test_scripts_functions_and_whole_server_commands_are_refused(self):
        # Forms that change nothing if one got through: alice may run them all.
        sha = "e0e1f9fabfc9d4800c877a703b823ac0578ff8db"
        dined = self.run_plugin()
        for cmd in (
            ["EVALSHA", sha, "0"],
            ["eval_ro", "return 1", "0"],
            ["EVALSHA_RO", sha, "0"],
            ["FCALL", "f", "0"],
            ["FCALL_RO", "f", "0"],
            ["FUNCTION", "LIST"],
            ["SCRIPT", "EXISTS", sha],
            ["SWAPDB", "6", "7"],
            ["MOVE", "no-such-key", "6"],
            ["SHUTDOWN", "ABORT"],
        ):
            self.assert_refused(dined, cmd, cmd[0].upper())

    def test_client_reaches_only_the_sessions_own_connection(self):
        dined = self.run_plugin()
        c = dined.connect()
        c.cmd("AUTH", "dine-plugin-ok")
        for cmd in (
            ["CLIENT", "SETNAME", "worker"],
            ["client", "getname"],
            ["CLIENT", "ID"],
            ["CLIENT", "INFO"],
            ["CLIENT", "SETINFO", "LIB-NAME", "x"],
            ["CLIENT", "NO-EVICT", "OFF"],
            ["CLIENT", "NO-TOUCH", "OFF"],
            ["CLIENT", "REPLY", "ON"],
        ):
            reply = c.cmd(*cmd)
            self.assertFalse(isinstance(reply, tuple) and "dine:" in reply[1], (cmd, reply))
        self.assertEqual(c.cmd("CLIENT", "GETNAME"), b"worker")
        # Forms that change nothing if one got through.
        for cmd in (
            ["CLIENT"],
            ["CLIENT", "LIST"],
            ["client", "kill", "ID", "999999"],
            ["CLIENT", "PAUSE", "1"],
            ["CLIENT", "TRACKING", "ON", "REDIRECT", "999999"],
            ["CLIENT", "UNBLOCK", "999999"],
        ):
            self.assert_refused(dined, cmd, "CLIENT")

    def test_copy_stays_in_the_credentials_database(self):
        dined = self.run_plugin()
        c = dined.connect()
        c.cmd("AUTH", "dine-plugin-ok")
        self.assertEqual(c.cmd("SET", "src", "v"), "OK")
        self.assertEqual(c.cmd("COPY", "src", "dst", "REPLACE"), 1)
        self.assertEqual(c.cmd("GET", "dst"), b"v")
        # Keys named DB are only keys.
        self.assertEqual(c.cmd("COPY", "src", "DB", "REPLACE"), 1)
        self.assertEqual(c.cmd("COPY", "DB", "db2", "REPLACE"), 1)
        c.cmd("COPY", "src", "copied", "DB", "6", "REPLACE")
        admin = Client(socket.create_connection(("127.0.0.1", self.redis.port)))
        self.addCleanup(admin.sock.close)
        self.assertEqual(admin.cmd("AUTH", self.redis.default_password), "OK")
        self.assertEqual(admin.cmd("SELECT", "6"), "OK")
        self.assertEqual(admin.cmd("EXISTS", "copied"), 0)
        for cmd in (
            ["COPY", "src", "copied", "DB", "6"],
            ["copy", "src", "copied", "replace", "db", "6"],
            ["COPY", "src", "copied", "REPLACE", "REPLACE", "DB", "6"],
        ):
            self.assert_refused(dined, cmd, "COPY")

    def test_a_command_over_8_mib_is_refused(self):
        dined = self.run_plugin()
        c = dined.connect()
        c.cmd("AUTH", "dine-plugin-ok")
        # Refused on the length alone, before the plug-in holds any of it.
        c.sock.sendall(b"*2\r\n$3\r\nGET\r\n$%d\r\n" % (8 * 1024 * 1024))
        reply = c.reply()
        self.assertEqual(reply[0], "err")
        self.assertIn("8 MiB", reply[1])
        self.assertTrue(c.closed())

    def test_a_command_under_8_mib_passes(self):
        dined = self.run_plugin()
        c = dined.connect()
        c.cmd("AUTH", "dine-plugin-ok")
        big = b"x" * (7 * 1024 * 1024)
        self.assertEqual(c.cmd("SET", "big", big), "OK")
        self.assertEqual(c.cmd("STRLEN", "big"), len(big))

    def test_a_login_the_server_refuses_is_reported_without_the_secret(self):
        dined = self.run_plugin(password="not-" + secrets.token_hex(8))
        c = dined.connect()
        self.assertEqual(
            c.cmd("AUTH", "dine-plugin-ok"),
            ("err", "ERR dine: the server refused the plug-in's login"),
        )
        self.assertTrue(c.closed())
        self.assertNotIn(self.password.encode(), c.seen)
        self.assert_no_secret(c)

    def test_shutdown_makes_it_exit(self):
        dined = self.run_plugin()
        c = dined.connect()
        c.cmd("AUTH", "dine-plugin-ok")
        self.assertEqual(dined.shutdown(), 0)


if __name__ == "__main__":
    unittest.main()
