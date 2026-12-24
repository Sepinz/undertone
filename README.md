# Undertone

Make your own subliminal videos and sounds: a frequency or ambience on top, your
words hidden underneath.

![The Undertone window](docs/screenshot.png)

## Installing it

[Download Undertone-Setup.exe](https://github.com/Sepinz/undertone/releases/latest/download/Undertone-Setup.exe)
(Windows 10 or 11, 64-bit), open it and press Next. It puts Undertone in the
Start menu and brings ffmpeg along, so video, MP3 and M4A work right away. It
needs no administrator password. Double-clicking a saved project then opens it.

The setup file is not signed, so Windows may say it protected your PC. Press
"More info", then "Run anyway".

To remove it, use Windows Settings, Apps. Your projects and voice recordings stay.

If you build it yourself, `Undertone.exe` also runs without installing. Then only WAV works, unless ffmpeg
is on the computer: `winget install Gyan.FFmpeg`.

## Using it

1. **Sound**: pick a tone (432, 528, any number from 20 to 2000 Hz) and ambience.
2. **Words**: one sentence per line. A Windows voice reads them, or record your own.
3. **Picture**: a moving backdrop, or your own picture or video.
4. Drag the orange line down to hide the words deeper. "Hear only the voice"
   lets you check them.
5. **Export** as MP4, M4A, MP3 or WAV, up to 10 hours (WAV up to 6).

**Sleep timer**, under the clock: the sound fades out over the last five minutes
and stops. It only affects listening in the app, not exported files.

Keys: Space plays, Ctrl+Z / Ctrl+Y undo and redo, Ctrl+S saves, Ctrl+E exports.
You can also drop sounds, pictures and videos on the window.

## Building it

    cargo build --release
    cargo test

If the folder path is very long, set `CARGO_TARGET_DIR` to a short one first.
`cargo run --example make -- Calm calm.mp4` exports without the window.

`installer\build.ps1` makes `Undertone Setup.exe`. It needs Inno Setup 6 and the
ffmpeg from winget.
