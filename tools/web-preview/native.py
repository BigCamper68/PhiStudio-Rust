"""Run the native probe paths on a fresh virtual X11 display."""
import argparse
from contextlib import ExitStack, contextmanager
import json
import os
from pathlib import Path
import select
import subprocess
import sys
import time

from PIL import ImageChops, ImageGrab
import psutil

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "artifacts/checks/web-preview"
BINARY = ROOT / "target/debug/examples/web-preview"


@contextmanager
def process(*args):
    child = subprocess.Popen(args, cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             bufsize=0)
    try:
        yield child
    finally:
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=3)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
        child.stdin.close()
        child.stdout.close()


def receive(child, timeout=15):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if not select.select([child.stdout], [], [], max(0, end - time.monotonic()))[0]:
            break
        line = child.stdout.readline()
        if not line:
            raise RuntimeError(f"{child.args} exited before responding")
        if line.startswith(b"{"):
            return json.loads(line)
    raise TimeoutError(child.args)


def send(child, event):
    child.stdin.write(json.dumps(event).encode() + b"\n")


def click(x, y):
    subprocess.run(["xdotool", "mousemove", str(x), str(y), "mousedown", "1",
                    "mouseup", "1"], check=True, timeout=3)


def verify(native, overlay, paused):
    layout = receive(overlay)
    send(native, layout)
    assert receive(native) == {"layout": 1}, layout
    time.sleep(.4)
    composite = ImageGrab.grab()
    composite.save(OUTPUT / "overlay.png")
    delta = ImageChops.difference(paused, composite)
    assert delta.getbbox() and delta.getbbox()[2] < 320 and delta.getbbox()[3] < 120, delta.getbbox()
    assert composite.getpixel((12, 12)) == (20, 27, 42)
    click(75, 28)
    action = receive(overlay)
    assert action == {"panel": "statistics", "widget": "count", "value": None}
    send(native, action)
    send(overlay, receive(native)["panel"])
    assert receive(overlay) == {"label": "Notes: 4"}
    send(native, {"generation": 0, "pick": [.5, .5]})
    assert receive(native) == {"stale": 0}
    # Locate the blue tap in the left half, excluding the panel and HUD.
    pixels = paused.load()
    taps = [(x, y) for y in range(90, 270) for x in range(160, 400)
            if pixels[x, y][2] > 150 and pixels[x, y][1] > 100
            and pixels[x, y][2] - pixels[x, y][0] > 40]
    assert taps, "No blue tap in the paused demo"
    x, y = (round(sum(axis) / len(taps)) for axis in zip(*taps))
    durations = []
    for _ in range(10):
        start = time.perf_counter()
        click(x, y)
        event = receive(overlay)
        assert abs(event["pick"][0] * 960 - x) < 1 and abs(event["pick"][1] * 540 - y) < 1
        send(native, event)
        reply = receive(native)
        assert reply == {"picked": [0, 0]}, (event, reply)
        durations.append((time.perf_counter() - start) * 1000)
    return {"tap": [x, y], "pick_roundtrip_ms": durations, "changed_bounds": delta.getbbox()}


def memory_mib(children):
    rss = pss = 0
    for child in children:
        root = psutil.Process(child.pid)
        for proc in [root, *root.children(recursive=True)]:
            try:
                info = proc.memory_footprint() if hasattr(proc, "memory_footprint") else proc.memory_full_info()
                rss += proc.memory_info().rss
                pss += info.pss
            except psutil.NoSuchProcess:
                pass
    return {"rss_mib": round(rss / 2**20, 1), "pss_mib": round(pss / 2**20, 1)}


def measure(seconds, mode):
    web = mode != "native"
    with ExitStack() as stack:
        native = stack.enter_context(process(BINARY))
        ready = receive(native)
        assert ready["ready"] == [1280, 720], ready
        time.sleep(.4)
        paused = ImageGrab.grab()
        assert paused.size == (960, 540)
        assert paused.getpixel((480, 270))[0] > 170, "Offscreen viewport leaked into window"
        children = [native]
        report = {}
        if web:
            overlay = stack.enter_context(process(sys.executable, Path(__file__).with_name("overlay.py")))
            send(overlay, ready["panel"])
            children.append(overlay)
            report = verify(native, overlay, paused)
        else:
            paused.save(OUTPUT / "native.png")
        send(native, {"seconds": seconds, "clock": mode == "live"})
        started = time.monotonic()
        ticks = 0
        while True:
            if "rss_mib" not in report and time.monotonic() - started >= 1.5:
                report.update(memory_mib(children))
            if not select.select([native.stdout], [], [], .1)[0]:
                if time.monotonic() - started > seconds + 15:
                    raise TimeoutError("Native playback")
                continue
            message = receive(native)
            if "clock" not in message:
                report.update(message)
                break
            send(overlay, message)
            ticks += 1
        report["clock_messages"] = ticks
        if mode == "live":
            assert receive(overlay, 3) == {"ticks": 10}
        assert (ticks > 0) == (mode == "live") and "frames" in report
        assert native.wait(timeout=5) == 0
        assert all(child.poll() is None for child in children[1:])
        return report


def run(seconds, modes):
    OUTPUT.mkdir(parents=True, exist_ok=True)
    with process("xcompmgr", "-n") as compositor:
        time.sleep(.25)
        results = {"seconds": seconds}
        for mode in modes:
            results[mode] = measure(seconds, mode)
            print(mode, results[mode], flush=True)
            assert compositor.poll() is None
        name = f"{modes[0]}.json" if len(modes) == 1 else "results.json"
        (OUTPUT / name).write_text(json.dumps(results, indent=2) + "\n")


if __name__ == "__main__":
    if not __debug__:
        sys.exit("Run the probe with assertions enabled")
    parser = argparse.ArgumentParser()
    parser.add_argument("--seconds", type=int, default=60, choices=range(1, 121), metavar="N")
    modes = ["native", "live", "static"]
    parser.add_argument("--mode", choices=modes)
    args = parser.parse_args()
    if args.mode:
        modes = [args.mode]
    # Restrict screen capture and XTest clicks to our own virtual display.
    subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 960x540x24 -nolisten tcp",
                    sys.executable, "-B", "-c", f"import native; native.run({args.seconds}, {modes!r})"],
                   cwd=Path(__file__).parent, check=True,
                   env={**os.environ, "QT_QPA_PLATFORM": "xcb", "QT_SCALE_FACTOR": "1"})
