#!/bin/sh
# Install dine's local speech services: speech-to-text (whisper.cpp server)
# and text-to-speech (Kyutai Pocket TTS by default). Everything is pinned by
# exact version and SHA-256 and goes under $DINE_SPEECH_HOME
# (~/.local/share/dine-speech). Safe to run again: verified files are kept.
# After install the services need no internet and no secrets.
#
#   scripts/speech/install.sh [options]
#     --profile cpu|gpu        gpu builds whisper.cpp with CUDA (needs nvcc). Default cpu.
#     --stt-model base.en|small.en|base.en-q5_1|small.en-q5_1   Default base.en (cpu), small.en (gpu).
#     --tts pocket|piper|none  Default pocket. piper is refused, see docs/speech-services.md.
#     --host ADDR              Address both services listen on. Default 127.0.0.1.
#     --stt-port N             Default 8090.  --tts-port N  Default 8095.
#     --threads N              CPU threads for each service. Default: all cores.
#     --jobs N                 Parallel compile jobs. Default 2.
#     --cuda-arch N            CUDA architecture for --profile gpu. Default 86 (RTX 30xx).
#     --no-systemd             Do not write or start systemd --user units.
set -eu

die() { echo "install.sh: $*" >&2; exit 1; }
say() { echo "==> $*"; }

PROFILE=cpu STT_MODEL= TTS=pocket HOST=127.0.0.1 STT_PORT=8090 TTS_PORT=8095
THREADS=$(nproc 2>/dev/null || echo 4) JOBS=2 CUDA_ARCH=86 SYSTEMD=1
while [ $# -gt 0 ]; do
  case $1 in
    --profile) PROFILE=$2; shift ;;
    --stt-model) STT_MODEL=$2; shift ;;
    --tts) TTS=$2; shift ;;
    --host) HOST=$2; shift ;;
    --stt-port) STT_PORT=$2; shift ;;
    --tts-port) TTS_PORT=$2; shift ;;
    --threads) THREADS=$2; shift ;;
    --jobs) JOBS=$2; shift ;;
    --cuda-arch) CUDA_ARCH=$2; shift ;;
    --no-systemd) SYSTEMD=0 ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *) die "unknown option $1" ;;
  esac
  shift
done
# Piper needs onnxruntime, whose source repository (github.com/microsoft/onnxruntime) has
# returned 404 since 2026-11-17, so its wheels cannot be checked against their source.
# Set the variable only after checking it yourself.
if [ "$TTS" = piper ] && [ "${DINE_SPEECH_ALLOW_UNVERIFIED_ONNXRUNTIME:-}" != 1 ]; then
  die "piper needs onnxruntime, which cannot be verified right now; see docs/speech-services.md"
fi
case $PROFILE in cpu) : "${STT_MODEL:=base.en}" ;; gpu) : "${STT_MODEL:=small.en}" ;; *) die "--profile must be cpu or gpu" ;; esac

HERE=$(cd "$(dirname "$0")" && pwd)
PREFIX=${DINE_SPEECH_HOME:-$HOME/.local/share/dine-speech}
mkdir -p "$PREFIX/bin" "$PREFIX/models" "$PREFIX/src" "$PREFIX/venv"

# uv must never fetch its own Python or build from source: wheels only, from the lock.
export UV_PYTHON_DOWNLOADS=never UV_NO_BUILD=1
command -v uv >/dev/null || die "uv is required (https://docs.astral.sh/uv/)"
command -v curl >/dev/null || die "curl is required"
command -v sha256sum >/dev/null || die "sha256sum is required"

# ---- pins ------------------------------------------------------------------
WHISPER_VERSION=1.9.5
WHISPER_URL=https://github.com/ggml-org/whisper.cpp/archive/refs/tags/v$WHISPER_VERSION.tar.gz
WHISPER_SHA256=ff1a9053feb509ff9d7729703355541ae9690073a6b1c40eb692c962e0dc1720

