# Audio stems and guides

Open **Audio guide** from the note-grid toolbar. Under **Stem separation**
choose **UMX · Vocals and accompaniment** for two tracks or **UMX-HQ · Four
stems** for vocals, drums, bass and other instruments. The model preference is
stored in editor settings. **Separation off** is the default.

Select **Separate music** to process the current song. The first run may
download 36 MB for UMX or 143 MB for UMX-HQ. Verified files are reused offline.
The song stays on the device. The progress control distinguishes preparing the
model from running separation, and **Cancel** stops either stage.

Once the stems are ready, check one or more under **Playback and guide source**.
The mix drives the waveform and attacks, and **Show stem spectrograms** displays
the selected tracks in separate frequency lanes. **Import stem…** adds aligned
audio files through the platform picker, up to four files per song. All tracks
start at the original music's zero point, share the chart offset, and are padded
or trimmed to the original duration. Use untrimmed stems from the same recording.
The note generator can use the mixed attacks on the original chart clock.
Play, pause, seek and playback rate continue to use the native music transport.
Choose **Original music** to return to the mix. Changing projects or disabling
separation releases the temporary stems. The source music, chart, history and
saved package are independent of this audition.

## Local resources

The separator processes songs up to ten minutes at 44.1 kHz. Private temporary
audio uses approximately 21 MB per minute per stem. Stem PCM is mixed on the
worker in blocks and only the active mix is kept decoded for repeated playback.
Model weights stay
under `audio-stems-v1/open-unmix` in private application storage. A failed
download keeps any already verified checkpoint files available for retry.

The CPU runtime uses the licensed UMX vocal model in two-stem mode and the four
official UMX-HQ models in four-stem mode. The former reconstructs accompaniment
from the residual. The latter normalizes the four learned magnitude masks to
reconstruct the stereo mixture. Both use centered Hann STFT windows, bounded
blocks with context and crossfades. The implementation uses RustFFT and
matrixmultiply on the worker thread and requires no external inference runtime.

The checkpoint catalog pins file lengths, SHA-256 values and the floating point
tensor offsets from the original CPU state dictionaries. The loader reads only
these tensor ranges after verifying the complete digest. The layer layout and
inference semantics follow the [Open-Unmix reference model](https://github.com/sigsep/open-unmix-pytorch/blob/master/openunmix/model.py).
Model files and license information are available from the [UMX record](https://zenodo.org/records/3340804)
and the [UMX-HQ record](https://zenodo.org/records/3267291).

## Validation

The offline checkpoint test ran both released models on ARM across a block
boundary and reconstructed the mixture within 0.000002 per sample. On that host
the optimized two- and four-stem cases processed 4.05 seconds in about 0.41 and
1.57 seconds respectively. The standard test suite checks stereo reconstruction,
resampling, checkpoint lengths and digests, preferences and stale job ownership.

The desktop Miniquad probe passed in landscape and at 360×780 logical points
with density 2.75. It processed a music sample, canceled and restarted a request,
downloaded and verified a fresh two-stem model at the compact size, auditioned
stems with the native transport and verified different waveform/attack sources.
The project JSON and original PCM stayed intact. The original audio guide GPU
regression also passed. Evidence is under `artifacts/checks/audio-stems`.

Workspace validation recorded 884 passing tests and 27 ignored tests. The
official checkpoint test also ran separately with the pinned files. Desktop
build, all-target Clippy and Android arm64 library check passed. The touch input
and Android build checks were performed on the development host.
