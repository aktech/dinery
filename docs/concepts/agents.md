---
title: Agents
weight: 2
description: "A coding agent program running in a sandbox, with a terminal you can open from any device."
---

# Agents

An agent is a coding agent program (Claude Code, Codex, Pi and others) running inside a [sandbox](sandboxes.md), with its own terminal. You give it a repository and a task; it works in the sandbox until it is done or needs you.

```sh
dine new https://github.com/<you>/<repo> --agent claude "fix the failing test"
```

`--agent` takes a preset, or any command line. `dine presets` lists the presets: Claude Code (`claude`), Codex (`codex`), Pi (`pi`), Gemini CLI (`gemini`), opencode, aider, Google Antigravity, Cursor CLI, Amp, GitHub Copilot CLI, Qwen Code and Kimi Code. A preset knows how to install the agent, start it, resume it, sign it in and tell when it is working. Claude Code, Codex and Pi are in every sandbox already; most others install inside the sandbox the first time one starts there.

## The terminal

The terminal lives inside the sandbox, so the agent keeps running with no one watching. Open it from the app or with `dine attach <agent>`: you first see what it printed while you were away, then live output. `Ctrl-]` detaches in the CLI. Several devices can watch the same agent.

## Status

dinery shows whether each agent is **working**, **idle** or **needs input**, and can notify you when it needs you. It learns this from the agent's own hooks where the agent has them, else from what the agent prints, else from terminal activity alone (which cannot tell "waiting" from "done").

## Resume

When a sandbox restarts (after a reboot, a pause or a settings change), dinery starts each agent again with its own resume command, such as `claude --resume`, so it carries on with the same conversation.

## Your profile

Every agent starts with dinery's short sandbox instructions and your agent profile: your git name and email, skills, the plugins you added, memory learned from agents if you turned learning on, and instructions of your own if you gave some (`dine profile import --claude-md PATH`), kept once for the whole fleet. A **bare** agent (`--bare`) gets none of it.

## Agents that start agents

When you turn it on, an agent can start other agents, each in a new sandbox, and talk to them, at most two levels deep. It is off by default.

## Read more

- [agents.md](../agents.md): every preset's sign-in, status and install in detail.
- [Delegation](../delegation.md), [bare agents](../bare.md), [schedules](../schedules.md) and [workflows](../workflows.md).
- [Credentials](credentials.md): how an agent signs in to its provider without holding your key.
