"""Drive the compiled WebView UI against the actual editor, then replay edits in prpr."""
import json
from pathlib import Path
from shutil import which
import subprocess
from tempfile import TemporaryDirectory

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
HOST = ROOT / 'target/debug/examples/alpha-host'
OUT = ROOT / 'artifacts/checks/alpha'


def test(page, root, host):
    errors, history, states = [], [], []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.set_default_timeout(4000)

    def send(raw):
        host.stdin.write(raw + '\n')
        host.stdin.flush()
        result = host.stdout.readline()
        states.append(json.loads(result))
        history.append(raw)
        return result

    page.expose_function('hostPost', send)
    page.evaluate("""() => {
        window.Phi = {
            post: async raw => window.receive(await window.hostPost(raw)),
            move: (ms, play) => window.transport = [ms,play],
            viewport: (...box) => window.area = box, close: () => {}
        }
    }""")
    page.set_content((ROOT / 'tools/alpha/dist/index.html').read_text())
    page.locator('canvas').wait_for()
    page.wait_for_function('() => !!window.area')
    assert page.evaluate('() => window.transport') == [300, False]

    def ready():
        page.wait_for_function("() => !document.querySelector('.strip .add:disabled')")
        assert not errors, errors
        assert 'error' not in states[-1], states[-1]

    def tap(name):
        page.get_by_role('button', name=name, exact=True).tap()
        ready()

    def note():
        return states[-1]['lines'][0]['notes'][0]

    for w, h in [(640, 320), (890, 400)]:
        page.set_viewport_size(dict(width=w, height=h))
        page.wait_for_function('() => document.querySelector("canvas").clientWidth === innerWidth')
        assert page.evaluate("""() => ['header','.strip','.transport','.types'].every(
            sel=>{let e=document.querySelector(sel);return e.scrollWidth<=e.clientWidth})""")
        page.screenshot(path=OUT / f'layout-{w}.png', scale='css')
    tap('Switch theme')
    assert page.locator('main.light').count() == 1
    tap('Switch theme')
    tap('Expand preview')
    page.wait_for_function('() => window.area[2] === 1 && window.area[3] > .8')
    tap('Restore editor')
    page.wait_for_function('() => window.area[2] < .8')
    tap('Play')
    page.evaluate('() => window.clockTick(600)')
    tap('Pause')
    tap('Return to start')
    tap('Next step')
    assert page.evaluate('() => window.transport') == [100, False]
    tap('Increase Beat')
    assert note()['beat'] == 1.25 and states[-1]['dirty']
    tap('Undo')
    assert note()['beat'] == 1
    tap('Redo')
    assert note()['beat'] == 1.25
    box = page.locator('canvas').bounding_box()
    x = box['width'] * (.32 + 1/8)
    y = box['y'] + 32 + (box['height'] - 42) * (.5 + 300/1350)
    page.touchscreen.tap(round(x), round(y))
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(x+box['width']/8, y-15, steps=6)
    page.mouse.up()
    ready()
    assert note()['beat'] == 2.25 and note()['x'] > -300, note()
    tap('Hold')
    tap('Increase Length')
    assert note()['end'] == 3.5
    tap('Above')
    assert note()['above'] == 2
    tap('Delete')
    assert len(states[-1]['lines'][0]['notes']) == 3
    tap('Add Hold')
    assert states[-1]['selected'] == 3
    tap('Projects')
    tap('2,400 notes')
    tap('Cancel')
    tap('2,400 notes')
    tap('Discard')
    assert sum(len(line['notes']) for line in states[-1]['lines']) == 2400
    tap('Projects')
    page.get_by_label('Chart title').fill('Test α')
    page.get_by_label('BPM', exact=True).fill('120')
    tap('Create')
    tap('Flick')
    tap('Add Flick')
    assert note()['kind'] == 3
    tap('Save copy')
    assert not states[-1]['dirty']
    replay = list(history)
    tap('Projects')
    tap('Demo')
    tap('Projects')
    page.locator('.entry').tap()
    ready()
    assert states[-1]['title'] == 'Test α' and note()['kind'] == 3

    fixture = json.loads((ROOT / 'assets/charts/phistudio-demo.rpe.json').read_text())
    fixture['BPMList'].append(dict(startTime=[2, 0, 1], bpm=120))
    fixture['custom'] = {'test': 42}
    fixture['judgeLineList'].append(fixture['judgeLineList'][0])
    (root / 'incoming.json').write_text(json.dumps(fixture))
    tap('Projects')
    tap('Import RPE JSON')
    assert states[-1]['tempo'][1] == [2, .8, 120]
    page.get_by_label('Judge line').select_option(index=1)
    tap('Add Tap')
    tap('Export JSON')
    out = json.loads((root / 'outgoing.json').read_text())
    assert out['custom'] == fixture['custom']
    assert [len(line['notes']) for line in out['judgeLineList']] == [4, 5]
    rev = states[-1]['revision']
    for action in [dict(op='undo', revision=0), dict(op='open', key='../incoming.json'),
                   dict(op='delete', line=1, index=9999), dict(op='import')]:
        (root / 'incoming.json').write_text('invalid')
        assert 'error' in json.loads(send(json.dumps(dict({'revision': rev}, **action))))
    assert json.loads(send('{"op":"state","revision":0}'))['revision'] == rev
    print('UI, edit history, library, import, export and invalid commands OK')
    return replay


if __name__ == '__main__':
    OUT.mkdir(exist_ok=True, parents=True)
    with TemporaryDirectory() as root, sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=which('chromium'))
        page = browser.new_page(has_touch=True, device_scale_factor=2)
        with subprocess.Popen([HOST, root], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              text=True, bufsize=1) as host:
            commands = test(page, Path(root), host)
        browser.close()
    with TemporaryDirectory() as root:
        run = subprocess.run(['xvfb-run', '-a', HOST, root, '--render'], text=True, cwd=ROOT,
                             input='\n'.join(commands)+'\n', stdout=subprocess.PIPE,
                             timeout=90, check=True)
        assert run.stdout.count('{"ok":') == len(commands), run.stdout
        print(f'prpr rendered {len(commands)} editor states')
