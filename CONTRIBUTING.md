# Contributing

Thanks for helping. This page gets a fresh Linux machine from clone to passing checks, and says how changes land.

## Set up

You need Linux x86_64. Building and testing need no KVM and no account anywhere; only running real sandboxes does.

1. System packages (Debian or Ubuntu names; these are what CI installs):

   ```sh
   sudo apt-get install build-essential pkg-config curl clang
   ```

2. Rust through [rustup](https://rustup.rs). `rust-toolchain.toml` pins the toolchain (1.100.0) and its targets (`x86_64-unknown-linux-musl` for the guest binary, `wasm32-unknown-unknown` for the web client); rustup installs them on the first `cargo` command.
3. Node 24 for the web app.
4. For the web app's wasm client: `wasm-bindgen-cli` at exactly 0.2.130 (`cargo install --locked wasm-bindgen-cli --version 0.2.130`).

### Small machines

A cold build peaks near 5 GB of memory with 4 or more jobs. On a machine (or sandbox) with 4 GB, limit parallel jobs:

```sh
export CARGO_BUILD_JOBS=2      # the default uses every CPU and can run out of memory
cargo test -p dine --test it policy::   # one integration test file (each is a module of tests/main.rs)
cargo test -p dine --lib policy    # unit tests whose name matches "policy"
```

Every integration test is in one test binary, `it`; a new file in `crates/dine/tests` needs a `mod` line in `tests/main.rs` (a test says so). A plain `cargo build`/`test`/`clippy` leaves out the wasm client (`-p dine-web`), so its dependencies' features never force a rebuild of the rest.

## Build

```sh
cargo build                                                        # dine (CLI and daemon)
cargo build --release --target x86_64-unknown-linux-musl -p dine-guest

# web app: the wasm client, then the bundle into web/dist
cargo build --release -p dine-web --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir web/pkg target/wasm32-unknown-unknown/release/dine_web.wasm
(cd web && npm ci --ignore-scripts && npm run build)
```

`scripts/package.sh` builds a full release into `dist/`, and `DINE_FROM=dist sh dist/install.sh` installs it on this machine. (`scripts/build-web.sh`, which `package.sh` calls, builds the wasm client inside a microsandbox VM, so it needs KVM and `msb`. Without them, use the commands above.)

The desktop app is its own Cargo workspace in `desktop/`; see [docs/desktop.md](docs/desktop.md).

## Test

What CI runs, all of which works on your machine:

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --locked --release --target x86_64-unknown-linux-musl -p dine-guest
(cd web && npm ci --ignore-scripts && npm test && npm run build)
(cd desktop && cargo test --no-default-features --lib --locked)
scripts/deploy.test.sh
```

Some tests drive real programs:

- SSH agent tests log in to a real OpenSSH server: install `openssh-server`, or point `DINE_TEST_SSHD` at an `sshd` binary.
- Database proxy tests run a real PostgreSQL: install `postgresql`, or point `DINE_TEST_PG_BIN` at the directory holding `initdb`, `postgres` and `psql`.
- Scripts a person's computer runs (the handoff lines, packs, `install.sh`) must parse in macOS `sh`, which is bash 3.2.57: `scripts/macos-sh.sh ~/.cache/macos-sh` fetches a pinned prebuilt, and `DINE_TEST_SHELLS="$HOME/.cache/macos-sh/bin/sh:$(command -v dash)"` makes the tests parse each script in those shells. Bash 3.2 cannot parse a `case` pattern inside `$(...)` without its leading `(`: write `case $x in (a) ...`.
- Kubernetes proxy tests make certificates with `openssl`. With `DINE_TEST_KUBECTL` set to a kubectl binary, `kube_sandbox` also drives a real kubectl.

End-to-end suites that boot real sandboxes are `scripts/e2e*.sh`. They need KVM and microsandbox, which the per-push CI does not have, so run them on your own machine when you change sandbox behaviour. The fresh-machine suite (`scripts/e2e-fresh/run.sh`, [docs/notes/e2e-features.md](docs/notes/e2e-features.md)) installs a build with the real installer and runs every feature; the `e2e-fresh` workflow runs it weekly and on demand on a GitHub-hosted runner, which has KVM.

The web app runs with no machine at all in demo mode: build it, serve `web/dist` (or run `dine app`), and open it with `?demo=agents` (also `empty`, `states`, `offline`, `broken`, `signin`, `loading`).

## How changes land

1. Fork, branch from `main`, keep each change focused.
2. Add a test for any behaviour you change. Write it first and watch it fail. A change with no behaviour (docs, a comment) needs no test.
3. Pin every new dependency to an exact version and run `scripts/vet-dep.py` on it. Prefer no new dependency.
4. Make sure the checks above pass, then open a pull request using the template.

### Commit messages

Conventional style, describing what the code now does:

```
fix(web): reconnecting terminals keep their scrollback
feat(relay): dine relay check names the firewall rule that is missing
docs: install guide covers uninstalling
```

Plain sentences, no ticket numbers from other systems.

### Sign-off and licence

No DCO sign-off and no CLA. dinery is licensed under [Apache-2.0](LICENSE); by submitting a contribution you agree it is licensed under the same terms (section 5 of the licence).

### CI on pull requests

CI (`.github/workflows/ci.yml`) runs format, lint, tests, the guest build, `cargo audit` and the web tests. A change touching only docs skips them. Jobs run on runners provisioned for this repository, so a pull request from a fork may wait for a maintainer to approve its run, and in your fork itself the jobs have no runner to start on. Run the checks above locally before you open the pull request. Nothing from a fork is published: building and signing the `edge` release only happens on pushes to `main` ([docs/deploy.md](docs/deploy.md)).

## Security issues

Do not open a public issue; see [SECURITY.md](SECURITY.md).

By taking part you agree to the [Code of Conduct](CODE_OF_CONDUCT.md).
