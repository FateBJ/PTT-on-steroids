# Hardware interface

This is the contract between the mechanics and the firmware. Mechanics, the
footswitch, the enclosure and the battery mount are out of scope of the
software; the signals and connectors below are what the firmware expects.

## Control connector J1 (8 pins, 2.54 mm or JST-XH)

| Pin | Signal | Notes |
|---|---|---|
| 1 | GND | |
| 2 | 3V3 | up to 20 mA for LEDs |
| 3 | PEDAL | footswitch, shorted to GND when pressed, internal pull-up |
| 4 | HOST_BTN | momentary button to GND, internal pull-up |
| 5 | LED1 | slot 1, active high, series resistor on the LED board |
| 6 | LED2 | slot 2, active high |
| 7 | LED3 | slot 3, active high |
| 8 | BATT_SENSE | battery divider output, 0..3.3 V |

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
