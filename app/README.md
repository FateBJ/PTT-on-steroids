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

`pedal-gui` is the desktop configurator: device selection, press/release
action editor, host slots with select/pair/unpair buttons, macros JSON editor,
RU/EN and dark/light themes. Start it with a port argument (`pedal-gui /dev/ttyACM0`, `pedal-gui COM3`)
to connect immediately; the host list shows a pairing-mode hint when the active
slot is empty. Its Service section has a "New BLE identity"
button that clears all bonds and the IRK and reboots the pedal — use it when a
host keeps a stale key and refuses to pair, and also forget the device on that
host.

## Serial port permissions (Linux)

The device is a CDC ACM port owned by `root:uucp` on Arch and `root:dialout`
on Debian/Ubuntu. Add your user to that group once and log in again:

```
sudo usermod -aG uucp "$USER"        # Arch
sudo usermod -aG dialout "$USER"     # Debian/Ubuntu
```

On Windows no driver or permission setup is needed: the device appears as a
COM port.
