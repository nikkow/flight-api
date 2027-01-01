//! Voice messages: who may speak in the cockpit, when, and what is kept to be heard again.

pub mod chime;
pub mod level;
mod mp3;
#[cfg(windows)]
pub mod output;
pub mod sound;
pub mod wav;

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::api::board::Board;
use crate::clock::{Utc, local_time};
use chime::Chime;
use sound::Sound;

/// How often to look whether the output is still plugged in.
const LOOK_EVERY: Duration = Duration::from_secs(5);
/// Between the chime and the message.
const PAUSE_MS: u32 = 120;

/// Where the sound comes out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// What Windows knows it by, whatever is plugged in beside it.
    pub id: String,
    /// What people know it by.
    pub name: String,
}

/// What the settings say of the messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choices {
    pub is_on: bool,
    pub chime: Chime,
    /// The one of Windows when there is none.
    pub output: Option<Output>,
    /// Out of 100.
    pub volume: u8,
}

/// What plays the sounds.
pub trait Player: Send + Sync {
    /// Whether the output is plugged in.
    fn has(&self, output: Option<&Output>) -> bool;

    /// Plays `sound` to its end, or until `stop` is set, and calls `started` once it is heard.
    ///
    /// # Errors
    /// When the output is missing, or goes away meanwhile.
    fn play(&self, sound: &Sound, output: Option<&Output>, stop: &AtomicBool, started: &mut dyn FnMut()) -> io::Result<()>;
}

/// Why a message is not played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Off,
    NoFlight,
    Busy,
    NoOutput,
}

impl Refusal {
    /// As the API tells it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "messages_off",
            Self::NoFlight => "no_flight",
            Self::Busy => "busy",
            Self::NoOutput => "no_output",
        }
    }
}

/// What the window shows of the messages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Off,
    Empty,
    Playing {
        since: Instant,
        length: Duration,
    },
    /// A message to hear again, and the hour and minute it came.
    Last(u16, u16),
}

/// The messages of the cockpit, shared between the clients that send them and the window.
pub struct Voice {
    board: Arc<Board>,
    player: Box<dyn Player>,
    /// Called when [`Voice::view`] may have changed.
    changed: Box<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
}

struct State {
    choices: Choices,
    has_output: bool,
    looked_at: Option<Instant>,
    playing: Option<Playing>,
    last: Option<Last>,
    count: u32,
}

struct Playing {
    what: What,
    /// `None` until it is heard.
    since: Option<Instant>,
    length: Duration,
    stop: Arc<AtomicBool>,
}

#[derive(Clone, PartialEq, Eq)]
enum What {
    /// A message, by its name.
    Message(String),
    Replay,
    /// The chime alone, from the settings.
    Trial,
}

struct Last {
    sound: Arc<Sound>,
    at: (u16, u16),
}

impl Voice {
    /// Refuses everything until [`Voice::follow`] says otherwise.
    pub fn new(board: Arc<Board>, player: Box<dyn Player>, changed: Box<dyn Fn() + Send + Sync>) -> Arc<Self> {
        let choices = Choices {
            is_on: false,
            chime: Chime::None,
            output: None,
            volume: 0,
        };
        Arc::new(Self {
            board,
            player,
            changed,
            state: Mutex::new(State {
                choices,
                has_output: false,
                looked_at: None,
                playing: None,
                last: None,
                count: 0,
            }),
        })
    }

    /// Follows the settings. Turned off, the messages stop at once and are forgotten.
    pub fn follow(&self, choices: Choices) {
        let mut state = self.state();
        if !choices.is_on {
            state.last = None;
            state.stop();
        }
        state.choices = choices;
        state.looked_at = None;
        drop(state);
        self.refresh();
        (self.changed)();
    }

    /// Looks again at what depends on the flight and on the output. Called every second.
    pub fn refresh(&self) {
        let has_flight = self.board.has_flight();
        let mut state = self.state();
        let is_forgotten = !has_flight && state.last.take().is_some();
        // Nobody can speak: what is plugged in does not matter.
        if state.choices.is_on && has_flight && state.looked_at.is_none_or(|at| at.elapsed() >= LOOK_EVERY) {
            self.look(&mut state);
        }
        self.tell(&state);
        drop(state);
        if is_forgotten {
            (self.changed)();
        }
    }

    /// Whether a message would be played now.
    ///
    /// # Errors
    /// Why it would not.
    pub fn check(&self) -> Result<(), Refusal> {
        let mut state = self.state();
        self.look(&mut state);
        self.refusal(&state).map_or(Ok(()), Err)
    }

