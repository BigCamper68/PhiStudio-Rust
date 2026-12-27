"""Check the Android panel with the full Rust projection and a local transport stub."""
import json
from pathlib import Path
from shutil import which
import subprocess

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[3]


def projection(events=None):
    command = ["xvfb-run", "-a", ROOT / "target/debug/examples/web-preview", "--dense-check"]
    if events:
        command.append(json.dumps(events))
    result = subprocess.run(command, cwd=ROOT, timeout=60, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError(result.stderr)
    return next(json.loads(line)["timeline"] for line in result.stdout.splitlines()
                if line.startswith('{"timeline":'))


def check(browser, notes, width, height, density):
    page = browser.new_page(viewport={"width": width, "height": height},
                            device_scale_factor=density, has_touch=True)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.evaluate("""() => {
        window.events = [];
        window.Probe = {transport: (ms, play) => events.push([ms, play])};
    }""")
    page.set_content(Path(__file__).with_name("panel.html").read_text())
    assert not errors, errors
    assert page.evaluate("notes => setup(notes)", notes) == 2400
    for mode in [1, 2, 3]:
        page.evaluate("mode => { configure(mode); begin(); tick(59990) }", mode)
        page.wait_for_function("() => intervals.length >= 4")
        page.evaluate("() => { tick(30); tick(60); tick(90); }")
        stats = page.evaluate("finish()")
        assert stats["updates"] == 4 and stats["raf_p95_ms"] > 0, stats
        assert stats["draws"] == 4 if mode == 1 else stats["draws"] >= 5
        assert stats["clock_gap_p95_ms"] <= 150, stats
        assert not page.locator("nav").is_visible()
        assert page.evaluate("events") == []

    page.evaluate("configure(4)")
    page.locator("#forward").tap()
    assert page.evaluate("events.at(-1)") == [1000, False]
    box = page.locator("canvas").bounding_box()
    assert box["x"] + box["width"] <= width and box["y"] + box["height"] <= height, box
    x, y = box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(x - box["width"] / 4, y)
    page.mouse.up()
    ms, play = page.evaluate("events.at(-1)")
    assert abs(ms - 2500) < 20 and not play, ms
    page.locator("#toggle").tap()
    assert page.evaluate("events.at(-1)") == [ms, True]
    page.wait_for_function("() => shown > base")
    page.locator("#toggle").tap()
    assert not page.evaluate("events.at(-1)[1]")
    assert not errors, errors
    print(f"PASS {width}x{height} @ {density}x, clock, interpolation, dragging, playback")
    events = page.evaluate("events")
    page.close()
    return events


if __name__ == "__main__":
    data = projection()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=which("chromium"))
        commands = check(browser, data, 890, 400, 3)
        check(browser, data, 640, 320, 2)
        browser.close()
    assert projection(commands) == data
    print("PASS dense prpr seeks and replay of browser transport commands")
