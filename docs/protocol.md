# SERPHIX gym clock: BLE protocol

How SERPHIX Bluetooth gym clocks talk to their app, worked out from the Android app `com.bml.Beta` v1.1.8. "The app" below means that phone app. What still needs confirming on a real clock is listed in [testing.md](testing.md#still-to-confirm).

## Transport

| Item | Value |
|---|---|
| Discovery | BLE scan; connect to the first device whose advertised name **contains `SERPHIX`** |
| Notify | The app subscribes to **every** characteristic with the NOTIFY property (0x10), via CCCD `00002902-…` |
| Write | The first characteristic with WRITE_NO_RESPONSE (0x08), write type *no response*. Fallback: `0000ae01-0000-1000-8000-00805f9b34fb` |
| MTU | Never negotiated: every write is **≤ 20 bytes** |
| Pacing | Each packet starts with one **empty (0-byte) write**, then a 20 ms pause. After that, 20-byte chunks are sent with **20 ms** between them |
| Classic BT | The `com.sdwfqin.cbt` SPP library is bundled but never called. `BluetoothReceiver` only auto-bonds `SERPHIX` / `HC-05`. **Only BLE is needed.** |

## Frame: app → clock (JSON commands)

```
0x7F  CMD  LEN_HI  LEN_LO  <JSON bytes (UTF-8)>
LEN = byte length of JSON;  LEN_HI = LEN / 128,  LEN_LO = LEN % 128   (7-bit each)
```
The whole frame is split into 20-byte writes.

JSON is compact (`{"a":1,"b":[1,2]}`, no spaces), and keys keep the insertion order shown below. The app builds a Java `LinkedHashMap`, runs it through `toString()` and re-parses it with `org.json`. Side effects of that path:
- Values are typed by org.json's lenient parser. Every value the app sends is already an int, array or object, so plain JSON matches.
- The app reuses maps, so keys from earlier commands sometimes leak into later packets (for example a Tabata save may also carry the last `"tabata"` key). That is a bug and is **not** reproduced.

## Frame: app → clock (binary upload)

```
packet 1:  0x7F CMD L3 L2 L1 L0         (L = byte length, base-128 big-endian, 4 digits)
then:      raw bytes in 20-byte writes, 20 ms apart  (empty write + 1 ms before the header)
```
Used for voice recordings (`0x31`–`0x33`).

**Standby image (`0x24`)** is different: `0x7F 0x24` followed directly by the raw bytes, with **no length field**. All of it goes out as one 20-byte-chunked stream.

## Frame: clock → app (notifications)

```
first notification:  0x7F  TYPE  LEN_HI  LEN_LO  [first JSON bytes…]
following:           JSON bytes until LEN bytes have arrived
```
| TYPE | Meaning | JSON |
|---|---|---|
| `0x40` | Settings dump | `{"setting":{screen_brightness, screen_color[3], sub_screen_color[3], voice_value, voice_tip, temp_unit, chime[], chime_switch, infrared_control, voice_control, hour_clock}}` |
| `0x41` | Alarm list | `{"timer":{"alarm_clock":[alarm…]}}` |
| `0x42`–`0x49` | Fitness plan slots 1–8 | `{"serfix":{"exercise_plan":[plan]}}` (sic, "serfix") |
| `0x4A` | Preset values | `{"serfix":{"tabata":{…},"emom":{…},"amrap":{…}}}` |
| `0x4B` | Fitness plan slot 9 | as `0x42` |
| `0x50` | Clock asks the app to disconnect | (none) |

The app matches TYPE without regard to case, and it treats the remaining bytes as a Latin-1/UTF-8 string.

## Connect sequence
1. Subscribe to notifications.
2. Clear the local alarm list and all 9 plan slots (the clock is the source of truth).
3. Wait 100 ms, then send **`0x04` settime**.
4. The clock pushes `0x40`, `0x41`, `0x42`… back, and the app fills in its UI from them.

This Windows app then also sends brightness (`0x22`) and voice volume (`0x26`); see [development.md](development.md#change-what-is-sent-on-connect).

## Commands (app → clock)

Time fields shown as "MMSS" are a 4-digit `mm:ss` string with the colon removed, sent as an int (`01:30` → `130`, `00:20` → `20`).

| CMD | Purpose | JSON |
|---|---|---|
| `0x01` | Stopwatch | `{"stopwatch":S}` S: 1 = start/resume, 2 = pause, 0 = stop/exit |
| `0x02` | Countdown | `{"count_down":{"switch_count_down":S,"hour":h,"minute":m,"second":s}}` S: 1 = start/continue, 2 = pause, 0 = cancel/exit |
| `0x03` | Alarms (full list, enabled ones only) | `{"alarm_clock":[alarm…]}` (max 10) |
| `0x04` | Set time | `{"settime":{"year":2026,"month":12,"day":3,"hour":14,"minute":5,"second":9,"week":W}}` W: Sun = 0 … Sat = 6 |
| `0x11` | Start Tabata | `{"tabata":{"tabata_switch":1,"exercise_time":MMSS,"reset_time":MMSS,"action_num":n,"exercise_round":r,"round_interval":MMSS,"exercise_name":["Action1",…]}}` |
| `0x12` | Start EMOM | `{"emom":{"emom_switch":1,"exercise_time":MMSS,"exercise_round":r}}` |
| `0x13` | Start AMRAP | `{"amrap":{"amrap_switch":1,"exercise_time":MMSS,"exercise_round":r,"round_interval":MMSS}}` |
| `0x14` | Save plan to slot N | `{"exercise_plan0N":{…plan…, "exercise_num":N}}`. Preset plans have the same body as 0x11–0x13 with `*_switch:0`, then `exercise_num` |
| `0x14` | Reorder plans | `{"exercise_plan":["<plan JSON as string>","{}",…×9]}` |
| `0x15` | Start custom plan now | `{"exercise_plan00":plan}` |
| `0x4C` | Delete plan slot N | `{"exercise_num":N}` |
| `0x3A` | Workout control | `{"all_back":1}` = back/exit workout, `{"all_back":2}` = pause/resume |
| `0x22` | Brightness | `{"screen_brightness":0..5}` |
| `0x23` | Main screen colour | `{"screen_color":[r,g,b]}`. `[256,256,256]` = grey, `[257,257,257]` = gradient |
| `0x2D` | Sub screen colour | `{"sub_screen_color":[r,g,b]}` (same special values) |
| `0x26` | Voice volume | `{"voice_value":0..5}` |
| `0x27` | Voice type | `{"voice_tip":T}` 1 = male, 2 = female, 3 = deep |
| `0x28` | Temperature unit | `{"temp_unit":U}` 1 = °C, 2 = °F |
| `0x29` | Hourly chime | `{"chime":[…]}`: selected hours h ∈ 0..23 encoded as `(h+1)*100` (so 100…2400); empty = off |
| `0x2B` | IR remote | `{"infrared_control":0/1}` |
| `0x2F` | 12/24 h | `{"hour_clock":12 or 24}` |
| `0x31`–`0x33` | Upload voice recording slot 1–3 | binary MP3 (see above) |
| `0x36`–`0x38` | Play voice slot 1–3 on the clock | `{"play":1}` |
| `0x24` | Standby image | binary, 320×480 RGB565 **big-endian**, 307200 bytes (no button in v1.1.8; experimental) |

### Codes the phone app never sends

These are in the app's command table, but no screen uses them. The meanings are guesses from the names and order of the app's default settings.

| CMD | Guess |
|---|---|
| `0x21` | Bluetooth speaker on/off, `{"bluetoohspeaker":0/1}` (sic) |
| `0x25` | Standby screen text, `{"standby_page_text":"…"}` |
| `0x2A` | Daylight saving time, `{"dst":0/1}` |
| `0x2C` | Voice control, `{"voice_control":0/1}` |
| `0x2E` | Chime on/off, `{"chime_switch":0/1}` |
| `0x35`, `0x39` | Unknown |

### Alarm object
```json
{"switch_alarm_clock":1,"time":HHMM,"reminders":[CC,YY,M,D],"repeat":[…],"prompt_tone":"Bright"}
```
- `time`: `07:30` → `730`.
- `repeat`: 1 = Mon … 6 = Sat, 7 = Sun, **8 = every day**. Order as the app builds it: Sun(7), Mon(1)…Sat(6), Every(8).
- `reminders`: a one-off date `[year/100, year%100, month, day]`, or `[0,0,0,0]` when the alarm uses weekly repeat.
- `prompt_tone` (UI label → wire): Beep → `"Bright"`, Vibration → `"Beep"`, Nature → `"Brisk"`, recording slot → `"Deep"`.
- Disabled alarms are **left out** of the list sent to the clock. The app keeps them only locally.

### Custom plan object
```json
{"preparation_time":10,"exercise_num":N,"exercise_name":"Custom Mode","exercise_round":r,"round_interval":MMSS,
 "exercise_item":[{"item_name":"Push ups","item_time":MMSS,"item_type":1},{"item_name":"Rest","item_time":30,"item_type":2}]}
```
`preparation_time` is 10 (on) or 0 (off). `item_type` is 1 = exercise, 2 = rest. `exercise_num` is only present when the plan is saved.

### Voice recordings
Mic at 16 kHz mono 16-bit, encoded with LAME to MP3 (16 kHz, mono, 16 kbps, quality 7). The whole file is uploaded with `0x31`/`0x32`/`0x33`.

## Value ranges (from the app's pickers)
Times 00:00–59:59 · Tabata actions 1–8 · rounds 1–59 · brightness/volume 0–5 · up to 10 alarms · 9 plan slots.
