# Fonts

Every face ships with the app (loaded with `@font-face`); nothing is fetched at runtime.

## Fira Sans (the app's sans)

The screen's text is Fira Sans, the humanist sans Erik Spiekermann and Carrois Type Design drew for Mozilla, in two
weights. Files are copied unchanged from the Fira repository at the commit of its release tag. Licence: SIL Open Font
License 1.1 with Reserved Font Name Fira, copied here as `OFL.txt`. The files are unmodified, so the reserved name may be kept.

Repository: https://github.com/mozilla/Fira (owner mozilla)
Tag: `4.202`, commit `48a8d0a0354e933c0d1cfcf9feb07ccb00eb6fa9` (2015-12-02, the repository's latest release tag)

| File | Source path at that commit | sha256 |
|---|---|---|
| `FiraSans-Regular.woff2` (400) | `woff2/FiraSans-Regular.woff2` | `0fe48aded097c2a11942a70bfef48510abf875a8e800f43d4007dce8d2a3aebe` |
| `FiraSans-Medium.woff2` (500) | `woff2/FiraSans-Medium.woff2` | `e1aa3f0abca6fd9f7b868c56ab3ec0e0db21222ef50e84fabbf21963c10dd704` |
| `OFL.txt` | `LICENSE` | `3d70884eedc6b82c9563e1848bc2a8189aacf1743e39d8fc4afb860c6da031a5` |

Downloaded from `https://raw.githubusercontent.com/mozilla/Fira/<commit>/<path>`. Both carry the `tnum` feature the app
uses for tabular figures.

## Google Sans (diagrams and exported run documents)

Diagrams (`diagrams.ts`, `diagram-draw.ts`) and exported run documents (`run-document.ts`) embed Google Sans, Google's
geometric sans. Each file is one variable font covering weights 400 to 600, split by script the way Google Fonts serves
it. Licence: SIL Open Font License 1.1, copied here as `GoogleSans-OFL.txt`.

| File | Source | sha256 |
|---|---|---|
| `GoogleSans-Latin.woff2` | `https://fonts.gstatic.com/s/googlesans/v76/4UasrENHsxJlGDuGo1OIlJfC6l_24rlCK1Yo_Iqcsih3SAyH6cAwhX9RPjIUvbQoi-E.woff2` (the latin subset) | `215cc18cf3c463e59219e851b705583d77198ab8c5fb79bd8fd2cdd579ad6bd8` |
| `GoogleSans-LatinExt.woff2` | `https://fonts.gstatic.com/s/googlesans/v76/4UasrENHsxJlGDuGo1OIlJfC6l_24rlCK1Yo_Iqcsih3SAyH6cAwhX9RPjwUvbQoi-Entw.woff2` (the latin-ext subset) | `17db488bd66fba0f14aae4d5731a80ba64094e1ba5373df89e4700393b7c6547` |
| `GoogleSans-OFL.txt` | `ofl/googlesans/OFL.txt` in https://github.com/google/fonts at commit `3e6a55cf5c3a745ae5a90fef4229e9bcb8f1352a` | `2b75ef20f13d83a7514aee452c4782c20cdc9ff2dee17600f44d37a06d4fb958` |

The subsets' URLs and unicode ranges come from `https://fonts.googleapis.com/css2?family=Google+Sans:wght@400..600`.

## Code

Code, diffs and the terminal keep Cascadia Code from npm `@fontsource/cascadia-code`. The other terminal fonts a person may pick in Settings > Appearance are Fira Code (below) and npm `@fontsource/jetbrains-mono`, `@fontsource/source-code-pro` and `@fontsource/ibm-plex-mono`; a face is fetched only when text uses it.

## Fira Code (UI monospace)

`FiraCode-VF.woff2` (variable, weights 300 to 700) is `woff2/FiraCode-VF.woff2` from https://github.com/tonsky/FiraCode release 6.2
(`Fira_Code_v6.2.zip` sha256 `0949915ba8eb24d89fd93d10a7ff623f42830d7c5ffc3ecbf960e4ecad3e3e79`), file sha256
`408e876a202f15ea6ee307a70a65cf40ceb222c589a0b17e0a3a371db96dd49f`. Licence: SIL OFL 1.1. It is also the terminal's Fira Code
when picked in Settings > Appearance; the terminal's default stays Cascadia Code, whose bold cut draws its box drawing.

## Be Vietnam Pro (wordmark)

The wordmark is "dinery" in Be Vietnam Pro Bold, outlined to paths in `src/brand-glyphs.ts`; no font file ships. Source:
`ofl/bevietnampro/BeVietnamPro-Bold.ttf` in https://github.com/google/fonts at commit `3e6a55cf5c3a745ae5a90fef4229e9bcb8f1352a`,
sha256 `7f738fe5c43c8872807b20e2d30d42163618de8a4daf7f48a939adac32c16847`, outlined with fontTools 4.68.0. Licence: SIL OFL 1.1
(`ofl/bevietnampro/OFL.txt`, sha256 `6b7f8f73609a25ea78c891e34cf37b06f8a676b7ea986e941e43b009110f2a85`).
