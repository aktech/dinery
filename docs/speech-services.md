---
title: Speech services
weight: 16
description: Install a speech-to-text and a text-to-speech server on your own machine with one script, for voice in every browser and app.
---

# Speech services

At the end of this guide a machine on your network runs a speech-to-text server (whisper.cpp) and a text-to-speech server (Kyutai Pocket TTS), with no cloud, no keys and no internet once installed, and dinery uses them for [voice](voice.md).

They are optional. Chrome 139 or later hears without them; Safari, Firefox and the apps need the speech-to-text server.

| Service | Program | Port |
| --- | --- | --- |
| Speech to text | whisper.cpp server 1.9.5, model `base.en` (CPU) or `small.en` (GPU) | 8090 |
| Text to speech | Kyutai Pocket TTS 3.3.0, CPU only | 8095 |

Every download is pinned by exact version and SHA-256, and no Python package runs install scripts. Once installed, the services run offline.

## Prerequisites

- A Linux machine with `uv`, `curl`, `sha256sum`, a C++ compiler, `make`, and Python 3.11 to 3.14.
- On a CPU: about 1.1 GB of RAM and 1.7 GB of disk for both services.
- For the GPU profile: the CUDA toolkit (`nvcc`) and about 3 GB of free VRAM. The GPU profile has not been tested yet.
- A checkout of the dinery repository, for the script.

## Steps

1. Install, from the checkout. On the machine that runs `dined`, keep the default address, `127.0.0.1`, which only that machine reaches:

   ```sh
   scripts/speech/install.sh --profile cpu
   ```

   For a machine with an NVIDIA GPU (RTX 30xx is CUDA architecture 86):

   ```sh
   scripts/speech/install.sh --profile gpu --cuda-arch 86
   ```

   It writes and starts the systemd user services `dine-stt.service` and `dine-tts.service`. Files go to `~/.local/share/dine-speech`.
2. Keep them running after you log out:

   ```sh
   loginctl enable-linger
   ```

3. Point dinery at the speech-to-text server: **Settings**, **Connectors**, **Speech**, kind OpenAI-compatible transcriptions, address `http://127.0.0.1:8090/v1`, model `base.en` ([voice](voice.md#add-a-speech-server)).
4. Optional, for spoken replies: point it at Pocket TTS.

   ```sh
   dine voice speak --url http://127.0.0.1:8095
   ```

**What you should see:** **Check** in the Speech card hears its test sentence back, and dictation works in Safari and the apps.

Without systemd, add `--no-systemd`; the script prints the two commands that start the services.

## On another machine

To run the services on a machine other than `dined`'s, listen on its network address and use that address in step 3 (for example `http://10.0.0.20:8090/v1`):

```sh
scripts/speech/install.sh --profile cpu --host 0.0.0.0
```

> [!WARNING]
> Neither server has any sign-in. Anyone who can reach the ports can use them, and Pocket TTS can be made to download files. Allow only `dined`'s machine through the firewall.

dinery refuses a speech server whose address is not on your own network.

## Options

| Option | Default |
| --- | --- |
| `--stt-model base.en\|small.en\|base.en-q5_1\|small.en-q5_1` | `base.en` (CPU), `small.en` (GPU) |
| `--host ADDR` | `127.0.0.1` |
| `--stt-port N`, `--tts-port N` | 8090, 8095 |
| `--threads N` | All cores |
| `--jobs N` (compile jobs) | 2 |
| `--tts pocket\|none` | `pocket` |
| `--no-systemd` | Writes and starts systemd user services |

Running the script again keeps every file whose checksum still matches and rewrites the start scripts, so it is also how you change a port.

## Speed

On a 4-core CPU, whisper.cpp `base.en` transcribes a 4-second phrase in about 0.3 s, and Pocket TTS starts speaking a sentence in about 0.1 to 0.4 s. `scripts/speech/bench.py` measures your own machine.

## Other servers

Any server with an OpenAI-compatible `/v1/audio/transcriptions` works for hearing, such as speaches. speaches downloads no model by itself: run `POST /v1/models/<id>` once (for example `Systran/faster-whisper-base.en`) and use that id as the model. For speaking, any `/v1/audio/speech` server works (Kokoro-FastAPI, XTTS), or Piper's own server.

## Licences

whisper.cpp and its models: MIT. Pocket TTS: code MIT, weights CC-BY-4.0 (credit Kyutai when you publish its audio).

## Related

- [Voice](voice.md)
- [Voice concept](concepts/voice.md)
