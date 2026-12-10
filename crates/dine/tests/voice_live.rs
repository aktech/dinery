//! Voice against real speech servers, timed: a recorded WAV streamed in
//! real time through a real dined to the speech-to-text server, then
//! sentences spoken by the text-to-speech server. Opt-in, as it needs the
//! servers (scripts/speech/install.sh starts them):
//!
//! DINE_TEST_STT_URL=http://127.0.0.1:8090/v1 DINE_TEST_TTS_URL=http://127.0.0.1:8095 \
//! DINE_TEST_WAV=.../jfk.wav cargo test -p dine --test voice_live -- --ignored --nocapture

use crate::common;
use common::Dine;
use common::fake::World;
use dine_proto::voice::{
    Control, ListenApi, ListenEngine, SpeakApi, SpeakEngine, VoiceDecoder, VoiceEvent, VoiceFrame,
    VoiceSettings,
};
use dine_proto::{Request, Response};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const CHUNK_MS: u64 = 80;

/// A 16 kHz mono 16-bit WAV's samples.
fn read_wav(path: &str) -> Vec<i16> {
    let b = std::fs::read(path).unwrap();
    let data = b
        .windows(4)
        .position(|w| w == b"data")
        .expect("a data chunk")
        + 8;
    assert_eq!(
        u32::from_le_bytes([b[24], b[25], b[26], b[27]]),
        16_000,
        "16 kHz"
    );
    b[data..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes(*c))
        .collect()
}

