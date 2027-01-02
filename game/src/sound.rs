//! Звуки пульта: однобитные, как у PC speaker. Динамик либо включён, либо выключен, громкости у него нет.
//!
//! Мелодии короткие и у каждого события свои. Играет их отдельный поток: пульт никогда не ждёт звука, а если играть
//! не на чем, просто молчит.

use std::time::Duration;

use world::{CityNews, Gossip, News, Threat};

use crate::game::Heard;
use crate::settings::Volume;

/// Что звучит. Порядок важен: если за кадр случилось несколько событий, слышно последнее по списку.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cue {
    /// Чужой разговор в эфире.
    Static,
    /// Объявление Цереры.
    Announcement,
    Accepted,
    /// Погрузка, выгрузка, заправка.
    Work,
    Refused,
    Done,
    Landing,
    Launch,
    Telescope,
    Coin,
    Hello,
    // Отсюда начинаются тревоги.
    Trouble,
    Broken,
    Shot,
    Raid,
    Oxygen,
    Death,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Note {
    /// Частота, Гц, и длительность, мс.
    Tone(u32, u32),
    /// Шум: случайные щелчки с такой частотой.
    Noise(u32, u32),
    Rest(u32),
}

impl Cue {
    /// Каким звуком отметить событие.
    pub fn of(heard: &Heard) -> Option<Cue> {
        let news = match heard {
            Heard::Chatter("Эфир", _) => return Some(Cue::Static),
            Heard::Chatter("Церера", _) => return Some(Cue::Announcement),
            Heard::Chatter(..) => return None,
            Heard::News(news) => news,
        };
        Some(match news {
            News::Accepted { .. } => Cue::Accepted,
            News::Departed { .. } | News::TurnedBack { .. } => Cue::Launch,
            News::Arrived { .. } => Cue::Landing,
            News::Refueled { .. }
            | News::Transferred { .. }
            | News::Drained { .. }
            | News::Loaded { .. }
            | News::Unloaded { .. }
            | News::Dumped { .. }
            | News::Mined { .. }
            | News::Bought { .. } => Cue::Work,
            News::Sold { .. } => Cue::Coin,
            News::Done { .. }
            | News::CycleDone { .. }
            | News::Repaired { .. }
            | News::Charged { .. }
            | News::Helped { .. }
            | News::Printed { .. }
            | News::EngineAdded { .. }
            | News::Upgraded { .. }
            | News::Refitted { .. } => Cue::Done,
            News::HelpComing { .. }
            | News::HelpCame
            | News::HelpRefueled { .. }
            | News::Introduced { .. } => Cue::Hello,
            News::RockSeen { .. }
            | News::SpectrumTaken { .. }
            | News::RockGone { .. }
            | News::BodySeen { .. }
            | News::HeatSeen { .. }
            | News::Surveyed { .. } => Cue::Telescope,
            News::City(CityNews::Promo(_)) => Cue::Coin,
            News::City(_) => Cue::Announcement,
            News::Neighbour { what, .. } => match what {
                Gossip::Asks(_) | Gossip::Reminds { .. } => Cue::Trouble,
                Gossip::Died { .. } => Cue::Broken,
                Gossip::Gave | Gossip::BoughtHarvester | Gossip::Robbed => Cue::Static,
                _ => Cue::Hello,
            },
            News::AidGiven { .. } => Cue::Done,
            News::LowReturnFuel { .. }
            | News::Exhausted { .. }
            | News::Failed { .. }
            | News::RepeatStopped { .. }
            | News::ProcessorStarved
            | News::Searching { .. } => Cue::Trouble,
            News::Broken { .. } | News::BatteryDead { .. } => Cue::Broken,
            News::OxygenLow { .. } => Cue::Oxygen,
            News::TargetConfirmed => Cue::Accepted,
            News::Threat(Threat::Hurry) => Cue::Raid,
            // Здесь в ту же секунду звучит радар, модуль или сам выстрел.
            News::Threat(_) | News::GaveUp => return None,
            News::HoldingFire { .. } => Cue::Trouble,
            News::Cast { .. } => Cue::Done,
            News::Captured { .. } => Cue::Coin,
            News::RaidFled | News::RaidOutrun | News::AmbushEscaped { .. } | News::AmbushRepelled { .. } => {
                Cue::Hello
            }
            News::LootDropped { .. } => Cue::Work,
            News::Lasers { .. } | News::Slug { .. } => Cue::Shot,
            News::PirateNotice | News::Yielded { .. } => Cue::Trouble,
            News::TheyHit { .. }
            | News::HitOurselves { .. }
            | News::Plundered { .. }
            | News::Robbed { .. }
            | News::Stolen { .. } => Cue::Broken,
            News::ColdRock { .. }
            | News::StrangerSeen { .. }
            | News::StrangerBrakes { .. }
            | News::Boarding { .. }
            | News::Ambushed { .. } => Cue::Raid,
            News::Suffocated | News::Killed => Cue::Death,
        })
    }

