# Guide

This page used to hold install steps and every command. They now live here:

- Install: [install.md](install.md).
- Every command and its flags: [reference/cli.md](reference/cli.md).
- Environment variables, including the installer's: [reference/environment.md](reference/environment.md).
- LAN-open mode and people behind a sign-in proxy: [users.md](users.md).
- Agents and how each signs in: [agents.md](agents.md).

## Sign in

A phone, browser or the desktop app signs in by being added at the machine. Its sign-in screen shows a code (and, under "Use a terminal instead", its key). Run one of these on the machine:

```sh
dine device approve BCDF-GHJK
dine device add <key> --name phone
```

The screen moves on by itself, and the device then works on every machine of the fleet. `dine revoke <key>` removes it. [pairing.md](pairing.md) shows how a device already signed in can approve a new one without a terminal.

## In the app

Ctrl K (Cmd K on a Mac) searches, and also takes a sentence: "start a new agent to triage my inbox, it should only access Google services". dine sends it, with the names of your machines, repositories, agents, credentials, connectors, workflows and pages, to a model the machine already has: Pi's default model when it is one of the machine's own providers (Settings > Machines), else your stored Claude credential. The model only proposes. Names that do not exist are dropped and said, anything the sentence did not say keeps the form's default, and the answer comes back as New agent filled in. Nothing starts until you press Start.

On an agent's page the keyboard is in its terminal: when the page opens, when you switch agents, when the window comes back and after the terminal reconnects, so typing and dictation reach the agent without a click. It never moves while you are in a field, a dialog or Search. From anywhere else on the page, I goes back to the terminal.