# ggerganov/whisper.cpp on Hugging Face, commit 5359861c (2024-10-29).
WMODEL_REV=5359861c739e955e79d9a303bcbc70fb988958b1
wmodel_sha() {
  case $1 in
    base.en) echo a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002 ;;
    small.en) echo c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d ;;
    base.en-q5_1) echo 4baf70dd0d7c4247ba2b81fafd9c01005ac77c2f9ef064e00dcf195d0e2fdd2f ;;
    small.en-q5_1) echo bfdff4894dcb76bbf647d56263ea2a96645423f1669176f4844a1bf8e478ad30 ;;
    *) die "unknown --stt-model $1" ;;
  esac
}

# Pocket TTS weights: the public (not gated) repo, at the revisions pocket-tts 3.3.0 asks for.
POCKET_REPO=kyutai/pocket-tts-without-voice-cloning
POCKET_FILES="
e7205b6ee50e654a5ea19f0e9df2b0813b05e921 languages/english/model.safetensors 916ccd2686e9311cb40054893a3c4284393d658825ffc714a276f3e9b152344f
00eac05ed3d16bdc3f6b5d598874019c34a89214 languages/english/tokenizer.json f498428e1eafee50492f7be13dc9bfafcfc12e508cd0eb1b01c92ecd5d8c6687
00eac05ed3d16bdc3f6b5d598874019c34a89214 tokenizer.json f498428e1eafee50492f7be13dc9bfafcfc12e508cd0eb1b01c92ecd5d8c6687
4e1e0a3e611c51c0b4ed8174fc10f32a54644303 languages/english/embeddings/alba.safetensors d291428b416d6c36a1de7835e51dbe1e334b75e5af512bb18dd23a1047fe8f3b
4e1e0a3e611c51c0b4ed8174fc10f32a54644303 languages/english/embeddings/anna.safetensors 80b3c36dc29aa1acd09ed522099142c5236789c8c5e87b2a30523175772a531c
4e1e0a3e611c51c0b4ed8174fc10f32a54644303 languages/english/embeddings/eve.safetensors ec2bf13d4ac4bcee200ee7aec1deae8132bb5bd60233f815e12a4d8efe56b8c6
4e1e0a3e611c51c0b4ed8174fc10f32a54644303 languages/english/embeddings/george.safetensors 9cee0daccb0eda1631b73f8b35f6f8cb195885d55d2e1e20fc711f9e4456ceb0
4e1e0a3e611c51c0b4ed8174fc10f32a54644303 languages/english/embeddings/javert.safetensors 580e4b72d4065e906c14e580f97da478c9707bead74b0ef9c049e0ca8de997d9
4e1e0a3e611c51c0b4ed8174fc10f32a54644303 languages/english/embeddings/jean.safetensors 397583373a34c22781000a8d33e5cdceca30501368376605539b3e805bc8a837
4e1e0a3e611c51c0b4ed8174fc10f32a54644303 languages/english/embeddings/marius.safetensors b05946f39371f8853902b0486231f2d401c8a9570da9978329120d4ecfd009e9
4e1e0a3e611c51c0b4ed8174fc10f32a54644303 languages/english/embeddings/mary.safetensors 8eaed3701d6ba5602393b50876f6639d3ed5d7aacc356a3ee6337957a7cbe9d2
4e1e0a3e611c51c0b4ed8174fc10f32a54644303 languages/english/embeddings/paul.safetensors 400ea75cecbe796e6adab3526264acd7ca3f3cb39f9785f531f194bdc3b26007
4e1e0a3e611c51c0b4ed8174fc10f32a54644303 languages/english/embeddings/vera.safetensors 3a9d4a9237d8615b5c3d10610b16a3037edb163cc18df42f138bfbc1f2beb7a3
"

