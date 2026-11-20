---
name: dine-notify
description: Send your user a notification (email, phone push and the bell in the dine app) with `dine notify`. Use when the user asked to be told (e.g. "do X and notify me when done", "ping me if it fails"), when a workflow's job is to report, and when you are blocked on something only the user can fix.
---

# Telling your user with `dine notify`

You run inside a dine sandbox. `dine notify` sends a message to the person who owns this sandbox: in the bell of the dine app, and by email and push as their settings allow. It always goes to that person and nobody else; you cannot choose an address.

Send one when the user asked to be notified, when reporting is the task, or when you are blocked on something only they can fix: a missing credential, a broken tool, a decision that is theirs. Nobody may be watching your terminal, so a question left there can wait for hours. Name the exact problem and what you need, then carry on with the parts of the task you can still do. Never send progress you were not asked to report.

```sh
dine notify "The migration finished: 1,204 rows moved, 0 errors."
dine notify --title "Nightly tests" --email "All 412 tests pass on main."
dine notify --push "The deploy is waiting for your approval."
dine notify --title "Blocked" "No credential for the staging database: psql to db.example.com is refused. Grant one and send me a follow-up; the rest of the task is done."
dine notify --title "Inbox digest" --email - < digest.md   # long Markdown from a file or stdin
```

- Without `--email` or `--push` it goes everywhere the user's settings allow (by default email, push and the bell). `--email` or `--push` sends on that one and the bell only.
- `--title` becomes the email subject (`[dine] <title>`) and the push title; without it, your task's name is used. A link back to you is added on its own.
- Plain text or Markdown, at most 16 KiB. Put the answer itself in the message, not "see the terminal".
- At most 10 messages an hour per sandbox; `dine notify` says so when you hit it.
- It waits a few seconds and prints what happened on each channel, e.g. `email: sent`, `push: not sent: off in the owner's settings`. Tell the user if the channel they asked for was not sent.
- It fails with the reason (no message, too long, too many) and exits non-zero; say so to the user rather than retrying in a loop.
