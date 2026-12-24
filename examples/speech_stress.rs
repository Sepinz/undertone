//! Starts Windows speech from many threads at once. Must never crash.
use undertone::speech::{Speaker, voices};

fn main() {
    let threads: Vec<_> = (0..8)
        .map(|i| {
            std::thread::spawn(move || {
                voices().expect("voices");
                let speaker = Speaker::new().expect("speaker");
                speaker
                    .speak(&format!("line {i}"), "", 1.0)
                    .expect("speech")
                    .len()
            })
        })
        .collect();
    assert!(threads.into_iter().all(|t| t.join().is_ok_and(|n| n > 0)));
}
