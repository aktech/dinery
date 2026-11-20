//! `dine voice`: the fleet's voice settings (Settings > Connectors > Speech
//! in the app), kept on the control plane.

use clap::{Subcommand, ValueEnum};
use dine::client::Client;
use dine::paths::Paths;
use dine_proto::voice::{DEFAULT_VOICE, SpeakApi, VoiceSettings};
use dine_proto::{Request, Response};

#[derive(Subcommand)]
pub enum VoiceCmd {
    /// Show the speech servers voice uses.
    Show,
    /// Speak through this text-to-speech server. What hears, and the rest,
    /// stay as they are; from off, voice is turned on with the defaults.
    Speak {
        /// e.g. http://127.0.0.1:8095. On your own network only.
        #[arg(long)]
        url: String,
        #[arg(long, value_enum, default_value_t = Api::PocketTts)]
        api: Api,
        /// The voice used when the person chose none. Default: as saved, or alba.
        #[arg(long)]
        voice: Option<String>,
        /// The model, for a server that serves several.
        #[arg(long)]
        model: Option<String>,
    },
    /// Turn voice off for the fleet.
    Off,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Api {
    /// Kyutai Pocket TTS: POST <url>/tts.
    PocketTts,
    /// OpenAI's API: POST <url>/audio/speech.
    Speech,
    /// Piper's own HTTP server: POST <url>.
    Piper,
}

impl From<Api> for SpeakApi {
    fn from(a: Api) -> SpeakApi {
        match a {
            Api::PocketTts => SpeakApi::PocketTts,
            Api::Speech => SpeakApi::Speech,
            Api::Piper => SpeakApi::Piper,
        }
    }
}

async fn ask(paths: &Paths, req: Request) -> anyhow::Result<Response> {
    match Client::connect(&paths.socket).await?.request(&req).await? {
        Response::Error { message } => anyhow::bail!(message),
        r => Ok(r),
    }
}

async fn saved(paths: &Paths) -> anyhow::Result<Option<VoiceSettings>> {
    match ask(paths, Request::VoiceGet).await? {
        Response::Voice { voice } => Ok(voice.settings),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
}

pub async fn run(paths: &Paths, cmd: VoiceCmd) -> anyhow::Result<()> {
    let settings = match cmd {
        VoiceCmd::Show => {
            match saved(paths).await? {
                None => println!("Voice is off: turn it on with dine voice speak --url URL"),
                Some(s) => {
                    let machine = match s.machine.as_str() {
                        "" => "the control plane",
                        m => m,
                    };
                    match s.speak.api {
                        SpeakApi::Browser => println!("Speaks: the browser, on the device"),
                        _ => println!(
                            "Speaks: {} ({:?}) voice {}",
                            s.speak.url, s.speak.api, s.speak.voice
                        ),
                    }
                    match &s.listen {
                        Some(l) => println!("Hears: {} ({:?})", l.url, l.api),
                        None => println!("Hears: the browser, on the device"),
                    }
                    println!("Served by: {machine}");
                }
            }
            return Ok(());
        }
        VoiceCmd::Off => None,
        VoiceCmd::Speak {
            url,
            api,
            voice,
            model,
        } => {
            let mut s = saved(paths).await?.unwrap_or_default();
            s.speak.url = url;
            s.speak.api = api.into();
            if let Some(v) = voice {
                s.speak.voice = v;
            }
            // The browser's settings name no voice; a server's need one.
            if s.speak.voice.is_empty() {
                s.speak.voice = DEFAULT_VOICE.into();
            }
            if let Some(m) = model {
                s.speak.model = m;
            }
            Some(s)
        }
    };
    match ask(paths, Request::VoiceSet { settings }).await? {
        Response::Ok => Ok(()),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
}
