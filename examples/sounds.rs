//! Writes 20 seconds of every built-in sound, for listening checks.
use undertone::{
    dsp::{SR, ambience::Ambience},
    model::AmbienceKind,
};

fn main() -> anyhow::Result<()> {
    let folder = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    for kind in AmbienceKind::BUILT_IN {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: SR as u32,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::create(format!("{folder}/{}.wav", kind.label()), spec)?;
        let mut sound = Ambience::new(kind, 3);
        for _ in 0..20 * SR as usize {
            for s in sound.step() {
                wav.write_sample((s.clamp(-1.0, 1.0) * 32_767.0) as i16)?;
            }
        }
        wav.finalize()?;
    }
    Ok(())
}
