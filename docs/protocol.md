# Configuration protocol v1

The device exposes a JSON-lines protocol over a USB CDC ACM interface. The same
USB cable carries HID (keyboard, mouse, consumer control), so configuration
never requires Bluetooth.

The `info` reply also contains `sec`, the last security error seen since boot:
`0` after a successful handshake, `255` when none happened yet, negative when
`bt_conn_set_security()` itself failed (for example `-ENOMEM` when the bond
pool is full).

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
| `info` | — | device info: firmware, HID/BLE state, slot, advertising error |
| `ping` | — | `{"ok":true,"t":<device ms>}` |
| `get_cfg` | — | `{"ok":true,"crc":"1a2b3c4d","cfg":{...}}` |
| `set_cfg` | configuration fields at the top level | echo of the stored configuration |
| `reset_cfg` | — | echo of the default configuration |
| `select_slot` | `slot` 0..2 | `{"ok":true,"slot":1}` |
| `pair_slot` | `slot` 0..2 | forgets the slot and starts pairing mode |
| `unpair_slot` | `slot` 0..2 | forgets one slot, keeps the active one |
| `unpair_all` | — | removes every Bluetooth bond |
| `hosts` | — | `{"ok":true,"active":0,"peers":["aa:bb:...","",""]}` |
| `test` | — | taps the configured press action (starts a macro) |
| `run_macro` | `id` 0..3 | starts a macro without the pedal |
| `new_id` | — | delete all bonds and the stored IRK, then reboot; every host must be paired again |
| `transport` | `value`: `auto`, `usb` or `ble` | `{"ok":true}` |
| `adv` | — | restarts advertising, returns the stop/start codes |
| `btaddr` | — | local BLE address and controller state |
| `dfu` | — | `{"ok":true}`, then reboots into the UF2 bootloader |
| `reboot` | — | `{"ok":true}`, then reboots |

## Events

Pedal events are sent as soon as the host opens the port; they always start
with `"ev"`.

| Event | Payload |
|---|---|
| `pedal` | `state` (1 pressed, 0 released), `t` (ms since boot), `slot` |

## Host slots

The pedal keeps up to three BLE connections at the same time. Switching the
active slot does not disconnect any host; reports go only to the active slot.

A slot holds a bond. An empty slot means pairing mode: the pedal advertises
openly and the next new host that completes bonding becomes that slot's host.
A slot with a bond accepts only its bonded host; selecting it leaves pairing
mode. `pair_slot` (or holding the host button for three seconds) clears that
slot's bond, disconnects its host and enters pairing mode; the other slots keep
their bonds and connections.

## Macros

The configuration carries one macro with up to 64 steps. An action of type
`macro` references it with `id` 0.

```json
"press": {"type": "macro", "id": 0},
"macros": [
  {
    "steps": [
      {"op": "key", "down": 1, "usage": 4, "mods": 0},
      {"op": "delay", "ms": 120},
      {"op": "key", "down": 0, "usage": 4},
      {"op": "mouse", "down": 1, "button": 1},
      {"op": "mouse", "down": 0, "button": 1},
      {"op": "move", "dx": 10, "dy": -5},
      {"op": "wheel", "delta": 1}
    ]
  }
]
```

| Step | Fields | Meaning |
|---|---|---|
| `key` | `down`, `usage`, `mods` | press or release a HID keyboard usage with modifier bits |
| `mouse` | `down`, `button` | press or release a mouse button (1..5; 1 left, 2 right, 3 middle, 4 back, 5 forward) |
| `move` | `dx`, `dy` | relative pointer movement, -127..127 |
| `wheel` | `delta` | wheel step, -127..127 |
| `delay` | `ms` | wait, 0..60000 ms |

A macro runs in its own thread, keeps the keys it pressed, and releases
everything when it finishes (or is stopped with `macro_stop`). A pedal press
starts it and it runs to the end, including delays; releasing the pedal does
not stop it.

## Bonds

At boot the pedal removes bonds that do not belong to any slot, so stale keys
from failed pairings cannot exhaust the bond pool. `new_id` removes all bonds
and the stored IRK.

## Storage layout

The board's 32 kB storage area is split into two partitions so that the
Bluetooth stack and the pedal never erase each other:

| Partition | Address | Size | Used for |
|---|---|---|---|
| `storage_partition` | 0x0EC000 | 16 kB | NVS: Bluetooth bonds and settings |
| `ptt_partition` | 0x0F0000 | 16 kB | configuration copies A/B and host peer slots |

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
consumer page usage (supported: 0x0B5 next track, 0x0B6 previous track,
0x0B7 stop, 0x0CD play/pause, 0x0E2 mute, 0x0E9 volume+, 0x0EA volume-,
0x06F brightness+, 0x070 brightness-, 0x181 word processor, 0x18A email,
0x192 calculator, 0x194 browser, 0x221 search, 0x223 home, 0x224 back), `mouse` takes a button number from 1 to 5 in HID mouse
order: 1 left, 2 right, 3 middle, 4 back, 5 forward.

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


The `info` reply also contains `sec`, the last security error seen since boot:
`0` after a successful handshake, `255` when none happened yet, negative when
`bt_conn_set_security()` itself failed (for example `-ENOMEM` when the bond
pool is full).

## Transport

`transport auto` sends reports to the BLE host of the selected slot whenever
that slot has a stored peer, even if the host is not connected right now; USB
HID is used only when the selected slot is empty. `transport usb` and
`transport ble` force one link.