    pub fn is_alarm(self) -> bool {
        self >= Cue::Trouble
    }

    pub fn allowed(self, volume: Volume) -> bool {
        match volume {
            Volume::All => true,
            Volume::Alarms => self.is_alarm(),
            Volume::Silence => false,
        }
    }

    fn tune(self) -> &'static [Note] {
        use Note::*;
        match self {
            Cue::Static => &[Noise(5000, 40), Rest(30), Noise(3000, 70)],
            Cue::Announcement => &[Tone(659, 110), Tone(523, 170)],
            Cue::Accepted => &[Tone(1200, 25), Rest(25), Tone(1600, 25)],
            Cue::Work => &[Noise(700, 25), Rest(50), Noise(500, 35)],
            Cue::Refused => &[Tone(180, 90)],
            Cue::Done => &[Tone(784, 50), Tone(1047, 90)],
            Cue::Landing => &[Noise(1600, 90), Noise(900, 110), Noise(400, 130), Tone(110, 40)],
            Cue::Launch => &[Noise(400, 120), Noise(900, 110), Noise(1800, 110), Noise(3500, 160)],
            Cue::Telescope => &[Tone(1319, 40), Rest(40), Tone(1568, 40), Rest(40), Tone(2093, 70)],
            Cue::Coin => &[Tone(988, 60), Tone(1319, 200)],
            Cue::Hello => &[Tone(523, 80), Tone(659, 80), Tone(784, 80), Tone(1047, 160)],
            Cue::Trouble => &[Tone(330, 120), Rest(40), Tone(247, 200)],
            Cue::Broken => &[Noise(1200, 80), Tone(311, 110), Tone(233, 110), Tone(156, 240)],
            Cue::Shot => &[Noise(6000, 30), Noise(1500, 60), Tone(90, 90)],
            Cue::Raid => {
                &[Tone(740, 90), Rest(50), Tone(740, 90), Rest(50), Tone(740, 90), Rest(90), Tone(494, 320)]
            }
            Cue::Oxygen => &[
                Tone(880, 130),
                Tone(587, 130),
                Tone(880, 130),
                Tone(587, 130),
                Tone(880, 130),
                Tone(587, 200),
            ],
            Cue::Death => &[Tone(440, 220), Tone(349, 220), Tone(262, 260), Tone(175, 320), Tone(87, 700)],
        }
    }
}

/// Прямоугольная волна: `true` – мембрана вперёд, `false` – назад, `None` – динамик выключен.
fn wave(tune: &[Note], rate: u32) -> Vec<Option<bool>> {
    let mut samples = Vec::new();
    // Сдвиговый регистр, как в старых приставках.
    let mut register: u16 = 0xACE1;
    for note in tune {
        let (Note::Tone(_, length) | Note::Noise(_, length) | Note::Rest(length)) = *note;
        for index in 0..rate * length / 1000 {
            let halves = |hz: u32| u64::from(index) * u64::from(hz) * 2 / u64::from(rate);
            samples.push(match *note {
                Note::Rest(_) => None,
                Note::Tone(hz, _) => Some(halves(hz) % 2 == 0),
                Note::Noise(hz, _) => {
                    if index > 0 && halves(hz) != (u64::from(index) - 1) * u64::from(hz) * 2 / u64::from(rate)
                    {
                        let bit = (register ^ (register >> 2) ^ (register >> 3) ^ (register >> 5)) & 1;
                        register = (register >> 1) | (bit << 15);
                    }
                    Some(register & 1 == 1)
                }
            });
        }
    }
    samples
}

/// Размах волны от полного. Прямоугольная волна резкая, громче не надо.
const LOUDNESS: f32 = 0.06;

fn level(sample: Option<bool>) -> f32 {
    sample.map_or(0.0, |forward| if forward { LOUDNESS } else { -LOUDNESS })
}

/// Спокойные звуки – не чаще: на ×3600 событий слишком много.
const CALM_GAP: Duration = Duration::from_secs(1);

/// Динамик пульта.
pub struct Beeper {
    speaker: output::Speaker,
    /// Когда звучал прошлый, от запуска игры.
    last: Option<Duration>,
}

