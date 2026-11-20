---
title: The API guard
weight: 4
description: "A proxy in dined that stands between a sandbox and the cloud APIs whose tokens could mint the sandbox a key of its own."
---

# The API guard

Some tokens are more than a key to one service: they can make new keys. An Azure token can list a storage account's keys, a Microsoft Graph token can add a password to an app, a Cloudflare token can create another API token. If an agent made such a call, the new key would land inside the sandbox in plain text, and the rule that [no real credential enters a sandbox](credentials.md) would be broken.

The API guard stops that. It is a small HTTPS proxy inside `dined`, on the host, that stands in for these services:

- Azure Resource Manager (`management.azure.com`)
- Microsoft Graph (`graph.microsoft.com`)
- Cloudflare (`api.cloudflare.com`)
- Google Antigravity's Google hosts (Cloud Code, `www.googleapis.com` and Google's token endpoint)

## How a call reaches it

In a sandbox granted one of these tokens, those host names point at the sandbox itself, and the sandbox trusts a certificate authority `dined` made for the guard. A call to, say, `graph.microsoft.com` therefore lands at the guard, through the private pipe between `dined` and the sandbox. The ordinary credential proxy is given no rule for these hosts, so a call that found another way out would carry only the placeholder.

## What it does

For each call, the guard:

1. **Refuses calls that would hand out a credential**, before anything leaves your machine: listing or regenerating storage and cluster keys, publishing credentials, Graph's `addPassword` and `addKey`, new or rolled Cloudflare API and service tokens, a new Cloud Storage HMAC key, and similar. The agent gets an answer saying why.
2. **Puts the real token in** where the placeholder is, in the credential's own headers only. It uses the token current at that moment, so a token the control plane renewed reaches a long-running agent at its next call.
3. **Masks the real token** out of every answer before the sandbox sees it.

Every call it passes or refuses can be written to the [network audit log](network-audit.md) (off by default), by credential name, never by value.

The guard covers only the hosts above. Other services' credentials are swapped by the ordinary credential proxy, and AWS has a proxy of its own that also refuses key-minting calls.

## Read more

- [AWS, Google Cloud and Azure](../cloud.md#what-is-refused) and [connectors](../connectors.md): what each service refuses.
- [`crates/dine/src/api_guard.rs`](https://github.com/aktech/dinery/blob/main/crates/dine/src/api_guard.rs): the guard itself, with the full list of refused calls.
- [Security](../security.md#a-malicious-agent-inside-a-sandbox): the guard in the wider threat model.
