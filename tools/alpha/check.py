"""Drive the compiled WebView UI against the actual editor, then replay edits in prpr."""
import io
import json
import wave
import zipfile
from pathlib import Path
from shutil import which
import subprocess
from tempfile import TemporaryDirectory

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
HOST = ROOT / 'target/debug/examples/alpha-host'
OUT = ROOT / 'artifacts/checks/alpha'


def check_scrolling_labels(page):
    # Capture drawing commands, not a second implementation of the timeline.
    page.evaluate('''() => {
        for(const canvas of document.querySelectorAll('canvas')){
          const g=canvas.getContext('2d'), draw=g.fillText, rect=g.fillRect;
          canvas.labels=[];canvas.ink={};
          g.fillRect=function(x,y,w,h){
            if(x===0 && y===0){canvas.labels=[];canvas.ink={}}
            if(x===1 && h===20)canvas.labels.push(['badge', y+10]);
            rect.call(this,x,y,w,h);
          };
          g.fillText=function(text,x,y,...args){
            canvas.labels.push([text,y]);
            const sample=text==='49'||text==='115';
            const image=()=>g.getImageData(0,0,Math.ceil(60*devicePixelRatio),canvas.height).data;
            const before=sample && image();
            draw.call(this,text,x,y,...args);
            if(sample){
              const after=image();
              let changed=0;
              for(let i=0;i<after.length;i+=4)if(after[i]!==before[i])changed++;
              canvas.ink[text]=changed;
            }
          };
          canvas.restore=()=>{g.fillText=draw;g.fillRect=rect};
        }
    }''')
    seek = page.get_by_label('Seek', exact=True)
    ruler = page.get_by_label('Note timeline')
    events = page.get_by_label('Event timeline')
    height = ruler.evaluate('c=>c.clientHeight')
    head, step = height * .845, height / 7.82

    def frame(beat):
        seconds = round(beat*60/140, 3)
        seek.fill(f'{seconds:g}')
        actual = seconds*140/60
        labels = ruler.evaluate('c=>c.labels')
        assert ['badge',head] in labels and [f'{actual:.1f}',head+4] in labels, labels
        return labels, events.evaluate('c=>c.labels'), actual

    for fraction in [.14, .31, .49, .63, .78, .97]:
        frame(42+fraction)
    # The Move X end value 115 and beat 49 have the same baseline offset.
    # Both anchors cross both edges continuously, even with glyphs partially offscreen.
    for edge in [0, height]:
        counts={'49':[], '115':[]}
        for offset in [-11, -8, -5, -2, 1, 4, 7, 10, 13]:
            labels, captions, actual = frame(49 + (edge+offset-head-4)/step)
            expected = head-(49-actual)*step+4
            for values, target in [(labels,'49'),(captions,'115')]:
                assert any(v==target and abs(y-expected)<.01 for v,y in values), (expected,values)
            ink=page.evaluate("() => Array.from(document.querySelectorAll('canvas'),c=>c.ink)")
            counts['49'].append(ink[0]['49'])
            counts['115'].append(ink[1]['115'])
        for pixels in counts.values():
            if edge:
                pixels.reverse()
            assert pixels[0]==0 and pixels[-1]>0 and any(0<p<pixels[-1]*.92 for p in pixels),pixels
    print('Playhead and partial glyph pixels verified at both canvas edges')
    seek.fill('18')
    page.evaluate('''() => document.querySelectorAll('canvas').forEach(c=>c.restore())''')


