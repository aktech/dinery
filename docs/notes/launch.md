# Launch checklist

What is ready for open-sourcing dinery, and what only the owner can do, in order.

## Done

- **Docs site.** `site/docs/` builds `docs/` with Hugo 0.170.1 and the Darby theme, both downloaded at a pinned version and checked against a pinned SHA-256 (`scripts/docs-site.sh`). Sections: Get started (what is dinery, quick start, install), Concepts, Guides, Architecture, Reference (CLI, API, config, environment, agents), Help (security, FAQ, troubleshooting). Search, on-page contents, copy buttons, light and dark, no third-party requests. `docs/` stays flat so the code comments that cite `docs/<name>.md` keep working; `site/docs/hugo.toml` places each page in its section.
- **Working notes** moved to `docs/notes/` (not published). `docs/README.md` indexes the site's pages for readers on GitHub.
- **Landing page** (`site/`): one-line value, install command with a copy button, the desktop and iPhone screenshots in light and dark (demo data only), how it works in three steps, links to the docs and GitHub. Checked at 390, 768 and 1440 wide.
- **Pages workflow** (`.github/workflows/pages.yml`): every push to main that touches the site builds the landing page (with the web app demo under `app/`) and the docs under `docs/`, and fails on any broken link, missing anchor or link to a moved file (`scripts/docs-links.py`, tested by `scripts/docs_links_test.py`). It publishes the site for `https://dinery.aktech.app/` (with a `CNAME` file) and deploys nothing until the `PAGES_ENABLED` variable is set (step 6).
- **Quick start check** (`.github/workflows/quickstart.yml`): follows `docs/quickstart.md` on a fresh GitHub-hosted Ubuntu 24.04 runner with release files built from the commit, checks the download and uninstalls exactly as `docs/install.md` says, then checks nothing is left. It passed at a57863b (run 48423613194). Not covered: step 4 of the quick start (credentials), since the repository has no `DINE_E2E_GITHUB_TOKEN` and `DINE_E2E_CLAUDE_TOKEN` secrets; set them to cover it.

## Before you start: preview the site locally

```sh
scripts/docs-site.sh serve
```

Open <http://127.0.0.1:1313/docs/>. For the landing page: `scripts/site-fonts.sh && cd site && python3 -m http.server 8000` (the script downloads the Gambetta headline font, which git does not hold), then <http://127.0.0.1:8000/>.

## What only the owner can do, in order

The order is: squash, make the repository public, then tag 0.2.0, so the release is built on GitHub-hosted runners of a public repository and carries build provenance attestations. The site's domain is verified before any DNS record points at GitHub.

1. **Make the release signing key.** No key exists yet: `crates/dine/release-key.pem` has no public key and without the `DINE_RELEASE_SIGNING_KEY` secret a release has no `dine-update.json`, so installed machines can never self-update. From a checkout, with `gh` signed in as a repository admin:

   ```sh
   scripts/release-key.sh
   ```

   It sets the secret through a pipe (the private key never touches disk) and commits the public key. Do this before the squash so the key is in the published tree.

