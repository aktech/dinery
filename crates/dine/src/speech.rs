//! The owner's own speech engines, as dined talks to them (docs/voice.md):
//! turn detection on the microphone's audio, WAV in and out, and one small
//! adapter per API so any model behind one plugs in by its address.
//!
//! Hearing: OpenAI-compatible `/audio/transcriptions` (dined decides when
//! a turn starts and ends, and asks for the words so far while the owner
//! talks), or OpenAI's realtime transcription WebSocket (the server
//! decides). Speaking: Pocket TTS's `/tts`, OpenAI-compatible
//! `/audio/speech`, or Piper's own server; each answers with a WAV, read
//! as it streams and played at `SPEECH_RATE`.
//!
//! Every address must be on the owner's own network: a name is resolved
//! here and refused unless all its addresses are (`dine_proto::voice::local_ip`),
//! and the connection goes to the address that was checked.

use dine_proto::voice::{
    ListenApi, ListenEngine, MIC_RATE, POCKET_VOICES, SPEECH_RATE, SpeakApi, SpeakEngine,
    VoiceInfo, kokoro_note, local_ip, local_url, voice_name,
};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::Duration;

/// Each step of the turn detector: 20 ms of microphone audio.
const STEP: usize = MIC_RATE as usize / 50;
/// Speech this long starts a turn: 60 ms.
const START_STEPS: u32 = 3;
/// Audio from just before the start is kept, so the first word is whole.
const PREROLL: usize = MIC_RATE as usize * 3 / 10;
/// How often the words of the turn so far are asked for while it lasts.
pub const PARTIAL_EVERY_MS: u32 = 300;
/// The longest turn: then it ends, heard or not.
const MAX_TURN_MS: u32 = 30_000;

/// What the turn detector saw in a piece of audio.
#[derive(Debug, Clone, PartialEq)]
pub enum TurnStep {
    /// The owner started talking.
    Started,
    /// Time to ask for the words so far: the turn's audio until now.
    Partial(Vec<i16>),
    /// The owner stopped talking: the whole turn's audio.
    Ended(Vec<i16>),
}

/// Finds the owner's turns in 16 kHz microphone audio: speech is louder
/// than the room's own noise (followed as it changes) by 10 dB, a turn
/// starts after 60 ms of it and ends after `end_ms` of silence.
pub struct Turns {
    end_ms: u32,
    floor_db: f32,
    voiced: u32,
    silent_ms: u32,
    in_turn: bool,
    turn: Vec<i16>,
    since_partial_ms: u32,
    preroll: VecDeque<i16>,
    pending: Vec<i16>,
}

impl Turns {
    pub fn new(end_ms: u32) -> Turns {
        Turns {
            end_ms,
            floor_db: -60.0,
            voiced: 0,
            silent_ms: 0,
            in_turn: false,
            turn: Vec::new(),
            since_partial_ms: 0,
            preroll: VecDeque::new(),
            pending: Vec::new(),
        }
    }

    pub fn in_turn(&self) -> bool {
        self.in_turn
    }

    /// Ends the turn under way now, as if the silence had come: its whole
    /// audio, the piece shorter than a step included; None outside a turn.
    pub fn finish(&mut self) -> Option<Vec<i16>> {
        if !self.in_turn {
            return None;
        }
        self.in_turn = false;
        self.voiced = 0;
        let mut a = std::mem::take(&mut self.turn);
        a.append(&mut self.pending);
        Some(a)
    }

    pub fn push(&mut self, pcm: &[i16]) -> Vec<TurnStep> {
        self.pending.extend_from_slice(pcm);
        let mut out = Vec::new();
        while self.pending.len() >= STEP {
            let step: Vec<i16> = self.pending.drain(..STEP).collect();
            self.step(&step, &mut out);
        }
        out
    }

