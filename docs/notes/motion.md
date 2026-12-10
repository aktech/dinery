# Motion

All motion lives in `web/src/motion.css` (tokens and every surface) and `web/src/motion.ts` (the tab-line helper, `reducedMotion`, `useChanges` for motion that plays only when a value changes, `useListMotion` for lists whose rows arrive, leave and glide, `leaveCopy` for something that plays its leaving after its owner took it away). Values follow transitions.dev's scale. `transform`, `opacity` and `filter` move; a fold's height (grid rows) is the one layout property that eases. Durations: `--m-fast` 150 ms, `--m-med` 250 ms (open), `--m-close` 150 ms, `--m-slow` 350 ms. Easing: `--m-out` `cubic-bezier(0.22, 1, 0.36, 1)`, `--m-swap` ease-in-out, `--m-spring` `cubic-bezier(0.34, 1.35, 0.64, 1)`. Blur `--m-blur` 2 px. With `prefers-reduced-motion: reduce` every duration is zero, loops stop and the theme cross-fade is skipped; state still changes.

| Surface | Motion |
| --- | --- |
| Buttons, icon buttons, pills, tiles, segmented controls | Press scales to 0.97; colour and shadow ease in 120 ms |
| Busy buttons | The spinner fades in (150 ms); when the work ends, the icon grows back in from 0.25 with one overshoot (250 ms) |
| Page changes (list, agent, settings, profile, new) | New screen rises 8 px through a 2 px blur (250 ms), keyed per screen |
| Sidebar collapse and expand | Column swap is instant (no layout animation); labels fade in on expand |
| Repository tree folding | Chevron springs; rows drop in with a 20 ms stagger |
| Agent rows | Hover and press ease in 120 ms; press scales to 0.99 |
| Status changes | Dot and mark colour cross-fade 240 ms |
| Agent state changes (list row, agent screen header) | The new mark grows in from 0.25 through a 2 px blur with one overshoot (350 ms); the row's word rises 4 px through a blur (150 ms). Only a change seen on screen plays (`useChanges`), never a first draw |
| Agent list rows | An arriving row fades up 6 px through a blur (250 ms, 20 ms apart); a leaving row fades where it was, laid over the list (150 ms); the others glide to their new places (250 ms) (`useListMotion`). A tab, search or arrangement change redraws still |
| Folds (Profile, Settings) | Chevron turns; height eases open and shut with a fade (250 ms) |
| Right panel (dock) | Slides in 14 px through a blur (400 ms); tab line glides under the active tab; pane content rises |
| Tabs (status filters, All agents / By repository, side panel) | No line across the row: a short bar under the chosen tab's words slides to the next (250 ms); a soft highlight follows the pointer from tab to tab |
| Menus, jump palette | Open from their anchor corner, 0.97 to 1 (250 ms); close to 0.99 (150 ms) |
| Confirm buttons | The question pops in when armed |
| Dialogs | Scale up from 0.96 (250 ms); on a phone the sheet rises from the edge (320 ms). Closed, a copy shrinks to 0.98 and fades with its scrim (150 ms) (`leaveCopy`) |
| Toasts | Rise 16 px, 0.97 scale, 2 px blur (350 ms); leave in 250 ms; the others glide to their new places (250 ms) |
| Notifications | The panel grows out of the bell (0.97 to 1, 250 ms) and shrinks back (150 ms); the unread count pops when it changes (350 ms); a read line's dot fades; a group's lines drop in 30 ms apart |
| Starting an agent | The setup screen rises in as the form gives way; the live line's words rise in as each step begins (150 ms) |
| New agent tiles | Hover lifts 2 px; selecting pops with a spring |
| Toggles | Thumb travels with one small overshoot (350 ms) |
| Swaps in place | Agent status word and copied labels rise 4 px through a blur (150 ms); the theme icon scales up from 0.25 (250 ms); changed counts roll 0.14 em (455 ms) |
| Machine strip | Bar segments glide to new shares (350 ms) |
| Rename in place | Field grows out of the name |
| Loading | Skeletons sweep a light band |
| Empty states | Rise in, copy staggered 60 ms |
| Theme switch | Whole-page cross-fade through a view transition |
