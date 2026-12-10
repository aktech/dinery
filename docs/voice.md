---
title: Voice
weight: 15
description: Dictate to agents by voice, with the browser's own speech recognition or a speech server on your own network.
---

# Voice

At the end of this guide you can tap the microphone and speak to any agent (Claude Code, Codex, Pi or any other), and your words are typed in for you to send.

With a speech server set up, speech stays on your own machines: dinery refuses a speech server outside your own network and stores no audio. With none, the browser's own speech recognition hears you, and the browser may send the audio to its maker: Chrome to Google, Safari to Apple ([voice](concepts/voice.md)).

## Where it works with nothing installed

| Where you tap the microphone | With nothing installed |
| --- | --- |
| Chrome, Safari | Works, with the browser's own speech recognition. |
| Firefox | Needs a speech server. |
| The iPhone app, the Mac app, the Linux desktop app | Works where the app's web view has speech recognition; otherwise needs a speech server. |

Where nothing can hear you, the microphone says so and how to add a speech server.

## Dictate to an agent

1. Open an agent and tap the microphone.
2. Speak.
3. Tap **Stop** to put the words in, or **Send** to send them at once.

**What you should see:** your words appear in the message box (on a phone) or at the agent's prompt (on a computer) while you speak, about a second behind you; in a text field, the last words, which may still change, are highlighted. **Stop** leaves the final words, ready to send.

The same microphone sits in every field where you write a task in plain words: New agent's prompt, New schedule, a workflow's instructions, and the Ctrl K bar. **Stop** puts the words in at the cursor, keeping what you typed.

## Add a speech server

For every browser and app, run a speech-to-text server on a machine of your own network, then tell dinery where it is.

### Prerequisites

- A speech-to-text server with an OpenAI-compatible `/v1/audio/transcriptions` endpoint: whisper.cpp's server, speaches (faster-whisper) or Parakeet. [Speech services](speech-services.md) installs whisper.cpp with one script.
- Its address on your network, reachable from a machine of the fleet.

### Steps

1. In the app, open **Settings**, **Connectors**, **Speech**.
2. Under **Machine that reaches the engines**, pick the machine that can reach the server.
3. Under **Speech to text**, set:
   - **Kind:** OpenAI-compatible transcriptions.
   - **Address:** the server's base address, for example `http://10.0.0.20:8090/v1` (or `http://127.0.0.1:8090/v1` when it runs on that machine).
   - **Model:** the model the server runs, for example `base.en` for the speech services script, or `Systran/faster-whisper-base.en` for speaches.
4. Save, then use **Check**: it speaks a sentence through the saved engines and hears it back.

**What you should see:** the card says **Speech is set up**, and the microphone works in Safari, Firefox and the apps.

The phone or browser streams its microphone to `dined`; `dined`, on the machine you picked, calls the server. If that machine cannot reach it, the app says which machine cannot reach which address.

## Turn it off

```sh
dine voice off
```

`dine voice show` prints the current settings. **Turn off speech** in the card does the same.

## Related

- [Speech services](speech-services.md): install whisper.cpp and Pocket TTS on your own machine.
- [Voice](concepts/voice.md)
- [Phone app](ios.md)
