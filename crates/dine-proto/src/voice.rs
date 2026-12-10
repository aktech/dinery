//! Voice: the app streams the owner's microphone to dined on the fleet's
//! speech machine, which talks to the owner's own speech servers (any model
//! behind an OpenAI-compatible or Piper API, on their own network, never a
//! cloud service) and streams back what was heard and the audio of what to
//! say (docs/voice.md).

use serde::{Deserialize, Serialize};

/// What dined tells the app on a voice stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VoiceEvent {
    /// The provider is listening.
    Ready,
    /// The words of the turn so far; each replaces the last. `tail`: the
    /// end of `text` that may still change (dictation); empty: unknown.
    Partial {
        text: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tail: String,
    },
    /// The owner started talking: whatever is being said stops.
    Start,
    /// The owner finished a turn: its words.
    Turn {
        text: String,
    },
    /// Everything of speech `id` was sent.
    Spoken {
        id: u32,
    },
    /// Answers `Finish`: the last words heard have been sent.
    Finished,
    Error {
        message: String,
    },
}

/// What the app asks of dined on a voice stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Control {
    /// Say `text` after whatever is queued, in `voice` (the engine's
    /// default when None); its audio comes as `Speech { id }`.
    Speak {
        id: u32,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        voice: Option<String>,
    },
    /// Stop saying anything: drop the queue and the speech under way.
    Hush,
    /// The owner is done talking: end the turn under way now, without
    /// waiting for silence, send its words, then `Finished`.
    Finish,
}

/// One frame of a voice stream, `[kind u8][len u32 big-endian][payload]`,
/// the shape of the terminal stream's frames.
#[derive(Debug, Clone, PartialEq)]
pub enum VoiceFrame {
    /// App to dined: microphone audio, 16-bit little-endian PCM, mono, `MIC_RATE`.
    Mic(Vec<u8>),
    Control(Control),
    Event(VoiceEvent),
    /// dined to app: audio of speech `id`, 16-bit little-endian PCM, mono, `SPEECH_RATE`.
    Speech {
        id: u32,
        pcm: Vec<u8>,
    },
}

/// The microphone's sample rate on the stream.
pub const MIC_RATE: u32 = 16_000;
/// The speech's sample rate on the stream.
pub const SPEECH_RATE: u32 = 24_000;
/// The largest frame either side sends.
pub const MAX_VOICE_FRAME: usize = 256 * 1024;

const MIC: u8 = 1;
const CONTROL: u8 = 2;
const EVENT: u8 = 3;
const SPEECH: u8 = 4;

impl VoiceFrame {
    pub fn encode(&self) -> Vec<u8> {
        let (kind, payload) = match self {
            VoiceFrame::Mic(pcm) => (MIC, pcm.clone()),
            VoiceFrame::Control(c) => (CONTROL, serde_json::to_vec(c).expect("serializes")),
            VoiceFrame::Event(e) => (EVENT, serde_json::to_vec(e).expect("serializes")),
            VoiceFrame::Speech { id, pcm } => (SPEECH, [&id.to_be_bytes()[..], pcm].concat()),
        };
        let mut out = Vec::with_capacity(5 + payload.len());
        out.push(kind);
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        out.extend_from_slice(&payload);
        out
    }
}

#[derive(Debug, thiserror::Error)]
pub enum VoiceFrameError {
    #[error("voice frame of kind {0} is unknown")]
    Kind(u8),
    #[error("voice frame of {0} bytes is over the limit")]
    TooLarge(usize),
    #[error("bad voice frame: {0}")]
    Bad(String),
}

/// Reads voice frames from bytes that arrive in any pieces.
#[derive(Default)]
pub struct VoiceDecoder {
    buf: Vec<u8>,
}

impl VoiceDecoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn next_frame(&mut self) -> Result<Option<VoiceFrame>, VoiceFrameError> {
        if self.buf.len() < 5 {
            return Ok(None);
        }
        let kind = self.buf[0];
        if !(MIC..=SPEECH).contains(&kind) {
            return Err(VoiceFrameError::Kind(kind));
        }
        let len = u32::from_be_bytes([self.buf[1], self.buf[2], self.buf[3], self.buf[4]]) as usize;
        if len > MAX_VOICE_FRAME {
            return Err(VoiceFrameError::TooLarge(len));
        }
        if self.buf.len() < 5 + len {
            return Ok(None);
        }
        let p: Vec<u8> = self.buf.drain(..5 + len).skip(5).collect();
        let bad = |e: serde_json::Error| VoiceFrameError::Bad(e.to_string());
        Ok(Some(match kind {
            MIC => VoiceFrame::Mic(p),
            CONTROL => VoiceFrame::Control(serde_json::from_slice(&p).map_err(bad)?),
            EVENT => VoiceFrame::Event(serde_json::from_slice(&p).map_err(bad)?),
            _ => {
                if p.len() < 4 {
                    return Err(VoiceFrameError::Bad("speech frame without its id".into()));
                }
                VoiceFrame::Speech {
                    id: u32::from_be_bytes([p[0], p[1], p[2], p[3]]),
                    pcm: p[4..].to_vec(),
                }
            }
        }))
    }
}

