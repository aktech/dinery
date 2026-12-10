#!/usr/bin/env python3
"""An example dine credential plug-in for Redis, built on dine_plugin.

The sandbox's client logs in with `AUTH <placeholder>` or
`AUTH <user> <placeholder>`. The plug-in checks the placeholder, connects to
the credential's server through dined, logs in there with the real user and
password, and from then on relays the session both ways. It refuses commands
that would change who the session is or reach past it (AUTH, CONFIG,
MIGRATE, scripts, other databases, other clients, ...) and ends the session
when one is sent. A command may be at most 8 MiB.

Credential fields: host, port, user (optional), password (secret).
"""

import os
import sys

# The plug-in may not write files, so no .pyc either.
sys.dont_write_bytecode = True
# Find dine_plugin next to this file, however the interpreter was started.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import socket  # noqa: E402
import threading  # noqa: E402

import dine_plugin  # noqa: E402

# The largest command a client may send, all of it counted. The plug-in
# holds a whole command in memory before checking it, so this bounds what
# each connection can make it hold: 8 MiB, enough for an example plug-in.
# A larger value with many connections at once can run the host out of
# memory; the Rust plug-in streams long values instead.
MAX_COMMAND = 8 * 1024 * 1024
# The longest header line of a command ("*3", "$5", ...).
MAX_HEADER = 64
# The longest reply line the server may answer the login with.
MAX_REPLY_LINE = 64 * 1024
# How long the server gets to send what it still owes the client.
DRAIN_SECONDS = 5

# Commands that would change who the session is, which database it uses or
# what the server does as a whole, or hand out data past the session.
REFUSED = {
    b"AUTH", b"HELLO", b"RESET", b"SELECT", b"CONFIG", b"ACL", b"MIGRATE",
    b"REPLICAOF", b"SLAVEOF", b"SYNC", b"PSYNC", b"MONITOR", b"MODULE",
    b"DEBUG", b"FAILOVER", b"SHUTDOWN", b"SWAPDB", b"MOVE",
    # A script or function runs commands the plug-in never sees, such as
    # SELECT of another database or MIGRATE.
    b"EVAL", b"EVALSHA", b"EVAL_RO", b"EVALSHA_RO", b"FCALL", b"FCALL_RO",
    b"FUNCTION", b"SCRIPT",
}

# The CLIENT subcommands that pass: they touch only the session's own
# connection. The others list, kill, pause or redirect to other clients.
CLIENT_OWN = {
    b"SETNAME", b"GETNAME", b"ID", b"INFO", b"SETINFO", b"NO-EVICT",
    b"NO-TOUCH", b"REPLY",
}

NOAUTH = b"-NOAUTH Authentication required.\r\n"
WRONGPASS = b"-WRONGPASS invalid username-password pair or user is disabled.\r\n"
LOGIN_REFUSED = b"-ERR dine: the server refused the plug-in's login\r\n"
UNREACHABLE = b"-ERR dine: the plug-in cannot reach the server\r\n"


class ProtocolError(Exception):
    """The peer sent something that is not RESP this plug-in accepts.

    The message is ours, never the peer's bytes."""


class Reader:
    """Buffered reads of lines and exact byte counts from a socket."""

    def __init__(self, sock):
        self.sock = sock
        self.buf = bytearray()
        self.pos = 0

    def _fill(self):
        if self.pos > 1024 * 1024:
            del self.buf[: self.pos]
            self.pos = 0
        data = self.sock.recv(65536)
        if not data:
            return False
        self.buf += data
        return True

    def line(self, limit):
        """The next line without its CRLF, or None at EOF."""
        while True:
            i = self.buf.find(b"\r\n", self.pos)
            if i >= 0:
                if i - self.pos > limit:
                    raise ProtocolError("line too long")
                line = bytes(self.buf[self.pos : i])
                self.pos = i + 2
                return line
            if len(self.buf) - self.pos > limit:
                raise ProtocolError("line too long")
            if not self._fill():
                return None

    def exact(self, n):
        """The next n bytes, or None at EOF."""
        while len(self.buf) - self.pos < n:
            if not self._fill():
                return None
        data = bytes(self.buf[self.pos : self.pos + n])
        self.pos += n
        return data

    def rest(self):
        """What is buffered and not read yet."""
        data = bytes(self.buf[self.pos :])
        self.buf, self.pos = bytearray(), 0
        return data


def _int(header, prefix):
    if header[:1] != prefix or not header[1:].isdigit():
        raise ProtocolError("expected an array of bulk strings")
    return int(header[1:])


def read_command(r):
    """One client command as a list of byte strings, or None at EOF.

    Only RESP arrays of bulk strings are accepted, at most MAX_COMMAND bytes
    in all."""
    header = r.line(MAX_HEADER)
    if header is None:
        return None
    count = _int(header, b"*")
    size = len(header) + 2
    args = []
    for _ in range(count):
        header = r.line(MAX_HEADER)
        if header is None:
            return None
        n = _int(header, b"$")
        size += len(header) + 2 + n + 2
        if size > MAX_COMMAND:
            raise ProtocolError("command over 8 MiB")
        data = r.exact(n + 2)
        if data is None:
            return None
        if data[-2:] != b"\r\n":
            raise ProtocolError("bulk string not ended by CRLF")
        args.append(data[:-2])
    return args