# Piper voice, rhasspy/piper-voices at commit 9f800697 (2023-09-23).
PIPER_VOICE_REV=9f800697ad9dfc9533f9e6191d04da0ecdd204f5
PIPER_VOICE=en/en_US/lessac/medium/en_US-lessac-medium
PIPER_ONNX_SHA256=5efe09e69902187827af646e1a6e9d269dee769f9877d17b16b1b46eeaaf019f
PIPER_JSON_SHA256=efe19c417bed055f2d69908248c6ba650fa135bc868b0e6abb3da181dab690a0

# ---- helpers ---------------------------------------------------------------
verified() { [ -f "$2" ] && echo "$1  $2" | sha256sum -c --status -; }

# fetch URL SHA256 DEST: download once, keep only if the SHA-256 matches.
fetch() {
  if verified "$2" "$3"; then return 0; fi
  mkdir -p "$(dirname "$3")"
  say "download $1"
  curl -fL --proto '=https' --tlsv1.2 --retry 3 -o "$3.part" "$1"
  verified "$2" "$3.part" || { rm -f "$3.part"; die "SHA-256 mismatch for $1"; }
  mv "$3.part" "$3"
}

# sync_venv NAME: create $PREFIX/venv/NAME exactly as py/NAME/uv.lock says.
sync_venv() {
  say "python env $1 (locked)"
  UV_PROJECT_ENVIRONMENT=$PREFIX/venv/$1 uv sync --project "$HERE/py/$1" --locked --no-build --no-dev --python-preference only-system -q
}

# ---- speech-to-text --------------------------------------------------------
STT_BIN=$PREFIX/bin/whisper-server-$WHISPER_VERSION-$PROFILE
if [ ! -x "$STT_BIN" ]; then
  fetch "$WHISPER_URL" "$WHISPER_SHA256" "$PREFIX/src/whisper.cpp-$WHISPER_VERSION.tar.gz"
  src=$PREFIX/src/whisper.cpp-$WHISPER_VERSION
  rm -rf "$src" && tar -xzf "$src.tar.gz" -C "$PREFIX/src"
  sync_venv build
  extra=
  if [ "$PROFILE" = gpu ]; then
    command -v nvcc >/dev/null || die "--profile gpu needs the CUDA toolkit (nvcc) on PATH"
    extra="-DGGML_CUDA=ON -DCMAKE_CUDA_ARCHITECTURES=$CUDA_ARCH"
  fi
  say "build whisper-server $WHISPER_VERSION ($PROFILE, -j$JOBS)"
  # shellcheck disable=SC2086
  "$PREFIX/venv/build/bin/cmake" -S "$src" -B "$src/build" -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_SHARED_LIBS=OFF -DWHISPER_BUILD_TESTS=OFF -DWHISPER_BUILD_EXAMPLES=ON \
    -DWHISPER_BUILD_SERVER=ON -DWHISPER_CURL=OFF -DWHISPER_SDL2=OFF \
    -DFETCHCONTENT_FULLY_DISCONNECTED=ON $extra >/dev/null
  "$PREFIX/venv/build/bin/cmake" --build "$src/build" --config Release -j "$JOBS" --target whisper-server
  install -m 755 "$src/build/bin/whisper-server" "$STT_BIN.tmp" && mv "$STT_BIN.tmp" "$STT_BIN"
fi
STT_MODEL_FILE=$PREFIX/models/ggml-$STT_MODEL.bin
fetch "https://huggingface.co/ggerganov/whisper.cpp/resolve/$WMODEL_REV/ggml-$STT_MODEL.bin" \
  "$(wmodel_sha "$STT_MODEL")" "$STT_MODEL_FILE"

cat >"$PREFIX/bin/dine-stt" <<EOF
#!/bin/sh
# whisper.cpp server, OpenAI-style: POST /v1/audio/transcriptions. VAD off (dined decides turns).
exec "$STT_BIN" -m "$STT_MODEL_FILE" -l en -t $THREADS -nt \\
  --host $HOST --port $STT_PORT --inference-path /v1/audio/transcriptions
EOF
chmod 755 "$PREFIX/bin/dine-stt"

