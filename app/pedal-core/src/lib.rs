//! Protocol client for the PTT on Steroids pedal.
//!
//! The device exposes a JSON-lines protocol over a USB CDC ACM port. This
//! crate wraps the port discovery, framing and the commands used by the
//! configurator.

use std::fmt;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::fd::AsRawFd;

use serde_json::{json, Value};
use serialport::SerialPort;

#[cfg(unix)]
type Port = serialport::TTYPort;
#[cfg(not(unix))]
type Port = serialport::COMPort;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Serial(serialport::Error),
    Json(serde_json::Error),
    Protocol(String),
    NotFound,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "io: {e}"),
            Error::Serial(e) => write!(f, "serial: {e}"),
            Error::Json(e) => write!(f, "json: {e}"),
            Error::Protocol(s) => write!(f, "protocol: {s}"),
            Error::NotFound => write!(f, "no pedal found (is it plugged in?)"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<serialport::Error> for Error {
    fn from(e: serialport::Error) -> Self {
        Error::Serial(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}

/// Candidate serial ports, most likely first.
pub fn candidate_ports() -> Vec<String> {
    #[cfg(target_os = "linux")]
    {
        let mut ports = Vec::new();
        if let Ok(entries) = std::fs::read_dir("/dev") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("ttyACM") || name.starts_with("ttyUSB") {
                    ports.push(format!("/dev/{name}"));
                }
            }
        }
        ports.sort();
        ports
    }

    #[cfg(target_os = "windows")]
    {
        serialport::available_ports()
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.port_name)
            .collect()
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Vec::new()
    }
}

pub struct Pedal {
    port: Port,
    rx: Vec<u8>,
}

impl Pedal {
    pub fn open(path: &str) -> Result<Self> {
        let mut port: Port = serialport::new(path, 115200)
            .timeout(Duration::from_millis(100))
            .open_native()?;

        // A previous program may have closed the port before reading the
        // last reply; drop anything still queued so command matching stays
        // aligned.
        #[cfg(unix)]
        {
            let fd = port.as_raw_fd();

            unsafe {
                let flags = libc::fcntl(fd, libc::F_GETFL);

                if flags >= 0 {
                    libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
                }
            }
        }

        let _ = port.clear(serialport::ClearBuffer::Input);

        Ok(Self {
            port,
            rx: Vec::new(),
        })
    }

    /// Try all candidate ports and pick the one that answers `hello`.
    pub fn open_auto() -> Result<Self> {
        Ok(Self::open_auto_path()?.0)
    }

    /// Find the pedal among the available ports and return the path used.
    pub fn open_auto_path() -> Result<(Self, String)> {
        let ports = candidate_ports();
        if ports.is_empty() {
            return Err(Error::NotFound);
        }

        let mut last = Error::NotFound;
        for path in ports {
            match Self::open(&path) {
                Ok(mut pedal) => match pedal.info() {
                    Ok(_) => return Ok((pedal, path)),
                    Err(e) => last = e,
                },
                Err(e) => last = e,
            }
        }

        Err(last)
    }

    pub fn request(&mut self, cmd: &Value) -> Result<Value> {
        let mut line = serde_json::to_string(cmd)?;
        line.push('\n');
        self.write_all_timeout(line.as_bytes(), Duration::from_millis(800))?;

        // Skip unsolicited events (connection changes, pedal presses) that
        // may arrive before the reply.
        loop {
            let value = self.read_json(Duration::from_millis(1200))?;
            if value.get("ev").is_none() {
                return Ok(value);
            }
        }
    }

