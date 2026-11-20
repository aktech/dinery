---
title: Voice
weight: 9
description: "Dictate to any agent with a microphone in the app, with speech recognized on your device or on a server of your own."
---

# Voice

Every agent's screen has a microphone. Tap it, speak, and your words are typed into the message box (on a phone) or at the agent's prompt (on a computer); you read them and send. The same microphone sits in every box where you write a task in plain words, such as New agent's prompt or a new schedule. It works with any agent, because dinery types your words the same way you would.

## Where the speech is recognized

Speech never goes to a cloud service. Either the browser recognizes it on the device, or a speech server on your own network does.

| Where you speak | With nothing set up |
| --- | --- |
| Chrome 139 or newer, on a computer | Works: Chrome recognizes the words on the device. |
| Safari, Firefox, the iPhone app, the desktop apps | Needs a speech server: these cannot keep recognition on the device. |

A speech server is any OpenAI-compatible speech-to-text server, such as [speaches](https://github.com/speaches-ai/speaches) or whisper.cpp's server, on a machine of your network. Give its address in Settings, Connectors, Speech. Your device streams the microphone to `dined` over the encrypted connection, and `dined` passes it to the server. `dined` refuses a speech server whose address is not on your own network.

A spoken conversation, where dinery also reads the agent's answers aloud, is built but switched off in the app for now.

## Read more

- [Quick start, step 5](../quickstart.md#5-start-an-agent): what voice needs on one machine.
- [Voice](../voice.md): how it works, and the research behind the choices.
- [Speech services](../speech-services.md): install whisper.cpp and a text-to-speech server with one script.