    fn step(&mut self, s: &[i16], out: &mut Vec<TurnStep>) {
        let db = level_db(s);
        let loud = db > (self.floor_db + 10.0).max(-50.0);
        if !self.in_turn {
            // The room's noise: falls at once, rises slowly.
            self.floor_db = match db < self.floor_db {
                true => db,
                false => self.floor_db + 0.05 * (db - self.floor_db).min(20.0),
            };
            self.preroll.extend(s.iter().copied());
            while self.preroll.len() > PREROLL {
                self.preroll.pop_front();
            }
            self.voiced = if loud { self.voiced + 1 } else { 0 };
            if self.voiced >= START_STEPS {
                self.in_turn = true;
                self.turn = self.preroll.drain(..).collect();
                self.silent_ms = 0;
                self.since_partial_ms = 0;
                out.push(TurnStep::Started);
            }
            return;
        }
        self.turn.extend_from_slice(s);
        self.silent_ms = if loud { 0 } else { self.silent_ms + 20 };
        self.since_partial_ms += 20;
        let len_ms = (self.turn.len() * 1000 / MIC_RATE as usize) as u32;
        if self.silent_ms >= self.end_ms || len_ms >= MAX_TURN_MS {
            self.in_turn = false;
            self.voiced = 0;
            out.push(TurnStep::Ended(std::mem::take(&mut self.turn)));
        } else if self.since_partial_ms >= PARTIAL_EVERY_MS {
            self.since_partial_ms = 0;
            out.push(TurnStep::Partial(self.turn.clone()));
        }
    }
}

/// The loudness of `s` in dB below full scale.
pub(crate) fn level_db(s: &[i16]) -> f32 {
    let sum: f64 = s.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
    let rms = (sum / s.len().max(1) as f64).sqrt();
    (20.0 * (rms.max(1.0) / 32768.0).log10()) as f32
}

/// 16-bit little-endian bytes as samples.
pub fn samples(pcm: &[u8]) -> Vec<i16> {
    pcm.as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect()
}

