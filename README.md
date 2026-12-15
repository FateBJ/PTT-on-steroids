# PTT on Steroids

Wireless push-to-talk foot pedal for voice chats — TeamSpeak, Discord, Mumble, in-game voice — built on the Nordic nRF52840.

The pedal presents itself to the host as a real HID keyboard and mouse. The operating system sees an ordinary Bluetooth or USB input device, so it works everywhere: in any chat client, in games, in virtual machines, and on Wayland desktops where global hotkeys are unreliable. No drivers, no admin rights, no background agents on the target machine.

![Configurator](docs/images/gui.png)

Service window (device information, firmware/GUI updates, settings, hosts, log):

![Service](docs/images/service.png)

## Features

- **BLE HID**: keyboard, mouse and consumer control in one connection
- **USB HID**: wired mode with zero latency, also used for configuration
- **3 hosts**, switched by a dedicated physical button with LED indication
- **Flexible actions**: a key, a modifier combo, a media key, a mouse button, mouse movement or a macro with delays — on press and on release
- **Native configurator** for Windows and Linux, plus a single-file Linux AppImage
- **Windows renders through Direct3D 12** (wgpu, with WARP fallback), so it also works in VirtualBox and Remote Desktop; the `.exe` is statically linked and needs no VC++ redistributable
- **4000 mAh Li-Po**: months of standby with the BLE link kept alive
- **Firmware and GUI updates**: Service → Updates downloads the latest firmware from GitHub and flashes it via UF2; the GUI checks GitHub releases and updates itself

## Download

Prebuilt binaries (`pedalctl`, `pedal-gui` for Windows and Linux) and the
firmware `ptt-pedal.uf2` are attached to
[releases](https://github.com/FateBJ/PTT-on-steroids/releases).

Linux users can also download `pedal-gui-x86_64.AppImage` — a single
executable for desktop distributions. Run it after `chmod +x`; if FUSE is not
available, use `./pedal-gui-x86_64.AppImage --appimage-extract-and-run`.

The GUI can check for and install newer releases from **Service → Updates**.
When started from the AppImage, the updater replaces the AppImage file itself.
The latest firmware from GitHub is available there as well.

## Hardware

| Part | Notes |
|---|---|
| Pro Micro nRF52840 ("Nologo" SuperMini) | USB ID `239a:00b3`, Zephyr target `promicro_nrf52840/nrf52840/uf2` |
| Li-Po 124065, 4000 mAh | charged by the on-board TP4054 at 300 mA |
| Footswitch, 3.5 mm jack | normally open, to GND, software debounce |
| 3 LEDs + host button | slot indication and switching |
| Slide switch | disconnects the load, not the charger (see `docs/hardware-interface.md`) |

## Repository layout

```
firmware/   Zephyr application: HID, BLE, configuration protocol, storage
app/        Rust workspace: pedal-core, pedalctl (CLI), pedal-gui (desktop)
docs/       Protocol, config schema, hardware interface, flashing
tools/      Release and flashing helpers
```

## Status

- USB HID (keyboard, mouse, consumer) + CDC composite — done
- JSON configuration protocol with persistent storage — done
- BLE HID (HOGP) with bonding — done
- Three host slots with a physical switch button and LED indication — done
- Command line configurator (`pedalctl`) — done
- GUI configurator (RU/EN, dark/light) — done
- Firmware flasher and GUI self-update from GitHub releases — done
- One macro with up to 64 steps (keys, mouse buttons, moves, wheel, delays),
  edited in the GUI with a clickable keyboard and mouse, an action panel and
  a step list, plus a live limit checker and a Help window with the syntax;
  the pedal stores its configuration in flash and works without the configurator
- Windows and Linux builds in CI — done

## Building

Firmware (Zephyr, no local SDK required):

```
docker run --rm -v "$PWD:/work" -w /work ghcr.io/zephyrproject-rtos/ci \
  west build -b promicro_nrf52840/nrf52840/uf2 firmware -d build
```

Configurator (Linux example, Windows binaries are built by CI):

```
cargo build --release --manifest-path app/Cargo.toml
```

## Known limitations

- Media (consumer) keys are described in the HID report map, but whether the
  host creates a consumer input device depends on the OS and driver.
- Battery sensing (`BATT_SENSE`) and the idle sleep timeout are reserved in the
  configuration but not implemented yet.
- Reports follow the selected slot: with `transport auto` a BLE slot with a
  known host gets every report, and USB HID is only a fallback for an empty
  slot. A USB-connected PC therefore does not receive keys meant for another
  slot.
- Up to three BLE connections at a time; switching a slot keeps every host
  connected.
- A computer that already knows the pedal may reconnect in a loop and keep it
  busy; remove or block the pedal on that computer while pairing another host.
- BLE behaviour is verified on Linux; Windows binaries are built by CI but the
  radio path has not been tested there yet.
- Windows startup errors are written to `%LOCALAPPDATA%\PTT on Steroids\gui.log`
  and shown in a message box.
- GUI self-update replaces the executable (or AppImage) in place, so it needs
  write access to that file/directory. The firmware flasher always uses the
  latest GitHub release, so a new firmware becomes available there after it is
  released.
- The AppImage uses the desktop's X11/Wayland and OpenGL libraries; GPU drivers
  are always supplied by the host system.

## License

MIT. See `LICENSE`.