def check_chart(page, tap, states):
    def open_page(name):
        tap('Chart')
        page.get_by_label('Chart page').select_option(label=name)

    open_page('Lines')
    page.get_by_label('New line name').fill('Orbit')
    tap('Add line')
    assert states[-1]['focus']==1
    assert states[-1]['lines'][1]['name']=='Orbit'
    open_page('Line properties')
    page.get_by_label('Parent',exact=True).select_option('0')
    page.get_by_label('Anchor X').fill('0.25')
    page.get_by_label('Z order').fill('3')
    tap('Apply line')
    props=states[-1]['lines'][1]['properties']
    assert props['father']==0 and props['anchor']==[.25,.5] and props['zOrder']==3
    open_page('Groups')
    page.get_by_label('New group').fill('Foreground')
    tap('Add group')
    open_page('Groups')
    page.get_by_label('Group',exact=True).select_option('1')
    tap('Assign selected lines')
    assert states[-1]['lines'][1]['properties']['Group']==1
    open_page('Lines')
    tap('Duplicate line')
    assert len(states[-1]['lines'])==3
    open_page('Lines')
    page.get_by_label('Move to',exact=True).select_option('0')
    tap('Move line')
    assert states[-1]['lines'][2]['properties']['father']==1
    tap('Undo')
    assert states[-1]['lines'][1]['properties']['father']==0
    open_page('Lines')
    page.get_by_label('Manage line').select_option('2')
    tap('Delete line')
    tap('Confirm delete')
    assert len(states[-1]['lines'])==2
    open_page('BPM')
    page.get_by_label('Change beat').fill('4')
    page.get_by_label('New BPM').fill('180')
    tap('Add BPM')
    assert states[-1]['tempo'][1]==[4,2,180]
    open_page('BPM')
    page.get_by_label('Tempo map').select_option('1')
    page.get_by_label('New BPM').fill('150')
    tap('Update BPM')
    assert states[-1]['tempo'][1][-1]==150
    open_page('BPM')
    page.get_by_label('Tempo map').select_option('1')
    tap('Delete BPM')
    tap('Confirm delete')
    assert len(states[-1]['tempo'])==1
    tap('Undo')
    assert states[-1]['tempo'][1][-1]==150
    open_page('Metadata')
    page.get_by_label('Charter',exact=True).fill('Author')
    page.get_by_label('Offset (ms)').fill('-6.5')
    tap('Apply metadata')
    assert states[-1]['chart']['metadata']['offset_ms']==-6.5
    cursor = states[-1]['chart']['cursor']
    tap('Panels')
    tap('History')
    tap('Start of history')
    assert states[-1]['chart']['cursor']==0 and len(states[-1]['lines'])==1
    tap('Panels')
    tap('History')
    page.locator('article .entry:visible').first.tap()
    page.wait_for_function('() => !document.querySelector("article")')
    assert states[-1]['chart']['cursor']==cursor and len(states[-1]['lines'])==2


def check_recovery():
    def run(root, *actions):
        result=subprocess.run([HOST,root],input=''.join(json.dumps(a)+'\n' for a in actions),text=True,
                              stdout=subprocess.PIPE,timeout=10,check=True)
        return [json.loads(row) for row in result.stdout.splitlines()]
    with TemporaryDirectory() as root:
        state=dict(op='state',revision=0)
        edit=dict(op='add',revision=1,line=0,grid=4,beat=12,x=0,kind=1,view=dict(beat=10.125,line=0))
        first=run(root,dict(op='blank',title='Crash test',bpm=135,revision=0),edit)
        assert first[-1]['dirty'] and first[-1]['checkpointWarning'] is None
        restored=run(root,state)[0]
        assert restored['title']=='Crash test' and restored['dirty'] and not restored['undo']
        assert restored['restored']==dict(beat=10.125,line=0)
        assert restored['lines'][0]['notes'][0]['beat']==12
        rev=restored['revision']
        assert 'error' in run(root,dict(op='open',revision=rev,key='../missing'))[0]
        assert run(root,state)[0]['dirty']
        saved=run(root,dict(op='save',revision=rev))[0]
        assert not saved['dirty']
        assert run(root,state)[0]['title']=='Meridian'
        run(root,dict(op='blank',title='Discard',bpm=135,revision=0),edit,dict(op='discard',revision=2))
        assert not run(root,state)[0]['dirty']
        run(root,dict(op='blank',title='Undo',bpm=135,revision=0),edit,dict(op='undo',revision=2))
        assert not run(root,state)[0]['dirty']
        print('Crash recovery, explicit save, undo and discard OK')


