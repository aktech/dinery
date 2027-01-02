#!/usr/bin/env python3
"""A stand-in for Claude Code 2.1.324 in dine's tests: only what dine's
message delivery depends on, as the real one does it.

- Arguments as dine passes them: `--session-id ID [-- PROMPT]` for a first
  start, `--resume ID` to continue (dine's resume script picks this when
  ~/.claude/projects/*/ID.jsonl exists, which a first start writes).
- Its screen: the conversation, then the input box between two rules, an
  empty box drawn as the line "❯", text as "❯" NBSP text, a paste of more
  than three lines or 800 characters folded as "[Pasted text #N +M lines]"
  ("+1 line" for two, "[Pasted text #N]" for one), as 2.1.352 draws it.
- Hooks from the managed settings dine writes (/etc/claude-code in the
  sandbox): UserPromptSubmit with {"prompt": ...} on stdin when a prompt
  is submitted (each folded paste in it wrapped in `<pasted_content
  id="...">` tags, as 2.1.352 hands it), PreToolUse when it works on its own, Stop when a turn ends;
  none for a command to itself (a line starting with "/" or "!"). As
  2.1.352 does, a turn cut short runs another hook in place of Stop:
  Interrupt for Esc mid-turn, StopFailure for an API error.
- A prompt submitted while it works is queued: its hook runs at once, as
  2.1.324's does, and its turn comes once the turn under way ends.
- Esc twice clears what the input box holds. Esc mid-turn with the box
  empty interrupts the turn; a queued prompt's turn comes next.
- `--version` prints its version, 2.1.352 unless ~/standin/version says
  another. Before 2.1.335 it has no Interrupt hook (an interrupted turn
  runs none), and settings naming a hook event it does not know stop it
  at start with 2.1.324's "Settings Warning" dialog, which Enter answers.

What a test turns on, as files in ~/standin:
- `dialog-on-resume`: a resumed conversation shows a select dialog, as
  2.1.324's "Resume this conversation?" for an old one: a paste is dropped
  and Enter answers it. ~/standin/answer answers it as its owner would.
- `slow-start`: it shows a banner, then for that many seconds takes no
  input and drops what was typed (a program still loading).
- `turn-on-resume`: a resumed conversation starts a turn of its own (a
  background task from before the stop reporting in), that many seconds.
- `turn-on-paste`: the same, once, as a paste arrives in the input box: a
  prompt submitted then waits for the end of that turn.
- `hook-delay`: that many seconds between taking a prompt and its hook.
- `turn-secs`: each turn takes that many seconds (1 otherwise).
- `api-error`: the next turn ends on an API error (once: the flag goes
  with it).
- `crash-on-paste`: it exits with code 1 as a paste arrives (once: the
  flag goes with it).
- `paste-waits`: a paste shows in the input box late, as a busy program
  draws it: only once ~/standin/show-paste exists (once: the flag goes
  with it).
- `paste-shows-with-next`: a paste shows only as the next one arrives,
  just before it (once: the flag goes with it).
- `box-rows`: the input box shows at most that many rows, its text wrapped
  at the terminal's width; more scroll out of view above, and its top rule
  says how many, as "─── ↑ 15 more ───" (no "❯" shows then).
- `reply`: what each turn's last message says (its Stop hook's
  `last_assistant_message`), "Done." otherwise.
- `permission-prompt`: the next turn stops at a permission dialog and runs
  the Notification hook for it, as 2.1.352 does: it takes no typed text
  (what comes is dropped), Enter answers it, and so does ~/standin/allow,
  as its owner would (once: the flag goes with it).

What it did is ~/standin/events.jsonl, one JSON object per line.
"""

import json
import os
import select
import subprocess
import sys
import termios
import time
import tty

HOME = os.environ["HOME"]
ST = os.path.join(HOME, "standin")
try:
    VERSION = open(os.path.join(ST, "version")).read().strip()
except OSError:
    VERSION = "2.1.352"
if sys.argv[1:] == ["--version"]:
    print(f"{VERSION} (Claude Code)")
    sys.exit(0)
