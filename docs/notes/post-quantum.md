# Post-quantum key exchange

Goal: traffic recorded today cannot be decrypted later by a quantum computer ("harvest now, decrypt later"). Every TLS and QUIC handshake dinery makes offers the hybrid group X25519MLKEM768 (X25519 plus ML-KEM-768, IANA codepoint 0x11EC, the group browsers and Cloudflare use) first.

Signatures (Ed25519 identities, ECDSA P-256 release signatures) are not changed here; see [Signatures](#signatures-not-changed).

## What was true before (iroh 1.4.1, rustls 0.23.46)

- Every rustls config in dined used `rustls::crypto::ring::default_provider()`: groups X25519, secp256r1, secp384r1. ring has no ML-KEM.
- iroh's `presets::Minimal` installs the same ring provider for the QUIC link, the relay client, address discovery (QAD) and DNS over HTTPS.
- n0's `iroh-relay` 1.4.1 binary, which `dine relay enable` installs, hardcodes `rustls::crypto::ring::default_provider()` in its `main.rs` for the relay's HTTPS and QUIC. It cannot be configured to use another provider.
- No aws-lc-rs, ml-kem or rustls-post-quantum in Cargo.lock.

## The approach

One rustls provider for all of dinery, in a new crate `crates/dine-tls`: ring's default provider with `X25519MLKEM768` put first in `kx_groups`, then ring's X25519, secp256r1 and secp384r1. The hybrid group is ring's X25519 plus RustCrypto's pure-Rust `ml-kem` (the same construction n0's noq 1.7.0 ships as `ring-ml-kem`), so the same code runs natively and in wasm.

Why not aws-lc-rs:

- It does not build for wasm32-unknown-unknown, so the app would need a second implementation anyway.
- It needs cmake and a C toolchain in every build (Linux x86_64, macOS arm64, the musl guest) and adds a C library build to every cold cache; CI jobs are held under 2 minutes.
- One implementation everywhere is one thing to review and test.

What it costs: RustCrypto's `ml-kem` has had no third-party audit of the kind aws-lc-rs has. It is constant-time by design (see [Security notes](#security-notes)), and the hybrid stays at least as strong as X25519 alone even if the ML-KEM half were broken.

Why not upgrade iroh to 1.7.0, which brings the same group: iroh 1.6.0 changed the relay handshake (relay protocol v3, which binds the handshake to the relay URL), so the upgrade changes how the relay authenticates clients. The owner's rule for this work is to change nothing about how the relay authenticates. 1.7.0 was also published on 2026-12-10, the day before this work. Upgrading is left as a separate, reviewed step; once it is done, `dine-tls` can use noq's `X25519MLKEM768` instead of its own.

### Mixed versions and downgrades

- The client lists X25519MLKEM768 first and sends two key shares, the hybrid one and a plain X25519 one (rustls sends the classical half of a hybrid group as a second share at no extra cost). A rustls server takes the first group in the client's list that it supports. So:
  - new to new: X25519MLKEM768;
  - new to old (ring only): X25519, no extra round trip;
  - old to new: X25519 (the old client offers nothing else).
- So a machine or app on the new build still connects to one on the old build. Classical X25519 stays accepted on dinery-to-dinery links for now. Only an old build on one end can cause it.
- Active downgrade: in TLS 1.3 both ends sign the transcript, which includes the client's group list. An attacker who strips X25519MLKEM768 from the ClientHello breaks the handshake unless they can forge Ed25519 (iroh) or the server certificate's signature during the connection. A future quantum computer cannot do that to a connection recorded in the past. So for "harvest now, decrypt later", a link between two new builds is always hybrid.
- Next step, once every machine and app of a fleet runs the new build: refuse X25519 on the device-to-machine and machine-to-machine QUIC link. Not by removing the classical groups from the endpoint's provider: iroh 1.4.1 hands the same provider to the relay client, address discovery and DNS over HTTPS, and the relay binary has X25519 only, so every device and machine would lose the relay. It needs either a post-quantum relay first or an iroh that takes a separate config for the peer link. dined logs the group of every connection a fleet member, device or preview opens (`key exchange` in the log, at info; join and pair connections, which anyone may open, at debug), which shows when no classical connections are left.

## Every key exchange dinery makes

"Hybrid first" means X25519MLKEM768 offered first with X25519, P-256 and P-384 as fallback. Both ends dinery: both sides are dinery code. Third party: the other end is someone else's server or client, and what it supports decides.

| Where | Code | Ends | Before | After |
|---|---|---|---|---|
| iroh QUIC link: device to machine, machine to machine, direct or through a relay | `net::bind`, `net::client_endpoint_on` | both dinery | X25519 | X25519MLKEM768 (X25519 with an old build) |
| App (browser, iPhone) to machine, iroh in wasm | `crates/dine-web` | both dinery | X25519 | X25519MLKEM768 (X25519 with an old build) |
| Relay client: HTTPS to the relay, QAD | iroh, from the endpoint's provider | dinery to n0's iroh-relay binary | X25519 | hybrid first; X25519 today, because the relay binary has ring only |
| Relay server (`dine relay enable`) | n0's `iroh-relay` 1.4.1 binary | serves dinery clients | X25519 | **unchanged, X25519**: blocked, see below |
| Relay access check | `relay_access.rs` | plain HTTP on 127.0.0.1 | none | none (never leaves the host) |
| dined's HTTPS clients: Web Push, updates, OCI registries, speech, intent, model sign-in, relay check | `push::tls_config` | third party | X25519 | hybrid first |
| Voice realtime WebSocket | `daemon/voice.rs` | third party | X25519 | hybrid first |
| Egress proxy upstream and SNI peek | `egress/mitm.rs`, `egress/peek.rs` | third party | X25519 | hybrid first |
| Egress proxy, toward the sandbox | `egress/mitm.rs` | sandbox's client | X25519 | whatever the sandbox's client offers; hybrid if it does (OpenSSL 3.5+, Go 1.24+, Chrome) |
| API guard: toward the sandbox, and upstream | `api_guard.rs` | sandbox / third party | X25519 | hybrid first |
| Cookie proxy: toward the sandbox, and upstream | `cookie_proxy.rs` | sandbox / third party | X25519 | hybrid first |
| Kubernetes, Postgres and AWS proxies upstream | `kube_proxy.rs`, `pg_proxy.rs`, `aws_proxy.rs` | third party | X25519 | hybrid first |
| Host services TLS for sandboxes | `service_tls.rs` | sandbox's client | X25519 | hybrid when the client offers it |
| Connect AWS callback (port 7843) | `connect_callback.rs` | AWS CloudFormation calls in | X25519 | hybrid when the client offers it |
| Web Push payload encryption | `push::encrypt` | browser's push key | ECDH P-256 | **unchanged**: RFC 8291 fixes P-256; the browser makes the key |

The relay only forwards the iroh QUIC packets, which are encrypted end to end between the device and the machine. So with the relay's own HTTPS still classical, the content of every connection through it is still protected by the hybrid QUIC handshake. What a recording of the relay's HTTPS would show to a future quantum computer is metadata: which endpoint ids use the relay and talk to which, packet sizes and timing.

### The relay server (blocked)

The relay is n0's prebuilt `iroh-relay` binary, pinned by SHA-256. Versions 1.4.1 to 1.6.0 hardcode ring in `main.rs`; 1.7.0 prefers X25519MLKEM768 by default (`tls-ring-ml-kem`). Making the relay hybrid means either:

1. moving to n0's iroh-relay 1.7.0 or later, which brings relay protocol v3 (1.6.0) and so changes the relay's authentication handshake; or
2. building and shipping dinery's own iroh-relay with a patched `main.rs`, replacing n0's pinned binary in `dine relay enable`.

Both change the relay, so both wait for the owner. Nothing in this work touches the relay's config, its `[access.http]` fleet-only check (which fails closed: no answer from dined means refused), or its 127.0.0.1-only ports. Clients already offer the hybrid group first, so the relay becomes hybrid with no client change once its binary does.

## Tests

Each was seen failing on the code before it (X25519 where X25519MLKEM768 was expected), then passing.

- `crates/dine-tls`: unit tests for the hybrid group (shares of the wrong length, an encapsulation key coefficient at or above the modulus, and small-order X25519 halves are refused by both sides; a ciphertext changed in transit gives a different secret); `tests/handshake.rs` runs full TLS 1.3 handshakes: two `dine_tls` ends agree on X25519MLKEM768, a `dine_tls` end and a ring-only end (an older dinery, or a third party without the group) agree on X25519 either way round.
- `crates/dine/tests/post_quantum.rs`: endpoints built by `net::bind` (dined) and `net::client_endpoint_on` (the CLI, devices) connect over iroh: device to machine and machine to machine are X25519MLKEM768 on both ends; an endpoint as older builds made it (iroh's ring preset) still connects with X25519, either way round; a real dined logs `key exchange X25519MLKEM768` for a device's connection; the API guard's and host services' TLS servers take X25519MLKEM768 from a client that offers it; dined's HTTPS client configuration offers it first.
- `crates/dine-web` (`the_apps_connection_to_a_machine_is_x25519mlkem768`, run natively in ci's dine-web clippy job): the app's endpoint and a machine agree on X25519MLKEM768.
- `scripts/e2e-relay.sh` (`crates/dine/tests/e2e_relay.rs`, run by hand and in e2e-fresh): through n0's pinned iroh-relay 1.4.1 with dined's access check, a device's connection to the machine is X25519MLKEM768 and dined logs it; a revoked key is refused by the relay; a relay whose access check nothing answers refuses a device of the fleet (it fails closed). `relay_daemon.rs` covers a never-seen key once the 16 pairing places are taken. `relay_host.rs` asserts the access URL under its `[access.http]` table.
- `clippy.toml` disallows `rustls::crypto::ring::default_provider`, `iroh_relay::tls::default_provider` (also reached as `iroh::tls::default_provider`), `rustls::ClientConfig::builder` and `rustls::ServerConfig::builder` (the process-wide default provider), so a new config with only classical groups fails `cargo clippy -D warnings` in ci. Not covered: iroh's `presets::Minimal` and `presets::N0`, which set ring's provider (clippy's `disallowed-types` does not catch a unit struct used as a value). No production code uses them; dine's integration tests do, on purpose, as older builds.

## Proof on real connections (2026-12-11)

- **Browser to machine through the relay.** The release wasm client (`cargo build --release -p dine-web --target wasm32-unknown-unknown`, wasm-bindgen 0.2.130) in headless Chromium 156, through the pinned iroh-relay 1.4.1 (dev mode, access check on), to a real dined: the app's `list` request was answered, and dined logged `connection from 6c2a2d7c21 (dine/client/1): key exchange X25519MLKEM768` (6c2a2d7c21 being the browser's key).
- **Device to machine through the relay.** `scripts/e2e-relay.sh`: asserted X25519MLKEM768 on the device's connection and the same line in dined's log.
- **Machine to machine, direct.** Two real dineds of one fleet (ci's fleet harness, direct addresses, no relay): every `dine/fleet/1` connection each accepted from the other logged `key exchange X25519MLKEM768`.
- **Mixed versions, real binaries.** A dined built from 7f65368 (before this work) as the control plane and a dined of this build as the worker: the old machine's four connections to the new one logged `key exchange X25519` and did their work; a device on this build was let in through the old machine and got answers from both, X25519MLKEM768 from the new one.
- **Independent implementation.** `dine_tls` against Go 1.27's `crypto/tls` limited to X25519MLKEM768 only, both directions on loopback: both negotiated X25519MLKEM768. (Third-party servers could not be checked from the sandbox this was built in: its egress proxy terminates TLS.)

## Dependencies

All pinned exactly (workspace `Cargo.toml`, `Cargo.lock`); no build scripts, no proc-macros among the new crates; `cargo audit` reports no vulnerability, and the same three warnings as before (chrono and paste unmaintained, ecdsa 0.17.0 yanked).

| Crate | Version | Published | Owners | OSV | Notes |
|---|---|---|---|---|---|
| ml-kem | 0.3.4 | 2026-10-31 | tarcieri, RustCrypto KEMs team | none | no `unsafe`; 0.3.5 to 0.3.7 (2026-12-08/09) left out: days old, and their fixes are for Cortex-M3 and RV32I |
| module-lattice | 0.2.4 | 2026-10-31 | tarcieri, RustCrypto teams | none | held back from 0.2.6 (2026-12-09), the version ml-kem 0.3.4 shipped with |
| kem | 0.3.0 | 2026-04-03 | tarcieri, newpavlov, RustCrypto | none | `forbid(unsafe_code)` |
| sha3 | 0.12.0 | 2026-05-15 | newpavlov, RustCrypto | none | `forbid(unsafe_code)` |
| shake | 0.1.0 | 2026-05-15 | newpavlov, RustCrypto | none | `forbid(unsafe_code)` |
| keccak | 0.2.2 | 2026-08-21 | newpavlov, RustCrypto | none | 221M downloads; 0.2.3 (2026-12-10) not taken |
| sponge-cursor | 0.1.0 | 2026-05-08 | newpavlov, RustCrypto | none | |
| noq-proto | 1.4.0 | 2026-10-20 | n0 (iroh-publisher) | none | already in the tree through iroh; now named by dine and dine-web to read the negotiated group |

getrandom 0.4.3, ring 0.17.14, zeroize 1.9.1 and rustls 0.23.46 were already in the tree at those versions. No aws-lc-rs, so no cmake or C toolchain change in ci or the release builds (Linux x86_64, macOS arm64, the musl guest).

## CI time

No job went over 2 minutes. The longest after the change: `test-build (others)` 107 s on the run that changed Cargo.lock (49 s before; its cache was cold for the new crates), then under 72 s; `web (1)` 85 to 90 s, unchanged. `clippy (dine-web)` went from 18 s to 79 s (run 48784165497, sccache cold): it now also builds and runs dine-web's native tests. The longest job of that run was a test shard at 93 s.

## Security notes

- Randomness: ML-KEM key generation and encapsulation use getrandom 0.4 (the OS on native; in the browser `crypto.getRandomValues`, through getrandom's `wasm_js` crate feature, which `crates/dine-tls/Cargo.toml` turns on; getrandom 0.4 does not read the `getrandom_backend` cfg in `.cargo/config.toml`). X25519 uses ring's `SystemRandom`, which in the browser is getrandom 0.2's `js` backend, turned on by ring's `wasm32_unknown_unknown_js` feature. Without these the build fails (`compile_error!`); a browser without `crypto.getRandomValues` fails the handshake. A failing RNG fails the handshake on both sides (`FailedToGetRandomBytes`); the server side draws the 32 encapsulation bytes itself, as ml-kem's own `encapsulate` would panic instead.
- Constant time: `ml-kem` 0.3.4 uses `ctutils` for comparisons and selection and was hardened against secret-dependent table lookups (0.3.3) and reductions (0.3.4). The fixes in 0.3.5 to 0.3.7 are for Arm Cortex-M3 and plain RV32I, whose multiply instructions are not constant time; dinery builds for x86_64, aarch64 and wasm32.
- Encapsulation keys from the peer go through FIPS 203's modulus check (`EncapsulationKey::new_from_slice`); X25519 refuses small-order points (ring).
- Shared secret: ML-KEM secret then X25519 secret, 64 bytes, as draft-ietf-tls-ecdhe-mlkem specifies for X25519MLKEM768.
- Symmetric ciphers are unchanged: AES-128-GCM, AES-256-GCM, ChaCha20-Poly1305 in TLS; XChaCha20-Poly1305 for sealed state. Grover's algorithm halves their key strength, which leaves at least 64-bit (AES-128) and 128-bit security; that is not a harvest-now risk on the same scale as broken key exchange.

## Independent review (2026-12-11)

A separate reviewer that did not write the code went through the change: construction against the spec, downgrades, fallback and mixed versions, wasm randomness, constant time in ml-kem 0.3.4 and module-lattice 0.2.4. Besides the tests here it checked TLS exporter values against Go 1.27's `crypto/tls` (equal on both ends, both directions), that a TLS 1.2-only server gets X25519 and never the hybrid group, that a P-256-only server gets P-256 after a HelloRetryRequest, that a forged HelloRetryRequest for X25519 is refused, and that one flipped byte in the server's hybrid share fails the handshake rather than falling back. No high or medium findings. Fixed from its low findings:

1. The `key exchange` line was logged at info for every completed handshake, before the access check, so anyone reaching the port could write lines. Now it is logged after the access decision, at info for members only (`post_quantum.rs` checks a refused key leaves no line).
2. The clippy guard caught only `ring::default_provider`; now also `iroh_relay::tls::default_provider` and the default-provider `ClientConfig::builder` and `ServerConfig::builder`.
3. The server side panicked on an RNG failure (ml-kem's `encapsulate` unwraps); it now fails the handshake.
4. The fail-closed relay test could pass with that relay not running; it now first checks the relay answers HTTP.
5. and 6. This note's next step (it would have cut devices off the classical relay) and its wasm randomness wiring were wrong; corrected above.

Left as they are: `crates/dine/tests/main.rs` allows the disallowed methods for the whole test binary, since 25 of its files stand in for third-party servers with ring's provider; no timing measurements of ml-kem were made (its constant-time code was read, not measured); 0-RTT data is post-quantum only when the handshake it resumes was.

## Signatures (not changed)

A quantum computer that can break Ed25519 or ECDSA could forge signatures from then on; it cannot forge signatures in connections or releases from the past. So signatures matter later than key exchange: when a cryptographically relevant quantum computer is near, not now.

What replacing them would take:

- **Machine and device identities (Ed25519, iroh `EndpointId`).** The identity is the iroh public key; it is in every pairing, every fleet list, every relay access check and the iroh TLS handshake (raw public keys, RFC 7250). Replacing it means ML-DSA-65 (FIPS 204) keys in iroh itself, or a hybrid Ed25519 + ML-DSA certificate. ML-DSA-65 public keys are 1952 bytes and signatures 3309 bytes, against 32 and 64: they no longer fit in a short id, a QR code or a DNS record, so the `EndpointId` would become a hash of the key. That is an iroh protocol change; dinery would follow iroh, not lead it.
- **Release signatures (ECDSA P-256, `scripts/release-key.sh`).** These can move earlier and more easily: sign each release with both P-256 and ML-DSA-65 (or SLH-DSA, hash-based, larger but with the most conservative assumptions), and have the updater require both. An updater that checks only P-256 keeps working during the move. A pure-Rust `ml-dsa` exists (RustCrypto); its maturity would need the same review as `ml-kem` here.
- **Web Push VAPID (ECDSA P-256)** and Web Push encryption are fixed by RFC 8291/8292 and the browsers' push services; they change when the standards do.
- **TLS certificates of third parties and of the relay (Let's Encrypt).** These follow the Web PKI, which has not moved to post-quantum certificates yet.