/// Where speech starts and ends in `s`, in ms: 20 ms steps over -35 dBFS.
fn speech_span(s: &[i16]) -> (u64, u64) {
    let loud: Vec<bool> = s
        .chunks(320)
        .map(|c| {
            let e: f64 = c.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / c.len() as f64;
            20.0 * (e.sqrt().max(1.0) / 32768.0).log10() > -35.0
        })
        .collect();
    let first = loud.iter().position(|&l| l).unwrap() as u64 * 20;
    let last = (loud.iter().rposition(|&l| l).unwrap() as u64 + 1) * 20;
    (first, last)
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

#[tokio::test]
#[ignore = "needs real speech servers"]
async fn a_recorded_turn_through_real_speech_servers_timed() {
    let (Ok(stt), Ok(tts), Ok(wav)) = (
        std::env::var("DINE_TEST_STT_URL"),
        std::env::var("DINE_TEST_TTS_URL"),
        std::env::var("DINE_TEST_WAV"),
    ) else {
        panic!("set DINE_TEST_STT_URL, DINE_TEST_TTS_URL and DINE_TEST_WAV");
    };
    let end_ms: u32 = std::env::var("DINE_TEST_END_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(500);
    let w = World::start();
    let d: &Dine = &w.d;
    let settings = VoiceSettings {
        machine: d.machine().await.id,
        listen: Some(ListenEngine {
            api: ListenApi::Transcriptions,
            url: stt,
            model: "base.en".into(),
            language: Some("en".into()),
        }),
        speak: SpeakEngine {
            api: SpeakApi::PocketTts,
            url: tts,
            model: String::new(),
            voice: "alba".into(),
        },
        end_of_turn_ms: Some(end_ms),
    };
    let r = d
        .request(Request::VoiceSet {
            settings: Some(settings),
        })
        .await;
    assert_eq!(r, Response::Ok);

    let mut audio = read_wav(&wav);
    let (onset, end) = speech_span(&audio);
    // Then a second and a half of quiet, as a room is after speaking.
    audio.extend((0..24_000).map(|i| ((i as f64 * 0.3).sin() * 20.0) as i16));

    let mut c = d.client().await;
    c.raw(&Request::VoiceStream { dictate: false })
        .await
        .unwrap();
    let s = c.into_stream();
    let (mut rd, mut wr) = tokio::io::split(s);
    let t0 = Instant::now();
    let sender = tokio::spawn(async move {
        for (i, chunk) in audio.chunks(16 * CHUNK_MS as usize).enumerate() {
            let at = t0 + Duration::from_millis(i as u64 * CHUNK_MS);
            tokio::time::sleep_until(at.into()).await;
            let bytes: Vec<u8> = chunk.iter().flat_map(|x| x.to_le_bytes()).collect();
            wr.write_all(&VoiceFrame::Mic(bytes).encode())
                .await
                .unwrap();
        }
        wr
    });
    let mut dec = VoiceDecoder::default();
    let mut started = None;
    let mut partials: Vec<(f64, String)> = Vec::new();
    let turn = loop {
        let f = next(&mut rd, &mut dec).await;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        match f {
            VoiceFrame::Event(VoiceEvent::Start) => {
                started.get_or_insert(ms);
            }
            VoiceFrame::Event(VoiceEvent::Partial { text, .. }) => partials.push((ms, text)),
            VoiceFrame::Event(VoiceEvent::Turn { text }) => break text,
            VoiceFrame::Event(e) => panic!("{e:?}"),
            _ => {}
        }
    };
    let turn_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let mut wr = sender.await.unwrap();
    println!("heard: {turn:?}");
    println!(
        "speech from {onset} ms to {end} ms of the recording; dined's end-of-turn silence {end_ms} ms"
    );
    println!(
        "start of turn noticed {:.0} ms after speech began",
        started.unwrap() - onset as f64
    );
    if partials.len() > 1 {
        let mut gaps: Vec<f64> = partials.windows(2).map(|w| w[1].0 - w[0].0).collect();
        println!(
            "{} partials; first {:.0} ms after speech began; median gap {:.0} ms; last: {:?}",
            partials.len(),
            partials[0].0 - onset as f64,
            median(&mut gaps),
            partials.last().unwrap().1
        );
    }
    println!(
        "end of turn: the words arrived {:.0} ms after speech ended ({:.0} ms after the silence was long enough)",
        turn_ms - end as f64,
        turn_ms - end as f64 - f64::from(end_ms)
    );
    assert!(turn.to_lowercase().contains("country"), "{turn}");

    // Dictation's Stop: the recording again, cut 200 ms after the last
    // word (no silence to end the turn), then Finish.
    let whole = read_wav(&wav);
    let cut = &whole[..(((end + 200) * 16) as usize).min(whole.len())];
    for chunk in cut.chunks(16 * CHUNK_MS as usize) {
        let bytes: Vec<u8> = chunk.iter().flat_map(|x| x.to_le_bytes()).collect();
        wr.write_all(&VoiceFrame::Mic(bytes).encode())
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(CHUNK_MS)).await;
    }
    let stopped = Instant::now();
    wr.write_all(&VoiceFrame::Control(Control::Finish).encode())
        .await
        .unwrap();
    let mut last = String::new();
    loop {
        match next(&mut rd, &mut dec).await {
            VoiceFrame::Event(VoiceEvent::Turn { text }) => last = text,
            VoiceFrame::Event(VoiceEvent::Finished) => break,
            VoiceFrame::Event(VoiceEvent::Error { message }) => panic!("{message}"),
            _ => {}
        }
    }
    println!(
        "stopped mid-turn: its words {:?} {:.0} ms after Finish",
        last,
        stopped.elapsed().as_secs_f64() * 1000.0
    );
    assert!(last.to_lowercase().contains("country"), "{last}");

    let sentences = [
        "I read the build script.",
        "It builds a release into the dist folder and writes an install script next to it.",
    ];
    for (i, text) in sentences.iter().enumerate() {
        let asked = Instant::now();
        let f = VoiceFrame::Control(Control::Speak {
            id: i as u32 + 1,
            text: (*text).into(),
            voice: None,
        });
        wr.write_all(&f.encode()).await.unwrap();
        let mut got = 0usize;
        let mut first_ms = None;
        loop {
            match next(&mut rd, &mut dec).await {
                VoiceFrame::Speech { pcm, .. } => {
                    first_ms.get_or_insert(asked.elapsed().as_secs_f64() * 1000.0);
                    got += pcm.len();
                }
                VoiceFrame::Event(VoiceEvent::Spoken { .. }) => break,
                VoiceFrame::Event(VoiceEvent::Error { message }) => panic!("{message}"),
                _ => {}
            }
        }
        let total = asked.elapsed().as_secs_f64() * 1000.0;
        let audio_ms = got as f64 / 48.0;
        println!(
            "spoke {:?}: first audio after {:.0} ms, {:.1} s of audio made in {:.1} s",
            text,
            first_ms.unwrap(),
            audio_ms / 1000.0,
            total / 1000.0
        );
    }
}

/// The next frame from dined.
async fn next(rd: &mut (impl tokio::io::AsyncRead + Unpin), dec: &mut VoiceDecoder) -> VoiceFrame {
    loop {
        if let Some(f) = dec.next_frame().unwrap() {
            return f;
        }
        let mut buf = [0u8; 16 * 1024];
        let n = tokio::time::timeout(Duration::from_secs(30), rd.read(&mut buf))
            .await
            .expect("a frame within 30 s")
            .unwrap();
        assert!(n > 0, "the voice stream ended");
        dec.push(&buf[..n]);
    }
}

/// The words of `wav` and when each ends, in ms, from the server's
/// `verbose_json` (whisper.cpp gives each word's times).
async fn word_ends(stt: &str, wav: &str) -> Vec<(String, f64)> {
    let boundary = "dine-live-words";
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\nverbose_json\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
    )
    .into_bytes();
    body.extend(std::fs::read(wav).unwrap());
    body.extend(format!("\r\n--{boundary}--\r\n").into_bytes());
    let reply = dine::speech::client_for(stt, Duration::from_secs(60))
        .await
        .unwrap()
        .post(format!("{stt}/audio/transcriptions"))
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&reply).unwrap();
    let mut out = Vec::new();
    for s in v["segments"].as_array().expect("segments") {
        for w in s["words"].as_array().expect("words: whisper.cpp's server") {
            let word = plain(w["word"].as_str().unwrap());
            if !word.is_empty() {
                out.push((word, w["end"].as_f64().unwrap() * 1000.0));
            }
        }
    }
    out
}

