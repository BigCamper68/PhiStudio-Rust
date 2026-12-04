# Original Phira renderer

`prpr`, `prpr-auto-offset`, `prpr-l10n` and the optional `prpr-avc` are copied
from TeamFlos/phira commit `0afd16621dd66557841a8cffe6813afff63335ec`.
The local [touch filter, ZIP and Speed Bézier patches](PHISTUDIO-PATCH.md) are verified against the
original source. The outer workspace manifest includes the renderer members and
uses zip 9 and lru 0.18 for archive and cache safety fixes.
`UPSTREAM-Cargo.toml` retains the original. `UPSTREAM.json` records the SHA-256
and upstream Git blob of every copied file. Run
`python tools/verify-prpr-source.py` from the PhiStudio root to check them.

PhiStudio's editor integration lives outside this directory in
`crates/phistudio-prpr`; it supplies resource loading, skin and an editing clock.
The parser, animation evaluation and rendering use prpr with the documented patches.
