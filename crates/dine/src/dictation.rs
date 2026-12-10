//! Dictation through an OpenAI-compatible `/audio/transcriptions` server
//! (docs/voice.md): the words show while the owner speaks. Every
//! `ASK_EVERY_MS` of new audio the words of the audio so far are asked for,
//! one request at a time; replies to an older request are dropped. Words two
//! replies in a row agree on are firm, the rest is a tail that may still
//! change. Stop asks once for the whole clip, and its words are final.

use crate::speech::level_db;
use dine_proto::voice::{MIC_RATE, VoiceEvent};

/// How much new audio waits for the next ask.
pub const ASK_EVERY_MS: usize = 800;
const MS: usize = MIC_RATE as usize / 1000;
/// The speech detector's step: 20 ms.
const STEP: usize = 20 * MS;
/// Speech this long means the owner has started: 60 ms.
const START_STEPS: u32 = 3;
/// Past this much audio since the last cut, the next ask is for the audio up
/// to a pause, whose words are then confirmed: each ask stays short.
const WINDOW_MS: usize = 20_000;

/// A request for the words of `audio`; `last`: the whole clip, after Stop.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub seq: u64,
    pub audio: Vec<i16>,
    pub last: bool,
}

/// One dictation: its audio, and what was asked and heard of it.
#[derive(Default)]
pub struct Dictating {
    audio: Vec<i16>,
    /// The room's noise, in dB (-60 at first), until the owner first speaks.
    floor_db: Option<f32>,
    voiced: u32,
    spoke: bool,
    /// Audio not yet looked at by the speech detector.
    unchecked: usize,
    /// How much audio there was at the last ask.
    asked_at: usize,
    seq: u64,
    /// The request waiting for its reply.
    waiting: Option<u64>,
    /// The newest ask answered, so an older reply is never shown over it.
    shown: u64,
    /// The words of the last reply shown.
    last_words: Vec<String>,
    /// Stop asked for the whole clip: no partial is shown after.
    stopped: bool,
    /// Where the audio still asked for starts: the last cut.
    start: usize,
    /// The confirmed words of the audio before `start`.
    confirmed: String,
    /// The ask for the audio up to a pause, and where that pause is.
    cutting: Option<(u64, usize)>,
}

impl Dictating {
    /// Takes the next piece of microphone audio; an ask when one is due.
    pub fn push(&mut self, pcm: &[i16]) -> Option<Ask> {
        self.audio.extend_from_slice(pcm);
        while !self.spoke && self.audio.len() - self.unchecked >= STEP {
            let s = &self.audio[self.unchecked..self.unchecked + STEP];
            self.unchecked += STEP;
            self.hear(level_db(s));
            if self.spoke {
                // The first ask comes ASK_EVERY_MS into the speech.
                self.asked_at = self.unchecked;
            }
        }
        self.due()
    }

    /// The speech detector: speech is 10 dB louder than the room's noise.
    fn hear(&mut self, db: f32) {
        let floor = *self.floor_db.get_or_insert(-60.0);
        let loud = db > (floor + 10.0).max(-50.0);
        self.voiced = if loud { self.voiced + 1 } else { 0 };
        self.spoke = self.voiced >= START_STEPS;
        // The room's noise: falls at once, rises slowly.
        self.floor_db = Some(match db < floor {
            true => db,
            false => floor + 0.05 * (db - floor).min(20.0),
        });
    }

    fn due(&mut self) -> Option<Ask> {
        if self.stopped
            || !self.spoke
            || self.waiting.is_some()
            || self.audio.len() - self.asked_at < ASK_EVERY_MS * MS
        {
            return None;
        }
        self.asked_at = self.audio.len();
        self.seq += 1;
        self.waiting = Some(self.seq);
        let mut end = self.audio.len();
        if end - self.start >= WINDOW_MS * MS {
            end = self.pause();
            self.cutting = Some((self.seq, end));
        }
        Some(Ask {
            seq: self.seq,
            audio: self.audio[self.start..end].to_vec(),
            last: false,
        })
    }

    /// The quietest 100 ms of the audio being asked for, past its first 2 s
    /// and before its last 0.5 s: where a cut splits no word.
    fn pause(&self) -> usize {
        let piece = 100 * MS;
        (self.start + 2000 * MS..self.audio.len() - 500 * MS)
            .step_by(piece)
            .min_by(|&a, &b| {
                level_db(&self.audio[a..a + piece]).total_cmp(&level_db(&self.audio[b..b + piece]))
            })
            .map_or(self.audio.len(), |a| a + piece / 2)
    }