# ---- text-to-speech --------------------------------------------------------
case $TTS in
  pocket)
    sync_venv pocket
    # Lay the pinned files out as a Hugging Face cache, then run offline.
    hub=$PREFIX/hf/hub/models--$(echo "$POCKET_REPO" | sed 's|/|--|g')/snapshots
    echo "$POCKET_FILES" | while read -r rev path sum; do
      [ -n "$rev" ] || continue
      fetch "https://huggingface.co/$POCKET_REPO/resolve/$rev/$path" "$sum" "$hub/$rev/$path"
    done
    cat >"$PREFIX/bin/dine-tts" <<EOF
#!/bin/sh
# Kyutai Pocket TTS: POST /tts (form: text, voice_url) streams 24 kHz 16-bit mono WAV. GET /health.
export HF_HOME="$PREFIX/hf" HF_HUB_OFFLINE=1 HF_HUB_DISABLE_TELEMETRY=1
export OMP_NUM_THREADS=$THREADS
exec "$PREFIX/venv/pocket/bin/pocket-tts" serve --host $HOST --port $TTS_PORT
EOF
    ;;
  piper)
    sync_venv piper
    base=https://huggingface.co/rhasspy/piper-voices/resolve/$PIPER_VOICE_REV/$PIPER_VOICE
    voice=$PREFIX/models/piper/$(basename "$PIPER_VOICE")
    fetch "$base.onnx" "$PIPER_ONNX_SHA256" "$voice.onnx"
    fetch "$base.onnx.json" "$PIPER_JSON_SHA256" "$voice.onnx.json"
    cat >"$PREFIX/bin/dine-tts" <<EOF
#!/bin/sh
# Piper HTTP server: POST / JSON {"text"} returns WAV.
exec "$PREFIX/venv/piper/bin/python" -m piper.http_server -m "$voice.onnx" --host $HOST --port $TTS_PORT
EOF
    ;;
  none) rm -f "$PREFIX/bin/dine-tts" ;;
  *) die "--tts must be pocket, piper or none" ;;
esac
[ -f "$PREFIX/bin/dine-tts" ] && chmod 755 "$PREFIX/bin/dine-tts"

# ---- services --------------------------------------------------------------
unit() { # unit NAME DESCRIPTION
  cat >"$UNITS/$1.service" <<EOF
[Unit]
Description=$2
After=network-online.target

[Service]
ExecStart=$PREFIX/bin/$1
Restart=on-failure
RestartSec=3
NoNewPrivileges=yes
PrivateTmp=yes

[Install]
WantedBy=default.target
EOF
}
if [ "$SYSTEMD" = 1 ] && systemctl --user show-environment >/dev/null 2>&1; then
  UNITS=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
  mkdir -p "$UNITS"
  unit dine-stt "dine speech-to-text (whisper.cpp $WHISPER_VERSION)"
  if [ -f "$PREFIX/bin/dine-tts" ]; then unit dine-tts "dine text-to-speech ($TTS)"; fi
  systemctl --user daemon-reload
  systemctl --user enable dine-stt.service
  systemctl --user restart dine-stt.service
  if [ -f "$PREFIX/bin/dine-tts" ]; then
    systemctl --user enable dine-tts.service
    systemctl --user restart dine-tts.service
  fi
  say "started: systemctl --user status dine-stt dine-tts (run 'loginctl enable-linger' to keep them up after logout)"
else
  say "systemd --user not used. Start them yourself, for example:"
  echo "  nohup $PREFIX/bin/dine-stt >$PREFIX/stt.log 2>&1 &"
  [ -f "$PREFIX/bin/dine-tts" ] && echo "  nohup $PREFIX/bin/dine-tts >$PREFIX/tts.log 2>&1 &"
fi
say "STT: http://$HOST:$STT_PORT/v1/audio/transcriptions"
[ -f "$PREFIX/bin/dine-tts" ] && say "TTS ($TTS): http://$HOST:$TTS_PORT"
exit 0
