#[cfg(feature = "audio")]
use rodio::source::{SineWave, Source};
#[cfg(feature = "audio")]
use rodio::{OutputStream, OutputStreamHandle};
#[cfg(feature = "audio")]
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub enum Sfx {
    Send,
    ReplyDone,
    Click,
    Mood,
    Cuddle,
}

#[cfg(feature = "audio")]
pub struct Sounds {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    pub enabled: bool,
}

#[cfg(not(feature = "audio"))]
pub struct Sounds {
    pub enabled: bool,
}

impl Sounds {
    #[cfg(feature = "audio")]
    pub fn new(enabled: bool) -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        Some(Self {
            _stream: stream,
            handle,
            enabled,
        })
    }

    #[cfg(not(feature = "audio"))]
    pub fn new(_enabled: bool) -> Option<Self> {
        None
    }

    pub fn play(&self, _sfx: Sfx) {
        #[cfg(feature = "audio")]
        {
            if !self.enabled {
                return;
            }
            let source: Box<dyn Source<Item = f32> + Send> = match _sfx {
                Sfx::Send => Box::new(
                    SineWave::new(880.0)
                        .take_duration(Duration::from_millis(80))
                        .fade_in(Duration::from_millis(8))
                        .amplify(0.18),
                ),
                Sfx::ReplyDone => Box::new(
                    SineWave::new(660.0)
                        .take_duration(Duration::from_millis(70))
                        .amplify(0.18)
                        .mix(
                            SineWave::new(990.0)
                                .take_duration(Duration::from_millis(110))
                                .amplify(0.14),
                        ),
                ),
                Sfx::Click => Box::new(
                    SineWave::new(1200.0)
                        .take_duration(Duration::from_millis(40))
                        .amplify(0.14),
                ),
                Sfx::Mood => Box::new(
                    SineWave::new(520.0)
                        .take_duration(Duration::from_millis(120))
                        .fade_in(Duration::from_millis(20))
                        .amplify(0.12),
                ),
                // Warm rising fifth (C5 + G5) — an affectionate chirp, softer
                // and rounder than the sharp Click tick.
                Sfx::Cuddle => Box::new(
                    SineWave::new(523.0)
                        .take_duration(Duration::from_millis(70))
                        .fade_in(Duration::from_millis(10))
                        .amplify(0.12)
                        .mix(
                            SineWave::new(784.0)
                                .take_duration(Duration::from_millis(120))
                                .fade_in(Duration::from_millis(30))
                                .amplify(0.10),
                        ),
                ),
            };
            let _ = self.handle.play_raw(source.convert_samples());
        }
    }
}
