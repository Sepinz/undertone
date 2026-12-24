//! Really downloads a voice pack into a folder and speaks with it:
//! cargo run --release --example voices -- kitten "C:\some\folder"

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use undertone::natural::VOICES;
use undertone::voice_pack::{Download, Pack};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let pack = match args.next().as_deref() {
        Some("kokoro") => Pack::Kokoro,
        _ => Pack::Kitten,
    };
    let folder = PathBuf::from(args.next().unwrap_or_else(|| "voices-test".into()));
    let start = Instant::now();
    let download = Download::start_in(folder.clone(), pack, || {});
    loop {
        if let Some(result) = download.result() {
            result?;
            break;
        }
        println!("{:3.0}%", download.progress() * 100.0);
        std::thread::sleep(Duration::from_secs(2));
    }
    println!("installed in {:.1?}", start.elapsed());
    let go = AtomicBool::new(false);
    for voice in VOICES.iter().filter(|voice| voice.pack == pack) {
        for (line, speed) in [
            ("I’m calm, Bjørn – I sleep deeply", 1.0),
            ("--sid=99 is safe", 2.0),
        ] {
            let start = Instant::now();
            let sound = voice.speak_from(&folder, line, speed, &go)?;
            let seconds = sound.len() as f32 / 48_000.0;
            println!(
                "{} said {seconds:.1} s in {:.1?}",
                voice.name,
                start.elapsed()
            );
        }
    }
    Ok(())
}
