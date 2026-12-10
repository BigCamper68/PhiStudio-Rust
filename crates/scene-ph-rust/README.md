# Scene PH Rust in PhiStudio

The scene library and CLI are adapted from
[Scene-ph-rust](https://github.com/BigCamper68/Scene-ph-rust).
Run `cargo run -p scene-ph-rust -- --help` for the layout, wireframe,
clip sampling, frame evaluation and asset lookup commands.

The embedded manifest describes PhiStudio's optional default results assets.
To try replacements in a development workspace, use these paths relative to
the directory containing the editor preferences.

- `video-assets/Texture2D/default-avatar.png`
- `video-assets/AudioClip/default-result.wav`

The manifest resolver also accepts the other image and audio formats it lists.
In the absence of these files the renderer uses the bundled Introduction
avatar and an original synthesized result theme. The MP4 export window can import and reset
custom media independently of these defaults.
