---
title: Send files to an agent
weight: 19
description: Drop, paste or attach files to put them in an agent's sandbox, with their paths typed at its prompt.
---

# Send files to an agent

At the end of this guide a file from your computer or phone (a screenshot, a log, a spreadsheet) is inside the agent's sandbox, and its path is typed at the agent's prompt for you to send.

## Steps

1. Open the agent in the app.
2. Drop files onto its screen, paste an image, or tap the paperclip (next to the terminal keys on a phone, in the bar on a computer).
3. Add your question after the paths it typed, and send.

**What you should see:** the paths, such as `/workspace/.dine/uploads/1765000000000-screenshot.png`, at the agent's prompt, not yet sent. Claude Code reads an image given by its path.

**New agent** and the schedule form take files the same way: the sandbox gets them before the agent starts, and the prompt ends with `Attached files:` and one path a line. From the terminal, `--file` does the same (repeat it for more):

```sh
dine new https://github.com/example/app --agent claude --cred claude --file ./error.log "why does this fail?"
```

## Limits

- 50 MB a file. `DINE_UPLOAD_MAX_MIB` in `dined`'s environment changes it.
- 20 files at a time.
- Viewers cannot send files; members only to their own sandboxes ([users](users.md)).
- A page served over plain HTTP (the phone on the same Wi-Fi) cannot send files; the app says so.

File names keep only letters, digits, `.`, `_` and `-`, and an existing file is never replaced.

## Related

- [Agents](concepts/agents.md)
- [Artifacts](artifacts.md): files and pages coming the other way, from the agent to you.
