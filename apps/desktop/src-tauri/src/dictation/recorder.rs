//! Microphone capture with cpal. Collects mono samples at the device's rate
//! and reports a peak level every 10 ms; `finish` returns 16 kHz audio, the
//! rate every model expects.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub const TARGET_RATE: u32 = 16_000;

pub struct Recorder {
    stream: cpal::Stream,
    audio: Arc<Audio>,
    rate: u32,
}

/// Called from the audio thread with the peak level of each 10 ms, in dBFS.
pub type LevelFn = Box<dyn FnMut(f32) + Send>;

impl Recorder {
    pub fn start(on_level: LevelFn) -> anyhow::Result<Self> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or_else(|| anyhow::anyhow!("No microphone found"))?;
        let config = device.default_input_config()?;
        let rate = config.sample_rate();
        let channels = config.channels() as usize;
        let audio = Arc::new(Audio {
            buffer: Mutex::new(Buffer {
                samples: Vec::with_capacity(rate as usize * 60),
                stop: None,
                done: false,
            }),
            drained: Condvar::new(),
        });
        let sink = Sink {
            audio: audio.clone(),
            rate,
            channels,
            chunk: (rate / 100) as usize,
            peak: 0.0,
            count: 0,
            on_level,
        };
        let stream = match config.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config.into(), sink)?,
            SampleFormat::I16 => build::<i16>(&device, config.into(), sink)?,
            SampleFormat::I32 => build::<i32>(&device, config.into(), sink)?,
            SampleFormat::U16 => build::<u16>(&device, config.into(), sink)?,
            other => anyhow::bail!("Unsupported sample format {other}"),
        };
        stream.play()?;
        Ok(Self {
            stream,
            audio,
            rate,
        })
    }

    /// Stops recording and returns the audio as 16 kHz mono.
    pub fn finish(self) -> Vec<f32> {
        // A callback may still owe us audio captured before the shortcut.
        // Bound the wait in case the device stalls or its clock is unreliable.
        let mut buffer = self.audio.buffer.lock().unwrap();
        buffer.stop = Some(self.stream.now());
        let (mut buffer, _) = self
            .audio
            .drained
            .wait_timeout_while(buffer, Duration::from_millis(40), |b| !b.done)
            .unwrap();
        let samples = std::mem::take(&mut buffer.samples);
        drop(buffer);
        drop(self.stream);
        resample(&samples, self.rate, TARGET_RATE)
    }
}

struct Audio {
    buffer: Mutex<Buffer>,
    drained: Condvar,
}

struct Buffer {
    samples: Vec<f32>,
    stop: Option<cpal::StreamInstant>,
    done: bool,
}

struct Sink {
    rate: u32,
    audio: Arc<Audio>,
    channels: usize,
    chunk: usize,
    peak: f32,
    count: usize,
    on_level: LevelFn,
}

impl Sink {
    fn push<T: Sample>(&mut self, data: &[T], capture: cpal::StreamInstant)
    where
        f32: FromSample<T>,
    {
        let mut buffer = self.audio.buffer.lock().unwrap();
        if buffer.done {
            return;
        }
        let frames = data.chunks_exact(self.channels);
        let mut count = frames.len();
        if let Some(stop) = buffer.stop {
            let remaining =
                (stop.duration_since(capture).as_secs_f64() * self.rate as f64).round() as usize;
            if remaining <= count {
                count = remaining;
                buffer.done = true;
                self.audio.drained.notify_one();
            }
        }
        for frame in frames.take(count) {
            let mono =
                frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / self.channels as f32;
            buffer.samples.push(mono);
            self.peak = self.peak.max(mono.abs());
            self.count += 1;
            if self.count >= self.chunk {
                (self.on_level)(20.0 * self.peak.max(1e-6).log10());
                self.peak = 0.0;
                self.count = 0;
            }
        }
    }
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut sink: Sink,
) -> anyhow::Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    Ok(device.build_input_stream(
        config,
        move |data: &[T], info| sink.push(data, info.timestamp().capture),
        |err| log::warn!("audio stream: {err}"),
        None,
    )?)
}

/// Linear interpolation: plenty for speech going to a 16 kHz model.
fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let len = (input.len() as f64 / ratio) as usize;
    (0..len)
        .map(|i| {
            let pos = i as f64 * ratio;
            let j = pos as usize;
            let frac = (pos - j as f64) as f32;
            let a = input[j];
            let b = *input.get(j + 1).unwrap_or(&a);
            a + (b - a) * frac
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_at_the_capture_time_even_between_callbacks() {
        let audio = Arc::new(Audio {
            buffer: Mutex::new(Buffer {
                samples: vec![],
                stop: Some(cpal::StreamInstant::new(1, 3_000_000)),
                done: false,
            }),
            drained: Condvar::new(),
        });
        let mut sink = Sink {
            audio: audio.clone(),
            rate: 1000,
            channels: 2,
            chunk: 10,
            peak: 0.0,
            count: 0,
            on_level: Box::new(|_| {}),
        };
        for ms in [0, 2, 4] {
            sink.push(
                &[0.5_f32, 0.5, 1.0, 1.0],
                cpal::StreamInstant::new(1, ms * 1_000_000),
            );
        }
        let buffer = audio.buffer.lock().unwrap();
        assert!(buffer.done);
        assert_eq!(buffer.samples, [0.5, 1.0, 0.5]);
    }

    #[test]
    fn resample_keeps_duration() {
        let input = vec![0.0; 48_000];
        assert_eq!(resample(&input, 48_000, 16_000).len(), 16_000);
        assert_eq!(resample(&input, 16_000, 16_000).len(), 48_000);
    }
}