os.makedirs(ST, exist_ok=True)
V = tuple(int(n) for n in VERSION.split("."))
# The hook events it knows: 2.1.324's list, and Interrupt from 2.1.335.
EVENTS = {"PreToolUse", "PostToolUse", "Notification", "UserPromptSubmit", "SessionStart", "SessionEnd", "Stop", "StopFailure", "SubagentStop", "PreCompact"}
if V >= (2, 1, 335):
    EVENTS.add("Interrupt")
SETTINGS = os.path.join(HOME, "..", "..", "etc", "claude-code", "managed-settings.json")
RULE = "─" * 60


def now_ms():
    return int(time.time() * 1000)


def flag(name):
    p = os.path.join(ST, name)
    if not os.path.exists(p):
        return None
    text = open(p).read().strip()
    return float(text) if text else 0.0


def log(event, **kw):
    kw.update(event=event, t=now_ms(), pid=os.getpid())
    with open(os.path.join(ST, "events.jsonl"), "a") as f:
        f.write(json.dumps(kw) + "\n")


args = sys.argv[1:]
session = None
resumed = False
prompt = None
for i, a in enumerate(args):
    if a in ("--session-id", "--resume"):
        session = args[i + 1]
        resumed = a == "--resume"
    if a == "--":
        prompt = " ".join(args[i + 1 :]) or None
        break
transcript = os.path.join(HOME, ".claude", "projects", "-workspace", f"{session}.jsonl")
os.makedirs(os.path.dirname(transcript), exist_ok=True)


def hooks(event, payload):
    try:
        settings = json.load(open(SETTINGS))
    except OSError:
        settings = {}
    payload = dict(payload, session_id=session, hook_event_name=event, transcript_path=transcript)
    for group in settings.get("hooks", {}).get(event, []):
        for h in group.get("hooks", []):
            subprocess.run(["sh", "-c", h["command"]], input=json.dumps(payload).encode(), timeout=10)


conversation = ["Claude Code (stand-in)"]
mode = "loading"
buf = ""
shown = ""
pastes = 0
queue = []
working_until = None
pending = b""


def draw():
    out = ["\x1b[H\x1b[2J"]
    lines = conversation[-12:]
    if mode == "dialog":
        lines += ["Resume this conversation?", "❯ 1. Resume", "  2. Start a new conversation"]
    elif mode == "permission":
        lines += ["Bash command", "  rm -rf build", "Do you want to proceed?", "❯ 1. Yes", "  2. No"]
    elif mode == "warning":
        lines += ["Settings Warning", f"  hooks: unknown hook events {sorted(unknown)} were ignored.", "❯ 1. Continue", "  2. Fix with Claude", "  3. Exit and fix manually"]
    elif mode == "input":
        text = shown.split("\n")
        rows = [("❯\u00a0" if i == 0 else "  ") + t for i, t in enumerate(text)] if shown else ["❯"]
        most = flag("box-rows")
        if most:
            width = os.get_terminal_size(1).columns
            wrapped = []
            for r in rows:
                wrapped += [r[:width]] + ["  " + r[k : k + width - 2] for k in range(width, len(r), width - 2)]
            if len(wrapped) > most:
                hidden = len(wrapped) - int(most)
                label = f"─── ↑ {hidden} more "
                lines += [label + "─" * (60 - len(label))] + wrapped[-int(most):] + [RULE]
                rows = None
        if rows is not None:
            lines += [RULE] + rows + [RULE]
        if queue:
            lines.append(f"  {len(queue)} queued")
    out.append("\r\n".join(lines))
    os.write(1, "".join(out).encode())


def run_hook(text, prompt=None):
    log("submitted", text=text)
    delay = flag("hook-delay")
    if delay:
        time.sleep(delay)
    hooks("UserPromptSubmit", {"prompt": prompt or text})
    log("hooked", text=text)