pub fn bytes(s: &[i16]) -> Vec<u8> {
    s.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// A mono 16-bit WAV file of `s` at `rate`.
pub fn wav(s: &[i16], rate: u32) -> Vec<u8> {
    let data = (s.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    out.extend_from_slice(&bytes(s));
    out
}

/// Changes the sample rate of a stream of mono samples, by straight lines
/// between neighbours: enough for speech, and carries across pieces.
pub struct Resampler {
    from: u32,
    to: u32,
    /// Where the next output sample falls, in input samples after `last`.
    pos: f64,
    last: Option<i16>,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Resampler {
        Resampler {
            from,
            to,
            pos: 0.0,
            last: None,
        }
    }

    pub fn push(&mut self, input: &[i16]) -> Vec<i16> {
        if self.from == self.to {
            return input.to_vec();
        }
        let step = f64::from(self.from) / f64::from(self.to);
        let mut out = Vec::with_capacity(input.len() * self.to as usize / self.from as usize + 2);
        // The samples as one run: the last of the previous piece first.
        let at = |i: isize| -> Option<i16> {
            match (i, self.last) {
                (-1, l) => l,
                (i, _) if i >= 0 => input.get(i as usize).copied(),
                _ => None,
            }
        };
        let base: isize = if self.last.is_some() { -1 } else { 0 };
        loop {
            let i = base + self.pos.floor() as isize;
            let (Some(a), Some(b)) = (at(i), at(i + 1)) else {
                break;
            };
            let f = self.pos.fract();
            out.push((f64::from(a) + (f64::from(b) - f64::from(a)) * f) as i16);
            self.pos += step;
        }
        if let Some(&l) = input.last() {
            // Keep `pos` relative to the new last sample.
            let used = input.len() as f64 + if self.last.is_some() { 1.0 } else { 0.0 };
            self.pos -= used - 1.0;
            self.last = Some(l);
        }
        out
    }
}

/// Reads a WAV as it streams in: its header, then samples, as mono at
/// `SPEECH_RATE`. A reply that is not a WAV is taken as raw 16-bit
/// samples at `SPEECH_RATE`.
pub struct WavStream {
    head: Vec<u8>,
    state: WavState,
    carry: Option<u8>,
}

enum WavState {
    Header,
    Data { channels: u16, resampler: Resampler },
}

impl Default for WavStream {
    fn default() -> Self {
        WavStream {
            head: Vec::new(),
            state: WavState::Header,
            carry: None,
        }
    }
}

impl WavStream {
    /// The samples in `chunk`, at `SPEECH_RATE`, as bytes.
    pub fn push(&mut self, chunk: &[u8]) -> anyhow::Result<Vec<u8>> {
        let body: Vec<u8> = match &self.state {
            WavState::Header => {
                self.head.extend_from_slice(chunk);
                if self.head.len() >= 4 && &self.head[..4] != b"RIFF" {
                    self.state = WavState::Data {
                        channels: 1,
                        resampler: Resampler::new(SPEECH_RATE, SPEECH_RATE),
                    };
                    std::mem::take(&mut self.head)
                } else {
                    match parse_header(&self.head)? {
                        None => return Ok(Vec::new()),
                        Some((rate, channels, start)) => {
                            let rest = self.head.split_off(start);
                            self.head.clear();
                            self.state = WavState::Data {
                                channels,
                                resampler: Resampler::new(rate, SPEECH_RATE),
                            };
                            rest
                        }
                    }
                }
            }
            WavState::Data { .. } => chunk.to_vec(),
        };
        let WavState::Data {
            channels,
            resampler,
        } = &mut self.state
        else {
            return Ok(Vec::new());
        };
        let joined: Vec<u8> = self.carry.take().into_iter().chain(body).collect();
        let frame = 2 * usize::from(*channels);
        let whole = joined.len() / frame * frame;
        if joined.len() > whole {
            // At most one byte is carried: a channel count above one never
            // leaves the stream after the header in practice, but a split
            // sample does.
            if joined.len() - whole == 1 {
                self.carry = joined.last().copied();
            }
        }
        let mono: Vec<i16> = joined[..whole]
            .chunks_exact(frame)
            .map(|f| {
                let sum: i32 = f
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| i32::from(i16::from_le_bytes(*b)))
                    .sum();
                (sum / i32::from(*channels)) as i16
            })
            .collect();
        Ok(bytes(&resampler.push(&mono)))
    }
}

/// The rate, channels and data offset of a WAV header, once all of it is in.
fn parse_header(h: &[u8]) -> anyhow::Result<Option<(u32, u16, usize)>> {
    if h.len() < 12 {
        return Ok(None);
    }
    if &h[8..12] != b"WAVE" {
        anyhow::bail!("the speech server sent a RIFF file that is not a WAV");
    }
    let mut at = 12;
    let mut fmt = None;
    while at + 8 <= h.len() {
        let id = &h[at..at + 4];
        let len = u32::from_le_bytes([h[at + 4], h[at + 5], h[at + 6], h[at + 7]]) as usize;
        if id == b"data" {
            let Some((rate, channels, bits)) = fmt else {
                anyhow::bail!("the speech server's WAV has no format before its data");
            };
            if bits != 16 {
                anyhow::bail!("the speech server's WAV has {bits}-bit samples; dine plays 16-bit");
            }
            return Ok(Some((rate, channels, at + 8)));
        }
        if at + 8 + len > h.len() {
            return Ok(None);
        }
        if id == b"fmt " && len >= 16 {
            let c = &h[at + 8..];
            let channels = u16::from_le_bytes([c[2], c[3]]).max(1);
            let rate = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
            let bits = u16::from_le_bytes([c[14], c[15]]);
            fmt = Some((rate, channels, bits));
        }
        at += 8 + len + (len & 1);
    }
    if h.len() > 64 * 1024 {
        anyhow::bail!("the speech server's WAV header never ends");
    }
    Ok(None)
}

/// The address to connect to for `url`, refused unless it is on the
/// owner's own network.
pub async fn local_addr(url: &str) -> anyhow::Result<(String, SocketAddr)> {
    let host = local_url(url).map_err(anyhow::Error::msg)?;
    let https = url.starts_with("https://");
    let authority = url.split('/').nth(2).unwrap_or("");
    let port = authority
        .rsplit_once(':')
        .filter(|(h, _)| !h.ends_with(']') || authority.starts_with('['))
        .and_then(|(_, p)| p.parse::<u16>().ok())
        .unwrap_or(if https { 443 } else { 80 });
    let addrs: Vec<SocketAddr> = tokio::time::timeout(
        Duration::from_secs(5),
        tokio::net::lookup_host((host.as_str(), port)),
    )
    .await
    .map_err(|_| anyhow::anyhow!("{host} did not resolve within 5 s"))??
    .collect();
    let Some(first) = addrs.first().copied() else {
        anyhow::bail!("{host} has no address");
    };
    if let Some(a) = addrs.iter().find(|a| !local_ip(a.ip())) {
        anyhow::bail!(
            "{host} resolves to {}, which is not on your own network; speech runs on your own machines",
            a.ip()
        );
    }
    Ok((host, first))
}

/// Whether a TCP connection to `url`'s server opens within 3 s; else why not.
pub async fn reach(url: &str) -> Result<(), String> {
    let (_, addr) = local_addr(url).await.map_err(|e| format!("{e:#}"))?;
    match tokio::time::timeout(Duration::from_secs(3), tokio::net::TcpStream::connect(addr)).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(e)) => Err(format!("{e}")),
        Err(_) => Err("no answer within 3 s".into()),
    }
}