/// How dined hears the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListenApi {
    /// `POST <url>/audio/transcriptions` (OpenAI's API: whisper.cpp server,
    /// faster-whisper and speaches, Parakeet servers, LocalAI). dined
    /// decides when a turn starts and ends from the audio itself, and asks
    /// for the words of the turn so far while the owner talks.
    Transcriptions,
    /// `<url>/realtime?intent=transcription` over a WebSocket (OpenAI's
    /// realtime transcription: speaches and others); the server decides.
    Realtime,
}

/// How dined speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeakApi {
    /// `POST <url>/audio/speech` (OpenAI's API: Kokoro-FastAPI, speaches,
    /// openedai-speech with Piper or XTTS, LocalAI, F5-TTS and Orpheus servers).
    Speech,
    /// Piper's own HTTP server (`python -m piper.http_server`): `POST <url>`.
    Piper,
    /// Kyutai Pocket TTS (`pocket-tts serve`): `POST <url>/tts`, a form
    /// with `text` and `voice_url`, answered with a WAV streamed as it is
    /// made. It runs on a CPU, leaving the GPU to the models.
    PocketTts,
    /// The browser's own `speechSynthesis`, on the device: no server, so
    /// no address. The default.
    Browser,
}

/// Pocket TTS's built-in voices (pocket-tts 3.3.0,
/// `pocket_tts/utils/utils.py`): it has no request that lists them.
pub const POCKET_VOICES: &[(&str, &str)] = &[
    ("alba", "English"),
    ("marius", "English"),
    ("javert", "English"),
    ("jean", "English"),
    ("cosette", "English"),
    ("anna", "English"),
    ("vera", "English"),
    ("fantine", "English"),
    ("charles", "English"),
    ("paul", "English"),
    ("eponine", "English"),
    ("azelma", "English"),
    ("george", "English"),
    ("mary", "English"),
    ("jane", "English"),
    ("michael", "English"),
    ("eve", "English"),
    ("bill_boerst", "English"),
    ("peter_yearsley", "English"),
    ("stuart_bell", "English"),
    ("caro_davy", "English"),
    ("giovanni", "Italian"),
    ("lola", "Spanish"),
    ("juergen", "German"),
    ("rafael", "Portuguese"),
    ("daan", "Dutch"),
    ("estelle", "French"),
];

/// A voice id as a person reads it: `peter_yearsley` is "Peter Yearsley".
pub fn voice_name(id: &str) -> String {
    id.split(['_', '-'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListenEngine {
    pub api: ListenApi,
    /// The API's base, such as `http://10.0.0.20:8000/v1`.
    pub url: String,
    pub model: String,
    /// The language spoken, such as `en`; the engine guesses when None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeakEngine {
    pub api: SpeakApi,
    /// The server's address; empty when the browser speaks.
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub model: String,
    /// The voice used when the person chose none.
    #[serde(default)]
    pub voice: String,
}

impl SpeakEngine {
    /// The text-to-speech server's address; None when the browser speaks.
    pub fn server(&self) -> Option<&str> {
        (self.api != SpeakApi::Browser).then_some(self.url.as_str())
    }
}

/// The fleet's voice settings, kept on the control plane. No secrets:
/// the engines are the owner's own services on their own network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSettings {
    /// The machine whose dined talks to the engines, and serves voice
    /// streams; empty: whichever machine the app asks (the agent's own).
    #[serde(default)]
    pub machine: String,
    /// The server that hears; None: the browser hears, on the device.
    #[serde(default)]
    pub listen: Option<ListenEngine>,
    pub speak: SpeakEngine,
    /// How long a silence ends the owner's turn, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_of_turn_ms: Option<u32>,
}

pub const DEFAULT_END_OF_TURN_MS: u32 = 500;
/// Pocket TTS's own voice when none is named (`scripts/speech/install.sh`
/// serves it at `http://127.0.0.1:8095`).
pub const DEFAULT_VOICE: &str = "alba";

impl Default for VoiceSettings {
    /// The browser hears and speaks, on the device: what works on one
    /// machine with no speech server installed.
    fn default() -> Self {
        VoiceSettings {
            machine: String::new(),
            listen: None,
            speak: SpeakEngine {
                api: SpeakApi::Browser,
                url: String::new(),
                model: String::new(),
                voice: String::new(),
            },
            end_of_turn_ms: None,
        }
    }
}

impl VoiceSettings {
    pub fn end_of_turn_ms(&self) -> u32 {
        self.end_of_turn_ms.unwrap_or(DEFAULT_END_OF_TURN_MS)
    }

    /// Why these settings cannot be kept, if they cannot. Addresses must
    /// name the owner's own network: see `local_url`.
    pub fn check(&self) -> Result<(), String> {
        let listen = self.listen.as_ref();
        for (what, url) in [
            ("speech-to-text", listen.map(|l| l.url.as_str())),
            ("text-to-speech", self.speak.server()),
        ] {
            if let Some(url) = url {
                local_url(url).map_err(|e| format!("the {what} address: {e}"))?;
            }
        }
        let name = |s: &str| s.len() <= 200 && !s.chars().any(char::is_control);
        if !listen.is_none_or(|l| name(&l.model))
            || !name(&self.speak.model)
            || !name(&self.speak.voice)
        {
            return Err("a model or voice name is at most 200 characters".into());
        }
        if listen.and_then(|l| l.language.as_ref()).is_some_and(|l| {
            l.len() > 16 || !l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        }) {
            return Err("the language is a code such as en or pt-BR".into());
        }
        if self
            .end_of_turn_ms
            .is_some_and(|ms| !(200..=2000).contains(&ms))
        {
            return Err("the silence that ends a turn is 200 to 2000 ms".into());
        }
        Ok(())
    }
}

/// Whether `url` is an http(s) address on the owner's own network: a
/// loopback, private, link-local, shared (100.64/10, as Tailscale uses) or
/// unique local IP, or a name: dined checks what a name resolves to each
/// time it connects (`local_ip`). Returns the host.
pub fn local_url(url: &str) -> Result<String, String> {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .ok_or("it starts with http:// or https://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("it names a host, such as http://10.0.0.20:8000/v1".into());
    }
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or("").to_owned(),
        None => authority
            .rsplit_once(':')
            .map_or(authority, |(h, _)| h)
            .to_owned(),
    };
    if let Ok(ip) = host.parse::<std::net::IpAddr>()
        && !local_ip(ip)
    {
        return Err(format!(
            "{ip} is not on your own network; speech runs on your own machines"
        ));
    }
    Ok(host)
}

/// Whether `ip` is on the owner's own network or this machine.
pub fn local_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        std::net::IpAddr::V6(v6) => {
            let s = v6.segments();
            v6.is_loopback()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || v6.to_ipv4_mapped().is_some_and(|v4| local_ip(v4.into()))
        }
    }
}

