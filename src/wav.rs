//! 16-bit PCM WAV, mono: how recordings are kept in history and sent to
//! cloud models.

/// Encodes samples in [-1, 1].
pub fn encode(samples: &[f32], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// Decodes what [`encode`] wrote: the samples and their rate.
pub fn decode(bytes: &[u8]) -> anyhow::Result<(Vec<f32>, u32)> {
    anyhow::ensure!(
        bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE",
        "not a WAV file"
    );
    let mut rate = None;
    let mut pos = 12;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into()?) as usize;
        let body = &bytes[pos + 8..(pos + 8 + len).min(bytes.len())];
        match id {
            b"fmt " => {
                anyhow::ensure!(body.len() >= 16, "bad WAV format chunk");
                let field = |at: usize| u16::from_le_bytes([body[at], body[at + 1]]);
                anyhow::ensure!(
                    field(0) == 1 && field(2) == 1 && field(14) == 16,
                    "not 16-bit mono PCM"
                );
                rate = Some(u32::from_le_bytes(body[4..8].try_into()?));
            }
            b"data" => {
                let rate = rate.ok_or_else(|| anyhow::anyhow!("WAV data before its format"))?;
                let samples = body
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| i16::from_le_bytes(*b) as f32 / i16::MAX as f32)
                    .collect();
                return Ok((samples, rate));
            }
            _ => {}
        }
        pos += 8 + len + len % 2;
    }
    anyhow::bail!("WAV file has no audio")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_header_and_samples() {
        let bytes = encode(&[0.0, 1.0, -1.0], 16_000);
        assert_eq!(bytes.len(), 44 + 6);
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[44..46], &0i16.to_le_bytes());
        assert_eq!(&bytes[46..48], &i16::MAX.to_le_bytes());
    }

    #[test]
    fn decodes_what_it_encodes() {
        let (samples, rate) = decode(&encode(&[0.0, 0.5, -1.0], 16_000)).unwrap();
        assert_eq!(rate, 16_000);
        assert_eq!(samples.len(), 3);
        assert!((samples[1] - 0.5).abs() < 1e-3);
        assert!(decode(b"nope").is_err());
    }
}
