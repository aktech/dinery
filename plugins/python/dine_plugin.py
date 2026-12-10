"""A small SDK for dine credential plug-ins written in Python.

A credential plug-in logs in to a service for a sandbox, so the real secret
never enters the sandbox. dined starts one plug-in process per sandbox and
credential, and talks to it over a SOCK_SEQPACKET Unix socket on fd 3: one
packet holds one JSON object, and a packet that hands over a socket carries
it as SCM_RIGHTS.

Typical use:

    plugin, start = dine_plugin.connect()
    def handler(session):
        ...  # read session.client, check start.placeholder, session.dial(...)
    plugin.serve(handler)

The plug-in runs confined: it may not create sockets, so it only uses the
ones dined hands it (the client's, and the ones `Session.dial` returns).
Only the Python 3 standard library is used.
"""

import hmac
import json
import os
import socket
import sys
import threading

WIRE_VERSION = 1
SOCKET_FD = 3
MAX_MESSAGE = 64 * 1024
CAP_DIAL = "dial"
MAX_REASON = 200

# Room for a few fds per packet, so extra ones are received and closed
# rather than left to the kernel.
_MAX_FDS = 8


class PluginError(Exception):
    """dined broke the protocol, or offered nothing this SDK speaks."""


class DialError(OSError):
    """dined did not connect a dial: not an upstream, unreachable, or stopping."""


class Start:
    """The credential this plug-in serves, from dined's start message.

    `secrets` holds the real values: never send them toward the client.
    """

    def __init__(self, msg):
        self.credential = _str(msg, "credential")
        self.sandbox = _str(msg, "sandbox")
        self.placeholder = _str(msg, "placeholder")
        self.fields = _str_map(msg, "fields")
        self.secrets = _str_map(msg, "secrets")

    def __repr__(self):
        # Never print the secret values.
        return "Start(credential=%r, sandbox=%r, fields=%r, secrets=%r)" % (
            self.credential,
            self.sandbox,
            self.fields,
            sorted(self.secrets),
        )


class Plugin:
    """The plug-in's end of the socket to dined, after the handshake."""

    def __init__(self, sock):
        self._sock = sock
        # Session threads and the reader all send: one packet at a time.
        self._send_lock = threading.Lock()
        # Dials waiting for dined's answer: id -> [Event, fd or None, error].
        self._dials = {}
        self._dials_lock = threading.Lock()
        self._next_dial = 1
        self._stopped = False

    def serve(self, handler):
        """Tells dined it is ready, then serves until shutdown or EOF.

        Runs `handler(session)` in a thread of its own for each client
        connection. When the handler returns, the client socket is closed and
        dined is told the session ended (unless the handler said so itself).
        Returns when dined says shutdown or closes the socket; handler
        threads are daemon threads, so the process can exit right after.
        """
        self._send({"type": "ready"})
        try:
            self._read(handler)
        finally:
            self._stop()

    def _read(self, handler):
        while True:
            try:
                msg, fd = _recv(self._sock)
            except PluginError as e:
                self.fatal(str(e))
                return
            except OSError:
                return
            if msg is None:
                return
            kind = msg.get("type")
            if kind == "dialed":
                self._dialed(msg, fd)
                continue
            if kind == "conn" and fd is not None and _is_id(msg.get("conn")):
                client = _adopt(fd)
                if client is None:
                    continue
                session = Session(self, msg["conn"], client)
                threading.Thread(
                    target=_run, args=(handler, session), daemon=True
                ).start()
                continue
            _close_fd(fd)
            if kind == "shutdown":
                return

    def _dial(self, conn, host, port):
        with self._dials_lock:
            if self._stopped:
                raise DialError("the plug-in is stopping")
            dial = self._next_dial
            self._next_dial += 1
            waiter = [threading.Event(), None, None]
            self._dials[dial] = waiter
        try:
            self._send(
                {"type": "dial", "dial": dial, "conn": conn, "host": host, "port": port}
            )
        except OSError:
            with self._dials_lock:
                self._dials.pop(dial, None)
            raise DialError("dined is gone")
        waiter[0].wait()
        _, fd, error = waiter
        up = _adopt(fd) if fd is not None else None
        if up is None:
            raise DialError("dined did not connect %s:%d: %s" % (host, port, error))
        return up

    def _dialed(self, msg, fd):
        """Wakes the dial dined answered; drops answers nobody waits for."""
        with self._dials_lock:
            waiter = self._dials.pop(msg.get("dial"), None)
        error = msg.get("error")
        if waiter is None or error is not None or fd is None:
            _close_fd(fd)
            fd = None
        if waiter is not None:
            waiter[1] = fd
            waiter[2] = _line(error if error is not None else "no socket in the answer")
            waiter[0].set()

    def _stop(self):
        """Fails every dial still waiting: no answer comes after this."""
        with self._dials_lock:
            self._stopped = True
            waiting, self._dials = self._dials, {}
        for waiter in waiting.values():
            waiter[2] = "the plug-in is stopping"
            waiter[0].set()

    def fatal(self, message):
        """Tells dined the plug-in cannot go on, in one line: never a secret.

        dined logs it and stops the plug-in."""
        try:
            self._send({"type": "fatal", "message": _line(message)})
        except OSError:
            pass

    def _send(self, msg):
        with self._send_lock:
            _send(self._sock, msg)