def submit(text, hooked=False, prompt=None):
    global working_until
    # A command to the program runs without the prompt hook, as 2.1.324's
    # slash and shell commands do.
    if text.lstrip()[:1] in ("/", "!"):
        log("command", text=text)
        conversation.append("❯ " + text)
        draw()
        return
    with open(transcript, "a") as f:
        f.write(json.dumps({"type": "user", "message": text}) + "\n")
    if not hooked:
        run_hook(text, prompt)
    conversation.append("❯ " + text.split("\n")[0])
    conversation.append("● " + reply())
    working_until = time.time() + (flag("turn-secs") or 1.0)
    if flag("permission-prompt") is not None:
        os.remove(os.path.join(ST, "permission-prompt"))
        ask_permission()
    draw()


def reply():
    try:
        return open(os.path.join(ST, "reply")).read().strip() or "Done."
    except OSError:
        return "Done."


def ask_permission():
    global mode, working_until
    mode, working_until = "permission", None
    log("permission-asked")
    draw()
    hooks("Notification", {"notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash"})


def permission_answered(by):
    global mode, working_until
    log("permission-answered", by=by)
    mode = "input"
    hooks("PreToolUse", {"tool_name": "Bash"})
    working_until = time.time() + (flag("turn-secs") or 1.0)
    draw()


def end_turn(hook, payload):
    """Ends the turn under way with `hook`; a queued prompt's turn is next."""
    global working_until
    working_until = None
    hooks(hook, payload)
    log("turn-ended", hook=hook)
    if queue:
        submit(queue.pop(0), hooked=True)
    draw()


def own_turn(secs):
    global working_until
    log("own-turn")
    hooks("PreToolUse", {"tool_name": "Monitor"})
    conversation.append("● A background task reported in.")
    working_until = time.time() + secs
    draw()


def on_enter():
    global buf, shown, mode
    if mode == "warning":
        log("warning-answered")
        mode = "input"
        draw()
        if prompt and not resumed:
            submit(prompt)
        return
    if mode == "dialog":
        log("dialog-answered", by="keyboard")
        mode = "input"
        draw()
        return
    if mode == "permission":
        permission_answered("keyboard")
        return
    if mode != "input" or not buf:
        return
    global hooked_buf
    text, buf, shown = buf, "", ""
    prompt, hooked_buf = hooked_buf, ""
    if working_until is not None:
        if text.lstrip()[:1] not in ("/", "!"):
            run_hook(text, prompt)
        queue.append(text)
        draw()
    else:
        submit(text, prompt=prompt)


pasted_turn = False
late_paste = None
held_paste = None


hooked_buf = ""


def add_text(text, paste):
    global buf, shown, pastes, hooked_buf
    buf += text
    if paste and (text.count("\n") >= 3 or len(text) > 800):
        pastes += 1
        n = text.count("\n")
        shown += f"[Pasted text #{pastes}" + ("" if n == 0 else f" +{n} line" + ("s" if n > 1 else "")) + "]"
        hooked_buf += f'\n\n<pasted_content id="2d9a">\n{text}\n</pasted_content id="2d9a">\n\n'
    else:
        shown += text
        hooked_buf += text
    draw()
last_esc = 0.0


def on_text(text, paste):
    global buf, shown, pastes, pasted_turn
    if mode != "input":
        log("input-dropped", mode=mode, text=text)
        return
    global late_paste, held_paste
    if paste and held_paste is not None:
        earlier, held_paste = held_paste, None
        add_text(earlier, True)
    elif paste and flag("paste-shows-with-next") is not None:
        held_paste = text
        os.remove(os.path.join(ST, "paste-shows-with-next"))
        log("paste-held")
        return
    if paste and flag("paste-waits") is not None:
        late_paste = text
        os.remove(os.path.join(ST, "paste-waits"))
        log("paste-late")
        return
    if paste and flag("crash-on-paste") is not None:
        os.remove(os.path.join(ST, "crash-on-paste"))
        log("crashed")
        termios.tcsetattr(fd, termios.TCSADRAIN, old)
        os._exit(1)
    add_text(text, paste)
    turn = flag("turn-on-paste")
    if paste and turn is not None and not pasted_turn and working_until is None:
        pasted_turn = True
        own_turn(turn)