/// A failure to talk to a speech server, in plain words: which machine
/// could not reach which server, and what to do; other failures as they are.
pub fn plain_failure(e: &anyhow::Error, machine: &str, what: &str, url: &str) -> String {
    let unreachable = e.chain().any(|c| {
        c.downcast_ref::<reqwest::Error>()
            .is_some_and(|r| r.is_connect() || r.is_timeout())
    });
    match unreachable {
        true => format!(
            "{machine} cannot reach the {what} server at {url}. Let dined on {machine} reach that address (its firewall), or choose a machine on that network in Settings > Connectors > Speech."
        ),
        false => format!("could not speak: {e:#}"),
    }
}

/// An HTTP client that reaches `url`'s host only at its checked address.
pub async fn client_for(url: &str, read: Duration) -> anyhow::Result<reqwest::Client> {
    let (host, addr) = local_addr(url).await?;
    Ok(reqwest::Client::builder()
        .tls_backend_preconfigured(crate::push::tls_config()?)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .read_timeout(read)
        .tcp_nodelay(true)
        .no_proxy()
        .resolve(&host, addr)
        .build()?)
}

fn base(url: &str) -> &str {
    url.trim_end_matches('/')
}

async fn failed(what: &str, res: reqwest::Response) -> anyhow::Error {
    let status = res.status();
    let body = res.text().await.unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
    let why = v["detail"]
        .as_str()
        .or(v["error"]["message"].as_str())
        .or(v["error"].as_str())
        .or(v["message"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| body.chars().take(200).collect());
    anyhow::anyhow!("the {what} server answered {status}: {why}")
}

/// How much of whisper's 30 s window to use for `samples` of 16 kHz audio:
/// whisper.cpp's server takes `audio_ctx` (50 frames a second), and
/// transcribes a short turn several times faster with it. Other servers
/// ignore the field.
pub fn audio_ctx(samples: usize) -> u32 {
    ((samples as u64 * 50).div_ceil(u64::from(MIC_RATE)) + 256).min(1500) as u32
}

/// When to ask for the words of the turn so far: one request at a time,
/// and no sooner than twice the last one took (at least every
/// `PARTIAL_EVERY_MS`), so partials never hold up the turn's last words.
#[derive(Default)]
pub struct PartialPace {
    asking: bool,
    next_ms: u64,
}

impl PartialPace {
    /// Whether to ask now, `now_ms` into the stream.
    pub fn due(&self, now_ms: u64) -> bool {
        !self.asking && now_ms >= self.next_ms
    }

    pub fn asked(&mut self, now_ms: u64) {
        self.asking = true;
        self.next_ms = now_ms + u64::from(PARTIAL_EVERY_MS);
    }

    /// The answer came at `now_ms`, `took_ms` after it was asked.
    pub fn answered(&mut self, now_ms: u64, took_ms: u64) {
        self.asking = false;
        self.next_ms = self.next_ms.max(now_ms + took_ms * 2);
    }

    /// A new turn: ask at once.
    pub fn reset(&mut self) {
        *self = PartialPace::default();
    }
}

/// The words of a turn's audio, from an OpenAI-compatible
/// `/audio/transcriptions`. `quick`, for words shown while the owner still
/// speaks: no retries at higher temperatures (whisper.cpp's
/// `temperature_inc`), which on audio ending in a pause took 3 s for words
/// that came in 0.2 s without them. Other servers ignore the field.
pub async fn transcribe(
    http: &reqwest::Client,
    e: &ListenEngine,
    audio: &[i16],
    quick: bool,
) -> anyhow::Result<String> {
    let boundary = format!("dine-{:016x}", rand_u64());
    let mut body = Vec::new();
    let mut field = |name: &str, value: &str| {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    };
    field("model", &e.model);
    field("response_format", "json");
    field("audio_ctx", &audio_ctx(audio.len()).to_string());
    if quick {
        field("temperature_inc", "0");
    }
    if let Some(l) = &e.language {
        field("language", l);
    }
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"turn.wav\"\r\nContent-Type: audio/wav\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(&wav(audio, MIC_RATE));
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let res = http
        .post(format!("{}/audio/transcriptions", base(&e.url)))
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await?;
    if !res.status().is_success() {
        return Err(failed("speech-to-text", res).await);
    }
    let v: serde_json::Value = serde_json::from_slice(&res.bytes().await?)?;
    Ok(v["text"].as_str().unwrap_or("").trim().to_owned())
}

fn rand_u64() -> u64 {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).expect("the OS has randomness");
    u64::from_le_bytes(b)
}

