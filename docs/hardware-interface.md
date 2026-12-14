# Hardware interface

This is the contract between the mechanics and the firmware. Mechanics, the
footswitch, the enclosure and the battery mount are out of scope of the
software; the signals and connectors below are what the firmware expects.

## Control connector J1 (8 pins, 2.54 mm or JST-XH)

| Signal | MCU pin | Board pad | Notes |
|---|---|---|---|
| PEDAL | P0.06 | D1 | footswitch to GND, internal pull-up |
| HOST_BTN | P0.08 | D0 | momentary button to GND, internal pull-up |
| LED1 | P0.17 | D2 | slot 1, active high, 330 ohm |
| LED2 | P0.20 | D3 | slot 2, active high, 330 ohm |
| LED3 | P0.22 | D4 | slot 3, active high, 330 ohm |
| BATT_SENSE | TBD | — | battery divider, 0..3.3 V |

The status LED (D13, P0.15) is the on-board red LED.

Button behaviour: a short press switches to the next host slot; holding for
three seconds clears the active slot and enters pairing mode (fast LED blink).
The active slot LED is solid when connected, blinks slowly when advertising to
a known host and quickly in pairing mode.

Optional pads: `CHRG` (open-drain from the charger, low while charging) and
`STDBY` (low when charge is complete).

## Footswitch

- Normally open momentary switch, one side to `PEDAL`, the other to `GND`.
- 3.5 mm TRS jack: tip = PEDAL, sleeve = GND, ring unused.
- Optional 100 nF from PEDAL to GND for EMI; the firmware debounces 8 ms by
  default (configurable 2..50 ms).

## LEDs

Three LEDs, one per host slot. Suggested colours: green, blue, amber.
Recommended current 2..5 mA at 3.3 V. The firmware drives them as plain GPIO
and supports brightness via PWM if the assigned pins have PWM capability.

## Battery and power

- Li-Po 124065, 4000 mAh, 3.7 V, with protection circuit.
- The on-board TP4054 charges at 100 mA by default; the 300 mA jumper on the
  back of the board must be bridged. Full charge takes about 14 hours.
- **The power switch must disconnect the load, not the charger**, otherwise the
  battery cannot be charged while the pedal is switched off. On the SuperMini
  the charger output and the regulator input share the `RAW` node, so the
  cleanest option is to cut the `RAW` -> regulator trace and switch that, or to
  use the regulator `EN` pin. Charging with the switch on is acceptable but
  slows the end of the charge cycle.
- Battery voltage is measured through a 1 MOhm / 1 MOhm divider into
  `BATT_SENSE` (2.1 uA leakage, negligible for a 4000 mAh cell).

## USB

- USB-C for charging and configuration.
- The device enumerates as a composite device: HID (keyboard, mouse, consumer)
  and CDC ACM.

## Debug

- SWDIO, SWCLK, GND and 3V3 pads must stay accessible for recovery.
- A double press of the reset button enters the UF2 bootloader (USB mass
  storage).
