# Configurator

`pedal-core` is the protocol client, `pedalctl` is the command line front end.

## Build

```
cargo build --release
```

Static binary without runtime dependencies (Linux):

```
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

## Usage

```
pedalctl ports
pedalctl info
pedalctl get > cfg.json
pedalctl set cfg.json
pedalctl test
pedalctl slot 0..2
pedalctl pair 0..2
pedalctl unpair 0..2
pedalctl new-id
pedalctl transport auto|usb|ble
pedalctl monitor
pedalctl dfu
```

`pedal-gui` is the desktop configurator: the Service → Settings tab has the
port, device name and debounce (устранение дребезга); the press/release
action editor has a clickable classic 104-key keyboard layout (Esc, F1-F12,
navigation cluster, arrows, numpad; extra F13-F24 below) and a clickable
mouse diagram with labelled buttons; the keyboard labels can be switched
between EN and RU (the HID key code itself is physical, the character depends
on the OS layout); modifiers are toggled directly by clicking the modifier
keys on the layout. The layout follows the classic ANSI keyboard, see
[Wikimedia Qwerty.svg](https://commons.wikimedia.org/wiki/File:Qwerty.svg).

![Keyboard action](../docs/images/keyboard.png) Changes are sent to the pedal with the Apply
button (Read in Service → Settings reloads the pedal's configuration and
switches the editor to the stored action type); the Macro button in the top bar opens a separate macro editor
window that loads the macro from the pedal, edits it with Start/Finish and
save (one macro, up to 64 steps, live limit checks) and has a JSON editor for
fine-tuning; host slots with select/pair/unpair buttons,
The application language (EN/RU) and dark/light theme are switched in
Service → Settings. Start it with a port argument (`pedal-gui /dev/ttyACM0`, `pedal-gui COM3`)
to connect immediately; the host list shows a pairing-mode hint when the active
slot is empty. ![Mouse action](../docs/images/mouse-action.png)

The mouse diagram follows a classic corded mouse top view: a tapered body with
an inner palm contour, large main buttons following the body, a ribbed scroll
wheel in a centre housing, and two side buttons (5 forward above 4 back), with
the cord and plug at the top. The buttons have no text labels; the selected
and hovered button is highlighted. References: [mouse top-view diagram (SVG)](https://raw.githubusercontent.com/MattCheramie/GopherTrunk/e2292120c5d073cd0dc1552e41d8a1f9757641b3/docs/reference/mouse.md),
[corded mouse top view](https://toppng.com/free-image/computer-mouse-cord-top-PNG-free-PNG-Images_70453).

The Help, Service and Macro windows are independent native windows (they can
be moved outside the main window). The Service menu (top bar) opens a Service
window with four tabs — device
information (firmware, radio, counters, security state), settings (port,
device name, debounce), host slots (select/pair/unpair/refresh) and the log —
and also holds DFU, a new BLE
identity (clears bonds and the IRK and reboots the pedal), unpairing all slots
and resetting the configuration; each destructive action asks for confirmation. Use a new BLE
identity when a host keeps a stale key and refuses to pair, and also forget the
device on that host. If the pedal reboots and its CDC port name changes,
the GUI rescans the ports, reconnects and re-applies the configuration that
was loaded locally (including unsaved edits), so a reboot does not require
restarting the GUI.

## Serial port permissions (Linux)

The device is a CDC ACM port owned by `root:uucp` on Arch and `root:dialout`
on Debian/Ubuntu. Add your user to that group once and log in again:

```
sudo usermod -aG uucp "$USER"        # Arch
sudo usermod -aG dialout "$USER"     # Debian/Ubuntu
```

On Windows no driver or permission setup is needed: the device appears as a
COM port.