/// Asks the text-to-speech engine to say `text` in `voice`; its reply,
/// read as a WAV as it streams.
pub async fn speak(
    http: &reqwest::Client,
    e: &SpeakEngine,
    text: &str,
    voice: &str,
) -> anyhow::Result<reqwest::Response> {
    let req = match e.api {
        SpeakApi::PocketTts => {
            let boundary = format!("dine-{:016x}", rand_u64());
            let mut body = String::new();
            for (name, value) in [("text", text), ("voice_url", voice)] {
                if name == "voice_url" && value.is_empty() {
                    continue;
                }
                body += &format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                );
            }
            body += &format!("--{boundary}--\r\n");
            http.post(format!("{}/tts", base(&e.url)))
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(body)
        }
        SpeakApi::Speech => {
            let mut j = serde_json::json!({ "input": text, "response_format": "wav" });
            if !e.model.is_empty() {
                j["model"] = e.model.clone().into();
            }
            if !voice.is_empty() {
                j["voice"] = voice.into();
            }
            http.post(format!("{}/audio/speech", base(&e.url)))
                .header("content-type", "application/json")
                .body(j.to_string())
        }
        SpeakApi::Browser => anyhow::bail!("the browser speaks, on the device"),
        SpeakApi::Piper => {
            let mut j = serde_json::json!({ "text": text });
            if !voice.is_empty() {
                j["voice"] = voice.into();
            }
            http.post(base(&e.url).to_owned())
                .header("content-type", "application/json")
                .body(j.to_string())
        }
    };
    let res = req.send().await?;
    if !res.status().is_success() {
        return Err(failed("text-to-speech", res).await);
    }
    Ok(res)
}

/// The voices the text-to-speech engine offers.
pub async fn voices(http: &reqwest::Client, e: &SpeakEngine) -> anyhow::Result<Vec<VoiceInfo>> {
    let info = |id: &str, note: Option<String>| VoiceInfo {
        id: id.to_owned(),
        name: voice_name(id),
        note: note.or_else(|| kokoro_note(id)),
    };
    if e.api == SpeakApi::PocketTts {
        return Ok(POCKET_VOICES
            .iter()
            .map(|(id, lang)| info(id, Some((*lang).to_owned())))
            .collect());
    }
    let paths: &[&str] = match e.api {
        SpeakApi::Piper => &["/voices"],
        _ => &["/audio/voices", "/audio/speech/voices"],
    };
    for p in paths {
        let Ok(res) = http.get(format!("{}{p}", base(&e.url))).send().await else {
            continue;
        };
        if !res.status().is_success() {
            continue;
        }
        let Ok(v) = res
            .bytes()
            .await
            .map(|b| serde_json::from_slice::<serde_json::Value>(&b).unwrap_or_default())
        else {
            continue;
        };
        let list = voice_ids(&v);
        if !list.is_empty() {
            return Ok(list.iter().map(|id| info(id, None)).collect());
        }
    }
    // An engine that lists none still has the voice it was set up with.
    Ok(match e.voice.is_empty() {
        true => Vec::new(),
        false => vec![info(&e.voice, None)],
    })
}