    /// Read one JSON object, skipping diagnostic lines that do not start with `{`.
    fn write_all_timeout(&mut self, mut data: &[u8], timeout: Duration) -> Result<()> {
        let deadline = Instant::now() + timeout;

        while !data.is_empty() {
            match self.port.write(data) {
                Ok(0) => std::thread::sleep(Duration::from_millis(1)),
                Ok(n) => data = &data[n..],
                Err(e)
                    if e.kind() == std::io::ErrorKind::TimedOut
                        || e.kind() == std::io::ErrorKind::WouldBlock =>
                {
                    if Instant::now() >= deadline {
                        return Err(Error::Protocol("write timeout".into()));
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(e) => return Err(e.into()),
            }
        }

        let _ = self.port.flush();

        Ok(())
    }

    fn read_json(&mut self, timeout: Duration) -> Result<Value> {
        let deadline = Instant::now() + timeout;

        loop {
            if let Some(pos) = self.rx.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.rx.drain(..=pos).collect();
                let text = String::from_utf8_lossy(&line);
                let text = text.trim();
                if text.starts_with('{') {
                    return Ok(serde_json::from_str(text)?);
                }
                continue;
            }

            if Instant::now() >= deadline {
                return Err(Error::Protocol("timeout".into()));
            }

            let mut buf = [0u8; 256];
            match self.port.read(&mut buf) {
                Ok(0) => std::thread::sleep(Duration::from_millis(1)),
                Ok(n) => self.rx.extend_from_slice(&buf[..n]),
                Err(e)
                    if e.kind() == std::io::ErrorKind::TimedOut
                        || e.kind() == std::io::ErrorKind::WouldBlock =>
                {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    pub fn info(&mut self) -> Result<Value> {
        self.request(&json!({"cmd": "hello"}))
    }

    pub fn ping(&mut self) -> Result<Value> {
        self.request(&json!({"cmd": "ping"}))
    }

    pub fn get_cfg(&mut self) -> Result<Value> {
        let reply = self.request(&json!({"cmd": "get_cfg"}))?;
        Ok(reply.get("cfg").cloned().unwrap_or(Value::Null))
    }

    /// Send a configuration object. Extra keys from a `get_cfg` reply are dropped.
    pub fn set_cfg(&mut self, mut cfg: Value) -> Result<Value> {
        let map = cfg
            .as_object_mut()
            .ok_or_else(|| Error::Protocol("configuration must be an object".into()))?;

        map.remove("ok");
        map.remove("crc");
        map.remove("cfg");
        map.insert("cmd".into(), json!("set_cfg"));

        self.request(&cfg)
    }

    pub fn reset_cfg(&mut self) -> Result<Value> {
        self.request(&json!({"cmd": "reset_cfg"}))
    }

    pub fn test(&mut self) -> Result<Value> {
        self.request(&json!({"cmd": "test"}))
    }

    pub fn transport(&mut self, value: &str) -> Result<Value> {
        self.request(&json!({"cmd": "transport", "value": value}))
    }

    pub fn hosts(&mut self) -> Result<Value> {
        self.request(&json!({"cmd": "hosts"}))
    }

    pub fn select_slot(&mut self, slot: u8) -> Result<Value> {
        self.request(&json!({"cmd": "select_slot", "slot": slot}))
    }

    pub fn pair_slot(&mut self, slot: u8) -> Result<Value> {
        self.request(&json!({"cmd": "pair_slot", "slot": slot}))
    }

    pub fn unpair_all(&mut self) -> Result<Value> {
        self.request(&json!({"cmd": "unpair_all"}))
    }

    pub fn unpair_slot(&mut self, slot: u8) -> Result<Value> {
        self.request(&json!({"cmd": "unpair_slot", "slot": slot}))
    }

    pub fn reboot(&mut self) -> Result<Value> {
        self.request(&json!({"cmd": "reboot"}))
    }

    pub fn new_id(&mut self) -> Result<Value> {
        self.request(&json!({"cmd": "new_id"}))
    }

    pub fn dfu(&mut self) -> Result<Value> {
        self.request(&json!({"cmd": "dfu"}))
    }

    /// Block until the next event or timeout.
    pub fn next_event(&mut self, timeout: Duration) -> Result<Value> {
        self.read_json(timeout)
    }
}
