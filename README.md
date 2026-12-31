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
Downloaded voices go too.

If you build it yourself, `Undertone.exe` also runs without installing. Then only WAV works, unless ffmpeg
is on the computer: `winget install Gyan.FFmpeg`.

## Using it

**[Read the guide](docs/GUIDE.md)** for step-by-step recipes: healing and rest, the
chakras, the third eye, out-of-body practice and sleep. They are also one click away,
under **New from…**.

1. **Sound**: pick a tone (432, 528, any number from 20 to 2000 Hz) and ambience.
2. **Words**: one sentence per line, or start with a ready-made theme. A computer
   voice reads them, or record your own.
3. **Picture**: a moving backdrop such as the kaleidoscope, or your own picture or
   video. "Breathing light" brightens and dims about 6 times a minute. "Frequency in
   the color" makes the blue and green pulse softly, 0.5 to 12 times a second.
4. Drag the orange line down to hide the words deeper. "Hear only the voice"
   lets you check them.
5. **Export** as MP4, M4A, MP3 or WAV, up to 10 hours (WAV up to 6).

**Sound journey**, on the Sound tab: the sound slowly changes from start to end,
for example from a relaxed pulse to a slow one, or from rain to ocean. The words
can also start clear and then sink under the sound.

**A whole night**, under Sound journey: 8 hours that sink and rise in waves of about
90 minutes, like sleep does, and get livelier in the last five minutes.

**Layered and Circling**, next to the other tones: Layered plays three close pitches
in each ear that beat softly together, with your exact tone in both ears. Circling
moves the tone around your head.
"Moving noise", under ambience, drifts from ear to ear. All three need headphones.

**Natural voices**, on the Words tab: 13 English voices that sound more like a
person. They are an optional download (57 or 158 MB). After that they work without
the internet, and your words never leave the computer.

**Your own presets**: "Save my sentences", under Ready-made on the Words tab, keeps
your sentences as a theme of your own. "Save this as a preset", under New from, keeps
the sound, words and picture together, to start from again.

**Random sizes**: "Give each line a random size", on the Picture tab, shows every
sentence somewhere between half and double the size you chose.

**My movie**, on the Picture tab: pick your own photos. They fade slowly into each
other, with one of your sentences on each. "Kaleidoscope before and after" starts and
ends the video calmly, up to 8 minutes on each side. "Add a song" plays your music
underneath. Click a photo to move or remove it.

**Over my screen**, under the clock: your picture and words lie faintly over the main
screen while you work. Clicks go straight through, and it goes on while Undertone is
minimized. Click it again to take it away.

**Night look**: the moon at the top makes the window dark. The sleep timer can
switch it on by itself.

**Sleep timer**, under the clock: the sound fades out over the last five minutes
and stops. It only affects listening in the app, not exported files.

Keys: Space plays, Ctrl+Z / Ctrl+Y undo and redo, Ctrl+S saves, Ctrl+E exports.
You can also drop sounds, pictures and videos on the window. Several pictures at once
become a movie.

## Good to know

- Slow breathing and calm sounds have good research behind them. Studies have not
  found that hidden words work better than a placebo, so hear them as a personal
  ritual, not as a treatment.
- Only dreaming about a goal can make people try less. Also planning for what may get in
  the way helps a little, which is what the "Small steps" sentences are for.
- The brain does follow a picture that pulses. Pulsing light with sound has lifted
  people's mood in a study of 262 people, and small studies hint at better sleep. A
  pulse as soft as the one in Undertone has not been tested for that.
- Whether the brain follows beating tones is not settled: in a review of 14 studies,
  5 supported it and 8 did not. Keep the volume low, and do not listen while driving.
- Matching a color to a tone is a playful idea, not a proven effect.
- Words never flash more than twice a second. The color frequency changes the
  brightness by less than half of what counts as a flash, and never touches red.
  Still, do not use it if anyone watching has epilepsy or is bothered by flashing
  light.

## Thanks to

- [ffmpeg](https://ffmpeg.org) makes the video, MP3 and M4A files.
- The natural voices are [Kokoro](https://huggingface.co/hexgrad/Kokoro-82M) and
  [Kitten](https://github.com/KittenML/KittenTTS) (Apache 2.0), spoken by
  [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache 2.0), which contains
  [eSpeak NG](https://github.com/espeak-ng/espeak-ng) (GPL 3). Undertone downloads
  them from the sherpa-onnx project when you ask for them.

## Building it

    cargo build --release
    cargo test

If the folder path is very long, set `CARGO_TARGET_DIR` to a short one first.
`cargo run --example make -- Calm calm.mp4` exports without the window.

`installer\build.ps1` makes `Undertone Setup.exe`. It needs Inno Setup 6 and the
ffmpeg from winget.
