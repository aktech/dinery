# Redis credential plug-in

Logs in to a Redis server for a sandbox. The sandbox's clients log in with
a placeholder (`REDIS_URL` holds it); the plug-in checks it, has dined
connect it to the server, logs in there with the real password, and relays.
The real password never enters the sandbox.

## Build and install

```sh
cargo build --release -p dine-cred-plugin --bin dine-redis-plugin
cp target/release/dine-redis-plugin plugins/redis/
```

The program goes next to `dine-plugin.json`. Before installing, set
`upstreams` in the manifest to the servers credentials may name
(`host:port`; `127.0.0.1:6379` is only an example): dined connects nowhere
else.

## Credential fields

| Field      | Required | Meaning                                         |
|------------|----------|-------------------------------------------------|
| `host`     | yes      | The server's host name or IP address.           |
| `port`     | yes      | The server's port.                              |
| `user`     | no       | The ACL user to log in as; default: `default`.  |
| `db`       | no       | The database the session uses; default: 0.      |
| `password` | secret   | The user's password.                            |

## What clients may do

Before the login the plug-in answers only `AUTH <placeholder>`,
`AUTH <any user> <placeholder>`, `HELLO <version> AUTH <any user>
<placeholder> [SETNAME <name>]`, `PING` and `QUIT`; anything else gets
`NOAUTH`. A wrong placeholder gets `WRONGPASS` and the connection closes.

After it, these commands are refused, and the refusal ends the session:

- logins and resets: `AUTH`, `HELLO` with `AUTH` or `SETNAME` (a plain
  `HELLO <version>` passes), `RESET`;
- other databases: `SELECT` of a database other than the credential's,
  `SWAPDB`, `MOVE`, and `COPY` with a `DB` option (a plain
  `COPY <src> <dst> [REPLACE]` passes; a `COPY` longer than six elements,
  or with any of them over 1 KiB, is refused too, since the plug-in reads
  only that much of it);
- scripts and functions, which run commands the plug-in never sees:
  `EVAL`, `EVALSHA`, `EVAL_RO`, `EVALSHA_RO`, `FCALL`, `FCALL_RO`,
  `FUNCTION`, `SCRIPT`;
- other clients: `CLIENT` other than `CLIENT SETNAME`, `GETNAME`, `ID`,
  `INFO`, `SETINFO`, `NO-EVICT`, `NO-TOUCH` and `REPLY`;
- the server as a whole: `CONFIG`, `ACL` other than `ACL WHOAMI`,
  `MIGRATE`, `REPLICAOF`, `SLAVEOF`, `SYNC`, `PSYNC`, `MONITOR`, `MODULE`,
  `DEBUG`, `FAILOVER`, `SHUTDOWN`.

Commands sent inline (not as RESP arrays) are refused too.

## Give the plug-in a narrow Redis user

The plug-in's filter is a second layer. The first is the server's ACL:
give the credential its own Redis user that can reach only its keys and
cannot run administrative, dangerous or scripting commands, so a command
the filter misses is still refused by the server. For example:

```
ACL SETUSER agents on >PASSWORD ~app:* &* +@all -@admin -@dangerous -@scripting -select -swapdb -move -migrate -client
```

Replace `PASSWORD` with a strong random one (`openssl rand -base64 32`)
and `app:*` with the key pattern the sandbox should reach, then use
`agents` as the credential's `user`. The user must still be allowed
`SELECT` of the credential's `db` if one is set: drop `-select` then, as
the plug-in itself refuses any other database. This ACL still lets
`COPY <src> <dst> DB <n>` write to another database (an ACL cannot limit
`COPY`'s options): the plug-in refuses it, and adding `-copy` makes the
server refuse it too.

## Not supported yet

TLS to the server: the plug-in connects over plain TCP, so use it only for
a server on a network the machine trusts.
