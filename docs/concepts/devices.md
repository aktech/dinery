---
title: Devices and sign-in
weight: 7
description: "Each browser, phone or app signs in once with a short code you approve, and can be signed out from anywhere."
---

# Devices and sign-in

A **device** is anything you use to reach your agents: a browser, the desktop app, the iPhone app. There is no dinery account and no password. Instead, each device makes its own key the first time it opens, and you let that key into your [fleet](machines.md).

## Signing in a device

The new device shows a code such as `BCDF-GHJK`. Approve it in one of these ways:

- **At the machine**, for your first device: `dine device approve BCDF-GHJK`.
- **On a device already signed in**: Profile, Devices, **Add a device**. Type the code the new device shows, or show the QR code there and scan it with the new device; then check the device and code it shows, and **Approve**.

This is the same flow a TV uses to sign in to a streaming account (OAuth 2.0 device authorization, RFC 8628). A code lasts 10 minutes, and nothing is let in until someone signed in approves that exact device and code. Once in, the device reaches every machine of the fleet, and every owner gets a **Device added** notification.

```mermaid
sequenceDiagram
  participant N as New device
  participant M as Your machine
  participant Y as You
  N->>M: my key, asking to join
  M-->>N: code BCDF-GHJK
  Y->>M: approve BCDF-GHJK
  M-->>N: you are in
```

## What a device may do

A device can start, watch, answer and stop agents and change their sandboxes. It cannot add machines, make invites, mount your folders or move the fleet to another relay: those are for the owner at a machine only. So a lost phone cannot widen its own reach.

## Signing out

`dine fleet` lists the devices; `dine revoke <key>` signs one out, as does Profile, Devices in the app. Every machine drops it within seconds. Signing out a device also signs out every device it approved, and those they approved, so add new devices from the one you keep.

## Read more

- [Quick start, step 3](../quickstart.md#3-sign-in) and [step 7](../quickstart.md#7-use-it-from-your-phone): your first device, and your phone.
- [Adding a device without a terminal](../pairing.md): the codes, limits and QR codes in detail.
- [iPhone app](../ios.md) and [desktop app](../desktop.md).