    /// The same, as the API tells it.
    pub fn ready(&self) -> Value {
        ready(self.check().err())
    }

    /// Plays a message after the chime. Returns its name once it is heard.
    ///
    /// # Errors
    /// Why it is not played.
    pub fn receive(self: &Arc<Self>, sound: Sound) -> Result<String, Refusal> {
        let mut state = self.state();
        self.look(&mut state);
        if let Some(refusal) = self.refusal(&state) {
            return Err(refusal);
        }
        state.count += 1;
        let id = format!("m-{}-{}", Utc::now().compact(), state.count);
        let sound = Arc::new(sound);
        let choices = state.choices.clone();
        let heard = self.start(state, What::Message(id.clone()), Arc::clone(&sound), choices);
        heard.recv().map_err(|_| Refusal::NoOutput)?;
        let mut state = self.state();
        // Turned off at this very moment: nothing is kept.
        if state.choices.is_on {
            state.last = Some(Last { sound, at: local_time() });
        }
        drop(state);
        (self.changed)();
        Ok(id)
    }

    /// Plays the last message again, without the chime.
    pub fn replay(self: &Arc<Self>) {
        let state = self.state();
        let sound = state.last.as_ref().map(|last| Arc::clone(&last.sound));
        if let Some(sound) = sound.filter(|_| state.playing.is_none()) {
            let choices = Choices {
                chime: Chime::None,
                ..state.choices.clone()
            };
            self.start(state, What::Replay, sound, choices);
        }
    }

    /// Plays the chime alone, as `choices` say before they are kept.
    pub fn try_out(self: &Arc<Self>, choices: Choices) {
        let state = self.state();
        if state.playing.is_none() {
            let nothing = Sound {
                rate: 48_000,
                samples: Vec::new(),
            };
            self.start(state, What::Trial, Arc::new(nothing), choices);
        }
    }

    /// Cuts what is being played.
    pub fn stop(&self) {
        self.state().stop();
    }

    /// What the window shows.
    pub fn view(&self) -> View {
        let state = self.state();
        let playing = state.playing.as_ref().filter(|playing| playing.what != What::Trial);
        match (playing, &state.last) {
            _ if !state.choices.is_on => View::Off,
            (
                Some(Playing {
                    since: Some(since), length, ..
                }),
                _,
            ) => View::Playing {
                since: *since,
                length: *length,
            },
            (_, Some(last)) => View::Last(last.at.0, last.at.1),
            _ => View::Empty,
        }
    }

    // Plays on a thread of its own. What is returned is told once it is heard, and closed when it never is.
    fn start(self: &Arc<Self>, mut state: MutexGuard<'_, State>, what: What, sound: Arc<Sound>, choices: Choices) -> Receiver<()> {
        let (sender, heard) = sync_channel(1);
        let stop: Arc<AtomicBool> = Arc::default();
        state.playing = Some(Playing {
            what: what.clone(),
            since: None,
            length: Duration::ZERO,
            stop: Arc::clone(&stop),
        });
        self.tell(&state);
        drop(state);
        let voice = Arc::clone(self);
        let playing = thread::Builder::new().spawn(move || {
            let whole = mixed(&sound, &choices);
            let mut started = || {
                voice.heard(whole.length());
                let _ = sender.try_send(());
            };
            let played = voice.player.play(&whole, choices.output.as_ref(), &stop, &mut started);
            voice.end(&what, played.is_ok(), stop.load(Ordering::Relaxed));
        });
        if playing.is_err() {
            self.end(&What::Trial, false, false);
        }
        heard
    }

    fn heard(&self, length: Duration) {
        if let Some(playing) = &mut self.state().playing {
            playing.since = Some(Instant::now());
            playing.length = length;
        }
        (self.changed)();
    }

    fn end(&self, what: &What, is_whole: bool, is_stopped: bool) {
        let mut state = self.state();
        let was_heard = state.playing.take().is_some_and(|playing| playing.since.is_some());
        if let What::Message(id) = what
            && was_heard
        {
            let reason = match (is_whole, is_stopped) {
                (_, true) => Some("stopped"),
                (false, _) => Some(Refusal::NoOutput.name()),
                _ => None,
            };
            let status = if reason.is_none() { "played" } else { "failed" };
            self.board.tell_end(&json!({ "id": id, "status": status, "reason": reason }));
        }
        self.look(&mut state);
        self.tell(&state);
        drop(state);
        (self.changed)();
    }

