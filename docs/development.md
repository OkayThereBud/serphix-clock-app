# Development

## Setup

See [Install](../README.md#install) for the tools you need. All commands run in `app/`.

```sh
npm ci
npx tauri dev                 # run with hot reload
npx tauri dev -- -- --trace   # same, logging packets from launch
cargo test -p serphix         # protocol and media tests; no clock needed
npm run build                 # type-check and build the front end
npx tauri build               # installer in target/release/bundle/nsis/
```

`cargo test` without `-p serphix` also compiles the Tauri app, which needs `dist/` to exist. Run `npm run build` first.

The app allows one running copy. Close an installed copy (check the tray) before starting a development build.

## Layout

| Path | What |
|---|---|
| `app/crates/serphix/` | Rust library with no UI code |
| `app/crates/serphix/src/protocol.rs` | Frames, 20-byte chunking, pacing, reassembly of replies |
| `app/crates/serphix/src/commands.rs` | One function per command, building its JSON |
| `app/crates/serphix/src/ble.rs` | Scanning, connecting and sending with btleplug |
| `app/crates/serphix/src/media.rs` | Microphone, audio decoding, MP3 encoding, picture conversion |
| `app/crates/serphix/src/state.rs` | Saved state, and how messages from the clock update it |
| `app/crates/serphix/tests/` | Expected bytes for commands, and media conversion |
| `app/src-tauri/src/main.rs` | Tauri commands, tray, closing and exit |
| `app/src-tauri/src/session.rs` | Connection lifecycle, sending, packet log |
| `app/web/src/api.ts` | Typed wrappers for the Tauri commands and events |
| `app/web/src/tabs/` | One file per tab; `raw.ts` is the raw command panel |
| `app/web/src/ui.ts` | Small DOM helpers; there is no UI framework |

## How it works

```
web/ (TypeScript)  --invoke-->  main.rs  -->  session.rs  -->  serphix crate  --BLE-->  clock
                   <--events--               Core              Link
```

`Core` in `session.rs` owns the connection, the saved state and the log. The UI calls Tauri commands and listens to these events:

| Event | When |
|---|---|
| `state` | The saved state changed |
| `status` | The connection changed: idle, scanning, connecting, connected, reconnecting |
| `trace` | A packet was sent or received, or something was logged |
| `progress` | A large upload moved on |
| `close-requested` | The window's X was pressed |

**The clock is the source of truth.** On connect the app forgets its plans and fills in settings, alarms and plans from what the clock sends. Commands that edit these call `require_link()` first, so nothing is changed offline.

**Sending.** `commands.rs` builds a `Transmission`, the exact list of writes and pauses. `Link::send` holds a lock, so commands never interleave.

**Reconnecting.** `generation` goes up with every connect or disconnect the user asks for. A reconnect loop stops when the number is no longer its own. Waits grow from 2 to 20 seconds.

**Exit.** The app disconnects before the process ends (5 seconds at most). Without that, Windows can keep the link open and the clock stays unavailable.

## Change what is sent on connect

`Core::open` in `app/src-tauri/src/session.rs` sends the time. `apply_connect_settings` then waits for the clock's settings (3 seconds at most) and sends brightness and volume. The wait matters: the clock's report holds the old values and would overwrite the new ones in the UI.

The values are constants at the top of the file, 0 to 5:

```rust
const CONNECT_BRIGHTNESS: u8 = 0;
const CONNECT_VOLUME: u8 = 5;
```

To leave the clock's own brightness and volume alone, remove the `tokio::spawn(self.clone().apply_connect_settings(…))` call in `Core::open`, and the function with it.

## Add a command

1. Add the code to `protocol::cmd` and a builder to `commands.rs`.
2. Add a test with the expected bytes or JSON to `crates/serphix/tests/protocol.rs`.
3. Add a `#[tauri::command]` to `main.rs` and list it in `generate_handler!`.
4. Add a wrapper to `web/src/api.ts` and call it from a tab.
5. Document it in [protocol.md](protocol.md).

To try a code before writing any of that, use **Debug → Advanced: raw command**.

## Packet logs

The Debug tab shows packets live and can write them to a file. To log from launch, start the app with `--trace`, or with `--trace=C:\some\dir` to pick the folder. TX lines show whole frames, before they are split into 20-byte writes. RX lines show raw notifications. Dumps are cut at 512 bytes per line.

Logs contain the clock's Bluetooth address. Remove it before sharing one.
