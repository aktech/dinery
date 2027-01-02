# Changelog

All notable changes to dine are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/). Every passing commit on `main` is also published as an `edge` build ([docs/deploy.md](docs/deploy.md)); this file lists tagged releases and what is on `main` since the last one.

## [Unreleased]

### Security

- An HTML artifact with a `style` attribute nested past the CSS parser's limit no longer panics the sanitizer: its style is dropped (ammonia 4.2.9, RUSTSEC-2026-0756).

## [0.3.0] - 2026-12-24

### Added

- Credentials granted with approval: `dine cred grant WS NAME --ask` gives a sandbox nothing of the credential, not even a placeholder, and does not restart it. Its agents ask before each use, and the owner approves or declines each request with `dine approvals` (`show`, `approve`, `decline`) or on the new **Approvals** page, which the bell links to. What is approved is done once, from the machine holding the credential, exactly as shown; a request declined or left for 30 minutes is never done. Sandboxes on workers ask too, through the control plane ([docs/approvals.md](docs/approvals.md)).
- `dine mail send` (to, cc, subject, a plain-text body) in a sandbox asks the owner to send an email through a Google connection with the `gmail.send` scope granted with approval. No Bcc, HTML, attachment or other header is sent, and text that shows other than it reads (bidi overrides, zero-width characters) is refused.
- `dine slack post --channel ID|#NAME "text"` in a sandbox asks the owner to post to Slack, through the new Slack connector (`dine connect slack`, a bot or user token). Granted the ordinary way, a sandbox gets a placeholder for Slack's read calls. The post goes as plain text: mentions such as `<!channel>` and disguised links show as typed instead of pinging anyone.
- `dine sms --to NUMBER "text"` in a sandbox asks the owner to send a text through the new Twilio connector (`dine connect twilio`). A Twilio connection can only be granted with approval, so no sandbox ever holds it; at most 25 texts are sent per machine per day.
- Agents and the groups on the Agents page can be renamed: `dine rename AGENT "NAME"` (`--group` for the group), **Rename** in an agent's More menu and its row, and a pencil beside each group's name. Before, an agent was named by the first line of its first message for its whole life, and a group by its repository or its folder ("work" by default). The agent's name stands in place of its first message in `dine ls`, the app, notifications, approvals, calls, documents and transcripts; a blank name brings the first message back, and renaming never starts a stopped or paused sandbox.
- Codex on a ChatGPT plan: `dine connect chatgpt` (or **ChatGPT (Codex)** in the app's Connectors) signs in through OpenAI's official "Sign in with ChatGPT" token sharing for open-source apps (a preview), with a client registered to your own account. dined keeps the tokens and renews them; a sandbox holds only a placeholder, which becomes the token only on its way to `api.openai.com`. Not yet tested against a real ChatGPT account.
- The orchestrator: one agent per owner that runs their other agents from a chat, at `/chat`, which the app now opens on. It can list, read, pause, stop and start its owner's sandboxes and tell them what to do; anything that grants a credential, removes a sandbox or starts one with credentials comes to the owner as a card to approve ([docs/orchestrator.md](docs/orchestrator.md)). It signs in with exactly the account the owner picks, or none.
- Transcripts: every agent's conversation (Claude Code, Codex, Pi) is kept on the control plane, scrubbed of secrets, after its sandbox is deleted. `dine transcript ls|show|export|rm` and the **Transcripts** page find, read and download them; `dine rm` refuses to delete a sandbox whose last capture failed unless `--force` ([docs/transcripts.md](docs/transcripts.md)).
- Any model from any provider: `dine models` lists the fleet's catalogue, `dine new --model provider/model` starts the agent that runs it with the provider's credential, and `dine model set AGENT MODEL` moves a running agent to another model on its own conversation. The app's New agent, workflows, and the agent and chat headers have a model picker. A model whose credential is missing, or whose server this machine cannot reach, is shown unavailable with the reason and refused before anything starts. New `fireworks` credential preset.
- Your own model providers: `dine provider add ID --base-url URL [--fetch]` and **Settings > Providers** add an OpenAI-compatible or Anthropic-compatible server to the catalogue, kept in the fleet's Pi models.json with every field a hand-made entry had. A provider gets a stored key only when its base URL is one of that key's hosts.
- `dine cred update NAME` (and a new value field in a credential's edit form in the app) replaces a token's value in place: name, hosts, tags and every grant stay, and running sandboxes send the new value from their next connection on, with no restart. A connected account gets **Sign in again** instead.
- `dine start` on a running sandbox, and **Start agent** in the app, start its stopped agents again in their own conversations. Before, an agent stopped with `dine kill` could not be brought back while its sandbox ran.
- Each grant records who made it, as whom and when, and notices about a grant name who made it.
- Message emails show the agent's Markdown as formatted text (paragraphs, lists, tables, code) instead of one monospace block, on a new centred card with one **Open in dine** button that Gmail, Apple Mail and Outlook all draw, and dark-mode colours. Links other than http and https show as text and images never load.
- `dine state retag [--yes]` on the control plane lists, and with `--yes` repairs, stored rows an older dine build left unreadable.
- `dine cloud` takes `--on MACHINE`, as its help said it did.
- `dine artifact publish report.pdf`: an agent hands over a PDF. Its page in the app says it is a PDF and offers **Download**; the PDF itself, which can carry scripts, is never shown inside the app.
- `dine machine set --setup-script FILE` adds your own tools to every new sandbox: dine runs the script as root in a copy of the base image, in a microVM with no credential or folder of yours, and new sandboxes start from the result once it builds ([docs/setup-script.md](docs/setup-script.md)). It builds again when the script changes or an update changes the base; when a build fails, its output is shown and new sandboxes keep the last image that worked. Only the owner at the machine sets it; bare sandboxes stay on the plain base; `none` removes it. microVM machines only.
- Profile > Devices shows when each device was last used, on which machine and how ("Last used 3 min ago on studio, through the relay"; the exact time on hover or a long press), "Never used" and "This device", most recently used first, with an icon for each kind (phone, browser, CLI, LAN gateway). Only owners see when devices were used. `dined` keeps it in memory and saves it once a minute, in a file of its own beside the control plane's database (`devices` in docs/api.md).
- Experimental, behind `DINE_GVISOR_CREDS=1`: gVisor sandboxes (Linux machines without KVM) can be granted header credentials (GitHub, the agents' keys, `dine cred add ... --host`). Each sandbox's only way out is microsandbox's own proxy, run by dine in a new program beside it, `dine-net`, so the sandbox holds only placeholders, as on a microVM.
- Experimental, behind `DINE_SPRITES=1` on the control plane with a stored `fly` token: `dine new --on fly` starts an agent on a Fly.io Sprite, with no credentials or host folders, asleep while nothing needs it. dined refuses a Sprite that Fly.io lets reach any service or connector.

### Security

- Release builds can only be signed by `main`'s own workflow code. The release signing key moved from a repository secret into a `release` GitHub environment that only `main` deploys to; a `release-guard` job fails the run unless the key is there, the environment allows exactly `main`, and an active `release tags` ruleset keeps `v*` tags from being moved or deleted. A tag not on `main` is refused, release builds use no cache, the website serves `install.sh` only with a signed `SHA256SUMS`, and builds trust the new key for self-update.
- GitHub tokens given to sandboxes can no longer change workflow files and can be held to chosen repositories. Before, each token had every permission the GitHub App holds on every repository it is installed on, so an agent could push a workflow that ran with the repository's Actions secrets. `dine connect github limit NAME [--repo OWNER/NAME]... [--workflows] [--as NAME]` sets what a connection's tokens reach.
- Each new agent's GitHub token reaches only the repositories it starts on, enforced by GitHub. Before, every agent given the fleet's GitHub App connection reached every repository the connection does. `--github` (`full`, `read` or chosen permissions), `--github-repo` and `--github-all-repos` on `dine new`, `dine schedule add` and `dine handoff`, and **GitHub access** in New agent and the schedule form, give an agent less or more; `dine connect github limit` takes `--access`. Existing schedules are limited to their own repositories too. Limits: a repository added later with `dine project add` is not in the sandbox's token (a private one does not clone, and the agent cannot push to it); an agent that starts on no repository, custom agents (workflows) that name credentials, and `dine cred grant` still get the whole connection. Update workers along with the control plane: an older worker gets no GitHub App connection for a new agent ([docs/connectors.md](docs/connectors.md#github)).
- LAN-open refuses every connection without the sign-in proxy's secret from the first one. Before, it took connections without it for 3 days after setup (for ever with `DINE_LAN_TRUST_NETWORK=1`), and while nobody was listed the first email a request named became the fleet's owner. List the first owner at the control plane with `dine user add EMAIL --role owner`.
- dine's TCP listeners (LAN-open, previews, the home-network app) close connections from internet addresses before reading a byte, and refuse to start on a public address. They also hold up against floods and idle connections, and `dine app` answers only a Host that is an address, `localhost` or listed in `DINE_APP_HOSTS`.
- A fleet's own relay admits only current members, plus a key the owner admits for some minutes with `dine relay admit KEY`, and drops a revoked key within seconds. The relay's host answers the internet on TCP 443 and UDP 7842 only, its access check port is held by systemd, and the AWS connect callback is off unless `dine relay enable --aws-callback`. Run `dine relay enable` again on a relay set up before.
- Only the control plane's signature adds a device, revokes a key or moves the control plane (by a numbered handover), and a request a worker passes on needs its asker's own signature. Before, any fleet machine's signature counted, so one compromised worker could let in a key of its own or take the control plane and its database.
- Wrong codes on the join channel no longer throw away the owner's open invites. Before, anyone who knew a machine id could keep new machines out with 5 wrong codes.
- `--allow` refuses cloud metadata, loopback, link-local and shared address space, and whole private networks (at most a /24 on TCP 443). Every sandbox is denied the host's own addresses and the cloud host services before any allow, and a stored policy from before is filtered.
- With the network audit on, a sandbox's connection must go to an address its own DNS lookup gave for the name it sends. Before, any address passed with an allowed name in its SNI or Host.
- Host folders that are or hold dine's state, its key, or credential and system folders (`~/.ssh`, `~/.config`, `~/.aws`, `~/.kube`, `/etc` and others, in any letter case on a Mac) can no longer be mounted. Writable mounts need dined started with `DINE_WRITABLE_MOUNTS=1`, since an agent can leave a `.git` there whose config runs commands as you; a sandbox with a writable mount stops booting until it is mounted read-only or the variable is set.
- A gVisor sandbox's disk is an image of its size (20 GiB, or `DINE_GVISOR_DISK_MIB`), so one agent can no longer fill the host's disk.
- A sandbox can no longer hang checkpoints (and with them idle and memory pausing for every sandbox), run its git hooks or filters on the host, or grow its checkpoint store past 8 GiB. Forged exit reports from an agent are rate limited.
- Chrome cookie databases handed back by a sandbox are read only as Chrome's own tables, within fixed limits, so a crafted one can no longer hang a stop or exhaust dined's memory.
- An agent's status comes only from its hooks. Before, any text it showed (`cat README.md`, a web page) could carry the status sequence and send a false "needs input", or hide a real one.
- `dine pull` refuses, unless `--trust-config`, every changed path starting with `.` at any depth and every agent or tool config name, also in the work's commits. Before, many such files (`.codex/`, `.gemini/`, `.aider.conf.yml`, `opencode.json` and others) came back without asking.
- The API guard passes Azure, Microsoft Graph and Cloudflare writes only from an allow list, refuses public access, sharing and new Worker code by default, and masks key-shaped values in answers. The AWS proxy refuses code-running, IAM, sharing and policy calls unless the account's action list names them exactly, and names every call as AWS reads it.
- The Kubernetes proxy holds workloads to the restricted Pod Security Standard and fills in its safe settings, writes only to built-in workloads (no webhooks, custom resources or RBAC), and refuses port-forwards to pods on the node's network.
- The Postgres read-only guard refuses quoted function names that hid forbidden calls, functions that run a query from text, and functions that write or act on the server from a SELECT.
- The orchestrator never reaches untrusted sandboxes (bare ones, workflows reading untrusted input, their children), needs the owner's yes to type into a sandbox holding credentials, a Chrome profile or a host folder, and gives children no more than their parent holds. A viewer's sandboxes, orchestrator and saved schedules start, stop and change nothing.
- Memory learning takes only the project memory of a sandbox's own projects, never `~/.claude/CLAUDE.md`, and never from untrusted sandboxes or the orchestrator.
- Home-network previews check every request, strip dine's cookies before the sandbox, and refuse another preview's page. `dine open`'s local port opens only for the browser it gives a one-time link, passed through a private page rather than a command line.
- In the app, an agent can write the clipboard at once only after your own mouse or pen selection, not after a key press or a swipe. The service worker keeps only the app's shell and forgets it on sign-out, and document images are not cached. Images from another server in agents' Markdown, documents, diagrams and transcripts load only on a click.
- Stored credentials, settings and Chrome profiles are bound to the database key, so a writer of the data directory without the key (a restored backup, a synced folder) can no longer change where a secret goes. The Web Push key and the CLI's device key are sealed, a file in the clear is refused, and extra release keys are read only from `~/.config/dine/update-keys.pem`.
- In update coordination a machine speaks only for itself, so a forged record can no longer hold the fleet's updates for good. A device may turn updates on, resume them and check now, but not pause them, turn them off or change their timing, and the owner is told when anyone else changes update settings.
- Agent CLIs installed in sandboxes get their dependencies as the registry stood when the pin was reviewed (`npm --before`, `uv --exclude-newer`), so a malicious dependency release published later never reaches new sandboxes.
- `scripts/web-pull.sh` passes the GitHub token to curl in a private file instead of its command line.

### Fixed

- A message sent to an agent could be marked delivered and read without ever reaching it: after a restart any redraw of the agent's screen counted as taking it, and a dialog Claude Code showed on resume swallowed the paste. A message now counts as read only when the agent's own prompt hook reports the same text was submitted (Claude Code, Codex, Gemini CLI, Qwen Code, Kimi Code, Cursor, Copilot, Antigravity, opencode and Pi, and the prompt log for aider and Amp). One not taken is typed in again, up to 5 times, only into an empty input box, and Enter goes only once the box holds exactly that text. Sessions of such agents launch hooks-only, so output alone never reads as a turn.
- Folders mounted without `--ro` can be written by agents, and files only their owner may read can be read through `--ro`. Before, the sandbox saw a mounted folder as root's, so every write failed with "Permission denied". A writable folder an agent turns into a git repository is mounted read-only from the next boot instead of stopping the sandbox from booting, and a writable mount can no longer overlap another mount.
- A schedule whose time passed while dined was off sometimes failed when it ran at start-up with "Text file busy": its sandbox was created twice. A sandbox is now created once, and a boot never writes over the dine-guest a running sandbox executes.
- Every Claude Code agent launched after a sandbox's first (started again, added with `dine agent`, after an update) answered "Not logged in" on fleet machines. Each launch now carries the sandbox's credential variables.
- An update or restart of dined no longer disturbs running agents. Before, a new dine-guest relaunched every idle agent's program three minutes later, idle sandboxes were rebooted when the new build made other secret rules, a restarted worker took the owner's own credential from sandboxes a device started, and a Chrome profile the control plane did not hand over was dropped for good. dined never takes a grant back on its own: only a revoke or removing the sandbox ends one.
- Self-update put back builds that had disturbed nothing, because the deploy gate saw an ended program's pid, or could not sign with a device key kept in the clear. A device key in the clear now fails only requests it would sign, and `dine doctor` says to rotate it.
- A dine build never runs on data a newer build wrote in a layout it does not read: it refuses to start and changes nothing, and `install.sh`, the deploy receiver and self-update refuse to install it. Installing a build older than the one installed needs `DINE_ALLOW_DOWNGRADE=1`, and self-update never installs an older build or replaces one with no serial.
- Idle sandboxes whose agents left only background work running (a `gh run watch` loop, a server) are paused once the whole sandbox has been quiet for 15 minutes, and each agent is told what was ended. Before, they kept their memory for hours, and every dined restart started the idle time over. `dine pause`, the app's pause button and memory refusals now judge idle by the same rule.
- On macOS, sandboxes are measured from msb's reading. Before, `dine ls` said they used 0 MB and admission counted each at its full size.
- `dine pull` works for sandboxes handed off from a Mac and pulled into a new folder, and `--no-session` works with `--save`. `--save` writes the file whole or not at all, and handoff packs made on a Mac carry no Mac metadata.
- A sandbox its owner stopped no longer starts again by itself: a health check or a command dined started could boot the VM, and the watchdog took a stopping VM for one that went down.
- A slow `runsc` no longer makes dined restart a running gVisor sandbox, ending its agents.
- `dine handoff --cred` and `dine new --cred` from a CLI signed in as a device on a worker found no credential the device may use.
- A credential can no longer be deleted while a sandbox on any machine holds it, and revoking a worker sandbox's last credential reaches the control plane.
- A control plane handing its role on waits until the new one has heard, and a first handover an older dine dropped no longer leaves devices without the owner's rights.
- A change dined shows (a sandbox paused, stopped) is saved first, so a crash right after no longer brings the sandbox back running.
- dined and the CLI opening the state database at the same moment no longer fail with "database is locked" or a key check error.
- Scheduled runs on workers: a run for a person the worker had not yet heard of no longer fails, a start the control plane sends again no longer boots a second sandbox, and a schedule, custom agent or person added while the control plane took over a joining machine's state is no longer lost until the next restart.
- A credential plug-in killed while busy is started again, and a plug-in no longer fails to start with "File descriptor in bad state".
- A machine whose update channel is behind the fleet says so in `dine update --status`, and CI fails instead of silently skipping the edge build when the signing key is not set up.
- A request cut off because dined restarted, or because its device was revoked, says so instead of a bare "Broken pipe" or transport error.
- An agent's terminal in the app is as you left it when you come back to its browser tab: at the same line, with only what is new sent. Before, each return cleared it and sent the whole conversation again (up to 2 MiB), which ran past from its start. An agent that already runs gets this once its sandbox restarts, as after a pause.
- A terminal whose link was slower than the agent's output for a while stood still for good, though typing still reached the agent, until its tab was left and opened again. Now it catches up by itself.
- A link in a published HTML document whose address the sanitiser removes (`data:`, `javascript:`, a file beside the page) shows as plain text, and `dine artifact publish` lists each such address on stderr so the agent can fix it. Before, it kept the link's look, did nothing when clicked, and nothing said so.
- A document's images show one by one as they arrive, each in a placeholder until then. Before, over a slow connection (any connection through a relay) every image showed as broken until the last had arrived, and all stayed broken if one failed. Now one that fails is tried again, then says it did not load with a Retry, and the others show. **Download .html** waits for the images and keeps them all, or names the missing ones and saves nothing; before, it saved a file whose images were missing for good.
- The link `dine artifact publish` prints opens the document from another device. Before, it was always `http://127.0.0.1:7433/artifacts/<id>` unless `DINE_APP_URL` was set, and a click on it in the agent's terminal opened a preview of port 7433 in the sandbox, where nothing listens. Now it names the address `dine lan-app on` serves the app at when no `DINE_APP_URL` is set (the call approval link and email links too), and a click on a document's link in a terminal opens its page in the app, on whichever device shows it.
- `dine unmount` left the sandbox failed with its agent stopped ("restore requires destination bindings for: mount /mnt/share"). A snapshot of a sandbox's disk records each mounted folder and msb refused to boot it without them; dine now tells msb that a folder missing from the sandbox's settings was taken out on purpose. The sandbox restarts without the folder and its agents resume, also for the last folder, a read-only one, one removed mid-turn, and one removed while the sandbox was stopped.
- A machine that joins a fleet with `dine join` restarts as a worker at once. Before, a machine used on its own first kept serving its own credentials (`dine cred ls`, grants, new agents) until its next restart, and its old credentials never reached the control plane.

## [0.2.1] - 2026-12-16

### Added

- `dine update --enable --on <machine>` (and `--disable`) from any device of the fleet and the app. The credential, repository and API builds are read with stay settable only at the machine.
- `dine new --cred` and `dine cred grant` from the CLI or a device can give a sandbox the owner's own sign-ins (such as a Google connection made in the app) when exactly one person has the owner role.

### Security

- The key exchange is post-quantum (X25519MLKEM768 offered first) on dined's TLS and on the iroh link between devices and machines, in the browser too; the relay fails closed.
- Only the fleet's devices act for the owner person: schedules and agents started by agents run as the machine and no longer reach the owner's own credentials.

### Fixed

- `dine send --now` to a paused sandbox woke it and typed the message into the agent's program while it was still starting: the text could land in the input box without being submitted, yet the message showed as read. A message is now typed only once the agent waits for input or is mid-turn (never into a program still starting, after a pause, a restart or a move onto a new dine-guest), and counts as read only once a turn starts or ends after it was typed, not on any change of status.
- After dined restarted (an update, a crash), sandboxes whose VMs had gone down were refused for memory and left failed, although the machine had room: each counted every other down sandbox at its full size before any of them booted. A sandbox whose VM is down now holds no memory until admission takes its boot, and one that must come back but finds no room waits, shown restarting, and starts as soon as memory frees.
- A sandbox could show as failed while `dine logs` said it had not failed. Two ways of failing kept no failure log: a VM that went down too often in 30 minutes, and a sandbox the dined that came back after a restart or update could not start (such as no memory to back it). Both now keep the log with the reason, as every other failure does.
- A sandbox holding a GitHub credential failed to start again (after a pause, a restart or a grant) once something in it had run `gh auth setup-git`, with "Use a regexp, --add or --replace-all to change credential.https://github.com.helper". dine now replaces every helper for github.com with its own at each start, and git refusing to set it no longer fails the start.
- Self-update no longer put the previous build back after a restart because an agent dined could not see yet had "lost" its program.
- Without a GitHub token (60 calls an hour), one update check no longer held every later GitHub call for the hour.
- Checkpoints save work where git refuses unnamed bare repositories, and a sandbox file that is not a git bundle is rejected.
- Sandboxes get the git identity git itself uses.
- The Gmail connector says that `gmail.modify` can send email.

## [0.2.0] - 2026-12-11

### Getting ready to open source

- Docs a newcomer needs: an install guide ([docs/install.md](docs/install.md)), self-hosting a single machine or a fleet ([docs/self-hosting.md](docs/self-hosting.md)), the security model for operators ([docs/security.md](docs/security.md)), a contributing guide that works on a fresh machine, and this changelog.
- Security reports go through GitHub's private vulnerability reporting.

### Added since 0.1.3

- **Fleet control plane:** one machine holds the fleet's credentials, profile, schedules and workflows in a SQLite database with every secret sealed under a key kept outside the data directory; workers fetch only what their sandboxes are granted ([docs/control-plane.md](docs/control-plane.md)).
- **Self-update:** CI can sign every passing commit on `main` and publish it as `edge`, and machines verify the signature, install one machine at a time, check that no agent was disturbed, and roll back otherwise ([docs/deploy.md](docs/deploy.md)). It needs the project's release signing key, which has not been made yet.
- **Moving work with nothing installed:** Resume on my computer shows one line, `curl -fsSL https://<app>/handoff/<code> | sh`, that streams the pack over HTTPS; `curl -fsSL https://<app>/handoff | sh` sends a clone's work and conversation to a new sandbox after you approve its code in the app (OAuth 2.0 device grant). Packs leave out the history the other side has: 151 MB to under 1 KB for a large repository ([docs/work-handoff.md](docs/work-handoff.md)).
- **Fixed:** the pack the resume line runs failed on macOS with a syntax error near `;;`: macOS `sh` (bash 3.2) cannot parse a `case` pattern without its leading `(` inside `$(...)`. CI now parses every script a person's computer runs in bash 3.2.57 and dash.
- **Fixed:** the handoff line from a clone of a private repository with an SSH remote started a sandbox that could not fetch the history, and printed success anyway. The line now asks the remote over HTTPS, with no sign-in, which branches it shows anyone; the pack leaves out only those, and sends the whole history when it shows none. It prints the sandbox's steps until the agent runs, and exits non-zero with the reason when the sandbox fails.
- **Fixed:** an agent started from the handoff line with "default credentials" off had no model sign-in ("Not logged in"). It now always gets the sign-in `dine new` would give it, through the proxy; the switch, now worded as service credentials (GitHub, clouds and others), governs the rest.
- **Fixed:** an agent's terminal in the app could show a broken screen (a status line drawn over the input box, words split at the edges) while the agent's own screen was fine. Every viewer of an agent shares one terminal size: a phone opening the agent resized it, and the desktop kept drawing at its own width; a reattach replayed output written at old widths at the new one. The session now tells every viewer each size in line with its output and replays history at the sizes it was written at; the viewer that types, taps, focuses or attaches last sets the size, as in tmux.
- **Self-hosted relay** with `dine relay enable`, admitting only fleet members ([docs/relay.md](docs/relay.md)).
- **gVisor backend** for Linux machines without KVM.
- **Credentials without secrets in the sandbox** for more services: connectors for GitHub, Google and Cloudflare; AWS, Google Cloud and Azure; Kubernetes clusters; PostgreSQL databases; SSH keys; Chrome profiles signed in through a cookie proxy ([docs/connectors.md](docs/connectors.md), [docs/cloud.md](docs/cloud.md), [docs/kubernetes.md](docs/kubernetes.md), [docs/databases.md](docs/databases.md), [docs/ssh-keys.md](docs/ssh-keys.md), [docs/browser-profiles.md](docs/browser-profiles.md)).
- **Schedules, workflows and delegation:** agents on a cron, saved agents with locked settings, and agents that start agents ([docs/schedules.md](docs/schedules.md), [docs/workflows.md](docs/workflows.md), [docs/delegation.md](docs/delegation.md)).
- **More agents:** Pi, Gemini, OpenCode, Aider, Antigravity, Cursor, Amp, Copilot, Qwen and Kimi beside Claude Code and Codex, and bare agents with none of your profile ([docs/agents.md](docs/agents.md), [docs/bare.md](docs/bare.md)).
- **Notifications** by email, Web Push and the app's bell; **people and roles** behind a sign-in proxy ([docs/notifications.md](docs/notifications.md), [docs/users.md](docs/users.md)).
- **Linux desktop app** (Tauri) ([docs/desktop.md](docs/desktop.md)).
- **Releases for Apple-silicon Macs:** each release carries dine for `aarch64` macOS and the Mac app as a `.dmg`, and its one `install.sh` installs on Linux and on Macs ([docs/macos.md](docs/macos.md), [docs/deploy.md](docs/deploy.md#releasing-a-version)).
- **Artifacts**, **phone calls** an agent places after you approve them, **voice**, **pausing idle sandboxes**, file drop, live resize and host usage ([docs/artifacts.md](docs/artifacts.md), [docs/calls.md](docs/calls.md), [docs/voice.md](docs/voice.md), [docs/pause.md](docs/pause.md)).

### Changed since 0.1.3

- Devices sign in by being added at a machine (`dine device add`); pairing links and Google sign-in are gone.

### Security since 0.1.3

- Google Antigravity (`agy`) is Google's own build from Google's storage (1.5.21, checked against the SHA-512 Google's updater publishes), in the base image, instead of a GitHub release installed in each sandbox. `scripts/agy-pin.py` finds and checks the next build to pin ([docs/agents.md](docs/agents.md#google-antigravity)).
- Findings of the November 2026 review fixed, among them: a compromised worker can no longer read every credential of the fleet, a stolen data directory no longer opens any secret, credentials are swapped only into their named header, and credential-minting calls to AWS, Google Cloud, Azure, Cloudflare and Kubernetes are refused ([docs/notes/security-review-2026-11.md](docs/notes/security-review-2026-11.md)).

## [0.1.3] - 2026-11-21

### Changed

- Release builds attest their provenance only when the repository is public.

## [0.1.2] - 2026-11-21

### Changed

- The release workflow installs Docker and the GitHub CLI only when the runner lacks them.

## [0.1.1] - 2026-11-21

### Changed

- CI and releases run on self-hosted runners.

## [0.1.0] - 2026-11-21

First release.

### Added

- `dine new` runs an agent (Claude Code, Codex or any command) in a persistent terminal inside a microVM sandbox.
- The web app signs in once over iroh and shows every agent's terminal; previews open any sandbox port from the app or the desktop.
- Change a running sandbox's credentials, network, mounts and resources; add projects and agents to it.
- `dine invite` and `dine join` add machines to a fleet.
- Web Push when an agent needs input, finishes or exits.
- Watch and click the sandbox's Chrome from any screen.
- A one-command installer with pinned, checksummed downloads.

[Unreleased]: https://github.com/aktech/dinery/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/aktech/dinery/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/aktech/dinery/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/aktech/dinery/releases/tag/v0.2.0
[0.1.3]: https://github.com/aktech/dinery/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/aktech/dinery/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/aktech/dinery/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/aktech/dinery/releases/tag/v0.1.0
