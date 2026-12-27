"""Check the transparent web layer independently of the native renderer."""
from io import BytesIO
from pathlib import Path
from shutil import which

from PIL import Image
from playwright.sync_api import sync_playwright

# Fixture from examples/plugins/note-statistics/src/lib.rs, with a hostile caption.
PANEL = {
    "kind": "panel", "id": "statistics",
    "widgets": [
        {"kind": "button", "id": "count", "text": "Count notes on active line", "enabled": True},
        {"kind": "label", "text": "<img src=x>"},
    ],
}


def check(browser, width, height, scale, aspect, viewport):
    page = browser.new_page(viewport={"width": width, "height": height},
                            device_scale_factor=scale, has_touch=True)
    def messages():
        return page.evaluate("window.events")

    page.evaluate("() => { window.events = []; window.sendToHost = e => events.push(e) }")
    page.set_content(Path(__file__).with_name("probe.html").read_text())
    page.evaluate("([ratio, panel]) => { aspect = ratio; showPanel(panel); layout() }",
                  [aspect, PANEL])
    assert messages() == [{"generation": 1, "viewport": viewport}], messages()
    assert page.locator("img").count() == 0
    layer = Image.open(BytesIO(page.screenshot(omit_background=True))).convert("RGBA")
    x, y = width // 2, height // 2
    assert layer.getpixel((round(x * scale), round(y * scale)))[3] == 0
    assert layer.getpixel((round(12 * scale), round(12 * scale)))[3] == 255
    if viewport[0] or viewport[1]:
        assert layer.getpixel((layer.width - 2, layer.height - 2))[3] == 255
        page.mouse.click(width - 2, height - 2)
    page.locator("button").click()
    assert messages()[1:] == [{"panel": "statistics", "widget": "count", "value": None}]
    page.touchscreen.tap(x, y)
    assert messages()[-1] == {"generation": 1, "pick": [0.5, 0.5]}
    rect = page.locator("#preview").bounding_box()
    page.mouse.click(rect["x"] + rect["width"] * .75, rect["y"] + rect["height"] * .25)
    pick = messages()[-1]["pick"]
    # Mouse coordinates can be quantized to CSS pixels.
    assert abs(pick[0] - .75) * rect["width"] <= 1
    assert abs(pick[1] - .25) * rect["height"] <= 1
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(20, 20)
    page.mouse.up()
    assert len(messages()) == 4
    page.mouse.move(x, y)
    page.mouse.down()
    page.set_viewport_size({"width": 800, "height": 600})
    page.wait_for_function("generation === 2")
    page.mouse.up()
    page.mouse.click(400, 300)
    assert len(messages()) == 6 and messages()[-1] == {"generation": 2, "pick": [.5, .5]}, messages()
    page.close()
    print(f"PASS {width}x{height} @ {scale}x, aspect {aspect:.3f}")


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=which("chromium"))
        print("Chromium", browser.version)
        check(browser, 1280, 720, 1, 16 / 9, [0, 0, 1280, 720])
        check(browser, 1280, 720, 1.25, 4 / 3, [200, 0, 1200, 900])
        check(browser, 360, 800, 2, 16 / 9, [0, 598, 720, 405])
        check(browser, 1200, 800, 1.5, 2, [0, 150, 1800, 900])
        browser.close()