    /// The reply to ask `seq`: its words, or None when it failed. What to
    /// show, and the next ask when one is due.
    pub fn answered(&mut self, seq: u64, text: Option<&str>) -> (Option<VoiceEvent>, Option<Ask>) {
        let words = text.map(spoken);
        let text = words.as_deref();
        if self.waiting == Some(seq) {
            self.waiting = None;
        }
        if let Some((asked, cut)) = self.cutting
            && asked == seq
        {
            self.cutting = None;
            if let Some(t) = text.filter(|_| !self.stopped) {
                self.confirmed = join(&self.confirmed, t);
                self.start = cut;
                self.last_words.clear();
            }
        }
        let shown = match text {
            // After Stop only the whole clip's words count.
            Some(_) if self.stopped && seq != self.seq => None,
            Some("") if !self.stopped => None,
            Some(t) if seq > self.shown => {
                self.shown = seq;
                Some(match self.stopped {
                    true => VoiceEvent::Turn {
                        text: t.trim().to_owned(),
                    },
                    false => self.partial(t),
                })
            }
            _ => None,
        };
        (shown, self.due())
    }

    /// The words of `t`, with the end not yet in the reply before it as the tail.
    fn partial(&mut self, t: &str) -> VoiceEvent {
        let words: Vec<String> = t.split_whitespace().map(str::to_owned).collect();
        let firm = words
            .iter()
            .zip(&self.last_words)
            .take_while(|(a, b)| same(a, b))
            .count();
        let tail = words[firm..].join(" ");
        self.last_words = words;
        let text = join(&self.confirmed, &self.last_words.join(" "));
        VoiceEvent::Partial { text, tail }
    }

    /// Stop: the ask for the whole clip, whose reply is the final words; None
    /// when the owner never spoke.
    pub fn finish(&mut self) -> Option<Ask> {
        if self.stopped || !self.spoke {
            return None;
        }
        self.stopped = true;
        self.seq += 1;
        self.waiting = Some(self.seq);
        Some(Ask {
            seq: self.seq,
            audio: std::mem::take(&mut self.audio),
            last: true,
        })
    }
}

