# Configuration protocol v1

The device exposes a JSON-lines protocol over a USB CDC ACM interface. The same
USB cable carries HID (keyboard, mouse, consumer control), so configuration
never requires Bluetooth.

## Transport

- USB CDC ACM, 115200 8N1 (the baud rate is ignored by the device).
- One JSON object per line, UTF-8, terminated by `\n`. Maximum line length is
  4096 bytes; longer lines are discarded and answered with `line_too_long`.
- The host must not send a new command before the previous one is answered
  or timed out (500 ms).
- The device never sends unsolicited responses to commands, only events.

## Handshake

```
-> {"cmd":"hello","proto":[1],"app":"pedalctl/0.1.0"}
<- {"ok":true,"proto":1,"fw":"0.1.0","hw":"promicro_nrf52840","serial":"57CCBF5924037249","caps":["hid","ble","macro","mouse","slots3","dfu"]}
```

If the host speaks a protocol version the device does not support, the device
answers `{"ok":false,"err":"proto_unsupported","proto":1}` and ignores all
commands except `hello` and `info`.

## Commands

| Command | Arguments | Reply |
|---|---|---|
| `hello` | `proto`, `app` | device info |
| `info` | — | device info, battery, slot, state |
| `get_cfg` | — | `{"ok":true,"cfg":{...},"crc":"1a2b3c4d"}` |
| `set_cfg` | `cfg`, `crc` (optional) | `{"ok":true,"crc":"..."}` |
| `reset_cfg` | — | `{"ok":true}` |
| `select_slot` | `slot` 0..2 | `{"ok":true,"slot":1}` |
| `clear_bond` | `slot` 0..2 | `{"ok":true}` |
| `test` | — | `{"ok":true}` — taps the configured press action |
| `log` | `on` bool | `{"ok":true}` — enables event stream |
| `ping` | — | `{"ok":true,"t":<device ms>}` |
| `dfu` | — | `{"ok":true}` then reboots into the UF2 bootloader |

## Events

Events are sent only after `log` is enabled, and always start with `"ev"`.

| Event | Payload |
|---|---|
| `pedal` | `state` (1 pressed, 0 released), `t` (ms since boot), `slot` |
| `slot` | `slot` (0..2) |
| `batt` | `mv`, `pct` |
| `hid` | `kind` (`key`, `mouse`, `consumer`), `usage` (optional) |
| `error` | `err`, `msg` |

## Errors

## Configuration object

`get_cfg` and `set_cfg` carry the configuration as a JSON object. `set_cfg`
accepts the configuration fields at the top level next to `"cmd"`; unknown
keys are ignored. Missing keys keep their default values.

```json
{
  "schema": 1,
  "name": "PTT Pedal",
  "debounce_ms": 8,
  "max_hold_ms": 180000,
  "sleep_after_s": 0,
  "brightness": 128,
  "slot": 0,
  "slots": [
    {"name": "PC 1", "color": 1},
    {"name": "PC 2", "color": 2},
    {"name": "PC 3", "color": 3}
  ],
  "press": {"type": "key", "usage": 104, "mods": 0},
  "release": {"type": "none"}
}
```

Key usages and modifiers are HID codes, not names: the host application owns
the human readable mapping. `usage` for `key` is a HID keyboard usage
(`104` is F13), `mods` is the HID modifier bitmask, `consumer` uses the 16-bit
consumer page usage, `mouse` takes a button number from 1 to 5.

Action types: `none`, `key`, `consumer`, `mouse`. On release the action that
was pressed is released first, then the `release` action is tapped, so a
`release` action can be used for a short confirmation beep or an extra click.

| Code | Meaning |
|---|---|
| `bad_json` | malformed JSON |
| `bad_cmd` | unknown command |
| `bad_arg` | argument missing or out of range |
| `line_too_long` | line exceeds 4096 bytes |
| `crc` | checksum mismatch |
| `flash` | configuration could not be persisted |
| `busy` | another operation is in progress |
| `proto_unsupported` | protocol version not supported |

## Timing and robustness

- `set_cfg` may briefly interrupt the BLE link while flash is written; the host
  must tolerate a disconnect and reconnect.
- The device validates the whole configuration before writing it. An invalid
  configuration is rejected and the previous one stays active.
- Configuration is stored twice with a CRC32 and a sequence number; a write
  interrupted by power loss falls back to the previous copy.
