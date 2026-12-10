<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="web/public/brand/dine-logo-white.svg">
    <img src="web/public/brand/dine-logo.svg" alt="dinery" width="364">
  </picture>
</p>

<p align="center"><b>Run coding agents safely on your own machines.</b></p>

<p align="center"><a href="https://dinery.aktech.app/">Website</a> · <a href="https://dinery.aktech.app/docs/">Docs</a></p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/desktop-agent-dark.webp">
  <img src="docs/images/desktop-agent-light.webp" width="100%" alt="The dinery web app: a Claude Code agent's live terminal in a sandbox, asking a question, with its uncommitted changes in the side panel">
</picture>

<p align="center">
  <a href="https://github.com/aktech/dinery/actions/workflows/ci.yml"><img src="https://github.com/aktech/dinery/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue" alt="License: Apache-2.0"></a>
  <img src="https://img.shields.io/badge/rust-1.100-orange?logo=rust" alt="Rust 1.100">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20iPhone-informational" alt="Platform: Linux, macOS (Apple silicon), iPhone app">
  <img src="https://img.shields.io/badge/status-early%20development-yellow" alt="Status: early development">
</p>

- **Sandboxed:** each agent in its own microVM.
- **Secrets stay out:** a credentials proxy swaps in real tokens on the way out.
- **Network audit:** every call is logged and allowed per host.
- **Any agent, any screen:** Claude Code, Codex, Gemini and more, from your phone, browser, Mac or terminal.

## Install

Linux (x86_64, KVM) or an Apple-silicon Mac.

```sh
curl -fsSL https://dinery.aktech.app/install.sh | sh
dine app
```

Then follow the [quick start](docs/quickstart.md).

## On your phone

The same app on an iPhone: see which agents need you, answer them, start new ones.

<p align="center">
  <img src="docs/images/demo-framed.gif" width="300" alt="The dinery app on an iPhone: start a Claude Code agent on a repository, answer its question, and see the app it built in the sandbox's browser">
</p>

<table>
  <tr>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/phone-agents-dark-framed.webp"><img src="docs/images/phone-agents-light-framed.webp" width="190" alt="The iPhone app: every agent and its state"></picture></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/phone-agent-dark-framed.webp"><img src="docs/images/phone-agent-light-framed.webp" width="190" alt="The iPhone app: an agent's live terminal, asking a question"></picture></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/phone-new-agent-dark-framed.webp"><img src="docs/images/phone-new-agent-light-framed.webp" width="190" alt="The iPhone app: starting a new agent on a repository with a prompt"></picture></td>
    <td align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/phone-signin-dark-framed.webp"><img src="docs/images/phone-signin-light-framed.webp" width="190" alt="The iPhone app: signing in with a code another device approves"></picture></td>
  </tr>
  <tr>
    <td align="center">Every agent</td>
    <td align="center">Answer one</td>
    <td align="center">Start one</td>
    <td align="center">Sign in</td>
  </tr>
</table>

## Docs

[Quick start](docs/quickstart.md) · [Install](docs/install.md) · [CLI](docs/reference/cli.md) · [Security](docs/security.md) · [All docs](docs/README.md)

[Contributing](CONTRIBUTING.md) · [Security policy](SECURITY.md) · [Apache-2.0](LICENSE)
