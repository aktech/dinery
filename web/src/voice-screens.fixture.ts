// Real screens of each harness at work: a spinner, a status bar, token
// counters, tool chrome and the input box with text the owner is typing.
export const SPIN_SCREENS: Record<string, string> = {
	claude: `╭───────────────────────────────────────────────────╮
│ ✻ Welcome to Claude Code!                         │
╰───────────────────────────────────────────────────╯

> fix the flaky test

⏺ I'll look at the test first.

⏺ Bash(cargo test -p dine flaky)
  ⎿  Running…

✻ Reticulating… (12s · ↑ 1.2k tokens · esc to interrupt)
· Crunching…
✽ Working…

╭───────────────────────────────────────────────────╮
│ > also check the docs                             │
╰───────────────────────────────────────────────────╯
  ⏵⏵ accept edits on (shift+tab to cycle)        Context left until auto-compact: 12%`,
	codex: `>_ OpenAI Codex (v0.46.0)

› fix the flaky test

• I'll look at the test first.

• Ran cargo test -p dine flaky
  └ test result: ok. 3 passed

◦ Working (12s • esc to interrupt)

› also check the docs

  ⏎ send   ⌃J newline   ⌃T transcript   ⌃C quit   100% context left`,
	gemini: `Tips for getting started:
1. Ask questions, edit files, or run commands.

> fix the flaky test

✦ I'll look at the test first.

╭──────────────────────────────────────────╮
│ ✔  Shell cargo test -p dine flaky        │
│                                          │
│    test result: ok. 3 passed             │
╰──────────────────────────────────────────╯

⠏ Reticulating splines... (esc to cancel, 4s)

Using: 1 GEMINI.md file
╭──────────────────────────────────────────╮
│ >   Type your message or @path/to/file   │
╰──────────────────────────────────────────╯
~/dine (main*)        no sandbox (see /docs)        gemini-2.5-pro (98% context left)`,
};

/** Words that must never be spoken: spinners, status bars, counters, tool chrome, the input box. */
export const NEVER_SPOKEN = /reticulating|crunching|working|tokens|esc to|interrupt|accept edits|shift\+tab|context left|auto-compact|cargo|test result|running|also check the docs|type your message|gemini\.md|sandbox|transcript|newline|welcome|openai codex|shell/i;

