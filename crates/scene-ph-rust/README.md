# Scene PH Rust in PhiStudio

The scene library and CLI are adapted from
[Scene-ph-rust](https://github.com/BigCamper68/Scene-ph-rust).
Run `cargo run -p scene-ph-rust -- --help` for the layout, wireframe,
clip sampling, frame evaluation and asset lookup commands.

The embedded manifest describes PhiStudio's optional default results avatar.
A development workspace can provide `video-assets/Texture2D/default-avatar.png`
relative to the directory containing the editor preferences. The renderer uses
the bundled Introduction avatar when this path has no image. Results are silent
by default. A music file imported in the MP4 export window loops for the duration
of the results screen.
