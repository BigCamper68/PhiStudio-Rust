# Third-party software and assets

PhiStudio Rust combines original editor code with the software and resources
identified below. The application is distributed under **GPL-3.0-only**; the
complete license is in [LICENSE](LICENSE). Separate dependency and asset
licenses remain applicable. This document does not relicense third-party work.

## Renderer and reference implementation

- **Phira / prpr**, by Mivik and the Phira contributors, is used under
  GPL-3.0-only. The parser, animation system, renderer, judgment logic, particles,
  shaders and companion crates in `vendor/phira` come from
  [TeamFlos/phira](https://github.com/TeamFlos/phira) at commit
  `0afd16621dd66557841a8cffe6813afff63335ec`. Its license is
  [vendor/phira/LICENSE](vendor/phira/LICENSE). `vendor/phira/UPSTREAM.json`
  records the original Git blobs and SHA-256 hashes. The outer vendored workspace
  selects the renderer crates, zip 9 and lru 0.18. `UPSTREAM-Cargo.toml` preserves the
  original manifest. Editor integration lives in `crates/phistudio-prpr`. The
  [patch record](vendor/phira/PHISTUDIO-PATCH.md) documents the Noise Field
  touch filter and the zip 9 filename API adaptation. The verifier reverses
  both patches before checking the upstream hashes in `UPSTREAM.json`.
- **PhiStudio Java**, by BigCamper68 and its contributors, is an MIT-licensed
  reference at commit `bb2e9b34520a97b10e9012c26101aec061b9a004` in
  [BigCamper68/PhiStudio](https://github.com/BigCamper68/PhiStudio).
  Conversion rules, selected authoring behavior and the demonstration fixture
  derive from that reference. The original notice is retained in
  [licenses/PhiStudio-Java-MIT.txt](licenses/PhiStudio-Java-MIT.txt).
  Conversion fixture provenance is recorded in
  `crates/phistudio-core/tests/fixtures/conversion/SOURCE.json`.
  The Java project's license is unchanged.

- **Scene PH Rust**, by BigCamper68, supplies the scene layout solver, streamed
  clip sampler, frame evaluator, asset resolver and CLI. Its original Rust code
  comes from [BigCamper68/Scene-ph-rust](https://github.com/BigCamper68/Scene-ph-rust)
  at commit `b13d44db16c43a46d16adc0614cc393c406fc4ab`. The
  [MIT notice](licenses/Scene-PH-Rust-MIT.txt) and
  [upstream scope notice](crates/scene-ph-rust/THIRD_PARTY_NOTICES.md) are retained.
  The MP4 export uses scene layouts and animation curves from the supplied
  Scene PH extraction. The input hashes are in
  [assets/video/scenes/SOURCE.json](assets/video/scenes/SOURCE.json).

## UI, graphics and audio dependencies

| Component | Source / version | License and retained notices |
| --- | --- | --- |
| Macroquad | [Mivik/prpr-macroquad](https://github.com/Mivik/prpr-macroquad), revision `2150130` | MIT OR Apache-2.0; consult the pinned source |
| Miniquad | [Mivik/prpr-miniquad](https://github.com/Mivik/prpr-miniquad), revision `138679c` | MIT OR Apache-2.0; `licenses/Miniquad-LICENSE-MIT.txt` and `licenses/Miniquad-LICENSE-APACHE.txt` |
| egui / epaint | [emilk/egui](https://github.com/emilk/egui), 0.21.0 | MIT OR Apache-2.0 for code; bundled fonts have separate terms below |
| pulldown-cmark | [pulldown-cmark](https://github.com/raphlinus/pulldown-cmark), 0.13.6 | MIT, see `licenses/pulldown-cmark-MIT.txt` and `licenses/unicase-MIT.txt` for the unicase dependency |
| egui-miniquad | 0.14.0, vendored with local changes | MIT OR Apache-2.0; both license texts and `PHISTUDIO-PATCH.md` are in `vendor/egui-miniquad` |
| glam | [bitshifter/glam-rs](https://github.com/bitshifter/glam-rs), 0.30.10 | MIT OR Apache-2.0; shared pure vector/matrix math, matching Macroquad |
| RustFFT | [ejmahler/RustFFT](https://github.com/ejmahler/RustFFT), 6.4.1 | MIT OR Apache-2.0; MIT notice in `licenses/RustFFT-MIT.txt` |
| matrixmultiply | [bluss/matrixmultiply](https://github.com/bluss/matrixmultiply), 0.3.11 | MIT OR Apache-2.0, with the MIT notice in `licenses/matrixmultiply-MIT.txt` |
| sha2 | [RustCrypto/hashes](https://github.com/RustCrypto/hashes), 0.10.9 | MIT OR Apache-2.0; MIT notice in `licenses/sha2-MIT.txt` |
| fastblur | [fschutt/fastblur](https://github.com/fschutt/fastblur), 0.1.1 | MIT; `licenses/fastblur-LICENSE.txt` |
| fs2 | [danburkert/fs2-rs](https://github.com/danburkert/fs2-rs), 0.4.3 | MIT OR Apache-2.0; consult the pinned crate source |
| chrono | [chronotope/chrono](https://github.com/chronotope/chrono), 0.4.45 | MIT OR Apache-2.0; consult the pinned crate source |
| Wasmi | [wasmi-labs/wasmi](https://github.com/wasmi-labs/wasmi), 2.0.5 | MIT OR Apache-2.0; MIT notice in `licenses/Wasmi-LICENSE-MIT.txt`; portable plugin interpreter, including Wasmi companion crates |
| libloading | [nagisa/rust_libloading](https://github.com/nagisa/rust_libloading), 0.8.9 | ISC; notice in `licenses/libloading-LICENSE.txt`; native plugin library loading |
| reqwest | [seanmonstar/reqwest](https://github.com/seanmonstar/reqwest), 0.12.28 | MIT OR Apache-2.0; asynchronous host HTTP with rustls TLS |
| tokio-tungstenite / tungstenite | [snapview/tokio-tungstenite](https://github.com/snapview/tokio-tungstenite), 0.30.0 | MIT / MIT OR Apache-2.0; bounded host WebSocket transport |
| keyring | [open-source-cooperative/keyring-rs](https://github.com/open-source-cooperative/keyring-rs), 4.2.0 | MIT OR Apache-2.0; desktop protected credential backends |
| Oboe bindings | [katyo/oboe-rs](https://github.com/katyo/oboe-rs), 0.6.1 | Apache-2.0; consult the dependency source and its bundled Oboe notices |
| sasa | [Mivik/sasa](https://github.com/Mivik/sasa), revision `e76229b` | The pinned manifest does not declare an SPDX license; consult its upstream source and notices |

`Cargo.lock` records the complete resolved dependency graph, registry checksums
and Git revisions, including transitive dependencies. This table highlights
major integrations and is not a substitute for individual dependency licenses.
Notices from newly resolved networking, TLS and credential-store dependencies
are retained in [`licenses/sdk-network/`](licenses/sdk-network/), with package
names and versions in filenames. This includes their platform backend notices.

Android `MainActivity` and `QuadNative` adapt the pinned Miniquad templates.
Application-specific changes cover package and library names, storage, input,
keyboard handling, display density, lifecycle, document pickers and safe areas.
The vendored egui-miniquad adapter contains compatibility, buffer lifetime, touch
input and DPI changes documented in its retained patch notice.

The Gradle wrapper and build tooling use Gradle's Apache-2.0 licensed software.
Android packages also include the selected NDK's runtime notices for the bundled
C++ runtime. The Android and iOS packaging scripts include this document, the
application license, and the retained `licenses` directory.

## Optional audio models

Open-Unmix **UMX** and **UMX-HQ** pretrained checkpoints are by Fabian-Robert
Stöter and Antoine Liutkus, published under the MIT license. PhiStudio downloads
unmodified files on demand from the [UMX record](https://zenodo.org/records/3340804)
and the [UMX-HQ record](https://zenodo.org/records/3267291). Its own CPU runtime
uses the checkpoint tensors as described in [Audio stems](docs/AUDIO-STEMS.md).

## Fonts

- **Ubuntu Regular**, copyright Canonical Ltd., is taken from the Phira 0.8.2
  release and distributed under Ubuntu Font Licence 1.0. See
  `licenses/Phira-Ubuntu-Font-Licence.txt`.
- **PGR / phigros.ttf**, copyright Mivik, is taken from the pinned Phira source
  under GPL-3.0-only.
- **Noto Emoji**, used by the UI and as a native emoji fallback, is distributed
  under SIL Open Font License 1.1. See `licenses/egui-fonts/OFL.txt`.
- egui's other embedded fonts, including **Ubuntu Light**, **Hack**, and
  **emoji-icon-font**, retain their own notices in `licenses/egui-fonts`.

Exact source locations, revisions, hashes and copyright information for the
application's font files are recorded in `assets/fonts/SOURCE.json`.

## Phigros Official resource pack

The images, sounds and metadata in `assets/skins/phigros` are identified by the
supplied pack as **Phigros Official**, authored by **PigeonGames**. These files
are retained unchanged. `assets/skins/phigros/SOURCE.json` records their hashes
and original archive provenance; `info.yml` retains the pack attribution.

These assets retain their original rights. Their inclusion does not place them
under the application's GPL license or grant additional redistribution rights.
No license grant for these assets is asserted by this document. User-imported
charts and resources remain subject to their respective owners' terms.

## MP4 presentation assets

The MP4 renderer uses the supplied `SongSelector-StartInfos` and `LevelOver`
scene data and the `Level` HUD transition clips from **Phigros 4.1.0**, Android
build 161, by **PigeonGames**. The script `tools/import-video-scenes.py` retains
the scene hierarchy, rectangle transforms, polygons, rendering styles, and
animation clips used by the export renderer. The original source hashes are in
[assets/video/scenes/SOURCE.json](assets/video/scenes/SOURCE.json).

The Introduction avatar, perfect-rank sprite, five Challenge Mode plates,
collection-file icon, retry icon and continue icon come from the supplied
export of the same build. [The sprite manifest](assets/video/results/SOURCE.json)
records the original paths and SHA-256 hashes of the unchanged PNG files.

These scene data and sprites retain their original ownership.
PhiStudio's GPL license does not relicense these resources.

The MP4 opening and results scenes use the **Source Han Sans & Saira Hybrid**
Regular and Hot font files from the same extraction. The embedded font name
tables attribute copyright © 2014 Adobe Systems Incorporated and declare
Apache-2.0. The original filenames and hashes are in
[assets/video/fonts/SOURCE.json](assets/video/fonts/SOURCE.json). The repository
includes the [full Apache-2.0 text](licenses/Miniquad-LICENSE-APACHE.txt).

MP4 results use the four supplied `LevelOver` WAV files. The
[audio manifest](assets/video/audio/SOURCE.json) records their original filenames,
track labels and SHA-256 hashes. The files retain their original ownership.

## Phigros gameplay HUD

The optional Phigros HUD in Preview and MP4 export uses the `Level` scene's
gameplay layout and original pause and progress sprites from **Phigros 4.1.0**,
Android build 161, by **PigeonGames**. PhiStudio uses them with permission, as
confirmed by the project maintainer. The Rust renderer shares the Source Han
Sans & Saira Hybrid Regular face listed above. The
[HUD manifest](assets/video/hud/SOURCE.json) records the source scene, runtime
layout methods and hashes. The original HUD design and sprites retain their
ownership and are separate from PhiStudio's GPL license.

## Noise Fields

Noise Fields in `crates/phistudio-prpr/src/noise_fields` use shaders, material
parameters and decoded textures extracted from the user-supplied Phigros Android
build 160 XAPK. These game assets retain their original ownership; the project's
GPL license does not relicense them. The geometry adapter was informed by
[Phira PR #901](https://github.com/TeamFlos/phira/pull/901) at
`0afa0fa11320a7c457f2fcce536c446df4b898ed` (2923fzyxfkj, GPL-3.0), then checked
against the supplied build's `PreviewBlockControl` and `GetEase` ARM64 methods.
The source manifest and adaptation details are in
`crates/phistudio-prpr/src/noise_fields/SOURCE.json` and `docs/NOISE-FIELDS.md`.

The optional color material mapping adapts PhiStudio Java's
`NoiseFieldColorShaders.java` at the MIT-licensed revision listed above. Field
forms and the Line2Area protocol were also studied at that revision; retained
source data and generated marker guides are separate from the extracted Phigros
resources. The 1×1 marker PNG in `assets/noise-fields` is generated by this project.

Noise editor behavior and Next 220 schema were studied in rpe-next at
`a9c5bc2b776513bac015516e916258be2f452f81`; the Rust implementation does not include
rpe-next implementation code. Regression data in
`crates/phistudio-core/tests/fixtures/noise-fields` comes from GPL-3.0 Phira Pro at
`d4b62e04d7d827d481812e49cee0b69d0fab46ad`. Its `SOURCE.json` retains original paths
and hashes; the samples record the rpe-next generator revision separately.

## Editor sounds and shader presets

- **Kenney** supplies the CC0-1.0 source clips for the four sampled editor
  palettes. PhiStudio trims, mixes to mono and normalizes selected cues from
  [UI Audio](https://kenney.nl/assets/ui-audio),
  [Interface Sounds](https://kenney.nl/assets/interface-sounds),
  [Digital Audio](https://kenney.nl/assets/digital-audio) and
  [Sci-Fi Sounds](https://kenney.nl/assets/sci-fi-sounds). The source archives,
  member names and hashes are recorded in `assets/editor-sounds/SOURCE.json`.
  Original notices are retained in `licenses/editor-sounds/`.
- **GPUImage** supplies the BSD-3-Clause algorithms for the Sepia and Posterize
  GLSL ES presets, adapted from
  [BradLarson/GPUImage at commit 167b038](https://github.com/BradLarson/GPUImage/tree/167b0389bc6e9dc4bb0121550f91d8d5d6412c53/framework/Source).
  Each shader carries the upstream notice into exported projects. The app also
  ships `licenses/GPUImage-BSD-3-Clause.txt`.

## Independently implemented features

The audio-guide analyzer and project version-control implementation are original
Rust code. They do not bundle a neural model or an external analysis program.
Feature behavior was informed in part by
[rpe-next](https://github.com/kclg-YSJ/rpe-next); no rpe-next source code or model
weights are included. This reference does not imply that rpe-next is licensed
under this project's GPL license.

Application icon variants share the original PhiStudio Rust IPA artwork through
`tools/icon_art.py`; they are not taken from a third-party icon pack.

## Direct Rust dependencies

The table covers normal and build dependencies declared by workspace members
across supported targets. License expressions come from the resolved package
manifests. Regenerate it with `python3 tools/third-party.py`.

<!-- BEGIN cargo inventory -->
| Package | Locked version | Manifest license |
| --- | --- | --- |
| anyhow | 1.0.104 | MIT OR Apache-2.0 |
| async-trait | 0.1.92 | MIT OR Apache-2.0 |
| base64 | 0.22.1 | MIT OR Apache-2.0 |
| cc | 1.9.0 | MIT OR Apache-2.0 |
| chrono | 0.4.45 | MIT OR Apache-2.0 |
| csv | 1.4.0 | Unlicense/MIT |
| egui | 0.21.0 | MIT OR Apache-2.0 |
| egui-miniquad | 0.14.0 | MIT OR Apache-2.0 |
| fastblur | 0.1.1 | MIT |
| fs2 | 0.4.3 | MIT/Apache-2.0 |
| futures-util | 0.3.34 | MIT OR Apache-2.0 |
| glam | 0.30.10 | MIT OR Apache-2.0 |
| glyph_brush | 0.7.12 | Apache-2.0 |
| image | 0.25.10 | MIT OR Apache-2.0 |
| jni | 0.21.1 | MIT/Apache-2.0 |
| keyring | 4.2.0 | MIT OR Apache-2.0 |
| libloading | 0.8.9 | ISC |
| macroquad | 0.3.25 | MIT/Apache-2.0 |
| matrixmultiply | 0.3.11 | MIT/Apache-2.0 |
| pollster | 0.4.0 | Apache-2.0/MIT |
| prpr | 0.8.2 | GPL-3.0-only |
| prpr-l10n | 0.1.0 | See upstream notices |
| pulldown-cmark | 0.13.6 | MIT |
| quinn | 0.11.12 | MIT OR Apache-2.0 |
| rcgen | 0.14.6 | MIT OR Apache-2.0 |
| reqwest | 0.12.28 | MIT OR Apache-2.0 |
| ring | 0.17.14 | Apache-2.0 AND ISC |
| rustfft | 6.4.1 | MIT OR Apache-2.0 |
| sasa | 0.1.0 | See upstream notices |
| semver | 1.0.28 | MIT OR Apache-2.0 |
| serde | 1.0.229 | MIT OR Apache-2.0 |
| serde_json | 1.0.154 | MIT OR Apache-2.0 |
| serde_yaml | 0.9.34+deprecated | MIT OR Apache-2.0 |
| sha2 | 0.10.9 | MIT OR Apache-2.0 |
| tempfile | 3.27.0 | MIT OR Apache-2.0 |
| thiserror | 2.0.21 | MIT OR Apache-2.0 |
| tokio | 1.54.1 | MIT |
| tokio-tungstenite | 0.30.0 | MIT |
| ttf-parser | 0.25.1 | MIT OR Apache-2.0 |
| url | 2.5.9 | MIT OR Apache-2.0 |
| wasmi | 2.0.5 | MIT/Apache-2.0 |
| zip | 9.0.5 | MIT |
<!-- END cargo inventory -->

## Verification

Run these commands from the repository root to verify retained source and asset
provenance:

```sh
python3 tools/third-party.py --check
python3 tools/verify-prpr-source.py
python3 tools/verify-note-skin.py
python3 tools/verify-preview-assets.py
python3 tools/verify-noise-fields.py
python3 tools/generate-icons.py --check
```