def clear_hooked():
    global hooked_buf
    hooked_buf = ""


def feed(data):
    """Handles terminal input; returns what is left of an unfinished paste."""
    global buf, shown
    while data:
        if data.startswith(b"\x1b[200~"):
            end = data.find(b"\x1b[201~")
            if end < 0:
                return data
            on_text(data[6:end].decode(errors="replace").replace("\r\n", "\n").replace("\r", "\n"), True)
            data = data[end + 6 :]
        elif data[:1] == b"\r":
            on_enter()
            data = data[1:]
        elif data[:1] == b"\x15":
            buf = shown = ""
            clear_hooked()
            draw()
            data = data[1:]
        elif data == b"\x1b" or (data[:1] == b"\x1b" and data[1:2] != b"["):
            global last_esc, working_until
            if mode == "warning":
                on_enter()
            elif working_until is not None and not buf and "Interrupt" in EVENTS:
                conversation.append("  Interrupted · What should Claude do instead?")
                end_turn("Interrupt", {"source": "user", "reason": "stop", "via": "terminal"})
            elif working_until is not None and not buf:
                log("interrupted-without-hook")
                working_until = None
                draw()
            elif time.time() - last_esc < 1.0 and buf:
                buf = shown = ""
                clear_hooked()
                log("cleared")
                draw()
            last_esc = time.time()
            data = data[1:]
        elif data[:1] == b"\x1b":
            data = data[1:]
        else:
            ch = data[:1].decode(errors="replace")
            if ch.isprintable():
                on_text(ch, False)
            data = data[1:]
    return b""


fd = 0
old = termios.tcgetattr(fd)
tty.setraw(fd)
try:
    log("started", resumed=resumed, session=session)
    if resumed:
        for line in open(transcript):
            conversation.append("❯ " + json.loads(line)["message"].split("\n")[0])
            conversation.append("● Done.")
    slow = flag("slow-start")
    draw()
    if slow is not None:
        end = time.time() + slow
        while time.time() < end:
            r, _, _ = select.select([fd], [], [], 0.05)
            if r:
                log("input-dropped", mode="loading", text=os.read(fd, 65536).decode(errors="replace"))
    mode = "dialog" if resumed and flag("dialog-on-resume") is not None else "input"
    try:
        unknown = set(json.load(open(SETTINGS)).get("hooks", {})) - EVENTS
    except OSError:
        unknown = set()
    if unknown:
        log("settings-warning", unknown=sorted(unknown))
        mode = "warning"
    draw()
    if prompt and not resumed and mode == "input":
        submit(prompt)
    turn = flag("turn-on-resume")
    if resumed and turn is not None and mode == "input":
        own_turn(turn)
    while True:
        if late_paste is not None and os.path.exists(os.path.join(ST, "show-paste")):
            text, late_paste = late_paste, None
            add_text(text, True)
        if mode == "permission" and os.path.exists(os.path.join(ST, "allow")):
            os.remove(os.path.join(ST, "allow"))
            permission_answered("owner")
        if mode == "dialog" and os.path.exists(os.path.join(ST, "answer")):
            os.remove(os.path.join(ST, "answer"))
            log("dialog-answered", by="owner")
            mode = "input"
            draw()
            if resumed and turn is not None:
                own_turn(turn)
        if working_until is not None and time.time() >= working_until:
            if flag("api-error") is not None:
                os.remove(os.path.join(ST, "api-error"))
                conversation.append("● API Error: 500 Internal server error")
                end_turn("StopFailure", {"error": "server_error", "last_assistant_message": "API Error: 500 Internal server error"})
            else:
                end_turn("Stop", {"last_assistant_message": reply(), "background_tasks": []})
        r, _, _ = select.select([fd], [], [], 0.05)
        if r:
            chunk = os.read(fd, 65536)
            if not chunk:
                break
            pending = feed(pending + chunk)
finally:
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
