# Undertone: plan

A small Windows desktop app (Rust, egui) for making your own subliminal audio and video.

## What you can do
- **Sound**: stack tone layers (presets such as 174-963 Hz, 432, 528, 136.1, or any number), each Pure, Binaural or Pulsing (isochronic). Stack ambience (rain, ocean, wind, fire, stream, white/pink/brown noise, or your own file).
- **Words**: one affirmation per line, spoken by a Windows voice, recorded by you, or loaded from a file. Speed, gap, overlapping layers.
- **Depth**: one control, "how far under the sound", in dB below the background. The voice follows the background's loudness, so it stays hidden when waves go quiet. "Hear only the voice" button. Optional silent mode (17.5 kHz carrier).
- **Picture**: moving backdrops, own image, own video. Words shown faintly or flashed (never more than 2 per second).
- **Export**: MP4 (wide, tall, square), M4A, MP3, WAV. 1 minute to 10 hours. Save/open projects, templates, autosave.

## Structure
- `model.rs` serde project data, validation (`sanitized()` clamps everything loaded from disk), templates
- `dsp/` `tone`, `noise`, `ambience`, `voice`, `mixer` (pure, deterministic, seedable; same code for preview and export), `resample`
- `audio/player.rs` render thread -> ring buffer -> cpal callback (callback never allocates or locks)
- `audio/recorder.rs` microphone -> WAV
- `speech.rs` WinRT SpeechSynthesizer; `ffmpeg.rs` find/run ffmpeg without console windows
- `visual/` `backdrop`, `text`, `schedule`, `renderer` (CPU, RGBA; same code for preview and export)
- `export.rs` worker thread, progress, cancel, no half-written file left behind
- `ui/` `theme`, `app`, `sound`, `words`, `picture`, `stage`, `depth`, `export_dialog`

## Key decisions
- glow backend rather than wgpu: less memory.
- Imported audio is decoded by ffmpeg into a raw PCM cache file on disk and streamed, not held in RAM.
- Long videos: render one seamless visual loop (whole number of word cycles), then ffmpeg repeats it with `-stream_loop -c copy` under full-length audio. An 8 hour video costs seconds of picture rendering.
- WAV over 4 GB is refused with a suggestion to use M4A.
- Limiter on the master, so stacked layers never clip.

## Order (tests first in each)
1. model  2. dsp  3. visual  4. speech + ffmpeg + export  5. player  6. ui  7. review, measure memory
