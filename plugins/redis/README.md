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
`AUTH`, `HELLO` with `AUTH` or `SETNAME` (a plain `HELLO <version>`
passes), `RESET`, `SELECT` of a database other than the credential's,
`CONFIG`, `ACL` other than `ACL WHOAMI`, `MIGRATE`, `REPLICAOF`, `SLAVEOF`,
`SYNC`, `PSYNC`, `MONITOR`, `MODULE`, `DEBUG` and `FAILOVER`. Commands sent
inline (not as RESP arrays) are refused too. This is a second layer: give
the credential a Redis user that cannot run dangerous commands
(`ACL SETUSER <user> ... -@dangerous`).

## Not supported yet

TLS to the server: the plug-in connects over plain TCP, so use it only for
a server on a network the machine trusts.
