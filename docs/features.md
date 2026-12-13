# Feature map: Android app → Windows replacement

Every screen of the phone app, and the commands it sends. The commands are described in [protocol.md](protocol.md).

| App screen | Controls | Commands | Notes |
|---|---|---|---|
| Connect (top bar icon) | scan / connect / status | scan "SERPHIX", connect, then `0x04` settime | The clock replies with `0x40`/`0x41`/`0x42+`; disconnect on `0x50` |
| Digital clock | sync time, alarm list with on/off toggles | `0x04`, `0x03` | Toggling re-sends the enabled alarm list |
| Stopwatch | start, pause, resume, exit | `0x01` 1/2/1/0 | Local timer mirrors the clock |
| Countdown | h:m:s picker, start, pause, continue, cancel | `0x02` 1/2/1/0 | |
| Alarms | time, repeat days or a one-off date, tone (Beep/Vibration/Nature/recording 1–3), save, delete | `0x03` | Max 10 |
| Voice recordings (alarm tone dialog) | record slot 1–3, preview, upload | `0x31`–`0x33` upload, `0x36`–`0x38` play on clock | 16 kHz mono MP3 |
| Fitness → Tabata | work, rest, action count + names, rounds, round rest; start; save to slot | `0x11`, `0x14`, `0x4C` | A 3-2-1 countdown is shown locally |
| Fitness → EMOM | time, rounds; start; save | `0x12`, `0x14`, `0x4C` | |
| Fitness → AMRAP | time, rounds, round rest; start; save | `0x13`, `0x14`, `0x4C` | |
| Fitness → Custom plan | name, rounds, round rest, prep on/off, items (exercise/rest + time); start; save | `0x15`, `0x14`, `0x4C` | |
| Fitness → plan list | 9 slots: start, delete, move up/down | `0x11`–`0x15`, `0x4C`, `0x14` reorder | |
| Running workout | back, pause/resume | `0x3A` all_back 1/2 | |
| Calendar / reminders | pick a date for a one-off alarm | feeds `reminders` in `0x03` | |
| Settings | brightness 0–5, main/sub colour (presets, RGB picker, grey, gradient), voice volume 0–5, voice male/female/deep, °C/°F, hourly chime hours, IR remote, 12/24 h | `0x22`, `0x23`, `0x2D`, `0x26`, `0x27`, `0x28`, `0x29`, `0x2B`, `0x2F` | |
| Settings (advanced) | standby image upload | `0x24` | Experimental: no button in the app, but the code is there |
| Debug | packet trace | (none) | New: TX/RX hex log |
