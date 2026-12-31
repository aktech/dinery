# Landing page fonts

Each row names where its files came from.

| Font | Package | Files | Licence |
|---|---|---|---|
| Fira Code (code) | the site's earlier copy, unchanged | `FiraCode-VF.woff2` | SIL OFL 1.1, `FiraCode-OFL.txt` |
| Recursive (text) | `@fontsource-variable/recursive@5.3.1` (published 2026-12-06, sha512 checked) | `recursive-latin{,-ext}-wght-normal.woff2`, weight-variable latin subset, unmodified | SIL OFL 1.1, `Recursive-OFL.txt` |
| Gambetta (headlines) | Fontshare by Indian Type Foundry, the official download https://api.fontshare.com/v2/fonts/download/gambetta (checked 2026-12-31), from its `Fonts/WEB/fonts` folder | `Gambetta-Light.woff2` (300), sha256 `fa3cdd9373ff59bb66cbefbe5e30a77e67611e7994f805bfb8e3f141e3c79710`; `Gambetta-Semibold.woff2` (600), sha256 `77d99804fcfa2403b9dc1a7465eab6c69c31dfa617ccf488fd101ada12a9fb9e` | ITF Free Font License (FFL) 2.0, https://www.fontshare.com/licenses/itf-ffl; files unmodified, as the licence requires. The licence forbids distributing the font files from a public repository and grants no right to share its own text alone (marked all rights reserved), so git holds neither: `scripts/site-fonts.sh` downloads the zip over HTTPS at Pages build time (and for a local preview), checks both files against the sha256 above and fails on a mismatch |
