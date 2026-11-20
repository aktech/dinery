---
title: Notifications
weight: 21
description: Hear from agents by email, push and the bell, when you asked them to tell you or when something needs you.
---

# Notifications

At the end of this guide you get an email or a push notification when an agent you asked ("do X and notify me when done") has something to tell you, and you choose which other events reach you.

There are two kinds:

- **Messages from your agents:** something an agent sends you on purpose with `dine notify` (when you asked to be told, or when it is blocked on something only you can fix, such as a missing credential), or a workflow's report. On by default for email, push and the bell.
- **Platform events:** an agent needs input, finished or failed, a scheduled run ended, a machine went offline or is low on memory, a connection needs reconnecting. In the bell only, unless you turn more on.

Each person sets their own in **Settings**, **Notifications**.

## Set up email

The fleet's owner does this once.

1. In **Settings**, **Notifications**, **Mail server**, fill in the host, port, STARTTLS (usually port 587) or TLS (usually 465), the user name, the sender address, and the password. Save.
2. Press **Send test email**. If the server refuses, the app shows what it said.

Or from a terminal on the machine that should send the email (the password is read from standard input):

```sh
dine mail set smtp.example.com --from dine@example.com --user dine@example.com --password-stdin < password.txt
dine mail test
```

`--tls` uses TLS from the start instead of STARTTLS (add `--port 465`). `dine mail show` prints the settings; `dine mail off` stops email and deletes the password.

**What you should see:** the test email in your inbox.

The password stays on the sending machine only, never in the browser or in any sandbox. Every other machine of the fleet hands its emails to that one. Email is always encrypted, and certificates are checked.

A person signed in through the sign-in proxy gets email at the address they signed in with ([users](users.md)). The owner using devices gives an address in **Settings**, **Notifications**.

## Turn on push

In **Settings**, **Notifications**, turn on push on each browser or phone. It needs the app at an HTTPS address. The desktop app has no push: it shows notifications itself while it is running. The iPhone app cannot get push yet; use email.

## Ask an agent to tell you

Just say so in the prompt: "run the migration and notify me when it is done". Every agent has a `dine-notify` skill and sends the message from its sandbox:

```sh
dine notify --title "Nightly tests" "All 412 tests pass on main."
```

It always goes to the sandbox's owner and nobody else: an agent cannot name an address. `--email` or `--push` sends on that channel only, and an agent can never turn on a channel you turned off. At most 10 messages an hour per sandbox.

## Choose platform events

In **Settings**, **Notifications**, under platform events, turn email or push on per event. For example: **Agent needs input** by push, **Scheduled run failed** by email.

The bell folds platform events into one line per kind ("Agent finished, and 4 more").

## No flood

- The first email to an address goes at once; more within a minute join one digest.
- At most 12 emails an hour per address.
- Each email has a link that turns that kind of email off.

Emails of platform events never hold credentials or long output; their short preview hides anything that looks like a token or key.

## Related

- [Workflows](workflows.md#get-the-answer-as-a-notification)
- [Schedules](schedules.md)
- [Internals](internals.md#notifications): how `dined` sends push without any push SDK.
