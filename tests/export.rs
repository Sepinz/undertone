//! Exports real files with ffmpeg and checks what is inside them.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use undertone::dsp::SR;
use undertone::export::Export;
use undertone::ffmpeg;
use undertone::model::*;
use undertone::prepare::prepare_now;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        // Spaces and letters outside English are part of the test.
        let path = std::env::temp_dir().join(format!("undertone {name} på {}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn files(&self) -> usize {
        std::fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn project(format: Format, minutes: f32) -> Project {
    Project {
        name: "Test – på".into(),
        minutes,
        format,
        frame_size: FrameSize::Wide720,
        words: Words {
            text: "I am calm\nI am here".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn export(project: &Project, target: &Path) -> anyhow::Result<()> {
    let prepared = prepare_now(project);
    assert!(prepared.problems.is_empty(), "{:?}", prepared.problems);
    Export {
        project,
        assets: &prepared.assets,
        target,
        progress: &|_, _| {},
        cancel: &AtomicBool::new(false),
    }
    .run()
}

fn probe(file: &Path, stream: &str, entry: &str) -> String {
    let ffprobe = ffmpeg::find().unwrap().with_file_name("ffprobe.exe");
    let output = Command::new(ffprobe)
        .args(["-v", "error", "-count_packets", "-select_streams", stream])
        .args(["-show_entries", entry, "-of", "csv=p=0"])
        .arg(file)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// Decodes to mono samples.
fn listen(file: &Path) -> Vec<f32> {
    let output = Command::new(ffmpeg::find().unwrap())
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-ac", "1", "-ar", "48000", "-f", "f32le", "-"])
        .output()
        .unwrap();
    let (samples, _) = output.stdout.as_chunks::<4>();
    samples.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

/// Loudness above 17 kHz, by removing everything below it.
fn very_high(samples: &[f32]) -> f32 {
    let mut low = undertone::dsp::filter::SteepLow::new(17_000.0);
    let kept: f32 = samples.iter().map(|s| low.step(*s).powi(2)).sum();
    let all: f32 = samples.iter().map(|s| s * s).sum();
    ((all - kept).max(0.0) / samples.len() as f32).sqrt()
}

#[test]
fn a_video_repeats_its_loop_for_the_full_length() {
    let folder = Folder::new("loop");
    let target = folder.0.join("my video.mp4");
    export(&project(Format::Mp4, 1.0), &target).unwrap();
    assert_eq!(
        probe(&target, "v:0", "stream=width,height,nb_read_packets"),
        "1280,720,1800"
    );
    for stream in ["v:0", "a:0"] {
        let seconds: f64 = probe(&target, stream, "stream=duration").parse().unwrap();
        assert!((seconds - 60.0).abs() < 0.05, "{stream} lasts {seconds}");
    }
    let times: Vec<f64> = probe(&target, "v:0", "packet=pts_time")
        .lines()
        .filter_map(|l| l.trim_matches(',').parse().ok())
        .collect();
    let even = times
        .windows(2)
        .all(|t| ((t[1] - t[0]) * 30.0 - 1.0).abs() < 0.02);
    assert!(even, "a frame is missing or doubled where the loop repeats");
    assert_eq!(folder.files(), 1, "leftover files");
}

#[test]
fn audio_formats_have_the_right_length_and_sound() {
    let folder = Folder::new("audio");
    for format in [Format::Wav, Format::M4a, Format::Mp3] {
        let target = folder.0.join("sound").with_extension(format.extension());
        export(&project(format, 0.25), &target).unwrap();
        let samples = listen(&target);
        let seconds = samples.len() as f32 / SR;
        assert!((seconds - 15.0).abs() < 0.1, "{format:?} lasts {seconds}");
        let peak = samples.iter().fold(0.0f32, |p, s| p.max(s.abs()));
        assert!((0.05..0.99).contains(&peak), "{format:?} peak {peak}");
        assert!(samples[..200].iter().all(|s| s.abs() < 0.01), "no fade in");
    }
}

#[test]
fn the_silent_voice_survives_every_format() {
    let folder = Folder::new("silent");
    let mut p = project(Format::Wav, 0.25);
    p.tones.clear();
    p.ambience.clear();
    p.words.silent = true;
    p.words.gap_seconds = 0.0;
    let mut original = 0.0;
    for format in [Format::Wav, Format::M4a, Format::Mp3] {
        p.format = format;
        let target = folder.0.join("quiet").with_extension(format.extension());
        export(&p, &target).unwrap();
        let level = very_high(&listen(&target));
        if format == Format::Wav {
            original = level;
        }
        assert!(
            level > 0.003 && level > original * 0.6,
            "{format:?}: {level} of {original}"
        );
    }
}

#[test]
fn my_own_video_and_sound_can_be_used() {
    let folder = Folder::new("own");
    let film = folder.0.join("my film.mp4");
    // Odd shape, different speed, no sound track of its own.
    let made = Command::new(ffmpeg::find().unwrap())
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=322x500:r=24:d=5",
        ])
        .args(["-pix_fmt", "yuv420p"])
        .arg(&film)
        .status()
        .unwrap();
    assert!(made.success());
    let song = folder.0.join("my song.mp3");
    let made = Command::new(ffmpeg::find().unwrap())
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=f=300:r=44100:d=6",
        ])
        .arg(&song)
        .status()
        .unwrap();
    assert!(made.success());
    let mut p = project(Format::Mp4, 0.25);
    p.picture.backdrop = Backdrop::Video(film.clone());
    p.picture.every_seconds = 1.0;
    p.ambience = vec![AmbienceLayer {
        kind: AmbienceKind::File(song),
        volume: 0.8,
    }];
    let target = folder.0.join("out.mp4");
    export(&p, &target).unwrap();
    assert_eq!(probe(&target, "v:0", "stream=nb_read_packets"), "450");
    let refused = export(&p, &film).unwrap_err().to_string();
    assert!(refused.contains("overwrite"), "{refused}");
}

#[test]
fn a_short_video_repeats_without_a_jump() {
    let folder = Folder::new("short");
    let film = folder.0.join("dark to light.mp4");
    let made = Command::new(ffmpeg::find().unwrap())
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("nullsrc=s=320x180:r=30:d=4,format=gray,geq=lum=2*N")
        .args(["-pix_fmt", "yuv420p"])
        .arg(&film)
        .status()
        .unwrap();
    assert!(made.success());
    let mut p = project(Format::Mp4, 1.0);
    p.words.enabled = false;
    p.picture.breathe = true;
    p.picture.backdrop = Backdrop::Video(film);
    let target = folder.0.join("out.mp4");
    export(&p, &target).unwrap();
    let seen = Command::new(ffmpeg::find().unwrap())
        .args(["-v", "error", "-i"])
        .arg(&target)
        .args(["-vf", "scale=1:1,format=gray", "-f", "rawvideo", "-"])
        .output()
        .unwrap()
        .stdout;
    assert_eq!(seen.len(), 1800);
    let (low, high) = (seen.iter().min().unwrap(), seen.iter().max().unwrap());
    assert!(high - low > 100, "{low} {high}");
    for (frame, pair) in seen.windows(2).enumerate() {
        assert!(pair[0].abs_diff(pair[1]) < 30, "{frame} {pair:?}");
    }
}

#[test]
fn the_color_frequency_survives_in_the_finished_video() {
    let folder = Folder::new("color");
    let mut p = project(Format::Mp4, 1.0);
    p.words.enabled = false;
    p.picture.color_hz = Some(10.0);
    let target = folder.0.join("out.mp4");
    export(&p, &target).unwrap();
    let seen = Command::new(ffmpeg::find().unwrap())
        .args(["-v", "error", "-i"])
        .arg(&target)
        .args([
            "-vf",
            "scale=32:18:flags=area,format=rgb24",
            "-f",
            "rawvideo",
            "-",
        ])
        .output()
        .unwrap()
        .stdout;
    let blue: Vec<f32> = seen
        .as_chunks::<{ 32 * 18 * 3 }>()
        .0
        .iter()
        .map(|frame| frame[2..].iter().step_by(3).map(|v| f32::from(*v)).sum())
        .collect();
    assert_eq!(blue.len(), 1800);
    let strength = |hz: f32| {
        let (mut x, mut y) = (0.0, 0.0);
        for (i, value) in blue.iter().enumerate() {
            let angle = i as f32 / 30.0 * hz * std::f32::consts::TAU;
            x += value * angle.cos();
            y += value * angle.sin();
        }
        2.0 * f32::hypot(x, y) / blue.iter().sum::<f32>()
    };
    let pulse = strength(10.0);
    println!(
        "pulse {pulse}, beside it {} {}",
        strength(9.0),
        strength(11.0)
    );
    // 14% went in.
    assert!((0.08..0.16).contains(&pulse), "{pulse}");
    assert!(strength(9.0) < pulse / 10.0 && strength(11.0) < pulse / 10.0);
}

#[test]
fn cancelling_leaves_nothing_behind() {
    let folder = Folder::new("cancel");
    for (format, after) in [(Format::Mp4, 5), (Format::Wav, 3), (Format::M4a, 3)] {
        let p = project(format, 2.0);
        let prepared = prepare_now(&p);
        let (cancel, calls) = (AtomicBool::new(false), AtomicU32::new(0));
        let result = Export {
            project: &p,
            assets: &prepared.assets,
            target: &folder.0.join("never").with_extension(format.extension()),
            progress: &|_, _| {
                if calls.fetch_add(1, Ordering::Relaxed) == after {
                    cancel.store(true, Ordering::Relaxed);
                }
            },
            cancel: &cancel,
        }
        .run();
        assert_eq!(result.unwrap_err().to_string(), "Cancelled");
        assert_eq!(folder.files(), 0, "{format:?}");
    }
}

#[test]
fn impossible_exports_explain_themselves() {
    let folder = Folder::new("refuse");
    let long = project(Format::Wav, 600.0);
    let error = export(&long, &folder.0.join("x.wav"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("M4A"), "{error}");
    let nowhere = folder.0.join("missing folder").join("x.wav");
    assert!(export(&project(Format::Wav, 0.25), &nowhere).is_err());
}

#[test]
fn a_finished_export_is_never_thrown_away() {
    use std::os::windows::fs::OpenOptionsExt;
    let folder = Folder::new("locked");
    let target = folder.0.join("calm.wav");
    std::fs::write(&target, "old").unwrap();
    // Like a media player that is still playing the old one.
    let player = std::fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&target)
        .unwrap();
    let said = export(&project(Format::Wav, 0.25), &target).unwrap_err();
    assert!(said.to_string().contains("calm 2.wav"), "{said}");
    assert!(folder.0.join("calm 2.wav").is_file());
    drop(player);
    assert_eq!(std::fs::read(&target).unwrap(), b"old");
}

/// How bright red, green and blue are in every frame.
fn colors_of(video: &Path) -> Vec<[u8; 3]> {
    let seen = Command::new(ffmpeg::find().unwrap())
        .args(["-v", "error", "-i"])
        .arg(video)
        .args(["-vf", "scale=1:1:flags=area,format=rgb24"])
        .args(["-f", "rawvideo", "-"])
        .output()
        .unwrap()
        .stdout;
    seen.as_chunks::<3>().0.to_vec()
}

#[test]
fn my_photos_become_a_movie_with_a_kaleidoscope_around_it() {
    let folder = Folder::new("it's my movie");
    let photo = |name: &str, color: [u8; 3]| {
        let path = folder.0.join(name);
        image::RgbImage::from_pixel(320, 180, image::Rgb(color))
            .save(&path)
            .unwrap();
        path
    };
    let mut p = project(Format::Mp4, 1.5);
    p.words.enabled = false;
    p.picture.backdrop = Backdrop::Photos;
    p.picture.photo_seconds = 5.0;
    p.picture.photos = vec![
        photo("red.png", [220, 20, 20]),
        photo("grønn.png", [20, 220, 20]),
    ];
    let target = folder.0.join("plain.mp4");
    export(&p, &target).unwrap();
    let plain = colors_of(&target);
    assert_eq!(plain.len(), 2700);
    // Five seconds each, from the first frame to the last.
    for (second, red) in [(1, true), (6, false), (11, true), (76, false), (81, true)] {
        let [r, g, _] = plain[second * 30];
        assert_eq!(r > g, red, "{second} {r} {g}");
    }
    p.picture.framed = true;
    let target = folder.0.join("framed.mp4");
    export(&p, &target).unwrap();
    let framed = colors_of(&target);
    assert_eq!(framed.len(), 2700, "every frame, and none twice");
    let is_photo = |[r, g, b]: [u8; 3]| r.max(g) > 170 && b < 60;
    let photos = framed.iter().filter(|color| is_photo(**color)).count();
    assert!((600..1500).contains(&photos), "{photos}");
    assert!(!is_photo(framed[30]) && !is_photo(framed[2690]));
    assert!(is_photo(framed[1350]), "{:?}", framed[1350]);
    for (frame, pair) in framed.windows(2).enumerate() {
        let jump = (0..3).map(|c| pair[0][c].abs_diff(pair[1][c])).max();
        assert!(jump < Some(20), "{frame} {pair:?}");
    }
    let refused = export(&p, &p.picture.photos[0]).unwrap_err().to_string();
    assert!(refused.contains("overwrite"), "{refused}");
}