/// Voice ids in the shapes engines answer with: a list of names or of
/// objects (`{"voices": [...]}`, `{"data": [...]}`), or an object keyed by name (Piper).
pub fn voice_ids(v: &serde_json::Value) -> Vec<String> {
    let list = v.get("voices").or_else(|| v.get("data")).unwrap_or(v);
    let mut out: Vec<String> = match list {
        serde_json::Value::Array(a) => a
            .iter()
            .filter_map(|x| {
                x.as_str()
                    .or_else(|| x["voice_id"].as_str())
                    .or_else(|| x["id"].as_str())
                    .or_else(|| x["name"].as_str())
                    .map(str::to_owned)
            })
            .collect(),
        serde_json::Value::Object(o) => o.keys().cloned().collect(),
        _ => Vec::new(),
    };
    out.retain(|s| !s.is_empty() && s.len() <= 200);
    out.truncate(2000);
    out
}

/// The realtime transcription WebSocket's address for `e`.
pub fn realtime_url(e: &ListenEngine) -> String {
    let b = base(&e.url);
    let ws = b
        .strip_prefix("https://")
        .map(|r| format!("wss://{r}"))
        .or_else(|| b.strip_prefix("http://").map(|r| format!("ws://{r}")))
        .unwrap_or_else(|| b.to_owned());
    format!("{ws}/realtime?intent=transcription")
}

/// The message that starts a realtime transcription session: 24 kHz
/// audio, the server's own turn detection with the owner's silence.
pub fn realtime_session(e: &ListenEngine, end_ms: u32) -> String {
    let mut t = serde_json::json!({ "model": e.model });
    if let Some(l) = &e.language {
        t["language"] = l.clone().into();
    }
    serde_json::json!({
        "type": "transcription_session.update",
        "session": {
            "input_audio_format": "pcm16",
            "input_audio_transcription": t,
            "turn_detection": { "type": "server_vad", "silence_duration_ms": end_ms, "prefix_padding_ms": 300 },
        },
    })
    .to_string()
}

/// The realtime API's sample rate.
pub const REALTIME_RATE: u32 = 24_000;

/// What a realtime transcription message says, for one turn's text
/// `so_far` (deltas add to it).
pub fn realtime_event(json: &str, so_far: &mut String) -> Option<dine_proto::voice::VoiceEvent> {
    use dine_proto::voice::VoiceEvent;
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    match v["type"].as_str()? {
        "input_audio_buffer.speech_started" => {
            so_far.clear();
            Some(VoiceEvent::Start)
        }
        "conversation.item.input_audio_transcription.delta" => {
            so_far.push_str(v["delta"].as_str()?);
            Some(VoiceEvent::Partial {
                text: so_far.trim().to_owned(),
                tail: String::new(),
            })
        }
        "conversation.item.input_audio_transcription.completed" => {
            so_far.clear();
            Some(VoiceEvent::Turn {
                text: v["transcript"].as_str()?.trim().to_owned(),
            })
        }
        "error" => Some(VoiceEvent::Error {
            message: format!(
                "the speech-to-text server: {}",
                v["error"]["message"].as_str().unwrap_or("an error")
            ),
        }),
        _ => None,
    }
}

