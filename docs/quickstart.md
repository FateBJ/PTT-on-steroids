# Quick start

## 1. Wire the pedal

See `hardware-interface.md` for the full table. In short, on the
nice!nano-compatible board:

| Signal | Pad | Connection |
|---|---|---|
| Footswitch | D1 | switch to GND |
| Host button | D0 | momentary button to GND |
| LED 1..3 | D2, D3, D4 | LED anode through 330 ohm to GND |
| Status LED | D13 | on-board, no wiring |

Internal pull-ups are enabled by the firmware; the buttons only short to GND.

## 2. Flash the firmware

1. Double-press the reset button: a UF2 drive (`NICENANO` on this board)
   appears.
2. Copy `ptt-pedal.uf2` to it. The board reboots by itself.

Or open **Service → Updates** in the configurator and press **Download and
flash the latest firmware**: it downloads `ptt-pedal.uf2` from the latest
GitHub release, switches the pedal into the UF2 bootloader and writes it.
With a running firmware you can also use `pedalctl dfu` and copy the file
manually.

## 3. Configure over USB

Linux needs the serial group once:

```
sudo usermod -aG uucp "$USER"    # Arch
sudo usermod -aG dialout "$USER" # Debian/Ubuntu
```

Then:

```
pedalctl info
pedalctl get > cfg.json
pedalctl set cfg.json
pedalctl test
```

Or start `pedal-gui`; with no port argument it finds the pedal automatically.
A specific port can still be selected in Service → Settings.

## 4. Pair a host

The pedal keeps one BLE connection at a time; slots are remembered. A slot is paired once:

1. Select the slot in the GUI or with `pedalctl slot N`.
2. Press and hold the host button for three seconds (fast LED blink), or run
   `pedalctl pair N`.
3. On the computer, add the Bluetooth device `PTT Pedal`.

The active slot LED is solid when its host is connected, blinks slowly while
the pedal advertises to a known host, and blinks fast in pairing mode.

Switching a slot does not disconnect the other hosts; reports go only to
the active slot. Pairing mode disconnects the target slot's host, advertises
openly and stores the next new host that connects.

If the computer was paired to the pedal before, remove the device in its
Bluetooth settings first (Windows: Remove device, Android: Forget). The pedal
clears its side of the bond when pairing starts.

Other computers that already know the pedal can reconnect in a loop and keep it
busy. Remove or block the pedal on them (``bluetoothctl remove`` /
``bluetoothctl block``) while pairing a new host.

## 5. Macros

A macro is a list of steps, executed by the pedal itself:

```json
{
  "press": {"type": "macro", "id": 0},
  "macros": [{"steps": [
    {"op": "key", "down": 1, "usage": 4, "mods": 0},
    {"op": "delay", "ms": 120},
    {"op": "key", "down": 0, "usage": 4}
  ]}]
}
```

Open the Macro window, press Start editing, paste the `macros` array into the
JSON section and press Finish and save; or edit `cfg.json` and use
`pedalctl set`. Step types: `key`, `mouse`, `move`, `wheel`, `delay`.

## When a host does not connect despite pairing

Usually the host still holds an old key. Remove `PTT Pedal` in the Bluetooth
settings (Windows) or Forget it (Android/Linux), then pair again. If that does
not help, the `{"cmd":"new_id"}` command clears all bonds and the IRK and
reboots the pedal: it returns as a new device and every host has to be paired
again.

## Windows notes

- Settings → Bluetooth & devices → Add device → Bluetooth → `PTT Pedal`.
- BLE HID uses Just Works: Windows normally shows no PIN dialog.
- If Windows reports "The setup of PTT Pedal has failed", remove the device
  (Remove device) and add it again; a stale Windows-side bond is the usual
  cause. If the pedal's side is stale too, use Service → New BLE identity.
- The pedal must be in pairing mode: the active slot's LED blinks fast.

## Troubleshooting

- `Permission denied` on Linux: the serial group is not active in the current
  session; log in again.
- The computer forgot the pedal but the pedal still has the bond: the firmware
  removes the stale bond automatically on an authentication failure; pair
  again.
- The pedal is not visible in a scan: it stops advertising while connected to
  another host; switch to an empty slot or use the host you want to pair.