/// `t` without the marks whisper puts for sounds that are not words, like
/// `[BLANK_AUDIO]` or `(wind blowing)`.
fn spoken(t: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in t.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether two words are the same but for case and punctuation.
fn same(a: &str, b: &str) -> bool {
    let plain = |w: &str| {
        w.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    plain(a) == plain(b)
}

fn join(a: &str, b: &str) -> String {
    [a.trim(), b.trim()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: usize = MIC_RATE as usize / 1000;

    fn speech(ms: usize) -> Vec<i16> {
        (0..ms * MS)
            .map(|i| ((i as f32 * 0.07).sin() * 8000.0) as i16)
            .collect()
    }

    fn silence(ms: usize) -> Vec<i16> {
        vec![0; ms * MS]
    }

    /// Pushes `audio` in 80 ms pieces, as the app sends it; the asks it made.
    fn feed(d: &mut Dictating, audio: &[i16]) -> Vec<Ask> {
        audio.chunks(80 * MS).filter_map(|c| d.push(c)).collect()
    }

    #[test]
    fn nothing_is_asked_before_the_owner_speaks_then_the_audio_so_far_every_800_ms_one_at_a_time() {
        let mut d = Dictating::default();
        assert!(feed(&mut d, &silence(3000)).is_empty());
        let asks = feed(&mut d, &speech(1000));
        assert_eq!(asks.len(), 1);
        // All the audio so far, asked 0.8 s into the speech.
        let at = asks[0].audio.len();
        assert!((3860 * MS..=3940 * MS).contains(&at), "{} ms", at / MS);
        assert!(!asks[0].last);
        // Still waiting for that reply: nothing more is asked.
        assert!(feed(&mut d, &speech(2000)).is_empty());
        let (_, next) = d.answered(asks[0].seq, Some("run the"));
        let next = next.expect("audio piled up while it waited: asked at once");
        assert_eq!(next.audio.len(), 6000 * MS);
    }

    fn partial(e: Option<VoiceEvent>) -> (String, String) {
        match e {
            Some(VoiceEvent::Partial { text, tail }) => (text, tail),
            e => panic!("not a partial: {e:?}"),
        }
    }

    /// Asks `d` again after more speech, answering the last ask with `words`.
    fn reply(d: &mut Dictating, words: &str) -> Option<VoiceEvent> {
        let ask = feed(d, &speech(900)).pop().expect("an ask");
        d.answered(ask.seq, Some(words)).0
    }

    #[test]
    fn words_two_replies_agree_on_are_firm_and_the_rest_is_a_tail_that_may_change() {
        let mut d = Dictating::default();
        assert_eq!(
            partial(reply(&mut d, "run the")),
            ("run the".into(), "run the".into())
        );
        assert_eq!(
            partial(reply(&mut d, "run the test")),
            ("run the test".into(), "test".into())
        );
        assert_eq!(
            partial(reply(&mut d, "run the tests and")),
            ("run the tests and".into(), "tests and".into())
        );
        assert_eq!(
            partial(reply(&mut d, "run the tests and push")),
            ("run the tests and push".into(), "push".into())
        );
    }

    #[test]
    fn a_reply_to_an_older_ask_is_dropped() {
        let mut d = Dictating::default();
        let ask = feed(&mut d, &speech(900)).pop().unwrap();
        let last = d.finish().expect("the whole clip");
        assert!(last.last);
        assert_eq!(d.answered(ask.seq, Some("run")).0, None);
        assert_eq!(
            d.answered(last.seq, Some("run the tests")).0,
            Some(VoiceEvent::Turn {
                text: "run the tests".into()
            })
        );
    }

    #[test]
    fn past_20_s_the_words_up_to_a_pause_are_confirmed_and_only_the_audio_after_it_is_asked_for() {
        let mut d = Dictating::default();
        let mut audio = speech(12_000);
        audio.extend(silence(400));
        audio.extend(speech(9_000));
        let mut asks: Vec<Ask> = Vec::new();
        let mut shown = Vec::new();
        let (mut pushed, mut cut_seen) = (0, false);
        for c in audio.chunks(80 * MS) {
            pushed += c.len();
            let Some(a) = d.push(c) else { continue };
            // The first ask for less than all the audio is the cut at the pause.
            let words = match (cut_seen, a.audio.len() < pushed) {
                (false, true) => "up to the pause",
                (true, _) => "after it",
                (false, false) => "up to the",
            };
            cut_seen |= a.audio.len() < pushed;
            shown.push(d.answered(a.seq, Some(words)).0);
            asks.push(a);
        }
        let i = asks
            .windows(2)
            .position(|w| w[1].audio.len() < w[0].audio.len())
            .expect("a cut")
            + 1;
        let cut = asks[i].audio.len() / MS;
        assert!(
            (12_000..=12_400).contains(&cut),
            "cut at {cut} ms, not in the pause"
        );
        // Asked once the audio passed 20 s: the ask before was just short of it.
        assert!(asks[i - 1].audio.len() >= 19_000 * MS);
        assert!(asks[i + 1].audio.len() < 10_000 * MS);
        // The first reply after the cut is all tail: nothing has agreed with it yet.
        assert_eq!(
            partial(shown.pop().unwrap()),
            ("up to the pause after it".into(), "after it".into())
        );
        let last = d.finish().unwrap();
        assert_eq!(last.audio.len(), audio.len());
    }

    #[test]
    fn stop_before_any_speech_asks_nothing() {
        let mut d = Dictating::default();
        feed(&mut d, &silence(2000));
        assert_eq!(d.finish(), None);
    }

    #[test]
    fn whispers_marks_for_sounds_that_are_not_words_are_left_out() {
        let mut d = Dictating::default();
        assert_eq!(reply(&mut d, " [BLANK_AUDIO]"), None);
        assert_eq!(
            partial(reply(&mut d, "(wind blowing) run the [MUSIC] tests")).0,
            "run the tests"
        );
        let last = d.finish().unwrap();
        assert_eq!(
            d.answered(last.seq, Some("run the tests [BLANK_AUDIO]")).0,
            Some(VoiceEvent::Turn {
                text: "run the tests".into()
            })
        );
    }

    #[test]
    fn words_differing_only_in_case_or_punctuation_agree() {
        let mut d = Dictating::default();
        reply(&mut d, "And so my fellow Americans.");
        assert_eq!(
            partial(reply(&mut d, "and so my fellow Americans, ask")).1,
            "ask"
        );
    }
}