/// A voice the text-to-speech engine offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    /// What it sounds like, when dine can tell (Kokoro's names say).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A person's choice of voices: their default and one per agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoicePrefs {
    #[serde(default)]
    pub default_voice: Option<String>,
    /// By agent id.
    #[serde(default)]
    pub agents: std::collections::BTreeMap<String, String>,
}

impl VoicePrefs {
    pub fn check(&self) -> Result<(), String> {
        if self.agents.len() > 500 {
            return Err("at most 500 agents have a voice of their own".into());
        }
        let ok = |v: &str| !v.is_empty() && v.len() <= 200 && !v.chars().any(char::is_control);
        if self
            .default_voice
            .iter()
            .chain(self.agents.values())
            .any(|v| !ok(v))
            || self.agents.keys().any(|k| k.len() > 64)
        {
            return Err("a voice name is 1 to 200 characters".into());
        }
        Ok(())
    }

    /// The voice to speak as `agent`: its own, else the person's default.
    pub fn voice_for(&self, agent: &str) -> Option<&str> {
        self.agents
            .get(agent)
            .or(self.default_voice.as_ref())
            .map(String::as_str)
    }
}

/// The voice settings as the app shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceStatus {
    /// None until an owner sets the engines up.
    pub settings: Option<VoiceSettings>,
    /// The asker may change them (owners).
    pub editable: bool,
    /// The asker's own choice of voices.
    #[serde(default)]
    pub prefs: VoicePrefs,
}

/// What `VoiceCheck` measured on the speech machine: a sentence spoken by
/// the text-to-speech engine, then heard back by the speech-to-text one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceCheck {
    /// From asking to the first audio.
    pub speak_first_ms: u64,
    pub speak_total_ms: u64,
    /// How long the spoken sentence lasts.
    pub audio_ms: u64,
    /// From sending that audio to its words (transcriptions API only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listen_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heard: Option<String>,
}

/// What a Kokoro voice id (`af_bella`) says of its voice.
pub fn kokoro_note(id: &str) -> Option<String> {
    let (tag, _) = id.split_once('_')?;
    let mut c = tag.chars();
    let lang = match c.next()? {
        'a' => "American English",
        'b' => "British English",
        'e' => "Spanish",
        'f' => "French",
        'h' => "Hindi",
        'i' => "Italian",
        'j' => "Japanese",
        'p' => "Brazilian Portuguese",
        'z' => "Mandarin Chinese",
        _ => return None,
    };
    let who = match c.next()? {
        'f' => "female",
        'm' => "male",
        _ => return None,
    };
    (c.next().is_none()).then(|| format!("{lang}, {who}"))
}
