---
title: Voice
weight: 9
description: "Dictate to any agent with a microphone in the app, with speech recognized by a server of your own or by the browser."
---

# Voice

Every agent's screen has a microphone. Tap it, speak, and your words are typed into the message box (on a phone) or at the agent's prompt (on a computer) while you speak; you read them and send. The same microphone sits in every box where you write a task in plain words, such as New agent's prompt or a new schedule. It works with any agent, because dinery types your words the same way you would.

## Where the speech is recognized

With a speech server set up, a server on your own network recognizes your speech and nothing leaves your network. With none, the browser's own speech recognition does, and the browser may send the audio to its maker to recognize it: Chrome sends it to Google, Safari may send it to Apple.

| Where you speak | With nothing set up |
| --- | --- |
| Chrome, Safari | Works: the browser's own speech recognition. |
| Firefox | Needs a speech server: it has no speech recognition of its own. |
| The iPhone app, the desktop apps | Works where their web view has speech recognition; otherwise needs a speech server. |

A speech server is any OpenAI-compatible speech-to-text server, such as [speaches](https://github.com/speaches-ai/speaches) or whisper.cpp's server, on a machine of your network. Give its address in Settings, Connectors, Speech. Your device streams the microphone to `dined` over the encrypted connection, and `dined` passes it to the server: about every 0.8 s it asks for the words so far, so they show while you speak, and on Stop it asks once for the whole recording. `dined` refuses a speech server whose address is not on your own network.

A spoken conversation, where dinery also reads the agent's answers aloud, is built but switched off in the app for now.

## Read more

- [Quick start, step 5](../quickstart.md#5-start-an-agent): what voice needs on one machine.
- [Voice](../voice.md): how it works, and the research behind the choices.
- [Speech services](../speech-services.md): install whisper.cpp and a text-to-speech server with one script.
