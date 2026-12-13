#!/usr/bin/env python3
"""Run under private Xvfb after building --example video-export-probe.
Requires ffmpeg/ffprobe in PATH. Compares the MP4 against actual prpr frame PNGs.
"""
import argparse,hashlib,json,os,re,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
for directory in ('results', 'fonts', 'audio', 'hud'):
    asset_root = ROOT / 'assets/video' / directory
    manifest = json.loads((asset_root / 'SOURCE.json').read_text())
    for name, record in manifest['files'].items():
        data = (asset_root / name).read_bytes()
        assert len(data) == record['bytes'], name
        assert hashlib.sha256(data).hexdigest() == record['sha256'], name
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--output',type=Path,default=ROOT/'artifacts/checks/video-export')
args=parser.parse_args();out=args.output.resolve();out.mkdir(parents=True,exist_ok=True)
frames=out/'frames';frames.mkdir(exist_ok=True)
env=dict(os.environ,PHISTUDIO_TEST_MOVIE_FRAMES=str(frames))
with (out/'probe.log').open('w') as log:
    subprocess.run([ROOT/'target/debug/examples/video-export-probe',out],cwd=ROOT,env=env,stdout=log,stderr=log,check=True,timeout=180)
report=json.loads((out/'result.json').read_text())
for name,count,audio in [('whole-song',110,True),('range-muted',30,False),('presentation',366,True)]:
    source=out/(name+'.mp4')
    meta=json.loads(subprocess.check_output(['ffprobe','-v','error','-show_streams','-show_format','-of','json',source],text=True))
    (out/(name+'-streams.json')).write_text(json.dumps(meta,indent=2)+'\n')
    video=[s for s in meta['streams'] if s['codec_type']=='video'];sound=[s for s in meta['streams'] if s['codec_type']=='audio']
    assert len(video)==1 and video[0]['codec_name']=='h264'
    assert [video[0]['width'],video[0]['height']]==[640,360]
    assert video[0]['avg_frame_rate']=='30/1' and int(video[0]['nb_frames'])==count
    assert abs(float(meta['format']['duration'])-count/30)<0.001
    assert len(sound)==int(audio)
    if audio:assert sound[0]['codec_name']=='aac' and sound[0]['sample_rate']=='48000' and sound[0]['channels']==2
    sections = [('0.000000' if name == 'whole-song' else '1.250000', 0, count)]
    if name == 'presentation':
        lengths = report['presentation_frames']
        assert lengths == [30, 45, 30, 111, 150]
        assert sum(lengths) == count
        labels = ['opening', 'lead-in', 'chart', 'outro', 'results']
        sections = [(label, sum(lengths[:i]), lengths[i]) for i, label in enumerate(labels)]
        for label in ('opening', 'lead-in', 'outro', 'results'):
            stills = sorted(frames.glob(label + '-*.png'))
            assert stills[0].read_bytes() != stills[-1].read_bytes(), label
        # No particles in this fixture. Only the HUD and field can move during transitions.
        def still(section, frame):
            return (frames / f'{section}-{frame:06}.png').read_bytes()
        assert still('lead-in', 10) != still('lead-in', 21) == still('lead-in', 44)
        assert still('chart', 29) == still('outro', 0) == still('outro', 6)
        assert still('outro', 6) != still('outro', 16) != still('outro', 27)
        assert still('outro', 27) == still('outro', 36) != still('outro', 46)
        assert still('outro', 46) != still('outro', 57) == still('outro', 110)
    scores = []
    for prefix, first, length in sections:
        stats = out / (name + '-' + prefix + '-psnr.txt')
        filters = (
            f'[0:v]format=yuv420p[ref];'
            f'[1:v]trim=start_frame={first}:end_frame={first + length},setpts=PTS-STARTPTS[mp4];'
            f'[ref][mp4]psnr=stats_file={stats}'
        )
        subprocess.run(['ffmpeg','-nostdin','-hide_banner','-loglevel','error',
                        '-framerate','30','-i',str(frames/(prefix+'-%06d.png')),
                        '-i',source,'-filter_complex',filters,
                        '-frames:v',str(length),'-f','null','-'],check=True)
        section_scores = [float(v) for v in re.findall(r'psnr_avg:([\d.]+|inf)',stats.read_text())]
        assert len(section_scores) == length and min(section_scores) > 32, (name, prefix, section_scores)
        scores.extend(section_scores)
    report[name]={'frames':count,'duration':meta['format']['duration'],
                  'minimum_frame_psnr_db':min(scores),'audio':audio}
# Decode AAC, measuring actual PCM rather than merely trusting the stream header.
audio=subprocess.check_output(['ffmpeg','-nostdin','-v','error','-i',out/'whole-song.mp4','-map','0:a:0','-f','s16le','-acodec','pcm_s16le','pipe:1'])
import array,math
samples=array.array('h',audio)
rms=math.sqrt(sum((v/32768.)**2 for v in samples)/len(samples))
assert rms>0.01,rms
report['decoded_audio_rms']=rms
results_pcm = subprocess.check_output(['ffmpeg','-nostdin','-v','error',
    '-i',out/'presentation.mp4','-map','0:a:0','-f','s16le','-acodec','pcm_s16le','pipe:1'])
results_pcm = array.array('h', results_pcm)
samples_per_frame = 48000 * 2 // 30
chart_start = sum(report['presentation_frames'][:2]) * samples_per_frame
chart_end = sum(report['presentation_frames'][:3]) * samples_per_frame
boundary = sum(report['presentation_frames'][:-1]) * samples_per_frame
# AAC windows can straddle the section boundary. The WAV unit test checks the exact sample.
assert max(map(abs, results_pcm[:chart_start - 8192])) < 16
assert max(map(abs, results_pcm[chart_start + 8192:chart_end - 8192])) > 1000
assert max(map(abs, results_pcm[chart_end + 8192:boundary - 8192])) < 16
reference_pcm = subprocess.check_output(['ffmpeg','-nostdin','-v','error',
    '-i',ROOT/'assets/video/audio/LevelOver3.wav','-t','1','-ar','48000',
    '-f','s16le','-acodec','pcm_s16le','pipe:1'])
reference_pcm = array.array('h', reference_pcm)
actual_pcm = results_pcm[boundary:boundary + len(reference_pcm)]
assert len(actual_pcm) == len(reference_pcm)
energy = math.sqrt(sum(x * x for x in actual_pcm) * sum(y * y for y in reference_pcm))
similarity = sum(x * y for x, y in zip(actual_pcm, reference_pcm)) / energy if energy else 0
assert similarity > 0.95, similarity
report['results_at_audio_similarity'] = similarity
(out/'verification.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
