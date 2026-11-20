"""Measure dine's local speech services. Standard library only; run with `python3 -I`.

  python3 -I scripts/speech/bench.py --wav samples/jfk.wav \
      [--stt http://127.0.0.1:8090/v1] [--tts http://127.0.0.1:8095 --tts-api pocket|piper|openai]

STT: cuts the first 2, 4 and 8 seconds of a real speech WAV (16 kHz mono) and
times POST <stt>/audio/transcriptions until the JSON answer arrives.
TTS: times a 10-word and a 30-word sentence: first audio byte (past the WAV
header) and the whole answer. One warm-up call each, then --runs timed runs;
prints median and p90 (nearest rank) in milliseconds.
"""
import argparse
import http.client
import io
import json
import math
import statistics
import time
import urllib.parse
import uuid
import wave

TEN = "Your build finished and every single test passed this time."
THIRTY = ("I looked at the failing job and found the cache key changed after the lockfile "
          "update, so every run rebuilt the toolchain; I pinned it and builds are fast again.")


def clip(path, seconds):
    with wave.open(path, "rb") as w:
        assert w.getframerate() == 16000 and w.getnchannels() == 1, "need a 16 kHz mono WAV"
        frames = w.readframes(int(seconds * 16000))
        params = w.getparams()
    buf = io.BytesIO()
    with wave.open(buf, "wb") as o:
        o.setparams(params)
        o.writeframes(frames)
    return buf.getvalue()


def multipart(fields, files=()):
    b = uuid.uuid4().hex
    out = io.BytesIO()
    for k, v in fields.items():
        out.write(f'--{b}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n'.encode())
    for k, name, data, ctype in files:
        out.write(f'--{b}\r\nContent-Disposition: form-data; name="{k}"; filename="{name}"\r\n'
                  f"Content-Type: {ctype}\r\n\r\n".encode())
        out.write(data + b"\r\n")
    out.write(f"--{b}--\r\n".encode())
    return out.getvalue(), f"multipart/form-data; boundary={b}"


def post(url, body, ctype, skip=0):
    """POST and return (ms to first byte after `skip` bytes, ms total, body)."""
    u = urllib.parse.urlsplit(url)
    c = http.client.HTTPConnection(u.hostname, u.port or 80, timeout=120)
    t0 = time.perf_counter()
    c.request("POST", u.path, body=body, headers={"Content-Type": ctype})
    r = c.getresponse()
    data, first = b"", None
    while True:
        chunk = r.read1(65536)
        if not chunk:
            break
        data += chunk
        if first is None and len(data) > skip:
            first = time.perf_counter()
    t1 = time.perf_counter()
    c.close()
    if r.status != 200:
        raise SystemExit(f"{url}: HTTP {r.status}: {data[:300]!r}")
    return (first - t0) * 1000 if first else None, (t1 - t0) * 1000, data


def stats(xs):
    xs = sorted(xs)
    return statistics.median(xs), xs[max(0, math.ceil(0.9 * len(xs)) - 1)]


def tts_request(api, base, text, voice):
    if api == "pocket":
        body, ctype = multipart({"text": text, "voice_url": voice or "alba"})
        return base.rstrip("/") + "/tts", body, ctype, 44
    if api == "piper":
        body = {"text": text}
        if voice:
            body["voice"] = voice
        return base.rstrip("/") + "/", json.dumps(body).encode(), "application/json", 44
    body = {"model": "tts-1", "input": text, "voice": voice or "af_heart", "response_format": "pcm"}
    return base.rstrip("/") + "/audio/speech", json.dumps(body).encode(), "application/json", 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--wav", required=True)
    ap.add_argument("--stt")
    ap.add_argument("--tts")
    ap.add_argument("--tts-api", default="pocket", choices=["pocket", "piper", "openai"])
    ap.add_argument("--voice")
    ap.add_argument("--runs", type=int, default=5)
    ap.add_argument("--audio-ctx", action="store_true",
                    help="send whisper.cpp's audio_ctx sized to the clip (50 per second + 256; less garbles short clips) instead of the full 30 s window")
    a = ap.parse_args()
    print("| test | median ms | p90 ms | runs |\n|---|---|---|---|")
    if a.stt:
        url = a.stt.rstrip("/") + "/audio/transcriptions"
        for sec in (2, 4, 8):
            fields = {"model": "whisper-1", "response_format": "json"}
            if a.audio_ctx:
                fields["audio_ctx"] = min(1500, sec * 50 + 256)
            body, ctype = multipart(fields,
                                    [("file", f"{sec}s.wav", clip(a.wav, sec), "audio/wav")])
            text = json.loads(post(url, body, ctype)[2])["text"].strip()
            times = [post(url, body, ctype)[1] for _ in range(a.runs)]
            m, p = stats(times)
            print(f"| STT {sec} s{' audio_ctx' if a.audio_ctx else ''} ({text[:40]!r}) | {m:.0f} | {p:.0f} | {a.runs} |")
    if a.tts:
        for name, text in (("10 words", TEN), ("30 words", THIRTY)):
            url, body, ctype, skip = tts_request(a.tts_api, a.tts, text, a.voice)
            post(url, body, ctype, skip)
            runs = [post(url, body, ctype, skip) for _ in range(a.runs)]
            audio_s = (len(runs[-1][2]) - skip) / (24000 * 2) if a.tts_api != "piper" else None
            for label, xs in (("first audio", [r[0] for r in runs]), ("total", [r[1] for r in runs])):
                m, p = stats(xs)
                extra = f", {audio_s:.1f} s of audio" if audio_s and label == "total" else ""
                print(f"| TTS {a.tts_api} {name} {label}{extra} | {m:.0f} | {p:.0f} | {a.runs} |")


if __name__ == "__main__":
    main()