def check_package(page, root, tap, ready, states, send):
    chart = json.loads((ROOT / 'assets/charts/phistudio-demo.rpe.json').read_text())
    audio = io.BytesIO()
    with wave.open(audio, 'wb') as wav:
        wav.setparams((2, 2, 44100, 0, 'NONE', ''))
        wav.writeframes(bytes(44100 * 4 * 2))
    image=(ROOT / 'assets/skins/phigros/click.png').read_bytes()
    with zipfile.ZipFile(root / 'incoming.zip','w') as package:
        package.writestr('folder/silence.wav', audio.getvalue())
        package.writestr('folder/art.png', image)
        package.writestr('folder/info.yml', 'name: Packaged chart\nchart: hard.json\nmusic: silence.wav\nillustration: art.png\noffset: -0.125\n')
        package.writestr('folder/easy.json', json.dumps(chart))
        chart['META']['offset']=25
        package.writestr('folder/hard.json', json.dumps(chart))

    tap('Projects')
    tap('Import ZIP / PEZ')
    picker=states[-1]['picker']
    assert len(picker['choices'])==2 and picker['suggested']==1, picker
    page.locator('article .entry:visible').nth(1).tap()
    ready()
    if page.get_by_role('button',name='Discard',exact=True).count():
        tap('Discard')
    assert states[-1]['title']=='Packaged chart'
    expected=states[-1]['media']
    assert expected['music']=='silence.wav' and expected['image']=='art.png' and abs(expected['offset']+.1)<1e-6, expected
    page.evaluate('generation => window.mediaReady(JSON.stringify({generation,duration:2,peaks:[0,25,100,150,230,200,100,20]}))',states[-1]['generation'])
    tap('Panels')
    tap('Audio')
    assert page.get_by_text('silence.wav',exact=False).count()==1
    page.get_by_label('Music volume').fill('40')
    page.get_by_label('Hits volume').fill('20')
    assert page.evaluate('() => window.volume')==[.4,.2]
    page.get_by_label('Waveform on note grid').uncheck()
    tap('Close menu')
    tap('Tools')
    tap('Add Flick')
    restored=json.loads(subprocess.run([HOST,root],input='{"op":"state","revision":0}\n',text=True,
                                      stdout=subprocess.PIPE,timeout=10,check=True).stdout)
    assert restored['dirty'] and restored['media']==expected and restored['origin']==states[-1]['origin']
    tap('Save copy')
    key=states[-1]['library'][0]
    tap('Projects')
    tap('Demo')
    assert states[-1]['media']['music'] is None
    tap('Projects')
    page.locator('article .entry:visible').filter(has_text='PhiStudio demo').last.tap()
    ready()
    assert states[-1]['media']==expected
    tap('Projects')
    tap('Export ZIP')
    with zipfile.ZipFile(root/'outgoing.zip') as package:
        assert package.read('silence.wav')==audio.getvalue() and package.read('art.png')==image
        assert len(json.loads(package.read('hard.json'))['judgeLineList'][0]['notes'])==5
        assert len(json.loads(package.read('easy.json'))['judgeLineList'][0]['notes'])==4
    tap('Projects')
    page.locator('article .entry:visible').first.tap()
    ready()
    assert len(states[-1]['picker']['choices'])==2
    tap('Close menu')
    rev=json.loads(send('{"op":"state","revision":0}'))['revision']
    with zipfile.ZipFile(root/'incoming.zip','w') as package:
        package.writestr('../outside',b'invalid')
    for invalid in [dict(op='archive'),dict(op='browse',key='../'),
                    dict(op='activate',key=picker['key'],index=2)]:
        assert 'error' in json.loads(send(json.dumps(dict(revision=rev,**invalid))))
    assert json.loads(send('{"op":"state","revision":0}'))['media']==expected
    assert not (root/'outside').exists()
    # A new process reloads the copy with resources, decodes audio and seeks.
    run=subprocess.run(['xvfb-run','-a',HOST,root,'--render'],text=True,cwd=ROOT,
                       timeout=45,check=True,
                       input=json.dumps(dict(op='open',revision=0,key=key))+'\n',stdout=subprocess.PIPE)
    report=next(json.loads(line) for line in run.stdout.splitlines() if line.startswith("{") and '"ok"' in line)
    assert report["ok"]==1 and report["duration"]>1.99 and report["bins"]>100, report
    tap('Projects')
    tap('Demo')
    tap('Tools')
    tap('Add Tap')
    tap('Projects')
    page.get_by_text('Project with music and artwork',exact=True).tap()
    (root/'incoming.media').write_bytes(audio.getvalue())
    tap('Choose music Up to 64 MiB')
    assert states[-1]['inputs']['audio']['details']=='2.000 seconds'
    (root/'incoming.media').write_bytes(image)
    tap('Choose image Up to 32 MiB')
    tap('Use current chart')
    assert not states[-1]['dirty'] and len(states[-1]['lines'][0]['notes'])==5
    assert states[-1]['media']['music']=='audio.wav' and states[-1]['media']['image']=='illustration.png'
    assert not (root/'new.audio').exists() and not (root/'new.image').exists()
    tap('Projects')
    tap('Export ZIP')
    with zipfile.ZipFile(root/'outgoing.zip') as package:
        assert package.read('audio.wav')==audio.getvalue() and package.read('illustration.png')==image
    print('ZIP selection, native audio, packaged save, reload, export and rejection OK')


