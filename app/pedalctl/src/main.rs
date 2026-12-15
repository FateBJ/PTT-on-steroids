//! pedalctl - command line configurator for the PTT on Steroids pedal.

use std::io::Read;
use std::time::Duration;

use pedal_core::{candidate_ports, Error, Pedal, Result};
use serde_json::Value;

const USAGE: &str = "\
pedalctl - configure the PTT on Steroids pedal

Usage:
  pedalctl ports                       list candidate serial ports
  pedalctl info                        device information
  pedalctl ping                        check that the device answers
  pedalctl get                         read the configuration as JSON
  pedalctl set <file|->                write a configuration (JSON)
  pedalctl reset                       restore factory defaults
  pedalctl test                        tap the configured press action
  pedalctl slot <0-2>                  switch to a host slot
  pedalctl pair <0-2>                  pairing mode for a host slot
  pedalctl unpair <0-2>                forget a host slot
  pedalctl transport <auto|usb|ble>    choose the HID transport
  pedalctl monitor                     print device events
  pedalctl new-id                      new BLE identity, clears all bonds (reboots)
  pedalctl dfu                         reboot into the UF2 bootloader

Options:
  --port <path>                        use a specific serial port
";

fn print_json(value: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn fail(msg: &str) -> Error {
    Error::Protocol(msg.to_string())
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "help" || args[0] == "-h" || args[0] == "--help" {
        print!("{USAGE}");
        return Ok(());
    }

    let command = args[0].as_str();
    let mut port: Option<String> = None;
    let mut rest: Vec<&str> = Vec::new();
    let mut i = 1;

    while i < args.len() {
        if args[i] == "--port" {
            if i + 1 >= args.len() {
                return Err(fail("--port needs a value"));
            }
            port = Some(args[i + 1].clone());
            i += 2;
        } else if let Some(value) = args[i].strip_prefix("--port=") {
            port = Some(value.to_string());
            i += 1;
        } else {
            rest.push(&args[i]);
            i += 1;
        }
    }

    if command == "ports" {
        for path in candidate_ports() {
            println!("{path}");
        }
        return Ok(());
    }

    let mut pedal = match &port {
        Some(path) => Pedal::open(path)?,
        None => Pedal::open_auto()?,
    };

    match command {
        "info" => print_json(&pedal.info()?)?,
        "ping" => print_json(&pedal.ping()?)?,
        "get" => print_json(&pedal.get_cfg()?)?,
        "set" => {
            let source = rest.first().ok_or_else(|| fail("set needs a file or '-'"))?;
            let text = if *source == "-" {
                let mut text = String::new();
                std::io::stdin().read_to_string(&mut text)?;
                text
            } else {
                std::fs::read_to_string(source)?
            };
            let cfg: Value = serde_json::from_str(&text)?;
            print_json(&pedal.set_cfg(cfg)?)?
        }
        "reset" => print_json(&pedal.reset_cfg()?)?,
        "test" => print_json(&pedal.test()?)?,
        "slot" => {
            let slot: u8 = rest
                .first()
                .ok_or_else(|| fail("slot needs a number 0..2"))?
                .parse()
                .map_err(|_| fail("slot must be 0, 1 or 2"))?;
            print_json(&pedal.select_slot(slot)?)?
        }
        "pair" => {
            let slot: u8 = rest
                .first()
                .ok_or_else(|| fail("pair needs a number 0..2"))?
                .parse()
                .map_err(|_| fail("slot must be 0, 1 or 2"))?;
            print_json(&pedal.pair_slot(slot)?)?
        }
        "unpair" => {
            let slot: u8 = rest
                .first()
                .ok_or_else(|| fail("unpair needs a number 0..2"))?
                .parse()
                .map_err(|_| fail("slot must be 0, 1 or 2"))?;
            print_json(&pedal.unpair_slot(slot)?)?
        }
        "transport" => {
            let mode = rest.first().ok_or_else(|| fail("transport needs auto, usb or ble"))?;
            print_json(&pedal.transport(mode)?)?
        }
        "new-id" => {
            print_json(&pedal.new_id()?)?;
        }
        "dfu" => {
            print_json(&pedal.dfu()?)?;
        }
        "monitor" => loop {
            match pedal.next_event(Duration::from_secs(2)) {
                Ok(event) => println!("{event}"),
                Err(Error::Protocol(_)) => {}
                Err(e) => return Err(e),
            }
        },
        other => {
            return Err(fail(&format!("unknown command: {other}")));
        }
    }

    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}