impl Beeper {
    pub fn new() -> Beeper {
        Beeper { speaker: output::Speaker::new(), last: None }
    }

    /// Последний звук сыграть не удалось.
    pub fn is_mute(&self) -> bool {
        self.speaker.is_mute()
    }

    /// `now` – сколько времени прошло с запуска.
    pub fn play(&mut self, cue: Cue, now: Duration) {
        if is_due(cue, self.last, now) {
            self.last = Some(now);
            self.speaker.play(cue);
        }
    }
}

fn is_due(cue: Cue, last: Option<Duration>, now: Duration) -> bool {
    cue.is_alarm() || last.is_none_or(|last| now.saturating_sub(last) >= CALM_GAP)
}

/// Играет в отдельном потоке: пульт никогда не ждёт звука.
#[cfg(not(target_arch = "wasm32"))]
mod thread {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{SyncSender, sync_channel};

    use super::{Cue, output};

    pub struct Speaker {
        queue: SyncSender<Cue>,
        mute: Arc<AtomicBool>,
    }

    impl Speaker {
        pub fn new() -> Speaker {
            let (queue, tunes) = sync_channel::<Cue>(3);
            let mute = Arc::new(AtomicBool::new(false));
            let failed = mute.clone();
            std::thread::spawn(move || {
                for cue in tunes {
                    failed.store(output::play(cue.tune()).is_err(), Ordering::Relaxed);
                }
            });
            Speaker { queue, mute }
        }

        pub fn is_mute(&self) -> bool {
            self.mute.load(Ordering::Relaxed)
        }

        pub fn play(&self, cue: Cue) {
            // Очередь полна – значит, и так слышно достаточно.
            let _ = self.queue.try_send(cue);
        }
    }
}

/// Браузер: Web Audio. Играть он разрешает только после первого нажатия, до него звука просто нет.
#[cfg(target_arch = "wasm32")]
mod output {
    use wasm_bindgen::JsValue;
    use web_sys::AudioContext;

    use super::{Cue, level, wave};

    const RATE: u32 = 44_100;

    pub struct Speaker(Option<AudioContext>);

    impl Speaker {
        pub fn new() -> Speaker {
            Speaker(None)
        }

        pub fn is_mute(&self) -> bool {
            false
        }

        pub fn play(&mut self, cue: Cue) {
            // Без звука играть можно, поэтому об ошибке молчим.
            let _ = self.sound(cue);
        }

        fn sound(&mut self, cue: Cue) -> Result<(), JsValue> {
            if self.0.is_none() {
                self.0 = Some(AudioContext::new()?);
            }
            let Some(context) = &self.0 else { return Ok(()) };
            if context.state() == web_sys::AudioContextState::Suspended {
                // Ждать разрешения незачем: звук, который опоздал, не нужен.
                let _ = context.resume()?;
            }
            let samples: Vec<f32> = wave(cue.tune(), RATE).into_iter().map(level).collect();
            let buffer = context.create_buffer(1, samples.len() as u32, RATE as f32)?;
            buffer.copy_to_channel(&samples, 0)?;
            let source = context.create_buffer_source()?;
            source.set_buffer(Some(&buffer));
            source.connect_with_audio_node(&context.destination())?;
            source.start()
        }
    }
}

/// Mac и Windows: прямо в звуковую карту.
#[cfg(any(windows, target_os = "macos"))]
mod output {
    pub use super::thread::Speaker;

    use std::sync::mpsc::channel;
    use std::time::Duration;

    use cpal::SampleFormat;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    use super::{Note, level, wave};

    pub fn play(tune: &[Note]) -> Result<(), String> {
        let device = cpal::default_host().default_output_device().ok_or("нет звуковой карты")?;
        let config = device.default_output_config().map_err(|error| error.to_string())?;
        if config.sample_format() != SampleFormat::F32 {
            return Err(format!("непривычный формат звука: {}", config.sample_format()));
        }
        let config = config.config();
        let channels = usize::from(config.channels).max(1);
        let samples = wave(tune, config.sample_rate);
        let length = Duration::from_secs_f64(samples.len() as f64 / f64::from(config.sample_rate));
        let mut samples = samples.into_iter();
        let (done, finished) = channel();
        let stream = device
            .build_output_stream(
                config,
                move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    for frame in out.chunks_mut(channels) {
                        let sample = samples.next();
                        if sample.is_none() {
                            let _ = done.send(());
                        }
                        frame.fill(level(sample.flatten()));
                    }
                },
                |_| {},
                None,
            )
            .map_err(|error| error.to_string())?;
        stream.play().map_err(|error| error.to_string())?;
        // Карта может и замолчать навсегда, например если компьютер спит.
        finished.recv_timeout(length + Duration::from_secs(2)).map_err(|error| error.to_string())?;
        // То, что карта взяла, но ещё не сыграла.
        std::thread::sleep(Duration::from_millis(120));
        Ok(())
    }
}