def test(page, root, host):
    errors, history, states = [], [], []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.set_default_timeout(6500)

    sizes=[]
    def send(raw):
        request=json.loads(raw)
        if request['op'] in ('audio','image'):
            request['name']='song.wav' if request['op']=='audio' else 'cover.png'
            raw=json.dumps(request)
        host.stdin.write(raw + '\n')
        host.stdin.flush()
        result = host.stdout.readline()
        sizes.append(len(result.encode()))
        state=json.loads(result)
        if 'delta' in state:
            assert 'lines' not in state
            host.stdin.write('{"op":"state","revision":0}\n')
            host.stdin.flush()
            complete=json.loads(host.stdout.readline())
            state['lines']=complete['lines']
            assert complete['revision']==state['revision']
        states.append(state)
        history.append(raw)
        return result

    def configure(raw):
        host.stdin.write(json.dumps(dict(**json.loads(raw),op='configure',revision=0))+'\n')
        host.stdin.flush()
        result=json.loads(host.stdout.readline())
        assert result=={'configured':True},result
    page.expose_function('hostConfigure',configure)
    page.expose_function('hostPost', send)
    page.evaluate("""() => {
        window.Phi = {
            configure: raw=>window.hostConfigure(raw),
            volume: (...values) => window.volume=values,
            post: async raw => window.receive(await window.hostPost(raw)),
            move: (ms, play, rate) => { window.transport = [ms,play]; window.rate = rate },
            viewport: (...box) => window.area = box, close: () => {}
        }
    }""")

    page.route('https://alpha.invalid/studio.ttf',
               lambda route: route.fulfill(path=ROOT / 'assets/fonts/phira.ttf',
                                           headers={'Access-Control-Allow-Origin': '*'}))
    page.set_content((ROOT / 'tools/alpha/dist/index.html').read_text())
    page.get_by_label('Note timeline').wait_for()
    page.evaluate('() => document.fonts.ready')
    assert page.evaluate('() => window.transport') == [18000, False]
    assert states[0]['title'] == 'Meridian'

    def ready():
        page.wait_for_function('() => document.querySelector("main").ariaBusy === "false"')
        assert not errors, errors
        assert 'error' not in states[-1], states[-1]

    def tap(name):
        scope = page.locator('article').last if page.locator('article').count() else page
        if scope is page and name == 'Tools':
            scope = page.locator('footer')
        scope.get_by_role('button', name=name, exact=True).tap()
        ready()

    def move_x():
        return states[-1]['lines'][0]['layers'][0][0][2]

    def field(name, value):
        control = page.get_by_label(name, exact=True)
        control.fill(str(value))
        control.press('Enter')
        ready()

    def drag(x, y, dx, dy):
        page.mouse.move(x, y)
        page.mouse.down()
        page.mouse.move(x+dx, y+dy, steps=6)
        page.mouse.up()
        ready()

    cdp = page.context.new_cdp_session(page)

    def touch_drag(x, y, dy, cancel=False):
        # Pace the movements as a drag and stop before lifting to avoid a fling.
        for i in range(7):
            cdp.send('Input.dispatchTouchEvent', dict(type='touchMove' if i else 'touchStart',
                     touchPoints=[dict(x=x, y=y + dy*i/6)]))
            page.wait_for_timeout(32)
        page.wait_for_timeout(100)
        cdp.send('Input.dispatchTouchEvent', dict(type='touchCancel' if cancel else 'touchEnd',
                                                 touchPoints=[]))
        ready()

    page.set_viewport_size(dict(width=890,height=400))
    page.screenshot(path=OUT/'Alpha-5-projects.png')
    page.screenshot(path=OUT/'home.png',scale='css')
    tap('Close menu')
    for w, h in [(640, 320), (760, 342), (810, 364), (890, 400), (1068, 480)]:
        page.set_viewport_size(dict(width=w, height=h))
        page.wait_for_function('() => [...document.querySelectorAll("canvas")].every(e=>Math.abs(e.width-e.clientWidth*devicePixelRatio)<1)')
        page.screenshot(path=OUT / f'layout-{w}.png', scale='css')
        assert page.evaluate("""() => [...document.querySelectorAll('.strip button')].every(
          b=>getComputedStyle(b).flexDirection==='row' && b.scrollHeight<=b.clientHeight)""")
        assert page.locator('.strip').evaluate('el=>el.scrollWidth<=el.clientWidth'), w
        if w == 760:
            page.screenshot(path=OUT / 'Alpha-5-compact.png')
        if w == 1068:
            page.screenshot(path=OUT / 'Alpha-5.png')
        assert page.evaluate('''() => ['header','footer','main','aside'].every(
            sel=>{let e=document.querySelector(sel);return e.scrollWidth<=e.clientWidth})''')
    page.get_by_label('Playback speed').tap()
    page.get_by_role('listbox').get_by_role('option',name='0.5×',exact=True).tap()
    assert page.evaluate('() => window.rate')==.5
    page.get_by_label('Playback speed').tap()
    page.get_by_role('listbox').get_by_role('option',name='1×',exact=True).tap()
    check_scrolling_labels(page)
    # Pinch over a live hold draft. Preserve the beat at the pinch center.
    box=page.get_by_label('Note timeline').bounding_box()
    cx=box['x']+box['width']*.52
    cy=box['y']+box['height']*.5
    def contacts(kind, *xs):
        cdp.send('Input.dispatchTouchEvent',dict(type=kind,
                 touchPoints=[dict(x=x,y=cy,id=i+1) for i,x in enumerate(xs)]))
        page.wait_for_timeout(32)
    tap('Hold')
    initial=len(states)
    contacts('touchStart',cx-40)
    contacts('touchStart',cx-40,cx+40)
    contacts('touchMove',cx-80,cx+80)
    contacts('touchEnd')
    ready()
    assert len(states)==initial
    at=page.evaluate('() => window.transport[0]')/1000
    assert abs(at-(18+.345*3.91*60/140))<.01,at
    tap('Transport controls')
    tap('Reset view')
    assert page.get_by_label('Note timeline').count()
    page.get_by_label('Seek',exact=True).fill('18')
    tap('Projects')
    tap('Meridian')
    tap('Visible tracks')
    page.get_by_label('Move Y', exact=True).uncheck()
    tap('Close menu')
    assert page.locator('.channels span').all_text_contents() == ['Move X','Rotate','Alpha','Speed']
    tap('Visible tracks')
    tap('Show all')
    tap('Close menu')
    assert page.locator('.channels span').count()==5
    page.get_by_text('Curve and links', exact=True).tap()
    field('Link group', 7)
    assert move_x()['linkGroup']==7
    field('Easing left', .2)
    assert move_x()['left']==.2
    tap('Edit Bezier')
    handles = page.get_by_label('Bezier handles').bounding_box()
    drag(handles['x'] + handles['width']*106/400, handles['y']+handles['height']*127/166, 35, -28)
    assert float(page.get_by_label('X1').input_value())>.3
    tap('Apply Bezier')
    assert move_x()['bezier'][0]>.3
    tap('Use preset')
    assert move_x()['bezier'] is None
    for _ in range(4):
        tap('Undo')
    tap('Projects')
    tap('Meridian')
    field('Start value', -222)
    assert move_x()['start'] == -222
    tap('Undo')
    assert move_x()['start'] == -160
    tap('Redo')
    assert move_x()['start'] == -222
    tap('Undo')
    tap('Panels')
    tap('Switch theme')
    assert page.locator('main.light').count() == 1
    tap('Panels')
    tap('Switch theme')
    tap('Preview')
    page.wait_for_function('() => window.area[2] === 1 && window.area[3] > .8')
    page.get_by_label('Playback speed').select_option('1.5')
    tap('Play')
    assert page.evaluate('() => window.rate') == 1.5
    tap('Pause')
    touch_drag(410,160,50)
    assert page.evaluate('() => window.transport[0]') > 18100
    tap('Return to start')
    tap('Next step')
    assert page.evaluate('() => window.transport') == [107, False]
    tap('Editor')
    page.wait_for_function('() => window.area[2] === 0')
    tap('Projects')
    tap('Demo')
    tap('Event')
    events = page.get_by_label('Event timeline').bounding_box()
    unit = events['height'] / 7.82
    y = events['y'] + events['height'] * .845
    drag(events['x'] + events['width'] * .1, y - 1.25*unit, 0, -unit*2)
    assert states[-1]['event'] == [0, 1]
    field('End value', 180)
    page.get_by_label('Easing', exact=True).select_option('7')
    ready()
    ev = states[-1]['lines'][0]['layers'][0][0][1]
    assert (ev['beat'], ev['until'], ev['end'], ev['easing']) == (2, 4, 180, 7), ev
    tap('Select')
    center = events['x'] + events['width'] * .1
    page.touchscreen.tap(center, y - 2.25*unit)
    assert page.get_by_label('End value').input_value() == '180'
    drag(center, y - 3.25*unit, 0, -unit)
    assert states[-1]['lines'][0]['layers'][0][0][1]['until'] == 5
    tap('Undo')
    assert states[-1]['lines'][0]['layers'][0][0][1]['until'] == 4
    page.touchscreen.tap(center, y - 2.25*unit)
    tap('Delete')
    page.get_by_label('Event layer').select_option('2')
    tap('Event')
    drag(center, y - 1.25*unit, 0, -unit)
    assert states[-1]['lines'][0]['layers'][2][0][0]['beat'] == 2
    tap('Undo')
    page.get_by_label('Event layer').select_option('0')
    tap('Select')
    box = page.get_by_label('Note timeline').bounding_box()
    x = box['x'] + 39 + (box['width']-48)*(.5-300/1350)
    # Hold the Rust reply until the pending frame has painted. A drop must not flash its old position.
    page.evaluate("() => {window.sendNow=Phi.post;Phi.post=msg=>window.deferred=msg}")
    canvas = page.get_by_label('Note timeline')
    page.touchscreen.tap(x,y-unit*.25)
    page.mouse.move(x, y-unit*.25)
    page.mouse.down()
    page.mouse.move(x+50, y-unit*1.25, steps=6)
    before_drop = canvas.evaluate('c=>c.toDataURL()')
    page.mouse.up()
    page.wait_for_function('() => !!window.deferred')
    assert before_drop == canvas.evaluate('c=>c.toDataURL()')
    page.evaluate('() => {Phi.post=window.sendNow;return Phi.post(window.deferred)}')
    ready()
    assert before_drop == canvas.evaluate('c=>c.toDataURL()')
    first = states[-1]['lines'][0]['notes'][0]
    assert first['beat'] == 2 and first['x'] > -300
    tap('Undo')
    assert states[-1]['lines'][0]['notes'][0]['beat'] == 1
    drag(box['x']+box['width']-50, y-unit*5, -55, 0)
    reset = page.get_by_label('Reset horizontal camera')
    assert reset.is_enabled()
    tap('Reset horizontal camera')
    tap('X lock')
    drag(box['x']+box['width']-50, y-unit*5, -55, 0)
    assert reset.is_disabled()
    tap('X lock')
    rev=states[-1]['revision']
    touch_drag(x,y-unit*.25,unit)
    assert states[-1]['revision']==rev and page.evaluate('() => window.transport[0]')>300
    page.get_by_label('Seek',exact=True).fill('0.3')
    tap('Hold')
    touch_drag(x, y-unit*3.25, unit*2)
    hold = states[-1]['lines'][0]['notes'][-1]
    assert hold['kind'] == 2 and hold['end'] == 4, hold
    tap('Select')
    assert page.get_by_role('button',name='Select',exact=True).get_attribute('aria-pressed') == 'true'
    hx = box['x']+39+(box['width']-48)*(.5+hold['x']/1350)
    def ends():
        note=states[-1]['lines'][0]['notes'][-1]
        return note['beat'], note['end']
    rev = states[-1]['revision']
    page.touchscreen.tap(hx,y-unit*2)
    touch_drag(hx,y-unit*1.25,unit*.5,cancel=True)
    assert states[-1]['revision']==rev
    touch_drag(hx,y-unit*1.25,unit*.5)
    assert ends()==(1.5,4),ends()
    tap('Undo')
    assert ends()==(2,4)
    page.touchscreen.tap(hx,y-unit*2)
    touch_drag(hx,y-unit*3.25,-unit*.5)
    assert ends()==(2,4.5),ends()
    touch_drag(hx,y-unit*2.5,-unit*.5)
    assert ends()==(2.5,5),ends()
    tap('Undo')
    tap('Undo')
    page.touchscreen.tap(hx,y-unit*2.25)
    field('Length', 3)
    assert states[-1]['lines'][0]['notes'][-1]['end'] == 5
    tap('Add')
    page.touchscreen.tap(x,y-unit*.25)
    assert '2 notes selected' in page.locator('aside').inner_text()
    page.touchscreen.tap(x,y-unit*.25)
    assert '1 note selected' in page.locator('aside').inner_text()
    tap('Add')
    tap('Tools')
    tap('Mirror X')
    assert states[-1]['lines'][0]['notes'][-1]['x']==-hold['x']
    tap('Undo')
    assert states[-1]['lines'][0]['notes'][-1]['x']==hold['x']
    tap('Tools')
    tap('Select all notes')
    assert '5 notes selected' in page.locator('aside').inner_text()
    original = [n['x'] for n in states[-1]['lines'][0]['notes']]
    tap('Tools')
    tap('Mirror X')
    assert [n['x'] for n in states[-1]['lines'][0]['notes']] == [-v for v in original]
    tap('Undo')
    assert [n['x'] for n in states[-1]['lines'][0]['notes']] == original
    tap('Box')
    drag(box['x']+42, y-4, box['width']-60, -unit*4)
    tap('Delete')
    assert len(states[-1]['lines'][0]['notes']) < 4
    tap('Undo')
    assert len(states[-1]['lines'][0]['notes']) == 5
    # Mixed groups retain channel/index identity and move by one history entry.
    tap('Select')
    tap('Add')
    page.touchscreen.tap(x, y-unit*.25)
    page.touchscreen.tap(center, y+unit*.25)
    assert '1 note · 1 event selected' in page.locator('aside').inner_text()
    tap('Add')
    tap('Copy')
    assert states[-1]['clipboard'][0]['notes'] == states[-1]['clipboard'][0]['events'] == 1
    rev = states[-1]['revision']
    drag(x,y-unit*.25,16,-unit)
    moved = states[-1]['lines'][0]
    assert states[-1]['revision']==rev+1
    assert moved['layers'][0][0][0]['beat']==1 and any(n['beat']==2 and n['x']<-200 for n in moved['notes'])
    tap('Undo')
    assert states[-1]['lines'][0]['layers'][0][0][0]['beat']==0
    tap('Box')
    drag(events['x']+8,y+unit*.6,events['width']*.75,-unit*.78)
    assert 'events selected' in page.locator('aside').inner_text()
    tap('Edit')
    tap('Duplicate')
    assert states[-1]['lines'][0]['layers'][0][0][-1]['beat']==4
    tap('Undo')
    tap('Select')
    before=page.evaluate('() => window.transport')
    page.touchscreen.tap(box['x']+46,y-unit*4.25)
    assert page.evaluate('() => window.transport')==before
    page.get_by_label('Seek',exact=True).fill('2')
    page.get_by_label('Seek',exact=True).blur()
    page.keyboard.press('Control+v')
    ready()
    pasted=states[-1]['lines'][0]
    assert len(pasted['notes'])==6 and pasted['layers'][0][0][-1]['beat']==5
    tap('Cut')
    assert len(states[-1]['lines'][0]['notes'])==5
    tap('Edit')
    tap('Paste options…')
    page.get_by_label('Clipboard history').select_option(index=1)
    tap('Paste mirrored')
    assert states[-1]['lines'][0]['notes'][-1]['x']==300
    tap('Undo')
    tap('Undo')
    tap('Undo')
    assert len(states[-1]['lines'][0]['notes'])==5
    tap('Tools')
    page.get_by_label('Tool page').select_option(label='Selection')
    tap('Select all notes')
    tap('Tools')
    page.get_by_label('Tool page').select_option(label='Batch values')
    page.get_by_label('Batch property').select_option('X')
    page.get_by_label('Values',exact=True).fill('111')
    tap('Apply values')
    assert all(n['x']==111 for n in states[-1]['lines'][0]['notes'])
    tap('Undo')
    tap('Transport controls')
    tap('Start')
    tap('Close menu')
    tap('Erase')
    drag(x,y-unit,66,-unit)
    assert len(states[-1]['lines'][0]['notes'])<=3
    tap('Undo')
    assert len(states[-1]['lines'][0]['notes'])==5
    tap('Select')
    page.touchscreen.tap(center,y-.5*unit)
    tap('Tools')
    page.get_by_label('Tool page').select_option(label='Events')
    tap('Subdivide')
    assert len(states[-1]['lines'][0]['layers'][0][0])==2
    tap('Tools')
    page.get_by_label('Tool page').select_option(label='Events')
    tap('Join linear events')
    assert len(states[-1]['lines'][0]['layers'][0][0])==1
    tap('Projects')
    tap('2,400 notes')
    tap('Cancel')
    tap('2,400 notes')
    tap('Discard')
    assert sum(len(line['notes']) for line in states[-1]['lines']) == 2400
    full=sizes[-1]
    tap('Tools')
    tap('Add Tap')
    assert sum(len(line['notes']) for line in states[-1]['lines']) == 2401
    assert sizes[-1] < full/20, (full,sizes[-1])
    print(f'Dense chart reply {full} B, add one note {sizes[-1]} B')
    tap('Undo')
    assert sum(len(line['notes']) for line in states[-1]['lines']) == 2400
    tap('Projects')
    page.get_by_label('Chart title').fill('Test α')
    page.get_by_label('BPM', exact=True).fill('120')
    tap('Create')
    tap('Tools')
    tap('Add Flick')
    assert states[-1]['lines'][0]['notes'][0]['kind'] == 3
    page.get_by_label('Side',exact=True).select_option('0')
    ready()
    page.get_by_label('Fake',exact=True).check()
    ready()
    page.get_by_text('Appearance and timing',exact=True).tap()
    for label,value in [('Size',1.25),('Speed',1.5),('Visible time',3),('Y offset',10),
                        ('Alpha',200),('Judge area',.8)]:
        field(label,value)
    page.get_by_text('Exact beats',exact=True).tap()
    field('Exact start','1:1/7')
    note=states[-1]['lines'][0]['notes'][0]
    assert note['above']==0 and note['fake'] and note['begin']=='1:1/7'
    assert [note[k] for k in ('size','speed','visible','offset','alpha','area')]==[1.25,1.5,3,10,200,.8]
    check_chart(page, tap, states)
    tap('Save copy')
    assert not states[-1]['dirty']
    replay = list(history)
    tap('Projects')
    tap('Demo')
    tap('Projects')
    page.locator('.entry:visible').tap()
    ready()
    assert states[-1]['title'] == 'Test α' and states[-1]['lines'][0]['notes'][0]['kind'] == 3

    assert states[-1]['chart']['metadata']['charter']=='Author'
    assert states[-1]['lines'][1]['properties']['father']==0
    assert states[-1]['chart']['groups']==['Default','Foreground']
    fixture = json.loads((ROOT / 'assets/charts/phistudio-demo.rpe.json').read_text())
    fixture['BPMList'].append(dict(startTime=[2, 0, 1], bpm=120))
    fixture['custom'] = {'test': 42}
    fixture['judgeLineList'][0]['eventLayers'][0]['moveXEvents'][0]['extra'] = 'kept'
    fixture['judgeLineList'].append(fixture['judgeLineList'][0])
    (root / 'incoming.json').write_text(json.dumps(fixture))
    tap('Projects')
    tap('Import JSON / PEC')
    assert states[-1]['tempo'][1] == [2, .8, 120]
    page.touchscreen.tap(center, y - .5*unit)
    field('End value', 72)
    page.get_by_label('Judge line').select_option(index=1)
    tap('Tools')
    tap('Add Tap')
    tap('Projects')
    tap('Export JSON')
    out = json.loads((root / 'outgoing.json').read_text())
    assert out['custom'] == fixture['custom']
    assert [len(line['notes']) for line in out['judgeLineList']] == [4, 5]
    saved = out['judgeLineList'][0]['eventLayers'][0]['moveXEvents'][0]
    assert saved['extra'] == 'kept' and saved['end'] == 72, saved
    rev = states[-1]['revision']
    overlap = dict(op='event', line=0, layer=0, channel=0, beat=0, until=2, grid=4, revision=rev)
    assert 'overlap' in json.loads(send(json.dumps(overlap)))['error']
    unchanged = json.loads(send('{"op":"state","revision":0}'))
    assert unchanged['revision'] == rev and unchanged['lines'][0]['layers'][0][0][0]['end'] == 72
    for action in [dict(op='undo', revision=0), dict(op='open', key='../incoming.json'),
                   dict(op='delete', line=1, index=9999), dict(op='import')]:
        (root / 'incoming.json').write_text('invalid')
        assert 'error' in json.loads(send(json.dumps(dict({'revision': rev}, **action))))
    assert json.loads(send('{"op":"state","revision":0}'))['revision'] == rev
    check_package(page,root,tap,ready,states,send)
    tap('Panels')
    tap('Creation defaults')
    field('New note Size',1.25)
    page.get_by_text('New lines',exact=True).tap()
    field('New line Speed',7.75)
    tap('Close menu')
    tap('Grid')
    page.get_by_label('Columns',exact=True).select_option('13')
    page.get_by_label('Snap',exact=True).select_option('48')
    tap('Close menu')
    tap('Panels')
    tap('Preview settings')
    page.get_by_label('HUD style').select_option('phigros')
    page.get_by_label('Accuracy',exact=True).check()
    tap('Close menu')
    tap('Projects')
    tap('Create')
    assert states[-1]['lines'][0]['layers'][0][4][0]['start']==7.75
    tap('Tools')
    tap('Add Tap')
    assert states[-1]['lines'][0]['notes'][0]['size']==1.25
    tap('Save copy')
    for name in ['Resize sidebar','Resize grids']:
        handle=page.get_by_label(name)
        rect=handle.bounding_box()
        drag(rect['x']+7,rect['y']+50,-40,0)
        assert handle.bounding_box()['x'] < rect['x']-35
    page.wait_for_timeout(250)
    ready()
    reopened=json.loads(subprocess.run([HOST,root],input='{"op":"state","revision":0}\n',text=True,
                                      stdout=subprocess.PIPE,timeout=10,check=True).stdout)
    prefs=reopened['preferences']
    assert prefs['sideWidth']>190 and prefs['split']<.55
    assert prefs['columns']==13 and prefs['grid']==48 and prefs['editor']['style']=='phigros'
    assert prefs['editor']['accuracy'] and prefs['editor']['note']['size']==1.25
    run=subprocess.run(['xvfb-run','-a',HOST,root,'--render'],text=True,cwd=ROOT,
                       timeout=40,check=True,input='{"op":"demo","revision":0}\n',stdout=subprocess.PIPE)
    assert '"ok":1' in run.stdout
    print('New note and line defaults, grid and native HUD settings OK')
    print('UI, edit history, library, import, export and invalid commands OK')
    return replay


if __name__ == '__main__':
    check_recovery()
    OUT.mkdir(exist_ok=True, parents=True)
    with TemporaryDirectory() as root, sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=which('chromium'))
        page = browser.new_page(has_touch=True, device_scale_factor=2.5)
        with subprocess.Popen([HOST, root], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              text=True, bufsize=1) as host:
            commands = test(page, Path(root), host)
        browser.close()
    with TemporaryDirectory() as root:
        run = subprocess.run(['xvfb-run', '-a', HOST, root, '--render'], text=True, cwd=ROOT,
                             input='\n'.join(commands)+'\n', stdout=subprocess.PIPE,
                             timeout=90, check=True)
        assert run.stdout.count('"ok":') == len(commands), run.stdout
        updates=run.stdout.count('"incremental":true')
        assert updates>10, updates
        print(f'prpr rendered {len(commands)} editor states, {updates} incremental')