/// A word without case or punctuation, to compare.
fn plain(w: &str) -> String {
    w.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Dictation (a stream with `dictate`): the recording streamed in real time
/// with no turns, Stop after its last word. Prints, for each word, how long
/// after it was spoken it first showed. Needs only DINE_TEST_STT_URL (a
/// whisper.cpp server, for its word times) and DINE_TEST_WAV.
#[tokio::test]
#[ignore = "needs a real speech server"]
async fn dictation_through_a_real_speech_server_timed() {
    let (Ok(stt), Ok(wav)) = (
        std::env::var("DINE_TEST_STT_URL"),
        std::env::var("DINE_TEST_WAV"),
    ) else {
        panic!("set DINE_TEST_STT_URL and DINE_TEST_WAV");
    };
    let spoken = word_ends(&stt, &wav).await;
    let w = World::start();
    let d: &Dine = &w.d;
    let settings = VoiceSettings {
        machine: d.machine().await.id,
        listen: Some(ListenEngine {
            api: ListenApi::Transcriptions,
            url: stt,
            model: "base.en".into(),
            language: Some("en".into()),
        }),
        speak: SpeakEngine {
            api: SpeakApi::Browser,
            url: String::new(),
            model: String::new(),
            voice: String::new(),
        },
        end_of_turn_ms: None,
    };
    let r = d
        .request(Request::VoiceSet {
            settings: Some(settings),
        })
        .await;
    assert_eq!(r, Response::Ok);
    let audio = read_wav(&wav);
    let (_, end) = speech_span(&audio);
    let cut = audio[..(((end + 300) * 16) as usize).min(audio.len())].to_vec();

    let mut c = d.client().await;
    c.raw(&Request::VoiceStream { dictate: true })
        .await
        .unwrap();
    let (mut rd, mut wr) = tokio::io::split(c.into_stream());
    let t0 = Instant::now();
    let sender = tokio::spawn(async move {
        for (i, chunk) in cut.chunks(16 * CHUNK_MS as usize).enumerate() {
            tokio::time::sleep_until((t0 + Duration::from_millis(i as u64 * CHUNK_MS)).into())
                .await;
            let bytes: Vec<u8> = chunk.iter().flat_map(|x| x.to_le_bytes()).collect();
            wr.write_all(&VoiceFrame::Mic(bytes).encode())
                .await
                .unwrap();
        }
        let stopped = Instant::now();
        wr.write_all(&VoiceFrame::Control(Control::Finish).encode())
            .await
            .unwrap();
        (wr, stopped)
    });
    let mut dec = VoiceDecoder::default();
    let mut partials: Vec<(f64, String, String)> = Vec::new();
    let last = loop {
        let f = next(&mut rd, &mut dec).await;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        match f {
            VoiceFrame::Event(VoiceEvent::Partial { text, tail }) => {
                partials.push((ms, text, tail))
            }
            VoiceFrame::Event(VoiceEvent::Turn { text }) => break text,
            VoiceFrame::Event(VoiceEvent::Error { message }) => panic!("{message}"),
            _ => {}
        }
    };
    let (_wr, stopped) = sender.await.unwrap();
    let final_ms = stopped.elapsed().as_secs_f64() * 1000.0;
    for (ms, text, tail) in &partials {
        println!("{ms:>6.0} ms  {text:?}  (tail {tail:?})");
    }
    println!("final, {final_ms:.0} ms after Stop: {last:?}");
    // Each word's delay: from the end of its sound to the first partial
    // with it in its place, give or take a word (whisper may hear one word
    // as two, or "ask" as "asked").
    let mut delays = Vec::new();
    for (i, (word, end_ms)) in spoken.iter().enumerate() {
        let shown = partials.iter().find(|(_, text, _)| {
            let ws: Vec<String> = text
                .split_whitespace()
                .map(plain)
                .filter(|w| !w.is_empty())
                .collect();
            (i.saturating_sub(1)..=i + 1).any(|j| ws.get(j) == Some(word))
        });
        match shown {
            Some((ms, ..)) => {
                println!(
                    "{word:>12}: spoken by {end_ms:>5.0} ms, shown at {ms:>5.0} ms: {:>5.0} ms later",
                    ms - end_ms
                );
                delays.push(ms - end_ms);
            }
            None => {
                println!("{word:>12}: spoken by {end_ms:>5.0} ms, first shown in the final words")
            }
        }
    }
    let n = delays.len();
    assert!(
        n > spoken.len() / 2,
        "most words showed while speaking: {n} of {}",
        spoken.len()
    );
    println!(
        "{n} of {} words showed while speaking; delay median {:.0} ms, max {:.0} ms",
        spoken.len(),
        median(&mut delays.clone()),
        delays.iter().copied().fold(0.0, f64::max)
    );
    assert!(plain(&last).contains("country"), "{last}");
}
