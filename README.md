# SERPHIX Clock for Windows

A Windows desktop app for SERPHIX Bluetooth gym and interval clocks. It does the job of the phone app from your PC: timers, alarms, workouts, voice recordings and settings, all over Bluetooth LE.

It also includes a [written spec of the clock's Bluetooth protocol](docs/protocol.md) and a Rust library that speaks it, if you want to build something of your own.

![The Workouts tab](docs/images/workouts.png)

> This is an unofficial project. It is not made, endorsed or supported by SERPHIX or the makers of the phone app. The protocol was worked out from the Android app (v1.1.8) for interoperability. Use it at your own risk.

## Features

- **Clock:** sets the clock to your PC's time on every connect, or on demand
- **Timers:** stopwatch and countdown
- **Alarms:** up to 10 active, weekly or on one date, with four tones
- **Voice recordings:** record or import three custom sounds and send them to the clock
- **Workouts:** Tabata, EMOM, AMRAP and custom plans, with nine plan slots on the clock
- **Settings:** brightness, colours, 12/24 h, °C/°F, voice and volume, infrared remote, hourly chime
- **Tray:** keeps running and connected in the background, and reconnects by itself
- **Debug:** live log of every packet, plus a panel for sending raw commands

| Timers | Settings |
|---|---|
| ![Stopwatch and countdown](docs/images/timer.png) | ![Clock settings](docs/images/settings.png) |

## Requirements

- Windows 10 or 11 with Bluetooth LE
- A clock whose Bluetooth name contains `SERPHIX`

## Install

Download the installer from the [latest release](https://github.com/OkayThereBud/serphix-clock-app/releases/latest) and run it. It isn't code-signed, so Windows may warn about an unknown publisher; choose **More info → Run anyway** to continue.

### Build it yourself

You need:

- [Rust](https://rustup.rs) 1.92 or newer, with the Visual Studio C++ build tools
- [Node.js](https://nodejs.org) 22.12 or newer (20.19+ also works)

```sh
cd app
npm ci
npx tauri build
```

The installer ends up in `app/target/release/bundle/nsis/`.

## First connection

1. Close the phone app or turn off the phone's Bluetooth. The clock accepts one connection at a time.
2. Turn the clock on and keep it near the PC.
3. Click **Find clock** and pick your clock from the list.

After that the app reconnects on its own when it starts or when the connection drops.

> **Every connect changes three things on the clock:** the time is set to the PC's, brightness goes to 0 and voice volume goes to 5. See [how to change that](docs/development.md#change-what-is-sent-on-connect).

## Documentation

| Document | What it covers |
|---|---|
| [User guide](docs/user-guide.md) | Every tab, the tray, where data is saved, troubleshooting |
| [Development](docs/development.md) | Project layout, how it works, running, testing, adding a command |
| [Protocol](docs/protocol.md) | The Bluetooth protocol: frames, commands, JSON bodies |
| [Feature map](docs/features.md) | Which phone app screen uses which command |
| [Live test checklist](docs/testing.md) | What to check against a real clock, and what is still unproven |

## Built with

[Tauri 2](https://tauri.app), Rust, TypeScript and [Vite](https://vite.dev). Bluetooth is handled by [btleplug](https://github.com/deviceplug/btleplug), audio by [cpal](https://github.com/RustAudio/cpal), [Symphonia](https://github.com/pdeljanov/Symphonia) and LAME (through [mp3lame-encoder](https://crates.io/crates/mp3lame-encoder), LGPL-3.0).

## Support the project

If you find this app useful, you can [buy me a coffee](https://buymeacoffee.com/okaytherebud). Thank you!

## License

Copyright (C) 2026 Steven

[GNU General Public License v3.0](LICENSE) (`GPL-3.0-only`). You may use, change and share this project, but if you distribute it or something based on it, you must do so under the same license and make the source code available. It comes with no warranty.

The libraries it uses keep their own licenses.
