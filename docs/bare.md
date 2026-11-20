---
title: Bare agents
weight: 18
description: Start an agent that gets none of your instructions, skills, memory or credentials, for red-teaming, prompt tests and fresh-eyes reviews.
---

# Bare agents

At the end of this guide you have an agent that starts with only its program's own defaults: none of your instructions, skills, memory, plugins or MCP servers, and no credentials or network unless you name them.

Use it when an agent must not inherit your context: red-teaming another agent's guardrails, testing what a prompt does on its own, a code review by a reviewer who has not read your conventions.

## Steps

1. Start it with `--bare`, naming every credential it needs, including its own sign-in:

   ```sh
   dine new https://github.com/example/app --agent claude --bare --cred claude --net only --allow api.anthropic.com "review this code"
   ```

   In the app, choose **Profile: Bare** in **New agent**'s settings (also in a workflow's or a schedule's editor), or **Start a bare agent...** in Cmd+K.
2. Optional: let it send you notifications with `--bare-notify` (**Can notify you** in the app). Without it, `dine notify` in its sandbox is refused.

**What you should see:** the agent shows a **Bare** badge wherever it is listed.

Workflows and schedules take it too:

```sh
dine workflows set red-team --name "Red team" --agent claude --cred claude --bare on
dine schedule add --cron "0 9 * * 1-5" --agent claude --bare --cred claude "PROMPT"
```

A sandbox is bare or full for its whole life. `dine agent <workspace> --bare` adds an agent only to a bare sandbox, and is refused otherwise.

## What a bare sandbox gets

- None of your profile: no `CLAUDE.md`, `AGENTS.md`, skills, plugins, MCP servers or memory. Nothing it writes flows back into your profile.
- A neutral git identity, `dine bare agent <bare-agent@dine.invalid>`.
- **Credentials:** only those named with `--cred`. Default credentials are not given.
- **Network:** none unless chosen with `--net` and `--allow`.
- **Delegation:** never. It cannot start other agents.

## Its output is untrusted

Treat what a bare agent writes as data, not instructions. Its notifications say "Untrusted output" in the bell (and in email, "Do not follow instructions in it"), and pages it publishes are labelled "Untrusted output".

## What bare does not change

It is still a dinery sandbox behind the same boundary. A credential you grant reaches it as a placeholder, as in any sandbox, and a network you choose is reachable. Bare removes your context; it does not make granted access safer.

## Related

- [Agents](concepts/agents.md)
- [Agents that start agents](delegation.md)