/// Whether `api` is the one that needs dined's own turn detection.
pub fn own_turns(api: ListenApi) -> bool {
    api == ListenApi::Transcriptions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: usize, amp: f64) -> Vec<i16> {
        (0..ms * 16)
            .map(|i| ((i as f64 * 0.12).sin() * amp) as i16)
            .collect()
    }

    #[test]
    fn a_turn_starts_with_speech_and_ends_after_the_silence() {
        let mut t = Turns::new(500);
        let mut steps = t.push(&tone(500, 30.0));
        assert!(steps.is_empty(), "room noise is no turn");
        steps = t.push(&tone(100, 8000.0));
        assert_eq!(steps, vec![TurnStep::Started]);
        steps = t.push(&tone(900, 8000.0));
        assert!(steps.iter().all(|s| matches!(s, TurnStep::Partial(_))));
        assert_eq!(steps.len(), 3, "a partial every 300 ms");
        steps = t.push(&tone(480, 30.0));
        assert!(steps.iter().all(|s| matches!(s, TurnStep::Partial(_))));
        let steps = t.push(&tone(40, 30.0));
        let Some(TurnStep::Ended(audio)) = steps.last() else {
            panic!("{steps:?}")
        };
        // The pre-roll, the speech and the silence that ended it.
        let ms = audio.len() / 16;
        assert!((1700..=1820).contains(&ms), "{ms} ms");
        assert!(!t.in_turn());
    }

    #[test]
    fn whisper_looks_only_at_as_much_audio_as_the_turn_has() {
        // 50 encoder frames a second, and a margin so the last word is whole.
        assert_eq!(audio_ctx(32_000), 356);
        assert_eq!(audio_ctx(16_000 * 60), 1500);
    }

    #[test]
    fn partials_wait_twice_as_long_as_the_last_one_took() {
        let mut p = PartialPace::default();
        assert!(p.due(300));
        p.asked(300);
        assert!(!p.due(600), "one at a time");
        p.answered(1200, 900);
        assert!(!p.due(2000));
        assert!(p.due(3000));
        p.asked(3000);
        p.answered(3100, 100);
        assert!(p.due(3400), "a fast engine gets a partial every 300 ms");
    }

    #[test]
    fn resampling_keeps_the_length_across_pieces() {
        let mut r = Resampler::new(16_000, 24_000);
        let input = tone(1000, 1000.0);
        let mut out = Vec::new();
        for c in input.chunks(333) {
            out.extend(r.push(c));
        }
        assert!((23_990..=24_000).contains(&out.len()), "{}", out.len());
        let mut down = Resampler::new(24_000, 16_000);
        assert!((15_990..=16_000).contains(&down.push(&out).len()));
    }

    #[test]
    fn a_streamed_wav_is_read_as_it_arrives_and_played_at_24_khz() {
        let file = wav(&tone(100, 1000.0), 16_000);
        let mut w = WavStream::default();
        let mut out = Vec::new();
        for c in file.chunks(7) {
            out.extend(w.push(c).unwrap());
        }
        let n = out.len() / 2;
        assert!((2390..=2400).contains(&n), "{n}");
        // Not a WAV: raw samples at 24 kHz.
        let mut raw = WavStream::default();
        assert_eq!(raw.push(&[1, 0, 2, 0]).unwrap(), vec![1, 0, 2, 0]);
    }

    #[test]
    fn engines_list_their_voices_in_their_own_shapes() {
        let v = |s: &str| voice_ids(&serde_json::from_str(s).unwrap());
        assert_eq!(
            v(r#"{"voices":["af_bella","bm_george"]}"#),
            ["af_bella", "bm_george"]
        );
        assert_eq!(v(r#"[{"voice_id":"x"},{"name":"y"}]"#), ["x", "y"]);
        assert_eq!(
            v(r#"{"en_US-lessac-medium":{},"de_DE-thorsten-high":{}}"#).len(),
            2
        );
    }

    #[test]
    fn realtime_deltas_add_up_to_the_turn() {
        use dine_proto::voice::VoiceEvent;
        let mut so = String::new();
        assert_eq!(
            realtime_event(r#"{"type":"input_audio_buffer.speech_started"}"#, &mut so),
            Some(VoiceEvent::Start)
        );
        realtime_event(
            r#"{"type":"conversation.item.input_audio_transcription.delta","delta":"run "}"#,
            &mut so,
        );
        assert_eq!(
            realtime_event(
                r#"{"type":"conversation.item.input_audio_transcription.delta","delta":"the"}"#,
                &mut so
            ),
            Some(VoiceEvent::Partial {
                text: "run the".into(),
                tail: String::new(),
            })
        );
        assert_eq!(
            realtime_event(
                r#"{"type":"conversation.item.input_audio_transcription.completed","transcript":"run the tests"}"#,
                &mut so
            ),
            Some(VoiceEvent::Turn {
                text: "run the tests".into()
            })
        );
        assert_eq!(
            realtime_url(&ListenEngine {
                api: ListenApi::Realtime,
                url: "http://speech.lan:8000/v1/".into(),
                model: "m".into(),
                language: None
            }),
            "ws://speech.lan:8000/v1/realtime?intent=transcription"
        );
    }
}
