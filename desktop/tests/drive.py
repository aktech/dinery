#!/usr/bin/env python3
"""Drives the built dine-desktop app against a real dined, through WebKitGTK's
own WebDriver (WebKitWebDriver), in a headless session (tests/session.sh).

Usage: drive.py <app-binary> <agent-id> <signin-dir> <screenshot-dir>

<signin-dir> holds config.json (the output of `dine web-config`). The app
signs in by being added on the machine: this script writes its key to
<signin-dir>/desktop.req and scripts/e2e-desktop.sh runs `dine device add`.

Standard library only. Runs inside the test sandbox (scripts/e2e-desktop.sh).
"""
import base64
import json
import os
import re
import subprocess
import sys
import time
import urllib.request

APP, AGENT, SIGNIN, SHOTS = sys.argv[1:5]
WD = "http://127.0.0.1:4444"
OPENED = "/tmp/opened.txt"
CONFIG = os.path.expanduser("~/.config/dine-desktop")
failures = []


def check(ok, msg):
    if not ok:
        failures.append(msg)
    print(f"{'ok  ' if ok else 'FAIL'} {msg}", flush=True)


def call(method, path, body=None):
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(WD + path, data=data, method=method, headers={"content-type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=120) as r:
            return json.load(r)["value"]
    except urllib.error.HTTPError as e:
        raise RuntimeError(f"{method} {path}: {e.read().decode()[:400]}") from None


class App:
    """One run of the app, as a WebDriver session."""

    def __init__(self, dark=False):
        # The app inherits the driver's environment, with automation on. Dark
        # mode is the desktop's own setting, which the settings portal hands to apps.
        env = {**os.environ, "TAURI_WEBVIEW_AUTOMATION": "true"}
        color_scheme("prefer-dark" if dark else "default")
        self.driver = subprocess.Popen(["WebKitWebDriver", "--port=4444"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        end = time.time() + 20
        while True:
            try:
                call("GET", "/status")
                break
            except Exception:
                if time.time() > end:
                    raise
                time.sleep(0.2)
        caps = {"capabilities": {"alwaysMatch": {"webkitgtk:browserOptions": {"binary": APP, "args": []}}}}
        self.sid = call("POST", "/session", caps)["sessionId"]

    def s(self, method, path, body=None):
        return call(method, f"/session/{self.sid}{path}", body)

    def js(self, script, *args):
        return self.s("POST", "/execute/sync", {"script": script, "args": list(args)})

    def wait(self, script, timeout=60, what=""):
        end = time.time() + timeout
        while time.time() < end:
            try:
                if self.js(script):
                    return True
            except RuntimeError:
                pass
            time.sleep(0.3)
        raise TimeoutError(what or script)

    def find(self, css):
        return list(self.s("POST", "/element", {"using": "css selector", "value": css}).values())[0]

    def click(self, css):
        self.s("POST", f"/element/{self.find(css)}/click", {})

    def type(self, css, text):
        self.s("POST", f"/element/{self.find(css)}/value", {"text": text})

    def shot(self, name):
        png = base64.b64decode(self.s("GET", "/screenshot"))
        with open(f"{SHOTS}/{name}.png", "wb") as f:
            f.write(png)

    def quit(self):
        try:
            self.s("DELETE", "")
        except Exception:
            pass
        self.driver.kill()
        self.driver.wait()


def color_scheme(value):
    """GNOME's dark mode switch: org.gnome.desktop.interface color-scheme."""
    subprocess.run(["gsettings", "set", "org.gnome.desktop.interface", "color-scheme", value], check=True)


def window_shot(name):
    """The whole screen, with the window manager's title bar."""
    subprocess.run(["import", "-window", "root", f"{SHOTS}/{name}.png"], check=True)


def opened():
    try:
        return open(OPENED).read().split()
    except FileNotFoundError:
        return []


def write_config(extra=None):
    """The desktop's config.json: the machines from `dine web-config`, plus `extra`."""
    with open(f"{SIGNIN}/config.json") as f:
        config = json.load(f)
    with open(f"{CONFIG}/config.json", "w") as f:
        json.dump({**config, **(extra or {})}, f)


def wait_opened(n, timeout=30):
    end = time.time() + timeout
    while time.time() < end and len(opened()) < n:
        time.sleep(0.2)
    return opened()


def main():
    os.makedirs(SHOTS, exist_ok=True)
    os.makedirs(CONFIG, exist_ok=True)
    # A desktop: GNOME's window manager for the title bar, a notification
    # server, and the settings portal (started on demand over D-Bus).
    subprocess.Popen(["mutter", "--x11", "--replace"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    subprocess.Popen(["dunst"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    # The default browser is a stand-in that records what it is asked to open.
    apps = os.path.expanduser("~/.local/share/applications")
    os.makedirs(apps, exist_ok=True)
    with open(f"{apps}/record-open.desktop", "w") as f:
        f.write("[Desktop Entry]\nType=Application\nName=Recorder\nExec=/src/desktop/tests/record-open.sh %u\nMimeType=x-scheme-handler/http;x-scheme-handler/https;\n")
    subprocess.run(["xdg-mime", "default", "record-open.desktop", "x-scheme-handler/http", "x-scheme-handler/https"], check=True)
    time.sleep(2)

    # 1. First start: the bundled app loads with no server, and the wasm
    #    iroh client starts inside WebKitGTK (the sign-in screen shows its key).
    write_config()
    app = App()
    app.wait("return !!document.querySelector('.signin-screen')", what="sign-in screen")
    check(True, "the bundled app starts with no server and shows the sign-in screen")
    check(app.js("return location.protocol") == "tauri:", "the page is the bundled app, not a web server")
    check(app.js("return document.documentElement.classList.contains('desktop-app')"), "the web app knows it runs in the desktop shell")

    # 2. One copy runs: a second launch wakes the running app and exits.
    t0 = time.time()
    second = subprocess.run([APP], timeout=20, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    check(second.returncode == 0, f"a second launch hands over to the running app and exits ({time.time() - t0:.1f} s)")
    check(app.js("return !!document.querySelector('.signin-screen')"), "the running app is still there after the second launch")

    # 3. Sign in: the app shows its key, the machine adds it
    #    (`dine device add`, run by scripts/e2e-desktop.sh), and the app moves on.
    app.wait("return !!document.querySelector('[data-device-key]')", timeout=20, what="device key")
    key, name, command = app.js("const p = document.querySelector('[data-device-key]'); return [p.dataset.deviceKey, p.dataset.deviceName, p.querySelector('code').textContent.trim()]")
    check(command == f'dine device add {key} --name "{name}"', f"the sign-in screen shows the command that adds this device ({command})")
    check(name == "Linux desktop app", f"the device is named for the desktop app ({name})")
    app.shot("desktop-light-signin")
    window_shot("desktop-light-signin-window")
    with open(f"{SIGNIN}/desktop.tmp", "w") as f:
        f.write(f"machine-a\n{key}\n{name}\n")
    os.rename(f"{SIGNIN}/desktop.tmp", f"{SIGNIN}/desktop.req")
    t0 = time.time()
    app.wait(f"return !!document.querySelector('[data-agent=\"{AGENT}\"]')", timeout=90, what="agent row")
    check(True, f"added on the machine, the running app signs in by itself and lists agent {AGENT} ({time.time() - t0:.1f} s)")
    app.wait("return [...document.querySelectorAll('[data-machine][data-link=\"online\"]')].some(e => e.textContent.includes('machine-b'))", timeout=90, what="second machine")
    check(True, "a machine that joined later shows up online without signing in again")
    check(app.js("return localStorage.getItem('dine.machines') !== null"), "the fleet is stored")

    # 4. Notifications: no Web Push in WebKitGTK, so the app notifies from its connection.
    check(app.js("return 'PushManager' in window") is False, "WebKitGTK has no Web Push (PushManager is missing)")
    check(app.js("return document.querySelector('.notice .hint')?.textContent.includes('While this app is open') ?? false"), "the notification offer says it works while the app is open")
    app.shot("desktop-light-agents")
    window_shot("desktop-light-agents-window")
    app.click(".notice .quiet-link")
    app.wait("return Notification.permission === 'granted' && !document.querySelector('.notice')", timeout=15, what="notifications on")
    check(True, "turning notifications on is granted by the shell and the offer goes away")

    # 5. The terminal: output arrives, typing reaches the agent.
    app.click(f'[data-agent="{AGENT}"]')
    app.wait("return (document.querySelector('.xterm-rows')?.textContent ?? '').includes('browser-ready')", timeout=60, what="terminal output")
    check(True, "the terminal shows the agent's output")
    app.click(".xterm-helper-textarea")
    app.type(".xterm-helper-textarea", "typed-in-desktop\n")
    app.wait("return ((document.querySelector('.xterm-rows')?.textContent ?? '').match(/typed-in-desktop/g) ?? []).length >= 2", timeout=30, what="echo")
    check(True, "typed input reaches the agent and echoes back")
    app.shot("desktop-light-terminal")
    window_shot("desktop-light-terminal-window")

    # The agent sends its owner a message (`dine notify`); the app shows it as a desktop notification.
    monitor = subprocess.Popen(["dbus-monitor", "--session"], stdout=subprocess.PIPE)
    # Records what the page asks for, to tell the app's part from WebKit's.
    app.js("window.__notes = []; window.Notification = new Proxy(Notification, {construct(t, a) { __notes.push(a[0]); return Reflect.construct(t, a); }})")
    time.sleep(1)
    app.type(".xterm-helper-textarea", "need\n")
    seen = ""
    end = time.time() + 30
    os.set_blocking(monitor.stdout.fileno(), False)
    while time.time() < end and "Build done" not in seen:
        seen += (monitor.stdout.read() or b"").decode(errors="replace")
        time.sleep(0.3)
    monitor.kill()
    notes = app.js("return window.__notes")
    check(any("Build done" in n for n in notes), f"the app raises a notification for the agent's message ({notes})")
    check("Build done" in seen, "WebKitGTK shows it as a desktop notification (org.freedesktop.Notifications)")
    time.sleep(1)
    window_shot("desktop-light-notification-window")
    # Clicking the notification brings the app forward on that agent.
    app.click('button[aria-label="Back to agents"]')
    app.wait("return !document.querySelector('[data-testid=\"terminal\"]')", timeout=10, what="agent list")
    subprocess.run(["dunstctl", "action", "0"], check=False)
    try:
        app.wait("return !!document.querySelector('[data-testid=\"terminal\"]')", timeout=15, what="terminal from notification")
        check(True, "clicking the notification opens that agent")
    except TimeoutError:
        check(False, "clicking the notification opens that agent")
        app.click(f'[data-agent="{AGENT}"]')

    # 6. Previews open in the system browser. Without a preview origin the
    #    machine hands out a one-time link on its LAN address.
    app.wait("return !!document.querySelector('[data-port=\"8000\"]')", timeout=30, what="port button")
    app.click('[data-port="8000"]')
    links = wait_opened(1)
    lan = links[0] if links else ""
    check(bool(re.fullmatch(r"http://(10|172\.(1[6-9]|2\d|3[01])|192\.168)\.[\d.]+:\d+/__dine/lan\?t=[0-9a-f]{64}", lan)), f"a preview opens the machine's one-time LAN link in the system browser ({re.sub(r't=.*', 't=...', lan) or 'nothing opened'})")
    check(app.js("return location.protocol") == "tauri:", "the window still shows the app")

    # 7. Web links never load in the window: http(s) goes to the browser, other schemes nowhere.
    # A link that opens a new window, clicked like a user would.
    app.js("const a = document.createElement('a'); a.id = 'ext'; a.href = 'https://example.com/from-window-open'; a.target = '_blank'; a.textContent = 'x'; a.style = 'position:fixed;top:0;left:0;z-index:99'; document.body.append(a)")
    app.click("#ext")
    app.js("document.getElementById('ext').remove()")
    # One at a time: a second navigation would cancel a first still pending.
    app.js("location.href = 'https://example.com/from-navigation'")
    wait_opened(3)
    app.js("location.href = 'file:///etc/passwd'")
    time.sleep(2)
    links = opened()
    check("https://example.com/from-window-open" in links, "window.open of a web page opens the system browser")
    check("https://example.com/from-navigation" in links, "navigating to a web page opens the system browser")
    check(not any(l.startswith("file:") for l in links), "a file: link opens nothing")
    time.sleep(1)
    check(app.js("return location.protocol + '//' + location.host") == "tauri://localhost", "the window never leaves the bundled app")

    # 8. Web page chrome: no context menu on plain interface, no zoom keys.
    check(app.js("const e = new MouseEvent('contextmenu', {bubbles: true, cancelable: true}); document.querySelector('h1, .term-title, header').dispatchEvent(e); return e.defaultPrevented"), "the web page menu does not open on the interface")
    check(app.js("return getComputedStyle(document.body).webkitUserSelect || getComputedStyle(document.body).userSelect") == "none", "interface text does not select like a web page")

    # 9. Size is remembered: resize, quit, start again.
    subprocess.run(["xdotool", "search", "--sync", "--onlyvisible", "--class", "dine-desktop", "windowsize", "%@", "1000", "720"], check=True)
    time.sleep(2)
    app.quit()
    state = json.load(open(f"{CONFIG}/window.json"))
    check((round(state["width"]), round(state["height"])) == (1000, 720), f"closing saves the window size ({state})")

    # 10. Second start: still signed in (storage persists), same size, and a
    #     configured preview origin is used instead of the LAN link.
    write_config({"previewOrigin": "https://preview.example.net"})
    app = App(dark=True)
    app.wait(f"return !!document.querySelector('[data-agent=\"{AGENT}\"]')", timeout=90, what="agent row after restart")
    check(True, "after a restart the app is still signed in and lists the agent")
    check(app.js("return [innerWidth, innerHeight]") == [1000, 720], f"the window opens at the saved size ({app.js('return [innerWidth, innerHeight]')})")
    check(app.js("return matchMedia('(prefers-color-scheme: dark)').matches"), "the desktop's dark mode (color-scheme prefer-dark) gives the app's dark theme")
    app.shot("desktop-dark-agents")
    window_shot("desktop-dark-agents-window")
    app.click(f'[data-agent="{AGENT}"]')
    app.wait("return !!document.querySelector('[data-port=\"8000\"]')", timeout=60, what="port button after restart")
    app.wait("return (document.querySelector('.xterm-rows')?.textContent ?? '').length > 0", timeout=30, what="terminal after restart")
    time.sleep(1)
    app.shot("desktop-dark-terminal")
    window_shot("desktop-dark-terminal-window")
    before = len(opened())
    app.click('[data-port="8000"]')
    links = wait_opened(before + 1)
    url = links[-1] if len(links) > before else ""
    check(url.startswith("https://preview.example.net/__dine/open.html#"), f"with a preview origin configured, a preview opens there in the system browser ({url[:60]}...)")
    # Turning dark mode off switches the running app.
    color_scheme("default")
    try:
        app.wait("return !matchMedia('(prefers-color-scheme: dark)').matches", timeout=10, what="light theme")
        check(True, "switching the desktop back to light switches the running app")
    except TimeoutError:
        check(False, "switching the desktop back to light switches the running app")
    app.quit()

    print(f"{len(failures)} failures")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