2. **Squash the history** as decided in [open-source-audit.md](open-source-audit.md): publish the current tree as one commit. One way, on a fresh clone:

   ```sh
   git checkout --orphan public main
   git commit -m "dinery: first public commit"
   git push --force origin public:main
   ```

   Then delete every other branch and tag on the remote, and do not push the local `refs/dine/checkpoints/*` or `worktree-agent-*` refs.

   **The squash resets the build serial.** Self-update installs a build only when its serial (main's commit count) is higher than the running one (`crates/dine/src/daemon/update.rs`). After the squash, main has 1 commit, so machines running a pre-squash build never update by themselves. Reinstall each of your machines with the installer once the first release is out (step 5).

3. **Verify the domain `aktech.app` for your GitHub account**, before any DNS record points at GitHub. This can be done now, while the repository is private. In your profile settings (not the repository's): Settings > Pages > Add a domain: `aktech.app`. GitHub shows a TXT record named `_github-pages-challenge-aktech.aktech.app`; add it at the DNS provider exactly as shown, wait until `dig _github-pages-challenge-aktech.aktech.app TXT +short` prints its value, then click Verify. Verification covers the domain's immediate subdomains, so only repositories you own can publish a Pages site on `dinery.aktech.app`; without it, a DNS record pointing at GitHub while no site claims the name can be taken over by another GitHub account.

4. **Make the repository public.** Settings > General > Danger zone > Change visibility, or:

   ```sh
   gh repo edit aktech/dinery --visibility public --accept-visibility-change-consequences
   ```

   Every workflow now runs on GitHub-hosted runners (`ubuntu-24.04`, and `macos-15` for the Mac jobs), which are free for a public repository. None has run on them in this repository yet, so watch the first runs (start any that did not start by themselves with `gh workflow run <file> --ref main`) and check:

   - `ci` on main: every job gets a runner within a minute. In `rust`, the `free-disk` step's second `df -h /` shows more free space than its first, the resource log in `Test` never shows `/` full, and `Test`, the guest build, the audit and the desktop, installer and script tests all pass inside the 45-minute timeout. `web`, `secrets` and `build` pass; `publish` signs and moves `edge` once `DINE_RELEASE_SIGNING_KEY` is set.
   - Actions > Caches lists the `rust-`, `web-` and `deploy-` keys after that run, and the next run of those jobs restores them (the cache steps print `Cache restored from key`). Check the total there against the repository's cache limit: if older keys are evicted on every run, the jobs build from scratch each time.
   - `pages` passes, and its Assemble step prints `dinery.aktech.app`.
   - `chaos`, `e2e-fresh` and `quickstart`: start each once by hand. In `e2e-fresh`, the "KVM for this user" step lists `/dev/kvm` as `crw-rw-rw-`; in `quickstart`, the "KVM for this user" step lists `/dev/kvm`. Both suites pass (steps that need missing secrets are skipped, not failed).
   - `macos` and `ios` ran on `macos-15` before; nothing about them changed.

   Optional: the `LINUX_RUNNER` repository variable names another runner label for the Linux jobs of `ci`, `chaos`, `pages` and `release` (docs/deploy.md). Leave it unset, and never set it to a self-hosted runner on the public repository: pull requests from forks would run their code there.

5. **Tag 0.2.0**, right after the repository is public, so the README's one-command install (`releases/latest`) works soon after. `Cargo.toml` and `desktop/Cargo.toml` must say `0.2.0` (the workflow checks).

   ```sh
   git tag v0.2.0
   git push origin v0.2.0
   gh run watch "$(gh run list --workflow release.yml -L 1 --json databaseId --jq '.[0].databaseId')"
   ```

   `release.yml` builds Linux x86_64 and Apple-silicon Mac binaries, one `install.sh`, the web app and the Mac `.dmg`, and publishes them with `SHA256SUMS` (and `dine-update.json`, signed with the key from step 1). Check it carries every file:

   ```sh
   gh release view v0.2.0 --json assets --jq '.assets[].name'
   ```

   The repository is public, so both attestation steps run (they are skipped only for a private repository). Check one:

   ```sh
   gh release download v0.2.0 -R aktech/dinery -p 'dine-0.2.0-x86_64-linux.tar.gz'
   gh attestation verify dine-0.2.0-x86_64-linux.tar.gz -R aktech/dinery
   ```

   Then, after step 9 (the install command is served by the website), check the published install from a machine that is not signed in to GitHub: follow `docs/quickstart.md` literally on a fresh Linux machine with KVM, and on a Mac follow the section below.

6. **Turn on GitHub Pages with the custom domain.** The repository must be public (Pages on a free plan needs it). Settings > Pages > Build and deployment > Source: **GitHub Actions**. Under Custom domain enter `dinery.aktech.app` and Save; its DNS check fails until step 7. The setting is what counts: for an Actions deploy GitHub ignores the `CNAME` file `pages.yml` publishes. `pages.yml` also runs when a release is published, to serve its `install.sh` at `/install.sh`; that run's ref is the release tag, so in Settings > Environments > `github-pages` > Deployment branches and tags, add the tag rule `v*` beside `main`. Then:

   ```sh
   gh variable set PAGES_ENABLED --body true
   gh workflow run pages.yml --ref main
   ```

7. **Add the DNS record:** `CNAME` `dinery` -> `aktech.github.io`, proxy off (DNS only), so GitHub can see the name and issue its certificate. It overrides the existing wildcard `*` record for `dinery.aktech.app` only; every other name still follows the wildcard. Check:

   ```sh
   dig dinery.aktech.app +noall +answer
   ```

   It prints `dinery.aktech.app. ... CNAME aktech.github.io.` followed by GitHub's addresses.

8. **Wait for the certificate, then enforce HTTPS.** Settings > Pages shows the DNS check as successful, then the certificate as issued (this can take a while). Then tick Enforce HTTPS.

9. **Check the site.** <https://dinery.aktech.app/> shows the landing page and <https://dinery.aktech.app/docs/> the docs, both over HTTPS with no certificate warning, and `http://dinery.aktech.app/` redirects to HTTPS:

   ```sh
   curl -sSI https://dinery.aktech.app/ | head -1
   curl -sSI https://dinery.aktech.app/docs/ | head -1
   curl -sSI http://dinery.aktech.app/ | grep -i '^location'
   curl -fsSL https://dinery.aktech.app/install.sh | grep '^VERSION='   # the newest release
   ```

10. **Repository settings.** Description, website `https://dinery.aktech.app/`, and topics.

## Verify the Mac path

Nothing of dinery has run on a real Mac yet: the build is made and started on GitHub's macOS runners only. On an Apple-silicon Mac (macOS 14 or newer), in order:

1. Check the machine: `uname -m; sw_vers -productVersion` prints `arm64` and 14 or higher.
2. Get the build and check it.
   - After 0.2.0 is tagged:

     ```sh
     v=0.2.0
     mkdir -p ~/dine-mac && cd ~/dine-mac
     curl -fsSLO https://github.com/aktech/dinery/releases/download/v$v/install.sh
     curl -fsSLO https://github.com/aktech/dinery/releases/download/v$v/SHA256SUMS
     shasum -a 256 -c --ignore-missing SHA256SUMS
     ```

     You should see `install.sh: OK`. (`--ignore-missing` was checked with `shasum` on Linux, not on macOS; if it is refused, compare `shasum -a 256 install.sh` with its line in `SHA256SUMS` by eye.)
   - Before 0.2.0, the newest passing `macos` workflow's build:

     ```sh
     run=$(gh run list -R aktech/dinery -w macos -b main -s success -L 1 --json databaseId -q '.[0].databaseId')
     gh run download "$run" -R aktech/dinery -n dine-aarch64-macos -D ~/dine-mac
     cd ~/dine-mac && shasum -a 256 -c SHA256SUMS
     ```

3. Install: `sh install.sh` (before 0.2.0: `DINE_FROM=~/dine-mac sh ~/dine-mac/install.sh`). You should see microsandbox and dinery installed, `dined is running.`, the base image build ending in `ready`, then the next steps. No password prompt.
4. `export PATH="$HOME/.local/bin:$PATH"; dine doctor` prints `ok` for dined, memory and disk.
5. `launchctl print gui/$(id -u)/io.github.aktech.dine.dined | grep 'state ='` prints `state = running`; `grep 'sandbox backend' ~/Library/Logs/dine/dined.log` prints `sandbox backend: Msb`.
6. The sandbox checks (needs `python3`: `xcode-select --install`):

   ```sh
   git clone https://github.com/aktech/dinery && cd dinery
   tar -xzf ~/dine-mac/dine-*-aarch64-macos.tar.gz -C ~/dine-mac
   DINE_MACOS_DIR=~/dine-mac sh scripts/macos-verify.sh
   ```

   It restarts dined through launchd, starts arm64 sandboxes, checks they reach the internet but not the Mac's LAN address, and checks the credential placeholder. It ends with `All slices checked so far pass`. After 0.2.0, download `dine-0.2.0-aarch64-macos.tar.gz` from the release first.
7. The first agent, as in `docs/quickstart.md`: `dine app`, open <http://127.0.0.1:7433/>, `dine device approve <code>` with the code it shows, `dine cred add github`, `dine cred add claude`, then `dine new https://github.com/octocat/Hello-World --agent claude --cred github --cred claude "explain this repo"`. You land in the agent's terminal; `Ctrl-]` detaches and `dine ls` lists it.
8. A preview: `dine agent <id> --agent "python3 -m http.server 8000 --bind 0.0.0.0" --no-attach`, then `dine open <id>` opens a page with a directory listing.
9. The phone: `dine lan-app on` prints `http://<lan-ip>:7433/`; a phone on the same Wi-Fi loads the app. Then `dine lan-app off`.
10. The Mac app: the `.dmg` from the release (before 0.2.0: `gh run download "$run" -R aktech/dinery -n dine-macos-app -D ~/dine-app`, then `shasum -a 256 -c dine-*.dmg.sha256`). Drag dine to Applications, Control-click it, choose Open twice. It should find dined by itself and show a code; `dine device approve <code>`, then Always Allow for the Keychain, and the agent list appears. The machine should show under the Mac's own name (fixed in this round; it used to be `machine`).
11. Upgrade: run step 3 again. dined restarts and `dine ls` still lists the agent.
12. Uninstall as `docs/install.md` says (Mac lines included), then check: `launchctl print gui/$(id -u)/io.github.aktech.dine.dined` says it cannot find the service, `pgrep -fl 'msb|dine'` prints nothing, and `ls -d ~/.local/share/dine ~/.config/dine ~/Library/Logs/dine ~/.microsandbox` finds none of them.

## Known gaps at launch

- The Linux desktop app is not built by `release.yml`; Linux users use the browser or build it with `scripts/build-desktop.sh`.
- The iPhone app is not distributed: it needs Xcode and is re-signed every 7 days on a free Apple ID. There is no Android app.
- On a Mac self-update is refused: rerun the installer to upgrade.
- gVisor sandboxes (Linux without KVM) cannot hold credentials, mount folders or take per-host network rules.
- **Decide: which glibc the Linux release supports.** `release.yml` builds on GitHub's `ubuntu-24.04` runner, so `dine` asks for glibc 2.39 (Ubuntu 24.04 and newer). On Debian 12 (glibc 2.36) a CI build still ran `dine app` but printed `weak version GLIBC_2.39 not found`; whether all of dined works there is not verified, and Ubuntu 22.04 (2.35) was not tried. Either build the release's `release` job on `ubuntu-22.04` or state glibc 2.39 in the install requirements.
- The product's own UI and messages still say "dine" where they mean the product: the sign-in screen ("Sign in to dine"), the tab title, the PWA name, the Mac app's name in Finder and its menus ("About dine", "Quit dine"), and many status and error texts in the web app and the server. The docs, README and landing page say dinery. Renaming the UI is a product change for the owner to decide.
- `docs/work-handoff.md` (`dine handoff`, `dine pull`) reads as an internal note and is not on the site yet.