class Session:
    """One client connection from the sandbox.

    `conn` is dined's number for it, `client` the connected socket.
    """

    def __init__(self, plugin, conn, client):
        self.conn = conn
        self.client = client
        self._plugin = plugin
        self._ended = False
        self._lock = threading.Lock()

    def dial(self, host, port):
        """Asks dined to connect to host:port for this session.

        Returns the connected socket (blocking). dined connects only to the
        manifest's upstreams. Raises DialError with dined's reason otherwise.
        """
        return self._plugin._dial(self.conn, host, int(port))

    def end(self, reason):
        """Tells dined how the session ended: a short line, never a secret.

        Only the first call is sent.
        """
        with self._lock:
            if self._ended:
                return
            self._ended = True
        try:
            self._plugin._send({"type": "end", "conn": self.conn, "reason": _line(reason)})
        except OSError:
            pass


def _run(handler, session):
    reason = "session closed"
    try:
        handler(session)
    except Exception as e:
        # Only the type: an exception's message may hold a secret.
        reason = "plug-in error: %s" % type(e).__name__
        print("dine plug-in: session %d: %s" % (session.conn, reason), file=sys.stderr)
    finally:
        session.client.close()
        session.end(reason)


def connect(sock=None):
    """Takes the socket to dined and does the handshake.

    Answers dined's hello with wire version 1 (and the dial capability when
    offered), then waits for start. Returns (Plugin, Start). `sock` is for
    tests; dined's plug-ins leave it out and get fd 3.
    Raises PluginError if dined does not offer version 1, after telling
    dined why.
    """
    if sock is None:
        # fileno= adopts the fd without calling socket(), which seccomp denies.
        sock = socket.socket(fileno=SOCKET_FD)
        sock.setblocking(True)
    msg, fd = _recv(sock)
    _close_fd(fd)
    if msg is None or msg.get("type") != "hello":
        raise PluginError("dined did not start with hello")
    versions = msg.get("versions")
    if not isinstance(versions, list) or WIRE_VERSION not in versions:
        why = "the plug-in speaks wire version %d, dined offers %r" % (
            WIRE_VERSION,
            versions,
        )
        _send(sock, {"type": "fatal", "message": _line(why)})
        raise PluginError(why)
    offered = msg.get("capabilities")
    caps = [CAP_DIAL] if isinstance(offered, list) and CAP_DIAL in offered else []
    _send(sock, {"type": "hello", "version": WIRE_VERSION, "capabilities": caps})
    msg, fd = _recv(sock)
    _close_fd(fd)
    if msg is None or msg.get("type") != "start":
        raise PluginError("dined did not send start after hello")
    return Plugin(sock), Start(msg)


def placeholder_ok(given, placeholder):
    """Whether `given` (what the client logged in with) is the placeholder.

    Compares in constant time.
    """
    return hmac.compare_digest(bytes(given), placeholder.encode())


def _send(sock, msg):
    data = json.dumps(msg, separators=(",", ":")).encode()
    if len(data) > MAX_MESSAGE:
        raise ValueError("message over %d bytes" % MAX_MESSAGE)
    sock.sendmsg([data])


def _recv(sock):
    """Reads one packet: (message or None on EOF, fd or None).

    Refuses packets over MAX_MESSAGE. Keeps at most one fd and closes any
    others that came with it.
    """
    data, fds, flags, _ = socket.recv_fds(sock, MAX_MESSAGE + 1, _MAX_FDS)
    fd = fds[0] if fds else None
    for extra in fds[1:]:
        _close_fd(extra)
    if not data:
        _close_fd(fd)
        return None, None
    if len(data) > MAX_MESSAGE or flags & socket.MSG_TRUNC:
        _close_fd(fd)
        raise PluginError("dined sent a packet over %d bytes" % MAX_MESSAGE)
    try:
        msg = json.loads(data)
    except ValueError:
        msg = None
    if not isinstance(msg, dict):
        _close_fd(fd)
        raise PluginError("dined sent a packet that is not a JSON object")
    return msg, fd


def _adopt(fd):
    """A socket object for a received fd, or None (fd closed) if it is not a
    socket. fileno= does not call socket(), which seccomp denies."""
    try:
        return socket.socket(fileno=fd)
    except OSError:
        _close_fd(fd)
        return None


def _line(text):
    """A reason as dined keeps it: one line, at most MAX_REASON characters."""
    return " ".join(str(text).split())[:MAX_REASON]


def _is_id(v):
    return isinstance(v, int) and not isinstance(v, bool) and v >= 0


def _close_fd(fd):
    if fd is not None:
        try:
            os.close(fd)
        except OSError:
            pass


def _str(msg, key):
    v = msg.get(key)
    if not isinstance(v, str):
        raise PluginError("start has no string %s" % key)
    return v


def _str_map(msg, key):
    v = msg.get(key, {})
    if not isinstance(v, dict) or not all(
        isinstance(k, str) and isinstance(x, str) for k, x in v.items()
    ):
        raise PluginError("start's %s is not a map of strings" % key)
    return dict(v)
