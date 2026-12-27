"""Transparent Qt WebEngine window for the isolated Linux/X11 experiment."""
import json
import sys
import os
from pathlib import Path

from PyQt6.QtCore import QSocketNotifier, Qt
from PyQt6.QtGui import QColor
from PyQt6.QtWebEngineCore import QWebEnginePage
from PyQt6.QtWebEngineWidgets import QWebEngineView
from PyQt6.QtWidgets import QApplication


class ProbePage(QWebEnginePage):
    def javaScriptConsoleMessage(self, level, message, line, source):
        if message.startswith("probe:"):
            print(message.removeprefix("probe:"), flush=True)


def main():
    app = QApplication(["overlay"])
    view = QWebEngineView()
    view.setWindowFlags(Qt.WindowType.FramelessWindowHint | Qt.WindowType.WindowStaysOnTopHint)
    view.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground)
    view.setGeometry(0, 0, 960, 540)
    page = ProbePage(view)
    view.setPage(page)
    page.setBackgroundColor(QColor("transparent"))
    panel = json.loads(sys.stdin.buffer.readline())
    updates = QSocketNotifier(sys.stdin.fileno(), QSocketNotifier.Type.Read)

    pending = bytearray()

    def update():
        line = os.read(sys.stdin.fileno(), 4096)
        if not line:
            app.quit()
            return
        pending.extend(line)
        if b"\n" not in pending:
            return
        lines = pending.split(b"\n")
        pending[:] = lines.pop()
        # Coalesce clock updates when the GUI loop is busy.
        event = json.loads(lines[-1])
        if "clock" in event:
            page.runJavaScript(f"tick({json.dumps(event['clock'])})")
            return
        data = json.dumps(event)
        page.runJavaScript(f"showPanel({data}); sendToHost({{label: document.querySelector('span').textContent}})")

    updates.activated.connect(update)
    source = Path(__file__).with_name("probe.html").read_text(encoding="utf-8")
    page.setHtml(source + """
        <script>
        window.sendToHost = event => console.log("probe:" + JSON.stringify(event));
        showPanel(%s);
        let ticks = 0;
        function tick(seconds) {
            document.querySelector("span").textContent = "Time " + seconds.toFixed(3);
            if (++ticks === 10) sendToHost({ticks});
        }
        layout();
        </script>
    """ % json.dumps(panel).replace("<", "\\u003c"))
    view.show()
    app.exec()


if __name__ == "__main__":
    main()
