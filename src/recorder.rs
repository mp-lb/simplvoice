//! Microphone capture with cpal. Collects mono samples at the device's rate
//! and reports a peak level every 10 ms; `finish` returns 16 kHz audio, the
//! rate every model expects.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::sync::{Arc, Mutex};

pub const TARGET_RATE: u32 = 16_000;

pub struct Recorder {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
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
        let samples = Arc::new(Mutex::new(Vec::with_capacity(rate as usize * 60)));
        let sink = Sink {
            samples: samples.clone(),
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
            samples,
            rate,
        })
    }

    /// Stops recording and returns the audio as 16 kHz mono.
    pub fn finish(self) -> Vec<f32> {
        drop(self.stream);
        let samples = std::mem::take(&mut *self.samples.lock().unwrap());
        resample(&samples, self.rate, TARGET_RATE)
    }
}

struct Sink {
    samples: Arc<Mutex<Vec<f32>>>,
    channels: usize,
    chunk: usize,
    peak: f32,
    count: usize,
    on_level: LevelFn,
}

impl Sink {
    fn push<T: Sample>(&mut self, data: &[T])
    where
        f32: FromSample<T>,
    {
        let mut out = self.samples.lock().unwrap();
        for frame in data.chunks(self.channels) {
            let mono =
                frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / self.channels as f32;
            out.push(mono);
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
        move |data: &[T], _: &_| sink.push(data),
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
    use super::resample;

    #[test]
    fn resample_keeps_duration() {
        let input = vec![0.0; 48_000];
        assert_eq!(resample(&input, 48_000, 16_000).len(), 16_000);
        assert_eq!(resample(&input, 16_000, 16_000).len(), 48_000);
    }
}
