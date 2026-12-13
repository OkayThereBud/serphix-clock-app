# User guide

- [Connecting](#connecting)
- [Clock](#clock) · [Timers](#timers) · [Alarms and voice](#alarms-and-voice) · [Workouts](#workouts) · [Settings](#settings) · [Debug](#debug)
- [Closing the app and the tray](#closing-the-app-and-the-tray)
- [Where your data is](#where-your-data-is)
- [Troubleshooting](#troubleshooting)

## Connecting

Click **Find clock** in the sidebar. The app scans for 5 seconds and lists the clocks it finds. If yours is missing, tick **Show all Bluetooth devices** and click **Scan again**.

The clock takes one connection at a time, so disconnect the phone app first.

With **Reconnect automatically** on (the default), the app connects to the last clock when it starts and keeps trying if the connection drops. **Disconnect** stops that until you connect again.

Each time the app connects:

1. It sets the clock's time from the PC, unless you turned that off.
2. The clock sends back its settings, alarms and saved plans. These replace the copies in the app, except for alarms you switched off, which only exist on the PC.
3. It sets whatever you switched on under [When the clock connects](#when-the-clock-connects). By default that is nothing.

Nearly everything needs a connection. Changes to alarms, plans and settings are refused while disconnected, because the clock would overwrite them on the next connect.

## Clock

Shows the PC's time and your alarms with on/off switches. **Set the clock to this time** sends the time again, for example after the PC changed time zone.

## Timers

A stopwatch and a countdown (up to 23:59:59) that run on the clock. The app shows its own copy of the running time, which can drift slightly from the clock's display. It does not follow a timer you start or stop on the clock itself.

## Alarms and voice

![The Alarms tab](images/alarms.png)

**Alarms** repeat on chosen weekdays or go off once on a date. The clock holds 10 active alarms. Switched-off alarms stay on the PC and don't count towards the 10.

**Voice recordings** are three custom sounds:

1. **Record** from the default microphone, or **Import file** (MP3, WAV, FLAC, OGG, M4A). Anything after 60 seconds is cut off.
2. **Listen** to check it on the PC.
3. **Send to clock**, then **Play on clock** to hear it there.

Alarms with the **Recording** tone use these sounds. The command only says "recording", not which of the three. Recordings are kept in the app only until it closes; the copy on the clock is not affected.

## Workouts

| Type | What you set |
|---|---|
| Tabata | Work and rest time, 1–8 named actions, rounds, rest between rounds |
| EMOM | Interval and rounds |
| AMRAP | Time, rounds, rest between rounds |
| Custom plan | Name, rounds, rest between rounds, optional 10 s get-ready countdown, and your own list of exercise and rest steps |

**Start on clock** runs the workout right away. **Pause / resume** and **Stop and go back** control whatever workout is running.

**Save to a plan slot** stores it in the first free one of the clock's nine slots. Under **Saved plans** you can start, edit, reorder and delete them. After you pick **Edit**, saving overwrites that slot unless you choose **Save as new instead**.

## Settings

![The Settings tab](images/settings.png)

The settings at the top are sent as soon as you change them.

- **Brightness** and **voice volume:** 0 to 5
- **Main** and **sub screen colour:** presets, any colour (**+**), grey, or a gradient
- **Clock format**, **temperature unit**, **voice** (male, female, deep) and the **infrared remote**
- **Hourly chime:** pick the hours; none turns it off

**Send all settings** sends everything again, for example after resetting the clock.

### When the clock connects

![The on-connect settings](images/on-connect.png)

Choose what the app sets on every connect, including automatic reconnects. Switch on a setting and pick its value. Anything switched off stays as it is on the clock.

- You can change these while disconnected. They apply from the next connect.
- A setting that is on here wins over changes you make elsewhere. If brightness is on with 0, a brightness you set by hand lasts until the next connect.
- Only **Set the time from this PC** is on by default. The phone app always sends the time, so if alarms, plans or settings stop loading after you turn it off, turn it back on.

### Standby picture

**Advanced: standby picture** uploads a picture cropped to 320×480. It takes about five minutes. The phone app has code for this but no button, so it may not work on your clock.

## Debug

![The Debug tab](images/debug.png)

Shows everything sent to the clock (TX) and received from it (RX). Tick **Save to a log file** to keep it.

**Advanced: raw command** sends any command code with your own JSON or raw bytes. An unknown code could change or reset something on the clock.

## Closing the app and the tray

The window's X asks what to do:

- **Minimize to tray** keeps the app running and connected.
- **Close the app** disconnects from the clock and exits.
- **Cancel** (or Esc) goes back to the window.

Click the tray icon to open the window again, or right-click it for **Open SERPHIX Clock** and **Close the app**. Starting the app a second time also brings the window back.

## Where your data is

| What | Where |
|---|---|
| Settings, alarms, plans and the last clock | `%APPDATA%\local.serphix.clock\state.json` |
| Log files | `%APPDATA%\local.serphix.clock\logs\` |

The app has no account or cloud service and talks only to the clock. Log files and `state.json` contain your clock's Bluetooth address, so look them over before posting them publicly.

To start fresh, close the app and delete `state.json`.

## Troubleshooting

**The clock isn't found.** Check that it is on, close by and not connected to a phone, and that Bluetooth is on in Windows. If it still doesn't appear, turn the clock off and on.

**It stays on "Reconnecting…".** Something else may hold the connection, usually the phone app. The app retries up to every 20 seconds. **Stop** ends the attempts.

**The clock can't be found after the app crashed or was killed.** Windows may still hold the old connection. Start the app again and let it reconnect. If that fails, turn the clock or Windows Bluetooth off and on.

**A setting keeps changing back.** It is probably switched on under [When the clock connects](#when-the-clock-connects). Version 0.1.0 always set brightness to 0 and volume to 5; newer versions don't.

**"No microphone found", or the recording is silent.** Check the default input device, and that Windows lets desktop apps use the microphone (Settings → Privacy & security → Microphone).

**Something behaves differently from the phone app.** Save a log on the Debug tab while doing it, and include it when you report the problem.
