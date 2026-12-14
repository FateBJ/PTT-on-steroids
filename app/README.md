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
pedalctl monitor
pedalctl dfu
```

## Serial port permissions (Linux)

The device is a CDC ACM port owned by `root:uucp` on Arch and `root:dialout`
on Debian/Ubuntu. Add your user to that group once and log in again:

```
sudo usermod -aG uucp "$USER"        # Arch
sudo usermod -aG dialout "$USER"     # Debian/Ubuntu
```

On Windows no driver or permission setup is needed: the device appears as a
COM port.
