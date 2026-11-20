---
title: Desktop app
weight: 3
description: The dinery app in its own window on Linux or an Apple-silicon Mac.
---

# Desktop app

At the end of this guide dinery runs in its own window on your computer, lists every agent on every machine of your fleet, and shows a desktop notification when one needs you.

The desktop app is the same app as in the browser, bundled inside the program, so it needs no server. It runs on x86_64 Linux and on Apple-silicon Macs. There is no Windows build.

## Mac

### Prerequisites

- An Apple-silicon Mac on macOS 12 or newer.

### Steps

1. Download the `.dmg` (for example `dine-0.2.0-arm64.dmg`) from the [newest release](https://github.com/aktech/dinery/releases/latest). Until the first release is published, take it from the `dine-macos-app` artifact of the newest successful `macos` workflow run instead:

   ```sh
   gh run download -R aktech/dinery -n dine-macos-app -D ~/dine-mac-app "$(gh run list -R aktech/dinery -w macos -b main -s success -L 1 --json databaseId -q '.[0].databaseId')"
   ```
2. Open it and drag **dine** to **Applications**.
3. The first time only: Control-click **dine** in Applications, choose **Open**, then **Open** again. The build is not signed with an Apple developer certificate, so macOS asks once.
4. The app shows a code such as `BCDF-GHJK`. Approve it from a device that is already signed in (**Profile**, **Devices**, **Add a device**), or on the machine:

   ```sh
   dine device approve BCDF-GHJK
   ```

5. When macOS asks whether dine may use its Keychain item, choose **Always Allow**.

**What you should see:** the app lists your agents.

If this Mac runs dinery itself ([Mac](macos.md)), the app finds it on its own. Otherwise, run `dine web-config` on a machine of your fleet and save its output on the Mac as `~/Library/Application Support/dine-desktop/config.json` before step 4.

### On a Mac

- Closing the window (⌘W) keeps the app in the Dock, connected. ⌘Q quits.
- ⌘N starts a new agent, ⌘K opens the command bar, ⌘, opens Settings.
- The device key is in your login Keychain (service `io.github.aktech.dine`), not in web storage.

## Linux

The Linux app is not in releases yet: you build it from a checkout of the repository. The build runs inside microsandbox virtual machines, so it needs `msb` (which the dinery installer puts on a machine) and `npm`, and installs nothing else on your computer.

### Steps

1. Build it, from the checkout:

   ```sh
   scripts/build-web.sh
   scripts/build-desktop.sh
   ```

   This writes a `.deb` and an AppImage to `target/desktop/`.
2. Install one of them:
   - The `.deb` (needs WebKitGTK 4.1, version 2.42 or newer, from your distribution; tested on Debian 12):

     ```sh
     sudo apt install ./target/desktop/dine-desktop_0.2.0_amd64.deb
     ```

   - Or the AppImage, one file that carries everything it needs. On first start it adds itself to the app menu:

     ```sh
     chmod +x target/desktop/dine-desktop-0.2.0-x86_64.AppImage
     ./target/desktop/dine-desktop-0.2.0-x86_64.AppImage
     ```

3. Tell the app about your fleet. On the computer, if it runs dinery too:

   ```sh
   mkdir -p ~/.config/dine-desktop
   dine web-config > ~/.config/dine-desktop/config.json
   ```

   Otherwise run `dine web-config` on a machine of your fleet and save its output on this computer at that path.
4. Start **dine** from the app menu. It shows a code; approve it as in step 4 of the Mac steps.

**What you should see:** the app lists every agent of the fleet. Starting the app again brings the running window forward.

For voice on Linux, install your distribution's GStreamer plugin for PipeWire or PulseAudio (`gstreamer1.0-pipewire` or `gstreamer1.0-pulseaudio` on Debian and Ubuntu).

## Previews open in your browser

The window only ever shows dinery itself. A tapped port, a link, or any web page opens in your default browser, so a page from a sandbox never runs next to the app's device key. Which address the browser opens:

1. **Your preview origin**, if you have one. Add a `"previewOrigin": "https://example-preview.net"` field to the app's `config.json`, next to the `machines` list `dine web-config` wrote. It works from anywhere ([previews](previews.md)).
2. **Otherwise, a one-time link on the machine's home network address.** It works when this computer is on the same network or tailnet as the machine.

## Notifications only while it runs

The app shows a desktop notification when an agent needs input, finishes or exits. Clicking it opens that agent. This works only while the app is running (minimised is fine). When it is closed nothing arrives; turn on email notifications for that ([notifications](notifications.md)).

## Where it keeps things

| What | Linux | Mac |
| --- | --- | --- |
| Device key | Web storage, in `~/.local/share/io.github.aktech.dine/` | Login Keychain, service `io.github.aktech.dine` |
| `config.json`, window size | `~/.config/dine-desktop/` | `~/Library/Application Support/dine-desktop/` |

## Sign it out

`dine fleet` lists the app under the name it signed in with; `dine revoke <id>` removes it, as for any device.

## Related

- [Devices](concepts/devices.md)
- [Phone app](ios.md)
- [Previews](previews.md)
