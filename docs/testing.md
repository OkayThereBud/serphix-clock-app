# Live test checklist

The automated tests check the bytes the app produces, not how a clock reacts. Run through this with a real clock after changing the connection or a command.

Disconnect the phone app first; the clock accepts one connection. Keep the Debug tab open and compare each TX line with [protocol.md](protocol.md).

- [ ] **Find clock** lists the clock, **Connect** goes green, and the clock shows the PC's time (TX `0x04`)
- [ ] Settings → **When the clock connects**: switch on brightness 0 and voice volume 5, then reconnect. After the clock's `0x40` settings arrive, TX shows `0x22` and `0x26`, and the clock follows
- [ ] Switch **Set the time from this PC** off and reconnect: no `0x04` is sent, and `0x40`, `0x41` and `0x42`… still arrive
- [ ] RX shows `0x40` settings, `0x41` alarms and `0x42`… plans; the Settings tab matches the clock
- [ ] Stopwatch: start, pause, resume, stop (`0x01` 1/2/1/0)
- [ ] Countdown: start, pause, continue, cancel (`0x02`)
- [ ] Alarm: add a weekly alarm and a one-date alarm, switch one off, and check the clock's alarm list (`0x03`)
- [ ] Voice: record slot 1, Listen, Send to clock (`0x31`), Play on clock (`0x36`); import an MP3 into slot 2
- [ ] Tabata / EMOM / AMRAP / custom plan start (`0x11`–`0x15`); **Pause / resume** and **Stop** (`0x3A`)
- [ ] Save a plan to a slot, move it up and down, delete it (`0x14`, `0x4C`), then reconnect and check the list
- [ ] Brightness, both colours (preset, custom, grey, gradient), 12/24 h, °C/°F, voice volume and type, IR, chime hours
- [ ] Turn the clock off: status goes to "Reconnecting…" and recovers when it is back
- [ ] Close the app while connected, then start it again: it reconnects without power-cycling the clock
- [ ] (Experimental) Standby picture: about 5 minutes over BLE; check that the clock accepts it
- [ ] X → **Minimize to tray**: the clock stays connected, and the tray icon brings the window back

If something does not behave like the phone app, save a log (Debug → **Save to a log file**) and compare it with an Android HCI snoop log of the phone app doing the same thing.

## Probing hidden features

Some command codes are [never sent by the phone app](protocol.md#codes-the-phone-app-never-sends). **Debug → Advanced: raw command** can send them and has a button for each guess, plus `voice_tip` 4 for a possible extra voice.

The clock reports its settings only on connect. Press **Reconnect** after a probe and compare the `settings:` line in the log.

## Still to confirm

- Whether Windows accepts the phone app's leading **empty write** before each command. Errors on it are ignored.
- Pacing. Windows timers can round the 20 ms gap up to about 31 ms, which only slows things down. If the clock drops data, this is not the cause.
- The standby picture (`0x24`). The phone app has no button for it, so the format (320×480 RGB565 big-endian, no length field) is unproven.
- Whether the clock sends its settings, alarms and plans on connect without getting the time (`0x04`) first. The phone app always sends it.
- Which of the three recordings an alarm with the Recording tone plays. The alarm only carries one tone name for all of them.
