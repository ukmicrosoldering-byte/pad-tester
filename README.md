<p align="center">
  <img src="assets/icon/icon256.png" alt="HTT logo" width="128">
</p>

<h1 align="center">Pad Tester</h1>

<p align="center">
  <b>Free controller tester for PlayStation, Xbox and Nintendo Switch Pro controllers.</b><br>
  Made by Jamie / Ging at <a href="https://ukmicrosoldering.co.uk/?page_id=1125">HTT</a> · <a href="https://ukmicrosoldering.co.uk">UK Microsoldering</a>
</p>

<p align="center">
  <a href="https://github.com/ukmicrosoldering-byte/pad-tester/releases"><b>⬇ Download the latest version</b></a> ·
  <a href="https://ukmicrosoldering.co.uk/?page_id=1125">Website</a> ·
  <a href="https://ukmicrosoldering.co.uk/?page_id=1125#feedback">Report a bug</a> ·
  <a href="#support-the-project">Donate</a>
</p>

---

Pad Tester checks every part of a game controller in one place. It's built for repair benches, but it's just as useful for anyone checking a second-hand pad. It shows a live 3D model of the controller that lights up as you press each button, then gives you a report to save or share.

It's free, built in my spare time, and shared with the community.

## Supported controllers

| Controller | Windows | Mac | Linux |
|---|:---:|:---:|:---:|
| PlayStation 5 DualSense and DualSense Edge | ✅ | ✅ | ✅ |
| PlayStation 4 DualShock 4 | ✅ | ✅ | ✅ |
| Xbox Series X\|S, Xbox One, Xbox Elite | ✅ | — | — |
| Nintendo Switch Pro Controller | ✅ | ✅ | ✅ |

Third-party and clone controllers may refuse calibration or report odd values. The app stops safely if they do.

## What it tests

- **Buttons**: press every button once and watch it light up on the 3D model
- **Sticks**: range, circularity and drift, with a 10× zoom on the centre
- **Triggers**: travel and DualSense adaptive resistance
- **Touchpad**: coverage, two fingers and click
- **Motion**: gyroscope and accelerometer
- **Haptics**: rumble motors and DualSense voice-coil actuators
- **Lights**: lightbar, player and mute LEDs
- **Audio**: speaker, headphone jack and microphones
- **Calibrate**: re-centre and re-range the sticks (DualSense and DualShock 4)
- **Report**: save the results as PDF, HTML, text or JSON
- **Raw**: live input and output data

## Download

Go to **[Releases](https://github.com/ukmicrosoldering-byte/pad-tester/releases)** and pick the file for your computer:

| Platform | File | Status |
|---|---|---|
| Windows 10 / 11 (64-bit) | `PadTester-v0.31-Windows.exe` | Main build |
| macOS 11 or newer | `PadTester-v0.28-Mac.dmg` | Untested build |
| Linux (64-bit) | `PadTester-v0.28.1-Linux-x86_64.tar.gz` | Untested build |

The downloads are also on the [HTT website](https://ukmicrosoldering.co.uk/?page_id=1125).

### First launch

- **Windows:** the app isn't signed, so SmartScreen may warn you. Choose **More info › Run anyway**.
- **Mac:** right-click Pad Tester and choose **Open**, or allow it under **System Settings › Privacy & Security**. Allow the microphone when asked so the mic tests can run.
- **Linux:** install the included `70-padtester.rules` file once so Pad Tester can open controllers without `sudo`. See `README-Linux.txt` in the download.

## Known limitations

Pad Tester is in beta.

- **Windows** is the most complete version.
  - PlayStation audio needs a USB cable, because Windows doesn't carry the controller's speaker, mics, headphone jack or voice-coil haptics over Bluetooth.
  - A PC can only reach a PS4 controller's headphone jack, so its speaker test may stay silent even on a working pad.
  - Xbox rumble, trigger motors and Elite paddles only run while Pad Tester is the front window.
  - Xbox controllers and Switch Pro controllers can't be calibrated from a PC. The Sticks page still measures drift and circularity. Calibrate a Switch Pro controller on a Switch.
  - PS4 controller calibration is still under investigation.
  - On a USB cable, Windows can keep the Xbox Share button for Game Bar screenshots, so it may not register. Over Bluetooth it works.
- **Mac:** no Xbox controllers, and PlayStation audio needs USB. This build hasn't been tested on a real Mac yet.
- **Linux:** no audio tests yet and no Xbox controllers. This build hasn't been tested with real controllers yet.

## Build it yourself

Pad Tester is written in Rust. Install Rust from [rustup.rs](https://rustup.rs), then run this in the project folder:

```
cargo build --release
```

The app is built to `target/release/`. For the Mac `.dmg`, run `bash mac/build-mac.sh` on a Mac. You can also start the **macOS build** workflow from this repo's **Actions** tab. [BUILD.txt](BUILD.txt) has the full details.

## Support the project

Pad Tester is and will stay free. If it saves you time, a donation helps me keep making things:

- [**Donate with PayPal**](https://paypal.me/ginghtt)
- [**Buy me a coffee**](https://buymeacoffee.com/httme)

Donations are optional and don't include support.

## Bugs and ideas

Use **Contact › Report a bug** in the app, the [feedback form on the website](https://ukmicrosoldering.co.uk/?page_id=1125#feedback), or this repo's [Issues](https://github.com/ukmicrosoldering-byte/pad-tester/issues). Please include your platform, Pad Tester version and the steps to reproduce the bug.

This is a spare-time project, so there's no support service or update schedule. I can't promise a reply or a fix.

## Licence and credit

Pad Tester is released under the [MIT Licence](LICENSE). You can use, share, change and redistribute it for free. Any copy or modified version must keep the copyright notice:

> Copyright © 2026 Jamie / Ging (HTT, UK Microsoldering)

If you share or host Pad Tester, please credit **Jamie / Ging at HTT** and link to [the HTT page](https://ukmicrosoldering.co.uk/?page_id=1125) or this repository, so people can find the latest version and the donation links. The MIT licence covers the code. The 3D controller models are by other creators and keep their own licences: see [CREDITS.md](CREDITS.md) for who made each one.

PlayStation, DualSense and DualShock are trademarks of Sony Interactive Entertainment. Xbox is a trademark of Microsoft. Nintendo Switch is a trademark of Nintendo. Pad Tester is an independent project and isn't affiliated with or endorsed by any of them.
