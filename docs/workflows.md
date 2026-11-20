---
title: Workflows
weight: 6
description: Save an agent with locked settings (agent, model, credentials, network, machine) and start it, by hand or on a schedule.
---

# Workflows

At the end of this guide you have a saved agent, a workflow, that always starts with exactly the settings you gave it, and that you can run with one tap or on a schedule.

A workflow fixes the agent program, model, instructions, default prompt, repositories, credentials, the hosts it may reach, the machine, its size, and whether it may start other agents. Starting it, you only choose the prompt and attach files. Nothing else can be changed at start, so a workflow that reads email cannot be started with your GitHub token by mistake.

The app lists workflows in the sidebar under **Workflows**. In the terminal they are `dine workflows` (also `dine agents`).

## Create one in the app

1. Tap **New workflow** at the bottom of the Workflows list.
2. Choose the agent, model, instructions, default prompt and repositories.
3. Choose exactly which credentials it gets, and which hosts it may reach (**Only listed hosts** is the safest).
4. If it reads anything someone else wrote (email, web pages, issues), turn on **Reads untrusted content**. The app then warns about anything that gives it more reach than it needs.
5. Save. Its page says in plain words what it can do. Tap **Run now**.

## Create one from the terminal

The options are defined in `crates/dine/src/cli_agents.rs`.

1. Save a workflow. This one runs Claude Code on a repository with only the `github` and `claude` credentials, reaching only their hosts:

   ```sh
   dine workflows set triage --agent claude --repo https://github.com/example/app --cred github --cred claude --net only --prompt "list the open issues that look like bugs"
   ```

2. Check what it can do, with any warnings:

   ```sh
   dine workflows show triage
   ```

3. Start it, with its own prompt or a new one:

   ```sh
   dine workflows start triage
   ```

4. Or schedule it, every day at 8:00:

   ```sh
   dine schedule add --custom triage --cron "0 8 * * *"
   ```

**What you should see:** the run shows on the workflow's page, with the agent it started and, when it finishes, its final answer.

`dine workflows set` with an existing id changes only the options you give. `dine workflows ls` lists them all; `dine workflows rm <id>` deletes one.

## Get the answer as a notification

For a workflow whose job is to report (a daily digest, say), set a notification title and turn on **Notify me when done**:

```sh
dine workflows set triage --done-title "Bug list ready" --notify on
```

The final answer then reaches whoever started it as a message, by email, push and the bell, as their [notification settings](notifications.md) allow.

## Least privilege

Mark a workflow untrusted (`--untrusted on`) when it reads content others wrote. A prompt injection in that content can make the agent do anything its credentials and network allow. The app and `dine workflows ls` then warn when:

- it may reach the whole internet (use **Only listed hosts**),
- a Google credential has scopes that change things, such as `gmail.send` (use a read-only one such as `gmail.readonly`),
- another credential may write or send (a GitHub token, an API key),
- it may start other agents.

A list of allowed hosts is not enough on its own: an agent allowed to reach Google's APIs can still send mail if its credential allows it. Use read-only credentials too.

## The example: Inbox triage

dinery ships one workflow, **Inbox triage**. It reads the last day's unread mail with Pi and tells you what needs attention, reaching only Gmail's hosts. It needs a Google account first:

1. Connect Google with Gmail read-only in **Settings**, **Connectors**, on the machine that will run it ([connectors](connectors.md#google)).
2. Edit Inbox triage: choose that connection, and a Pi model. Pi on Anthropic's models needs the `claude` credential too.
3. Run it from its page, or schedule it:

   ```sh
   dine schedule add --custom inbox-triage --cron "0 8 * * *"
   ```

## Google credentials (gws)

Without a browser, import a sign-in of the [gws CLI](https://github.com/googleworkspace/cli) instead of using Connectors:

1. On a computer you trust, sign gws in with only the scopes the agent needs, keeping its key in a file:

   ```sh
   GOOGLE_WORKSPACE_CLI_KEYRING_BACKEND=file gws auth login --scopes https://www.googleapis.com/auth/gmail.readonly
   ```

2. Copy `~/.config/gws` to the machine that will run the agent, then import it there:

   ```sh
   dine cred import-gws ~/.config/gws
   ```

   It prints the credential's name (`google` by default), hosts and scopes, never a value.

`dined` keeps the refresh token on the machine and refreshes the access token itself. A sandbox gets only a placeholder, swapped for the real token on requests to Google's API hosts. If Google refuses a refresh (revoked, or expired after 7 days for an app in Google's Testing status), **Settings**, **Credentials** shows why: sign gws in again and import again.

## Related

- [Schedules](schedules.md)
- [Credentials and connectors](connectors.md)
- [Agents](concepts/agents.md)
- [Credentials](concepts/credentials.md)
