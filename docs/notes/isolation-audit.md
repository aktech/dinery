# Isolation audit: what each person is sent

Every path by which dined hands a client anything about a sandbox, agent or other per-person item, and how it is kept to the person it belongs to. Rules in [users.md](../users.md). Tests: `crates/dine/tests/isolation.rs` (two people at once, live streams, a restarted worker, two owners) and `crates/dine/tests/people.rs`.

## The three checks everything goes through

| Check | Where | What it does |
| --- | --- | --- |
| Who the person is | `Daemon::listed_person` (`daemon/users.rs`) | The only way an email becomes a signed-in person: from the sign-in proxy's header, from another machine's gateway (`AsUser`, `api.rs`) and from a worker (`Forwarded::User`, `from_worker`). Refused while this machine's list is not the fleet's (a worker that has not heard the control plane since it started, or an unreadable saved list) and for anyone not on the list. The role is the list's, never the forwarding machine's word. |
| Whose an item is | `profile::owns` (`dine-proto/src/profile.rs`), through `Principal::sees_owner` and `Daemon::owns_item` / `item_access` | Only a listed person, only what was recorded with their email; a person with the owner role also gets what has no person recorded. Two owner-role people are two people. A person not on the list owns nothing. |
| Still allowed | `Daemon::revoked` (`daemon/users.rs`), `until_revoked` (`api.rs`) | A terminal, tunnel, voice stream or live list ends as soon as its person leaves the list or stops seeing its sandbox. Preview grants and LAN links a person made stop opening at the same moment (`may_preview`). |

Things a person starts later act as the person the list says now (`acting_as`): a schedule's run, a workflow's run, a sandbox's child. Someone no longer listed starts nothing.

## Paths

| Path | Produced at | Filtered by | Status |
| --- | --- | --- | --- |
| `list` | `daemon/mod.rs` `Request::List` | `infos_for` → `retain_seen` → `sees_owner`; the host's disk to owners only | OK |
| `watch`: workspace lists | `api.rs` `watch` | `infos_for` on every change; stream ends when revoked | Fixed: a restarted worker served this with an empty list, so everyone looked like the owner and saw every sandbox there until the next change |
| `watch`: usage samples | `api.rs` `watch` → `usage_for` | sandboxes by `retain_seen`; watchdog lines only about the person's own sandboxes | Fixed: every watcher got the machine's whole watchdog problem list, naming other people's sandboxes |
| Attach, screen, messages, changes, diff, files, checkpoints, audit, failure log, stop/start/pause/remove, agents, resize, policy, previews | `daemon/mod.rs` | `member_scope` (every request naming a sandbox or agent is in `authz::named_workspace`) | OK; open terminals and tunnels now end when revoked |
| Preview grants (`GrantPreview`) | `daemon/access.rs` `grant_preview`, `grants_for` | the grant remembers its person; opens nothing once `may_preview` fails | Fixed: lasted up to 12 h after removal |
| LAN preview links | `daemon/streams.rs` `lan_preview`, `lan.rs` | links and sessions remember the device or person; `prune_lan_people` on every list change | Fixed, as above |
| Inbox, bell | `daemon/notify.rs` | keyed by the person's email (`subject_of`) | OK |
| Notices (agent, run) | `daemon/notify.rs` `notice` | `Audience::Person(started_by)`, or every owner-role person for items with no person | OK; runs now record the starter's email, so an owner's run tells only them |
| Web push, email | `daemon/notify.rs` `push_to`, mail | subscriptions and addresses per person | OK |
| Schedules and their runs | `daemon/schedule.rs` `schedule_list`, `schedule_access` | `item_access`, `owns_run` | Fixed: two owner-role people saw and changed each other's |
| Workflows (agent defs) and their runs | `daemon/agents.rs` | `item_access`, `owns_run` | Fixed, as above |
| Who a run runs as | `daemon/schedule.rs` `run_principal` | `acting_as` | Fixed: an owner-role person's run by hand ran as the machine owner, with every person's credentials and Chrome profiles; a removed person's schedules kept running as them |
| Lent credentials | `daemon/agents.rs` `start_def`, `daemon/schedule.rs` `boot_here`, `daemon/grants.rs` `grant_offer` | `lent` / `lendable`: only the owner's own (or the machine's unprefixed ones for an item with no person) | Fixed: a workflow naming another person's credential lent it to everyone it was shared with |
| Documents (artifacts) | `artifacts.rs` | `sees_owner` | OK (now per person for owner-role people too) |
| Calls | `calls.rs` | `sees_owner` | OK (as above) |
| Credentials, SSH key uses, connectors, databases, clusters, clouds | `daemon/access.rs`, `daemon/ssh.rs`, `daemon/connectors.rs` | `Scope` (email prefix) | OK; adding a person whose prefix equals someone else's is refused (`tag_free`) |
| Chrome profiles | `daemon/chrome.rs` | `sees` by maker | OK |
| Agent profile, blobs | `daemon/profile.rs` | `view_for(person_key)`, `may_read` | OK; owner-role people share one profile by design |
| Import conflicts (`ConflictList`) | `daemon/control.rs` | owner role only | Fixed: members and viewers could read every person's credential and Chrome profile names |
| GitHub feed, pulls, repos | `daemon/access.rs`, `pulls.rs` | the person's credentials; heads from `infos_for` | OK |
| Voice | `daemon/voice.rs` | settings per person; the stream ends when revoked | OK |
| Delegation (`dine` inside a sandbox) | `daemon/delegate.rs` | lineage (`may_reach`); children act as the parent's person now (`acting_as`) | Fixed: a removed person's sandbox could still start children as them |
| `--on MACHINE`, `ToControlPlane` | `daemon/control.rs` `from_worker` | `listed_person`, `authorize`, `member_scope` again on the control plane | Fixed: the worker's word on the role was taken |
| Fleet, machine settings, presets, update status | `daemon/access.rs`, `daemon/control.rs` | machine-wide, no per-person data | OK (device names are shown to everyone) |
| The list of people | `ProfileGet` | everyone signed in, by design | OK |

## Known and left

- **Browser storage.** The repository list (`dine.githubRepos.<machine>`) and recent repositories stay in `localStorage` after a different person signs in on the same browser (`web/src/repos.ts`). Only matters for a shared browser.
- **Push unsubscribe** removes any subscription whose endpoint URL the asker knows (`daemon/notify.rs`): it can stop someone's pushes, not read them.
- **First sign-in race.** Two people connecting at the same instant to a control plane with nobody listed can both become owner.
- **Chrome profile by name** for a run with no person (from the machine or a device) falls back to anyone's profile of that name (`daemon/chrome.rs` `named`).