    fn look(&self, state: &mut State) {
        // Windows loads what it needs for the sound the first time: not for those who never use it.
        state.has_output = state.choices.is_on && self.player.has(state.choices.output.as_ref());
        state.looked_at = Some(Instant::now());
    }

    fn refusal(&self, state: &State) -> Option<Refusal> {
        match state {
            _ if !state.choices.is_on => Some(Refusal::Off),
            _ if !self.board.has_flight() => Some(Refusal::NoFlight),
            State { playing: Some(_), .. } => Some(Refusal::Busy),
            _ if !state.has_output => Some(Refusal::NoOutput),
            _ => None,
        }
    }

    fn tell(&self, state: &State) {
        self.board.tell_ready(ready(self.refusal(state)));
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn stop(&self) {
        if let Some(playing) = &self.playing {
            playing.stop.store(true, Ordering::Relaxed);
        }
    }
}

/// Whether a message would be played, as the API tells it.
pub fn ready(refusal: Option<Refusal>) -> Value {
    json!({ "ready": refusal.is_none(), "reason": refusal.map(Refusal::name) })
}

// The chime, then the message, both as loud as asked.
fn mixed(sound: &Sound, choices: &Choices) -> Sound {
    // The ear hears half of the force as much more than half.
    let volume = (f32::from(choices.volume) / 100.0).powi(2);
    let mut samples = choices.chime.samples(sound.rate);
    level::amplify(&mut samples, volume);
    if !samples.is_empty() {
        samples.resize(samples.len() + (sound.rate * PAUSE_MS / 1_000) as usize, 0);
    }
    let start = samples.len();
    samples.extend(&sound.samples);
    level::amplify(&mut samples[start..], volume * level::gain(&sound.samples, sound.rate));
    Sound { rate: sound.rate, samples }
}

#[cfg(test)]
pub mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::live::Live;
    use crate::reading::tests::parked;
    use crate::track::Change;

    /// Plays nothing, until told to end.
    #[derive(Default)]
    pub struct Fake {
        pub is_unplugged: AtomicBool,
        pub is_over: AtomicBool,
        pub played: AtomicUsize,
    }

    impl Player for Arc<Fake> {
        fn has(&self, _: Option<&Output>) -> bool {
            !self.is_unplugged.load(Ordering::Relaxed)
        }

        fn play(&self, sound: &Sound, output: Option<&Output>, stop: &AtomicBool, started: &mut dyn FnMut()) -> io::Result<()> {
            self.played.store(sound.samples.len(), Ordering::Relaxed);
            started();
            while !stop.load(Ordering::Relaxed) && !self.is_over.load(Ordering::Relaxed) {
                if !self.has(output) {
                    return Err(io::ErrorKind::NotFound.into());
                }
                thread::sleep(Duration::from_millis(1));
            }
            Ok(())
        }
    }

    pub fn choices() -> Choices {
        Choices {
            is_on: true,
            chime: Chime::None,
            output: None,
            volume: 100,
        }
    }

    pub fn fly(board: &Board) {
        let mut live = Live::default();
        let change = live.observe(0, Some(&parked()), None);
        board.publish(&live, change);
    }

    pub fn land(board: &Board) {
        board.publish(&Live::default(), Change::None);
    }

    fn sound() -> Sound {
        Sound {
            rate: 16_000,
            samples: vec![1_000; 16_000],
        }
    }

    fn cockpit() -> (Arc<Voice>, Arc<Fake>, Arc<Board>) {
        let (board, player) = (Arc::new(Board::default()), Arc::new(Fake::default()));
        let voice = Voice::new(Arc::clone(&board), Box::new(Arc::clone(&player)), Box::new(|| {}));
        voice.follow(choices());
        fly(&board);
        (voice, player, board)
    }