def encode(args):
    out = [b"*%d\r\n" % len(args)]
    for a in args:
        out.append(b"$%d\r\n%s\r\n" % (len(a), a))
    return b"".join(out)


def refused(cmd):
    """The name of the command if it is refused, else None."""
    name = cmd[0].upper()
    if name == b"ACL":
        allowed = len(cmd) == 2 and cmd[1].upper() == b"WHOAMI"
    elif name == b"CLIENT":
        allowed = len(cmd) >= 2 and cmd[1].upper() in CLIENT_OWN
    elif name == b"COPY":
        # COPY <src> <dst> ... DB <n> writes to another database.
        allowed = not any(a.upper() == b"DB" for a in cmd[3:])
    else:
        allowed = name not in REFUSED
    return None if allowed else name.decode()


def send(sock, data):
    try:
        sock.sendall(data)
    except OSError:
        pass


class Handler:
    """Serves the sessions of one credential."""

    def __init__(self, start):
        self.placeholder = start.placeholder
        self.host = start.fields["host"]
        self.port = int(start.fields["port"])
        user = start.fields.get("user", "")
        self.login = [b"AUTH"] + ([user.encode()] if user else [])
        self.login.append(start.secrets["password"].encode())

    def __call__(self, session):
        client = Reader(session.client)
        try:
            upstream = self.authenticate(session, client)
            if upstream is not None:
                self.relay(session, client, upstream)
        except ProtocolError as e:
            send(session.client, b"-ERR Protocol error: %s\r\n" % str(e).encode())
            session.end("protocol error: %s" % e)

    def authenticate(self, session, client):
        """Waits for the client's AUTH and logs in upstream.

        Returns the upstream Reader, or None when the session is over."""
        while True:
            cmd = read_command(client)
            if cmd is None:
                session.end("the client left before logging in")
                return None
            if not cmd:
                continue
            name = cmd[0].upper()
            if name == b"PING":
                send(session.client, b"+PONG\r\n")
            elif name == b"QUIT":
                send(session.client, b"+OK\r\n")
                session.end("the client quit before logging in")
                return None
            elif name != b"AUTH":
                send(session.client, NOAUTH)
            elif len(cmd) not in (2, 3):
                send(session.client, b"-ERR wrong number of arguments for 'auth' command\r\n")
            elif not dine_plugin.placeholder_ok(cmd[-1], self.placeholder):
                send(session.client, WRONGPASS)
                session.end("wrong placeholder")
                return None
            else:
                return self.open_upstream(session)

    def open_upstream(self, session):
        try:
            up = session.dial(self.host, self.port)
        except dine_plugin.DialError as e:
            send(session.client, UNREACHABLE)
            session.end(str(e))
            return None
        upstream = Reader(up)
        try:
            up.sendall(encode(self.login))
            answer = upstream.line(MAX_REPLY_LINE)
        except (OSError, ProtocolError):
            answer = None
        if answer != b"+OK":
            up.close()
            send(session.client, LOGIN_REFUSED)
            session.end("the server refused the plug-in's login")
            return None
        send(session.client, b"+OK\r\n")
        return upstream

    def relay(self, session, client, upstream):
        """Relays both ways until either side closes or a command is refused."""
        up = upstream.sock
        upstream_gone = threading.Event()
        stopping = threading.Event()

        def to_client():
            try:
                data = upstream.rest()
                while True:
                    if data:
                        session.client.sendall(data)
                    data = up.recv(65536)
                    if not data:
                        break
            except OSError:
                pass
            upstream_gone.set()
            if not stopping.is_set():
                # Wake the client reader: the session is over.
                try:
                    session.client.shutdown(socket.SHUT_RDWR)
                except OSError:
                    pass

        pump = threading.Thread(target=to_client, daemon=True)
        pump.start()
        last_word = b""
        while True:
            try:
                cmd = read_command(client)
            except ProtocolError as e:
                last_word = b"-ERR Protocol error: %s\r\n" % str(e).encode()
                reason = "protocol error: %s" % e
                break
            except OSError:
                cmd = None
            if cmd is None:
                gone = upstream_gone.is_set()
                reason = "the server closed the session" if gone else "the client closed the session"
                break
            if not cmd:
                continue
            name = refused(cmd)
            if name is not None:
                last_word = b"-ERR dine: %s is not allowed through dine's redis plug-in\r\n" % name.encode()
                reason = "refused %s" % name
                break
            try:
                up.sendall(encode(cmd))
            except OSError:
                reason = "the server closed the session"
                break
        # Let the server answer what it already got, so the client reads the
        # replies in order and the last word comes last.
        stopping.set()
        try:
            up.shutdown(socket.SHUT_WR)
        except OSError:
            pass
        pump.join(DRAIN_SECONDS)
        try:
            up.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        pump.join()
        up.close()
        send(session.client, last_word)
        session.end(reason)


def main():
    plugin, start = dine_plugin.connect()
    try:
        handler = Handler(start)
    except (KeyError, ValueError):
        plugin.fatal("the credential needs host, a numeric port and a password")
        return 1
    plugin.serve(handler)
    return 0


if __name__ == "__main__":
    sys.exit(main())