/// Остальные системы: через `aplay` из alsa-utils или `play` из sox.
#[cfg(not(any(windows, target_os = "macos", target_arch = "wasm32")))]
mod output {
    pub use super::thread::Speaker;

    use std::io::Write;
    use std::process::{Command, Stdio};

    use super::{Note, level, wave};

    const RATE: u32 = 22_050;
    const PLAYERS: [(&str, &str); 2] = [
        ("aplay", "-q -t raw -f S16_LE -c 1 -r 22050 -"),
        ("play", "-q -t raw -e signed-integer -b 16 --endian little -c 1 -r 22050 -"),
    ];

    pub fn play(tune: &[Note]) -> Result<(), String> {
        let sound: Vec<u8> = wave(tune, RATE)
            .into_iter()
            .flat_map(|sample| ((level(sample) * f32::from(i16::MAX)) as i16).to_le_bytes())
            .collect();
        for (program, keys) in PLAYERS {
            let child = Command::new(program)
                .args(keys.split(' '))
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            let Ok(mut child) = child else { continue };
            if let Some(mut stdin) = child.stdin.take() {
                // Программа могла сразу выйти: об этом скажет её код выхода.
                let _ = stdin.write_all(&sound);
            }
            if child.wait().is_ok_and(|status| status.success()) {
                return Ok(());
            }
        }
        Err("нет ни aplay, ни play".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Cue; 17] = [
        Cue::Static,
        Cue::Announcement,
        Cue::Accepted,
        Cue::Work,
        Cue::Refused,
        Cue::Done,
        Cue::Landing,
        Cue::Launch,
        Cue::Telescope,
        Cue::Coin,
        Cue::Hello,
        Cue::Trouble,
        Cue::Broken,
        Cue::Shot,
        Cue::Raid,
        Cue::Oxygen,
        Cue::Death,
    ];

    #[test]
    fn tunes_are_short_and_different() {
        for (index, cue) in ALL.into_iter().enumerate() {
            let length = wave(cue.tune(), 1000).len();
            assert!(length <= if cue == Cue::Death { 2000 } else { 900 }, "{cue:?}: {length} мс");
            assert!(ALL[..index].iter().all(|other| other.tune() != cue.tune()), "{cue:?}");
        }
    }

    #[test]
    fn tone_has_the_right_pitch() {
        let samples = wave(&[Note::Tone(440, 1000)], 44_100);
        assert_eq!(samples.len(), 44_100);
        let turns = samples.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert!((878..=880).contains(&turns), "{turns}");
    }

    #[test]
    fn noise_is_not_a_tone() {
        let samples = wave(&[Note::Noise(2000, 500)], 44_100);
        let forward = samples.iter().filter(|sample| **sample == Some(true)).count();
        assert!((samples.len() * 2 / 5..samples.len() * 3 / 5).contains(&forward), "{forward}");
    }

    #[test]
    fn calm_sounds_wait_and_alarms_do_not() {
        let start = Duration::from_secs(5);
        let soon = start + Duration::from_millis(300);
        assert!(is_due(Cue::Coin, None, start) && !is_due(Cue::Coin, Some(start), soon));
        assert!(is_due(Cue::Oxygen, Some(start), soon));
        assert!(is_due(Cue::Coin, Some(start), start + CALM_GAP));
    }

    #[test]
    fn volume_leaves_only_alarms_or_nothing() {
        for cue in ALL {
            assert!(cue.allowed(Volume::All) && !cue.allowed(Volume::Silence));
            assert_eq!(cue.allowed(Volume::Alarms), cue.is_alarm());
        }
        assert!(Cue::Oxygen.is_alarm() && !Cue::Coin.is_alarm());
    }

    /// `cargo test -p asteroid-harvest play_all -- --ignored`
    #[test]
    #[ignore = "играет все звуки вслух, нужна звуковая карта"]
    fn play_all() {
        for cue in ALL {
            println!("{cue:?}");
            output::play(cue.tune()).unwrap();
            std::thread::sleep(Duration::from_millis(400));
        }
    }
}