    fn wait_for(what: impl Fn() -> bool) {
        let start = Instant::now();
        while !what() {
            assert!(start.elapsed() < Duration::from_secs(5), "never came");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn plays_a_message_then_keeps_it() {
        let (voice, player, board) = cockpit();
        let (_, events) = board.listen();
        assert_eq!(voice.view(), View::Empty);
        let id = voice.receive(sound()).unwrap();
        assert!(matches!(voice.view(), View::Playing { length, .. } if length == Duration::from_secs(1)));
        assert_eq!(voice.receive(sound()), Err(Refusal::Busy));
        player.is_over.store(true, Ordering::Relaxed);
        wait_for(|| matches!(voice.view(), View::Last(..)));
        let told: String = events.try_iter().map(|event| event.text().to_owned()).collect();
        assert!(told.contains("{\"ready\":false,\"reason\":\"busy\"}"), "{told}");
        let end = format!("event: message\ndata: {{\"id\":\"{id}\",\"reason\":null,\"status\":\"played\"}}");
        assert!(told.contains(&end), "{told}");
        assert!(told.ends_with("{\"ready\":true,\"reason\":null}\n\n"), "{told}");
        assert_ne!(voice.receive(sound()).unwrap(), id);
    }

    #[test]
    fn says_why_nobody_can_speak() {
        let (voice, player, board) = cockpit();
        player.is_unplugged.store(true, Ordering::Relaxed);
        assert_eq!(voice.receive(sound()), Err(Refusal::NoOutput));
        land(&board);
        assert_eq!(voice.receive(sound()), Err(Refusal::NoFlight));
        voice.follow(Choices { is_on: false, ..choices() });
        assert_eq!(voice.receive(sound()), Err(Refusal::Off));
        assert_eq!(voice.ready(), json!({"ready": false, "reason": "messages_off"}));
    }

    #[test]
    fn tells_when_a_message_is_cut() {
        for unplugs in [false, true] {
            let (voice, player, board) = cockpit();
            let (_, events) = board.listen();
            voice.receive(sound()).unwrap();
            if unplugs {
                player.is_unplugged.store(true, Ordering::Relaxed)
            } else {
                voice.stop()
            }
            wait_for(|| matches!(voice.view(), View::Last(..)));
            let told: String = events.try_iter().map(|event| event.text().to_owned()).collect();
            let reason = if unplugs { "no_output" } else { "stopped" };
            assert!(told.contains(&format!("\"reason\":\"{reason}\",\"status\":\"failed\"")), "{told}");
        }
    }

    #[test]
    fn plays_the_last_message_again_without_a_word_to_the_clients() {
        let (voice, player, board) = cockpit();
        voice.replay();
        assert_eq!(voice.view(), View::Empty);
        voice.receive(sound()).unwrap();
        player.is_over.store(true, Ordering::Relaxed);
        wait_for(|| matches!(voice.view(), View::Last(..)));
        player.is_over.store(false, Ordering::Relaxed);
        let (_, events) = board.listen();
        voice.replay();
        wait_for(|| matches!(voice.view(), View::Playing { .. }));
        voice.stop();
        wait_for(|| matches!(voice.view(), View::Last(..)));
        let told: String = events.try_iter().map(|event| event.text().to_owned()).collect();
        assert!(!told.contains("event: message\n"), "{told}");
    }

    #[test]
    fn forgets_the_message_with_the_flight_or_when_turned_off() {
        let (voice, player, board) = cockpit();
        player.is_over.store(true, Ordering::Relaxed);
        let receive = || {
            voice.receive(sound()).unwrap();
            wait_for(|| matches!(voice.view(), View::Last(..)));
        };
        receive();
        land(&board);
        voice.refresh();
        assert_eq!(voice.view(), View::Empty);
        fly(&board);
        receive();
        voice.follow(Choices { is_on: false, ..choices() });
        assert_eq!(voice.view(), View::Off);
        voice.follow(choices());
        assert_eq!(voice.view(), View::Empty);
    }

    #[test]
    fn tries_the_chime_out_of_a_flight_and_before_it_is_kept() {
        let (voice, player, board) = cockpit();
        land(&board);
        voice.follow(Choices { is_on: false, ..choices() });
        let chime = Chime::Double;
        voice.try_out(Choices { chime, ..choices() });
        wait_for(|| player.played.load(Ordering::Relaxed) > chime.samples(48_000).len());
        assert_eq!(voice.view(), View::Off);
        assert_eq!(voice.state().choices.chime, Chime::None);
    }

    #[test]
    fn puts_the_chime_before_the_message() {
        let choices = Choices {
            chime: Chime::Single,
            volume: 50,
            ..choices()
        };
        let whole = mixed(&sound(), &choices);
        let chime = Chime::Single.samples(16_000).len() + 1_920;
        assert_eq!(whole.samples.len(), chime + 16_000);
        // A quarter of the force wanted of a voice.
        assert!((1_100..1_200).contains(&whole.samples[chime + 10]), "{}", whole.samples[chime + 10]);
    }
}
