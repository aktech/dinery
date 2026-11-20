---
title: Phone app
weight: 1
description: Use dinery from your phone, in the browser or as the iPhone app you build on a Mac.
---

# Phone app

At the end of this guide your phone lists every agent of your fleet, opens their terminals and approves what they ask, signed in with a key that never leaves the phone.

There are three ways to get dinery on a phone. Each one is the same app ([devices](concepts/devices.md)).

| Way | Needs | Good for |
| --- | --- | --- |
| [A browser on the same Wi-Fi](#on-the-same-wi-fi) | Nothing on the phone | Trying it at home |
| [A browser, from anywhere](#from-anywhere) | The web app on an HTTPS host you run | Android, or any phone |
| [The iPhone app](#the-iphone-app) | A Mac with Xcode, and the phone by cable | iPhone, with the key in the Keychain |

There is no App Store or Play Store listing, and no Android app.

## On the same Wi-Fi

1. On the machine that runs dinery, serve the app on its home network address:

   ```sh
   dine lan-app on
   ```

   It prints the address, for example `http://10.0.0.20:7433/`.
2. Open the app on that machine (`dine app`, then http://127.0.0.1:7433/). Go to **Profile**, **Devices**, **Add a device**, and choose **Browser**.
3. Scan the QR code with the phone's camera. The phone opens the app and shows a code such as `BCDF-GHJK`.
4. Check the computer shows the same code, then tap **Approve**.
5. Add the page to the phone's Home Screen.

**What you should see:** the phone lists your agents. The page loads only while the phone is on that Wi-Fi (or the same tailnet).

> [!WARNING]
> The page comes over plain HTTP. Anyone who can tamper with that network could serve the phone a different page that acts with its sign-in. Use it only on a network you trust, and run `dine lan-app off` when you are done. Without HTTPS the phone cannot send files, get push notifications or use the microphone. [Self-hosting](self-hosting.md#a-phone-on-the-same-wi-fi) has the details.

## From anywhere

Serve the web app from any static HTTPS host you already have, then sign the phone in from that address. [Self-hosting](self-hosting.md#reaching-dinery-on-your-network) shows how (option 2, "Any static host over HTTPS"). Over HTTPS everything works, push notifications and the microphone included.

## The iPhone app

The iPhone app is the same web app inside a small native shell. It keeps its device key in the iPhone Keychain and opens previews and links in Safari.

> [!NOTE]
> The iPhone app is new and has not yet been compiled by the project's own CI. If a step fails, please [open an issue](https://github.com/aktech/dinery/issues).

**You need:**

- A Mac with Xcode 16 or later, signed in to an Apple ID (Xcode, **Settings**, **Accounts**). A free Apple ID works. Note its team id.
- `ssh` access from the Mac to a machine of your fleet.
- The iPhone, a cable, and Developer Mode on (iPhone **Settings**, **Privacy & Security**, **Developer Mode**).
- A checkout of the dinery repository on the Mac.

### Steps

1. Export the web app your fleet runs, with its machine list, on a machine of the fleet, and copy it to the Mac. Replace `box-1` with that machine's ssh name:

   ```sh
   ssh box-1 'rm -rf ~/dine-web && dine web-export ~/dine-web && dine web-config > ~/dine-web/config.json'
   rm -rf ~/dine-web && scp -r box-1:dine-web ~/dine-web
   ```

   `dine web-export` writes the app's files and a `SHA256SUMS` list; the build refuses a copy that does not match it.
2. Connect the iPhone by cable, tap **Trust**, then build and install, from the checkout. Use your team id and a bundle id no one else uses:

   ```sh
   DINE_WEB_DIR=~/dine-web DINE_IOS_TEAM=ABCDE12345 DINE_IOS_BUNDLE_ID=com.example.dine scripts/build-ios.sh device
   ```

3. On the iPhone, trust your Apple ID: **Settings**, **General**, **VPN & Device Management**.
4. Open **dinery** on the Home Screen. It shows a code such as `BCDF-GHJK`.
5. Approve it from a device that is already signed in (**Profile**, **Devices**, **Add a device**, type the code), or on the machine:

   ```sh
   dine device approve BCDF-GHJK
   ```

**What you should see:** the app lists every agent of the fleet. `dine fleet` lists the phone among the devices.

To try it without a phone, `scripts/build-ios.sh simulator` installs it in an iPhone Simulator instead.

### Limits

- **A free Apple ID build lasts 7 days.** Run step 2 again to renew it. A paid Apple Developer Program membership (with TestFlight) removes that limit.
- **No push notifications when the app is closed yet.** Turn on email notifications to hear from agents while the app is closed ([notifications](notifications.md)).
- **Voice needs a speech server.** The iPhone does not offer the app on-device speech recognition, so dictation goes through a speech server you set up ([speech services](speech-services.md)).

## Sign a phone out

```sh
dine fleet
dine revoke <id>
```

`dine fleet` lists the phone's id. Signing a phone out also signs out every device it approved. **Profile**, **Devices** in the app does the same.

## Related

- [Devices](concepts/devices.md): what a signed-in device can do.
- [Self-hosting](self-hosting.md): serving the web app yourself.
- [Desktop app](desktop.md): the same app on Linux and Mac.
