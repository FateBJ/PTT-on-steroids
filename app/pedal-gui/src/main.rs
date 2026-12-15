#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! pedal-gui - desktop configurator for the PTT on Steroids pedal.

use eframe::egui;
use pedal_core::{candidate_ports, Pedal};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

mod updates;
use updates::{FlashPhase, PreparedFirmware, PreparedGuiUpdate, ReleaseInfo};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lang {
    Ru,
    En,
}

fn confirm_text(lang: Lang, action: ServiceAction) -> &'static str {
    match (action, lang) {
        (ServiceAction::Dfu, Lang::Ru) => {
            "Перезагрузить педаль в загрузчик UF2? Устройство перезапустится."
        }
        (ServiceAction::Dfu, Lang::En) => {
            "Reboot the pedal into the UF2 bootloader? The device will restart."
        }
        (ServiceAction::NewIdentity, Lang::Ru) => {
            "Стереть все бонды и IRK и перезагрузить педаль? Все хосты придётся спарить заново."
        }
        (ServiceAction::NewIdentity, Lang::En) => {
            "Clear all bonds and the IRK and reboot the pedal? Every host must be paired again."
        }
        (ServiceAction::UnpairAll, Lang::Ru) => "Отвязать все слоты и удалить их бонды?",
        (ServiceAction::UnpairAll, Lang::En) => "Unpair every slot and delete its bond?",
        (ServiceAction::ResetConfig, Lang::Ru) => {
            "Сбросить настройки к значениям по умолчанию?"
        }
        (ServiceAction::ResetConfig, Lang::En) => "Reset the configuration to defaults?",
    }
}

fn tr(lang: Lang, ru: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Ru => ru,
        Lang::En => en,
    }
}

fn update_progress_bar(ui: &mut egui::Ui, downloaded: u64, total: Option<u64>) {
    if let Some(total) = total.filter(|total| *total > 0) {
        let fraction = (downloaded as f32 / total as f32).clamp(0.0, 1.0);
        ui.add(
            egui::ProgressBar::new(fraction)
                .show_percentage()
                .desired_width(280.0),
        );
    }
}

/// All file descriptors above stdio. Used when replacing the running AppImage:
/// the old AppImage runtime uses a lifecycle pipe and a mount descriptor; if
/// the new process inherits either, the old FUSE mount never unmounts.
#[cfg(target_os = "linux")]
fn inherited_fds() -> Vec<i32> {
    let mut fds = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/proc/self/fd") {
        for entry in entries.flatten() {
            let Ok(fd) = entry.file_name().to_string_lossy().parse::<i32>() else {
                continue;
            };
            if fd >= 3 {
                fds.push(fd);
            }
        }
    }
    fds
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotAction {
    Select,
    Pair,
    Unpair,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActionKind {
    None,
    Key,
    Consumer,
    Mouse,
    Macro,
}

impl ActionKind {
    fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ActionKind::None, Lang::Ru) => "Нет",
            (ActionKind::None, Lang::En) => "None",
            (ActionKind::Key, Lang::Ru) => "Клавиша",
            (ActionKind::Key, Lang::En) => "Key",
            (ActionKind::Consumer, Lang::Ru) => "Медиа-клавиши",
            (ActionKind::Consumer, Lang::En) => "Media keys",
            (ActionKind::Mouse, Lang::Ru) => "Мышь",
            (ActionKind::Mouse, Lang::En) => "Mouse",
            (ActionKind::Macro, Lang::Ru) => "Макрос",
            (ActionKind::Macro, Lang::En) => "Macro",
        }
    }
}

const CONSUMER_KEYS: [(&str, &str, u32); 16] = [
    ("Следующий трек", "Next track", 0x0B5),
    ("Предыдущий трек", "Previous track", 0x0B6),
    ("Стоп", "Stop", 0x0B7),
    ("Плей/пауза", "Play/Pause", 0x0CD),
    ("Без звука", "Mute", 0x0E2),
    ("Громкость +", "Volume +", 0x0E9),
    ("Громкость −", "Volume −", 0x0EA),
    ("Яркость +", "Brightness +", 0x06F),
    ("Яркость −", "Brightness −", 0x070),
    ("Текстовый редактор", "Word processor", 0x181),
    ("Почта", "Email", 0x18A),
    ("Калькулятор", "Calculator", 0x192),
    ("Браузер", "Browser", 0x194),
    ("Поиск", "Search", 0x221),
    ("Домой", "Home", 0x223),
    ("Назад", "Back", 0x224),
];

const ALL_ACTIONS: [ActionKind; 5] = [
    ActionKind::None,
    ActionKind::Key,
    ActionKind::Consumer,
    ActionKind::Mouse,
    ActionKind::Macro,
];


const KEYS: &[(&str, u32)] = &[
    ("A", 4), ("B", 5), ("C", 6), ("D", 7), ("E", 8), ("F", 9), ("G", 10),
    ("H", 11), ("I", 12), ("J", 13), ("K", 14), ("L", 15), ("M", 16),
    ("N", 17), ("O", 18), ("P", 19), ("Q", 20), ("R", 21), ("S", 22),
    ("T", 23), ("U", 24), ("V", 25), ("W", 26), ("X", 27), ("Y", 28),
    ("Z", 29),
    ("1", 30), ("2", 31), ("3", 32), ("4", 33), ("5", 34), ("6", 35),
    ("7", 36), ("8", 37), ("9", 38), ("0", 39),
    ("Enter", 40), ("Esc", 41), ("Backspace", 42), ("Tab", 43), ("Space", 44),
    ("-", 45), ("=", 46), ("[", 47), ("]", 48), ("\\", 49), (";", 51),
    ("'", 52), ("`", 53), (",", 54), (".", 55), ("/", 56), ("CapsLock", 57),
    ("F1", 58), ("F2", 59), ("F3", 60), ("F4", 61), ("F5", 62), ("F6", 63),
    ("F7", 64), ("F8", 65), ("F9", 66), ("F10", 67), ("F11", 68), ("F12", 69),
    ("PrintScreen", 70), ("ScrollLock", 71), ("Pause", 72), ("Insert", 73),
    ("Home", 74), ("PageUp", 75), ("Delete", 76), ("End", 77), ("PageDown", 78),
    ("Right", 79), ("Left", 80), ("Down", 81), ("Up", 82), ("NumLock", 83),
    ("Kp /", 84), ("Kp *", 85), ("Kp -", 86), ("Kp +", 87), ("Kp Enter", 88),
    ("Kp 1", 89), ("Kp 2", 90), ("Kp 3", 91), ("Kp 4", 92), ("Kp 5", 93),
    ("Kp 6", 94), ("Kp 7", 95), ("Kp 8", 96), ("Kp 9", 97), ("Kp 0", 98),
    ("Kp .", 99), ("Menu", 101),
    ("F13", 104), ("F14", 105), ("F15", 106), ("F16", 107), ("F17", 108),
    ("F18", 109), ("F19", 110), ("F20", 111), ("F21", 112), ("F22", 113),
    ("F23", 114), ("F24", 115),
];

fn key_name(usage: u32) -> String {
    KEYS.iter()
        .find(|(_, code)| *code == usage)
        .map(|(name, _)| (*name).to_string())
        .unwrap_or_else(|| format!("HID {usage}"))
}

#[allow(dead_code)]
fn egui_key_usage(key: egui::Key) -> Option<u32> {
    use egui::Key::*;

    Some(match key {
        A => 4, B => 5, C => 6, D => 7, E => 8, F => 9, G => 10, H => 11,
        I => 12, J => 13, K => 14, L => 15, M => 16, N => 17, O => 18,
        P => 19, Q => 20, R => 21, S => 22, T => 23, U => 24, V => 25,
        W => 26, X => 27, Y => 28, Z => 29,
        Num1 => 30, Num2 => 31, Num3 => 32, Num4 => 33, Num5 => 34,
        Num6 => 35, Num7 => 36, Num8 => 37, Num9 => 38, Num0 => 39,
        Enter => 40, Escape => 41, Backspace => 42, Tab => 43, Space => 44,
        Minus => 45, Equals => 46, Plus => 46, OpenBracket => 47,
        OpenCurlyBracket => 47, CloseBracket => 48, CloseCurlyBracket => 48,
        Backslash => 49, Pipe => 49, Semicolon => 51, Colon => 51,
        Quote => 52, Backtick => 53, Comma => 54, Period => 55, Slash => 56,
        Questionmark => 56, Exclamationmark => 30,
        F1 => 58, F2 => 59, F3 => 60, F4 => 61, F5 => 62, F6 => 63,
        F7 => 64, F8 => 65, F9 => 66, F10 => 67, F11 => 68, F12 => 69,
        F13 => 104, F14 => 105, F15 => 106, F16 => 107, F17 => 108,
        F18 => 109, F19 => 110, F20 => 111, F21 => 112, F22 => 113,
        F23 => 114, F24 => 115,
        Insert => 73, Home => 74, PageUp => 75, Delete => 76, End => 77,
        PageDown => 78, ArrowRight => 79, ArrowLeft => 80, ArrowDown => 81,
        ArrowUp => 82,
        _ => return None,
    })
}


const MAX_MACROS: usize = 1;
const MAX_STEPS: usize = 64;

struct MacroCheck {
    json_error: Option<String>,
    macros: usize,
    steps: Vec<usize>,
    problems: Vec<String>,
}

fn check_range(
    problems: &mut Vec<String>,
    prefix: &str,
    step: &Value,
    field: &str,
    lo: i64,
    hi: i64,
) {
    let value = step.get(field).and_then(Value::as_i64);

    match value {
        Some(v) if (lo..=hi).contains(&v) => {}
        Some(v) => problems.push(format!("{prefix} {field}={v}, {lo}..{hi}")),
        None => problems.push(format!("{prefix} {field}, {lo}..{hi}")),
    }
}

fn check_macros(text: &str, lang: Lang) -> MacroCheck {
    let mut out = MacroCheck {
        json_error: None,
        macros: 0,
        steps: Vec::new(),
        problems: Vec::new(),
    };

    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(err) => {
            out.json_error = Some(err.to_string());
            return out;
        }
    };

    let Some(array) = value.as_array() else {
        out.problems.push(
            tr(lang, "macros должен быть массивом", "macros must be an array").to_string(),
        );
        return out;
    };

    out.macros = array.len();
    if array.len() > MAX_MACROS {
        out.problems.push(format!(
            "{}: {} > {}",
            tr(lang, "макросов", "macros"),
            array.len(),
            MAX_MACROS
        ));
    }

    for (mi, macro_value) in array.iter().enumerate() {
        let steps = macro_value.get("steps").and_then(Value::as_array);
        let count = steps.map_or(0, |s| s.len());

        out.steps.push(count);

        if count > MAX_STEPS {
            out.problems.push(format!(
                "{} {}: {} {} > {}",
                tr(lang, "макрос", "macro"),
                mi + 1,
                tr(lang, "шагов", "steps"),
                count,
                MAX_STEPS
            ));
        }

        let Some(steps) = steps else {
            out.problems.push(format!(
                "{} {}: {} steps[]",
                tr(lang, "макрос", "macro"),
                mi + 1,
                tr(lang, "нет", "missing")
            ));
            continue;
        };

        for (si, step) in steps.iter().enumerate() {
            let prefix = format!(
                "{} {}, {} {}:",
                tr(lang, "макрос", "macro"),
                mi + 1,
                tr(lang, "шаг", "step"),
                si + 1
            );
            let op = step.get("op").and_then(Value::as_str).unwrap_or("");

            match op {
                "key" => {
                    if step.get("down").and_then(Value::as_i64).is_none() {
                        out.problems.push(format!("{prefix} down"));
                    }
                    check_range(&mut out.problems, &prefix, step, "usage", 0, 255);
                    if step.get("mods").is_some() {
                        check_range(&mut out.problems, &prefix, step, "mods", 0, 255);
                    }
                }
                "mouse" => {
                    if step.get("down").and_then(Value::as_i64).is_none() {
                        out.problems.push(format!("{prefix} down"));
                    }
                    check_range(&mut out.problems, &prefix, step, "button", 1, 5);
                }
                "move" => {
                    check_range(&mut out.problems, &prefix, step, "dx", -127, 127);
                    check_range(&mut out.problems, &prefix, step, "dy", -127, 127);
                }
                "wheel" => {
                    check_range(&mut out.problems, &prefix, step, "delta", -127, 127);
                }
                "delay" => {
                    check_range(&mut out.problems, &prefix, step, "ms", 0, 60000);
                }
                "" => out.problems.push(format!("{prefix} op")),
                other => out.problems.push(format!("{prefix} {other}")),
            }
        }
    }

    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MacroOp {
    Key,
    Mouse,
    Move,
    Wheel,
    Delay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MacroStep {
    op: MacroOp,
    down: bool,
    usage: u8,
    mods: u8,
    button: u8,
    dx: i8,
    dy: i8,
    delta: i8,
    ms: u16,
}

impl MacroStep {
    fn key(down: bool, usage: u8, mods: u8) -> Self {
        Self { op: MacroOp::Key, down, usage, mods, button: 1, dx: 0, dy: 0, delta: 0, ms: 0 }
    }
    fn mouse(down: bool, button: u8) -> Self {
        Self { op: MacroOp::Mouse, down, usage: 0, mods: 0, button, dx: 0, dy: 0, delta: 0, ms: 0 }
    }
    fn move_by(dx: i8, dy: i8) -> Self {
        Self { op: MacroOp::Move, down: false, usage: 0, mods: 0, button: 1, dx, dy, delta: 0, ms: 0 }
    }
    fn wheel(delta: i8) -> Self {
        Self { op: MacroOp::Wheel, down: false, usage: 0, mods: 0, button: 1, dx: 0, dy: 0, delta, ms: 0 }
    }
    fn delay(ms: u16) -> Self {
        Self { op: MacroOp::Delay, down: false, usage: 0, mods: 0, button: 1, dx: 0, dy: 0, delta: 0, ms }
    }

    fn from_json(value: &Value) -> Option<Self> {
        let op = match value.get("op")?.as_str()? {
            "key" => MacroOp::Key,
            "mouse" => MacroOp::Mouse,
            "move" => MacroOp::Move,
            "wheel" => MacroOp::Wheel,
            "delay" => MacroOp::Delay,
            _ => return None,
        };
        let int = |key: &str| value.get(key).and_then(Value::as_i64);
        let down = value
            .get("down")
            .map(|v| v.as_bool().unwrap_or_else(|| v.as_i64().unwrap_or(0) != 0))
            .unwrap_or(false);

        Some(Self {
            op,
            down,
            usage: int("usage").unwrap_or(0).clamp(0, 255) as u8,
            mods: int("mods").unwrap_or(0).clamp(0, 255) as u8,
            button: int("button").unwrap_or(1).clamp(1, 5) as u8,
            dx: int("dx").unwrap_or(0).clamp(-127, 127) as i8,
            dy: int("dy").unwrap_or(0).clamp(-127, 127) as i8,
            delta: int("delta").unwrap_or(0).clamp(-127, 127) as i8,
            ms: int("ms").unwrap_or(0).clamp(0, 60000) as u16,
        })
    }

    fn to_json(self) -> Value {
        match self.op {
            MacroOp::Key => json!({
                "op": "key",
                "down": if self.down { 1 } else { 0 },
                "usage": self.usage,
                "mods": self.mods,
            }),
            MacroOp::Mouse => json!({
                "op": "mouse",
                "down": if self.down { 1 } else { 0 },
                "button": self.button,
            }),
            MacroOp::Move => json!({"op": "move", "dx": self.dx, "dy": self.dy}),
            MacroOp::Wheel => json!({"op": "wheel", "delta": self.delta}),
            MacroOp::Delay => json!({"op": "delay", "ms": self.ms}),
        }
    }

    fn label(&self, lang: Lang) -> String {
        match self.op {
            MacroOp::Key => {
                let key = key_name(self.usage as u32);
                let mods = mods_label(self.mods);
                let suffix = if self.down {
                    tr(lang, "нажать", "press")
                } else {
                    tr(lang, "отпустить", "release")
                };
                if mods.is_empty() {
                    format!("{} [{suffix}]", key)
                } else {
                    format!("{mods}+{key} [{suffix}]")
                }
            }
            MacroOp::Mouse => {
                let button = match self.button {
                    1 => tr(lang, "ЛКМ", "LMB"),
                    2 => tr(lang, "ПКМ", "RMB"),
                    3 => tr(lang, "СКМ", "MMB"),
                    4 => tr(lang, "Назад", "Back"),
                    _ => tr(lang, "Вперёд", "Forward"),
                };
                format!(
                    "{} {} [{}]",
                    tr(lang, "Мышь", "Mouse"),
                    button,
                    if self.down {
                        tr(lang, "нажать", "press")
                    } else {
                        tr(lang, "отпустить", "release")
                    }
                )
            }
            MacroOp::Move => format!(
                "{} dx={} dy={}",
                tr(lang, "Движение", "Move"),
                self.dx,
                self.dy
            ),
            MacroOp::Wheel => format!("{} {}", tr(lang, "Колесо", "Wheel"), self.delta),
            MacroOp::Delay => format!("{} {} {}", tr(lang, "Пауза", "Delay"), self.ms, tr(lang, "мс", "ms")),
        }
    }
}

fn mods_label(mods: u8) -> String {
    let mut parts = Vec::new();
    if mods & 0x01 != 0 { parts.push("Ctrl"); }
    if mods & 0x02 != 0 { parts.push("Shift"); }
    if mods & 0x04 != 0 { parts.push("Alt"); }
    if mods & 0x08 != 0 { parts.push("Win"); }
    if mods & 0x10 != 0 { parts.push("RCtrl"); }
    if mods & 0x20 != 0 { parts.push("RShift"); }
    if mods & 0x40 != 0 { parts.push("RAlt"); }
    if mods & 0x80 != 0 { parts.push("RWin"); }
    parts.join("+")
}

fn parse_macro_steps(text: &str) -> std::result::Result<Vec<MacroStep>, String> {
    let value: Value = serde_json::from_str(text).map_err(|err| err.to_string())?;
    let Some(array) = value.as_array() else {
        return Err("macros must be an array".into());
    };
    let Some(first) = array.first() else {
        return Ok(Vec::new());
    };
    let Some(steps) = first.get("steps").and_then(Value::as_array) else {
        return Err("steps must be an array".into());
    };
    let mut out = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        out.push(MacroStep::from_json(step).ok_or_else(|| format!("step {}", index + 1))?);
    }
    Ok(out)
}

fn macro_steps_json(steps: &[MacroStep]) -> String {
    let value = json!([{"steps": steps.iter().map(|step| step.to_json()).collect::<Vec<_>>()}]);
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "[]".into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MacroMode {
    Tap,
    Press,
    Release,
}

fn macro_add(steps: &mut Vec<MacroStep>, step: MacroStep) -> bool {
    if steps.len() >= MAX_STEPS {
        return false;
    }
    steps.push(step);
    true
}

fn macro_add_key(steps: &mut Vec<MacroStep>, usage: u8, mods: u8, mode: MacroMode) -> bool {
    match mode {
        MacroMode::Tap => {
            if steps.len() + 2 > MAX_STEPS {
                return false;
            }
            steps.push(MacroStep::key(true, usage, mods));
            steps.push(MacroStep::key(false, usage, 0));
            true
        }
        MacroMode::Press => macro_add(steps, MacroStep::key(true, usage, mods)),
        MacroMode::Release => macro_add(steps, MacroStep::key(false, usage, 0)),
    }
}

fn macro_add_mouse(steps: &mut Vec<MacroStep>, button: u8, mode: MacroMode) -> bool {
    match mode {
        MacroMode::Tap => {
            if steps.len() + 2 > MAX_STEPS {
                return false;
            }
            steps.push(MacroStep::mouse(true, button));
            steps.push(MacroStep::mouse(false, button));
            true
        }
        MacroMode::Press => macro_add(steps, MacroStep::mouse(true, button)),
        MacroMode::Release => macro_add(steps, MacroStep::mouse(false, button)),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ServiceTab {
    Device,
    Updates,
    Settings,
    Hosts,
    Log,
}

enum UpdateEvent {
    GuiCheckDone(Result<ReleaseInfo, String>),
    GuiDownloadProgress {
        downloaded: u64,
        total: Option<u64>,
    },
    GuiDownloadDone(Result<PreparedGuiUpdate, String>),
    FwDownloadProgress {
        downloaded: u64,
        total: Option<u64>,
    },
    FwDownloadDone(Result<PreparedFirmware, String>),
    FwFlashStatus(FlashPhase),
    FwFlashDone(Result<(), String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ServiceAction {
    Dfu,
    NewIdentity,
    UnpairAll,
    ResetConfig,
}

#[derive(Clone, Copy)]
struct ActionForm {
    kind: ActionKind,
    usage: u32,
    mods: u32,
    button: u32,
    macro_id: u32,
}

impl ActionForm {
    fn none() -> Self {
        Self {
            kind: ActionKind::None,
            usage: 0,
            mods: 0,
            button: 1,
            macro_id: 0,
        }
    }

    fn from_json(value: &Value) -> Self {
        let kind = match value.get("type").and_then(Value::as_str).unwrap_or("none") {
            "key" => ActionKind::Key,
            "consumer" => ActionKind::Consumer,
            "mouse" => ActionKind::Mouse,
            "macro" => ActionKind::Macro,
            _ => ActionKind::None,
        };

        Self {
            kind,
            usage: value.get("usage").and_then(Value::as_u64).unwrap_or(0) as u32,
            mods: value.get("mods").and_then(Value::as_u64).unwrap_or(0) as u32,
            button: value.get("button").and_then(Value::as_u64).unwrap_or(1) as u32,
            macro_id: value.get("id").and_then(Value::as_u64).unwrap_or(0) as u32,
        }
    }

    fn to_json(self) -> Value {
        match self.kind {
            ActionKind::None => json!({"type": "none"}),
            ActionKind::Key => json!({
                "type": "key",
                "usage": self.usage,
                "mods": self.mods,
            }),
            ActionKind::Consumer => json!({
                "type": "consumer",
                "usage": self.usage,
            }),
            ActionKind::Mouse => json!({
                "type": "mouse",
                "button": self.button,
            }),
            ActionKind::Macro => json!({
                "type": "macro",
                "id": self.macro_id,
            }),
        }
    }
}

#[derive(Clone)]
struct CfgForm {
    base: Value,
    name: String,
    debounce_ms: u32,
    max_hold_ms: u32,
    press: ActionForm,
    release: ActionForm,
}

impl Default for CfgForm {
    fn default() -> Self {
        Self {
            base: json!({}),
            name: "PTT Pedal".to_string(),
            debounce_ms: 8,
            max_hold_ms: 180_000,
            press: ActionForm {
                kind: ActionKind::Key,
                usage: 104, // F13
                mods: 0,
                button: 1,
                macro_id: 0,
            },
            release: ActionForm::none(),
        }
    }
}

impl CfgForm {
    fn from_json(value: &Value) -> Self {
        Self {
            base: value.clone(),
            name: value
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("PTT Pedal")
                .to_string(),
            debounce_ms: value.get("debounce_ms").and_then(Value::as_u64).unwrap_or(8) as u32,
            max_hold_ms: value
                .get("max_hold_ms")
                .and_then(Value::as_u64)
                .unwrap_or(180_000) as u32,
            press: ActionForm::from_json(value.get("press").unwrap_or(&Value::Null)),
            release: ActionForm::from_json(value.get("release").unwrap_or(&Value::Null)),
        }
    }

    fn to_json(&self) -> Value {
        let mut value = self.base.clone();

        if !value.is_object() {
            value = json!({});
        }

        value["schema"] = json!(1);
        value["name"] = json!(self.name);
        value["debounce_ms"] = json!(self.debounce_ms);
        value["max_hold_ms"] = json!(self.max_hold_ms);
        value["press"] = self.press.to_json();
        value["release"] = self.release.to_json();

        value
    }
}

#[derive(Clone, Copy)]
struct KbKey {
    en: &'static str,
    ru: &'static str,
    usage: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    modbit: u8,
}

struct App {
    lang: Lang,
    dark: bool,
    pedal: Option<Pedal>,
    ports: Vec<String>,
    port: String,
    info: Option<Value>,
    hosts: Option<Value>,
    cfg: CfgForm,
    macros_text: String,
    status: String,
    log: Vec<String>,
    confirm: Option<ServiceAction>,
    service_open: bool,
    service_tab: ServiceTab,
    macro_open: bool,
    reconnect_at: Option<std::time::Instant>,
    have_config: bool,
    saved_form: String,
    help_open: bool,
    macro_mode: MacroMode,
    macro_mods: u32,
    macro_pause_ms: u32,
    macro_edit: bool,
    macro_backup: String,
    macro_assign_press: bool,
    keyboard_ru: bool,
    update_tx: Sender<UpdateEvent>,
    update_rx: Receiver<UpdateEvent>,
    gui_checking: bool,
    gui_latest: Option<ReleaseInfo>,
    gui_check_error: Option<String>,
    gui_downloading: bool,
    gui_download_progress: (u64, Option<u64>),
    gui_prepared: Option<PreparedGuiUpdate>,
    gui_update_error: Option<String>,
    fw_downloading: bool,
    fw_download_progress: (u64, Option<u64>),
    fw_prepared: Option<PreparedFirmware>,
    fw_flashing: bool,
    fw_flash_phase: Option<FlashPhase>,
    fw_flash_done: bool,
    fw_flash_error: Option<String>,
    fw_cancel: Option<Arc<AtomicBool>>,
    fw_cancelling: bool,
    fw_last_tag: Option<String>,
}

impl App {
    fn new(auto_port: Option<String>) -> Self {
        let ports = candidate_ports();
        let port = auto_port.clone().or_else(|| ports.first().cloned()).unwrap_or_default();
        let (update_tx, update_rx) = std::sync::mpsc::channel();

        let mut app = Self {
            lang: Lang::Ru,
            dark: true,
            pedal: None,
            ports,
            port,
            info: None,
            hosts: None,
            cfg: CfgForm::default(),
            macros_text: "[]".to_string(),
            status: String::new(),
            log: Vec::new(),
            confirm: None,
            macro_open: std::env::var("PTT_GUI_MACRO").is_ok(),
            reconnect_at: None,
            have_config: false,
            service_open: std::env::var("PTT_GUI_SERVICE").is_ok()
                || std::env::var("PTT_GUI_SETTINGS").is_ok()
                || std::env::var("PTT_GUI_UPDATES").is_ok(),
            service_tab: if std::env::var("PTT_GUI_UPDATES").is_ok() {
                ServiceTab::Updates
            } else if std::env::var("PTT_GUI_SETTINGS").is_ok() {
                ServiceTab::Settings
            } else {
                ServiceTab::Device
            },
            saved_form: String::new(),
            help_open: std::env::var("PTT_GUI_HELP").is_ok(),
            macro_mode: MacroMode::Tap,
            macro_mods: 0,
            macro_pause_ms: 100,
            macro_edit: false,
            macro_backup: String::new(),
            macro_assign_press: true,
            keyboard_ru: true,
            update_tx,
            update_rx,
            gui_checking: false,
            gui_latest: None,
            gui_check_error: None,
            gui_downloading: false,
            gui_download_progress: (0, None),
            gui_prepared: None,
            gui_update_error: None,
            fw_downloading: false,
            fw_download_progress: (0, None),
            fw_prepared: None,
            fw_flashing: false,
            fw_flash_phase: None,
            fw_flash_done: false,
            fw_flash_error: None,
            fw_cancel: None,
            fw_cancelling: false,
            fw_last_tag: None,
        };

        if auto_port.is_some() {
            app.connect();
        } else {
            // A desktop / AppImage launch has no port argument. Detect the
            // pedal automatically and keep looking for it if it is not
            // plugged in yet.
            match Pedal::open_auto_path() {
                Ok((pedal, path)) => {
                    app.port = path;
                    app.attach(pedal, true);
                }
                Err(_) => {
                    app.reconnect_at = Some(
                        std::time::Instant::now() + Duration::from_millis(500),
                    );
                }
            }
        }

        app
    }

    fn log(&mut self, message: impl Into<String>) {
        self.log.push(message.into());
        if self.log.len() > 200 {
            self.log.remove(0);
        }
    }

    fn fail(&mut self, context: &str, err: pedal_core::Error) {
        self.status = format!("{context}: {err}");

        if matches!(
            &err,
            pedal_core::Error::Io(_) | pedal_core::Error::Serial(_)
        ) {
            self.log(format!("{context}: {err}; reconnecting"));
            self.pedal = None;
            self.info = None;
            self.hosts = None;
            self.reconnect_at = Some(
                std::time::Instant::now() + std::time::Duration::from_millis(500),
            );
            self.status = tr(
                self.lang,
                "Связь с педалью потеряна — переподключаюсь…",
                "Pedal connection lost — reconnecting…",
            )
            .to_string();
        }
    }

    fn new_identity(&mut self) {
        let Some(pedal) = self.pedal.as_mut() else {
            return;
        };

        match pedal.new_id() {
            Ok(_) => {
                self.log("new BLE identity, pedal reboots; reconnect when it is back");
                self.pedal = None;
                self.hosts = None;
                self.reconnect_at = Some(
                    std::time::Instant::now() + std::time::Duration::from_secs(3),
                );
                self.status =
                    tr(self.lang, "Педаль перезагружается…", "Pedal is rebooting…").to_string();
            }
            Err(err) => {
                self.log(format!("new-id: {err}; the pedal may still be rebooting"));
                self.pedal = None;
                self.hosts = None;
            }
        }
    }

    fn connect(&mut self) {
        let result = if self.port.is_empty() {
            match Pedal::open_auto_path() {
                Ok((pedal, path)) => {
                    self.port = path;
                    Ok(pedal)
                }
                Err(err) => Err(err),
            }
        } else {
            Pedal::open(&self.port)
        };

        match result {
            Ok(pedal) => self.attach(pedal, true),
            Err(err) => self.fail("open", err),
        }
    }

    fn attach(&mut self, mut pedal: Pedal, load: bool) {
        match pedal.info() {
            Ok(info) => {
                self.info = Some(info);
                self.pedal = Some(pedal);
                self.reconnect_at = None;
                self.status = "connected".into();
                self.log(if load { "connected" } else { "reconnected" });

                if load {
                    self.load_cfg();
                } else {
                    // Re-apply the local configuration after a reconnect: the
                    // pedal may have rebooted and fallen back to defaults.
                    self.apply_cfg();
                }

                self.refresh_hosts();
            }
            Err(err) => self.fail("info", err),
        }
    }

    fn disconnect(&mut self) {
        self.pedal = None;
        self.reconnect_at = None;
        self.info = None;
        self.status = "disconnected".into();
        self.log("disconnected");
    }

    fn refresh_hosts(&mut self) {
        let Some(pedal) = self.pedal.as_mut() else {
            return;
        };

        match pedal.hosts() {
            Ok(value) => {
                self.hosts = Some(value);
                if let Ok(info) = pedal.info() {
                    self.info = Some(info);
                }
            }
            Err(err) => self.fail("hosts", err),
        }
    }

    fn load_cfg(&mut self) {
        let Some(pedal) = self.pedal.as_mut() else {
            return;
        };
        match pedal.get_cfg() {
            Ok(value) => {
                self.cfg = CfgForm::from_json(&value);
                self.macros_text = serde_json::to_string_pretty(
                    self.cfg.base.get("macros").unwrap_or(&json!([])),
                )
                .unwrap_or_else(|_| "[]".to_string());
                self.macro_edit = false;
                self.macro_backup = self.macros_text.clone();
                self.have_config = true;
                self.saved_form = self.form_snapshot();
                self.log("configuration read");
            }
            Err(err) => self.fail("get_cfg", err),
        }
    }

    fn apply_cfg(&mut self) {
        if self.pedal.is_none() {
            return;
        }

        match serde_json::from_str::<Value>(&self.macros_text) {
            Ok(macros) => {
                if let Some(base) = self.cfg.base.as_object_mut() {
                    base.insert("macros".to_string(), macros);
                }
            }
            Err(err) => {
                self.status = format!("macros json: {err}");
                return;
            }
        }

        let Some(pedal) = self.pedal.as_mut() else {
            return;
        };
        let value = self.cfg.to_json();
        match pedal.set_cfg(value) {
            Ok(reply) => {
                self.status = tr(self.lang, "Сохранено", "Saved").into();
                self.saved_form = self.form_snapshot();
                self.log(format!("saved: {reply}"));
            }
            Err(err) => self.fail("set_cfg", err),
        }
    }

    fn reset_cfg(&mut self) {
        let Some(pedal) = self.pedal.as_mut() else {
            return;
        };
        match pedal.reset_cfg() {
            Ok(reply) => {
                if let Some(cfg) = reply.get("cfg") {
                    self.cfg = CfgForm::from_json(cfg);
                }
                self.status = tr(self.lang, "Сброшено", "Reset").into();
                self.log("defaults restored");
            }
            Err(err) => self.fail("reset_cfg", err),
        }
    }

    fn test_action(&mut self) {
        let Some(pedal) = self.pedal.as_mut() else {
            return;
        };
        match pedal.test() {
            Ok(reply) => self.log(format!("test: {reply}")),
            Err(err) => self.fail("test", err),
        }
    }

    fn macro_visual_ui(&mut self, ui: &mut egui::Ui) {
        let mut steps = match parse_macro_steps(&self.macros_text) {
            Ok(steps) => steps,
            Err(err) => {
                ui.colored_label(
                    egui::Color32::from_rgb(220, 90, 90),
                    format!("JSON: {err}"),
                );
                return;
            }
        };
        let mut changed = false;

        ui.weak(tr(
            self.lang,
            "Лимит: 1 макрос, до 64 шагов. Кликните по клавише или кнопке мыши; паузы, колесо и движение — кнопками ниже.",
            "Limit: 1 macro, up to 64 steps. Click keys or mouse buttons; delays, wheel and movement are the buttons below.",
        ));

        ui.horizontal(|ui| {
            ui.label(tr(self.lang, "Режим", "Mode"));
            ui.selectable_value(
                &mut self.macro_mode,
                MacroMode::Tap,
                tr(self.lang, "Нажать+отпустить", "Tap"),
            );
            ui.selectable_value(
                &mut self.macro_mode,
                MacroMode::Press,
                tr(self.lang, "Нажать", "Press"),
            );
            ui.selectable_value(
                &mut self.macro_mode,
                MacroMode::Release,
                tr(self.lang, "Отпустить", "Release"),
            );
            ui.separator();
            ui.label(tr(self.lang, "Шагов:", "Steps:"));
            ui.label(format!("{}/{}", steps.len(), MAX_STEPS));
        });

        ui.horizontal(|ui| {
            ui.label(tr(self.lang, "Раскладка клавиатуры", "Keyboard layout"));
            ui.selectable_value(&mut self.keyboard_ru, false, "EN");
            ui.selectable_value(&mut self.keyboard_ru, true, "RU");
        });
        if let Some(usage) =
            Self::classic_keyboard(
                self.lang,
                ui,
                self.keyboard_ru,
                &mut self.macro_mods,
                None,
                "macro_kb",
            )
        {
            if macro_add_key(
                &mut steps,
                usage as u8,
                self.macro_mods as u8,
                self.macro_mode,
            ) {
                changed = true;
            }
        }

        ui.separator();
        ui.label(tr(self.lang, "Мышь:", "Mouse:"));
        if let Some(button) = Self::mouse_widget(self.lang, ui, None) {
            if macro_add_mouse(&mut steps, button as u8, self.macro_mode) {
                changed = true;
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr(self.lang, "Колесо +1", "Wheel +1")).clicked()
                && macro_add(&mut steps, MacroStep::wheel(1))
            {
                changed = true;
            }
            if ui.button(tr(self.lang, "Колесо -1", "Wheel -1")).clicked()
                && macro_add(&mut steps, MacroStep::wheel(-1))
            {
                changed = true;
            }
            if ui.button(tr(self.lang, "Влево", "Left")).clicked()
                && macro_add(&mut steps, MacroStep::move_by(-10, 0))
            {
                changed = true;
            }
            if ui.button(tr(self.lang, "Вправо", "Right")).clicked()
                && macro_add(&mut steps, MacroStep::move_by(10, 0))
            {
                changed = true;
            }
            if ui.button(tr(self.lang, "Вверх", "Up")).clicked()
                && macro_add(&mut steps, MacroStep::move_by(0, -10))
            {
                changed = true;
            }
            if ui.button(tr(self.lang, "Вниз", "Down")).clicked()
                && macro_add(&mut steps, MacroStep::move_by(0, 10))
            {
                changed = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label(tr(self.lang, "Пауза, мс", "Delay, ms"));
            ui.add(egui::DragValue::new(&mut self.macro_pause_ms).range(1..=60000));
            if ui.button(tr(self.lang, "Добавить паузу", "Add delay")).clicked()
                && macro_add(&mut steps, MacroStep::delay(self.macro_pause_ms as u16))
            {
                changed = true;
            }
        });

        ui.separator();
        ui.horizontal(|ui| {
            ui.label(tr(self.lang, "Шаги макроса", "Macro steps"));
            if ui.button(tr(self.lang, "Очистить", "Clear")).clicked() {
                steps.clear();
                changed = true;
            }
        });

        let mut remove: Option<usize> = None;
        egui::ScrollArea::vertical()
            .max_height(160.0)
            .id_salt("macro_steps")
            .show(ui, |ui| {
                for (index, step) in steps.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("{}.", index + 1));
                        ui.label(step.label(self.lang));
                        if ui.small_button("x").clicked() {
                            remove = Some(index);
                        }
                    });
                }
            });
        if let Some(index) = remove {
            steps.remove(index);
            changed = true;
        }

        if changed {
            if steps.len() > MAX_STEPS {
                steps.truncate(MAX_STEPS);
            }
            self.macros_text = macro_steps_json(&steps);
        }
    }

    fn start_macro_edit(&mut self) {
        self.macro_backup = self.macros_text.clone();
        self.macro_edit = true;
    }

    fn cancel_macro_edit(&mut self) {
        self.macros_text = self.macro_backup.clone();
        self.macro_edit = false;
    }

    fn finish_macro_edit(&mut self) {
        let check = check_macros(&self.macros_text, self.lang);

        if check.json_error.is_some() || !check.problems.is_empty() {
            self.status = "macros: invalid".into();
            return;
        }

        if self.macro_assign_press && check.macros >= 1 {
            let value = json!({"type": "macro", "id": 0});

            if let Some(base) = self.cfg.base.as_object_mut() {
                base.insert("press".to_string(), value.clone());
            }
            self.cfg.press = ActionForm::from_json(&value);
        }

        self.macro_edit = false;
        self.macro_backup = self.macros_text.clone();
        self.apply_cfg();
    }

    fn form_snapshot(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}",
            self.cfg.name,
            self.cfg.debounce_ms,
            self.cfg.max_hold_ms,
            self.cfg.press.to_json(),
            self.cfg.release.to_json(),
            self.macros_text
        )
    }

    fn run_service(&mut self, action: ServiceAction) {
        match action {
            ServiceAction::Dfu => {
                let Some(pedal) = self.pedal.as_mut() else {
                    self.status =
                        tr(self.lang, "Нет подключения", "Not connected").to_string();
                    return;
                };
                match pedal.dfu() {
                    Ok(_) => self.log("DFU: rebooting into the bootloader"),
                    Err(err) => self.fail("dfu", err),
                }
            }
            ServiceAction::NewIdentity => self.new_identity(),
            ServiceAction::UnpairAll => {
                let result = match self.pedal.as_mut() {
                    Some(pedal) => pedal.unpair_all(),
                    None => Ok(Value::Null),
                };
                match result {
                    Ok(_) => {
                        self.log("all slots unpaired");
                        self.refresh_hosts();
                    }
                    Err(err) => self.fail("unpair", err),
                }
            }
            ServiceAction::ResetConfig => self.reset_cfg(),
        }
    }

    fn poll_update_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.update_rx.try_recv() {
            match event {
                UpdateEvent::GuiCheckDone(result) => {
                    self.gui_checking = false;
                    match result {
                        Ok(release) => {
                            self.gui_latest = Some(release);
                            self.gui_check_error = None;
                        }
                        Err(err) => self.gui_check_error = Some(err),
                    }
                }
                UpdateEvent::GuiDownloadProgress { downloaded, total } => {
                    self.gui_download_progress = (downloaded, total);
                }
                UpdateEvent::GuiDownloadDone(result) => {
                    self.gui_downloading = false;
                    match result {
                        Ok(update) => {
                            self.gui_update_error = None;
                            if cfg!(windows) {
                                self.gui_prepared = Some(update);
                            } else {
                                match updates::install_gui_update(&update) {
                                    Ok(()) => self.gui_prepared = Some(update),
                                    Err(err) => {
                                        let _ = std::fs::remove_file(&update.new_path);
                                        self.gui_update_error = Some(err);
                                    }
                                }
                            }
                        }
                        Err(err) => self.gui_update_error = Some(err),
                    }
                }
                UpdateEvent::FwDownloadProgress { downloaded, total } => {
                    self.fw_download_progress = (downloaded, total);
                }
                UpdateEvent::FwDownloadDone(result) => {
                    self.fw_downloading = false;
                    match result {
                        Ok(prepared) => {
                            self.fw_prepared = Some(prepared);
                            self.start_firmware_flash(ctx);
                        }
                        Err(err) => self.fw_flash_error = Some(err),
                    }
                }
                UpdateEvent::FwFlashStatus(phase) => {
                    if self.fw_flashing {
                        self.fw_flash_phase = Some(phase);
                    }
                }
                UpdateEvent::FwFlashDone(result) => {
                    self.fw_flashing = false;
                    self.fw_cancel = None;
                    match result {
                        Ok(()) => {
                            self.fw_cancelling = false;
                            self.fw_flash_phase = Some(FlashPhase::Rebooting);
                            self.fw_flash_done = true;
                            self.fw_flash_error = None;
                            if let Some(prepared) = self.fw_prepared.take() {
                                self.fw_last_tag = Some(prepared.tag);
                                let _ = std::fs::remove_file(&prepared.path);
                            }
                            self.status = tr(
                                self.lang,
                                "Прошивка записана — педаль перезагружается…",
                                "Firmware written — the pedal is rebooting…",
                            )
                            .to_string();
                            self.log("firmware: UF2 written");
                            self.reconnect_at = Some(
                                std::time::Instant::now() + Duration::from_secs(2),
                            );
                        }
                        Err(err) => {
                            self.fw_flash_phase = None;
                            if self.fw_cancelling || err == "cancelled" {
                                self.log("firmware: flash cancelled");
                                self.status = tr(self.lang, "Прошивка отменена", "Firmware cancelled")
                                    .to_string();
                            } else {
                                self.fw_flash_error = Some(err);
                                self.status = tr(
                                    self.lang,
                                    "Прошивка не удалась",
                                    "Firmware update failed",
                                )
                                .to_string();
                            }
                            self.fw_cancelling = false;
                            self.reconnect_at = Some(
                                std::time::Instant::now() + Duration::from_secs(1),
                            );
                        }
                    }
                }
            }
        }
    }

    fn start_gui_check(&mut self, ctx: &egui::Context) {
        if self.gui_checking || self.gui_downloading {
            return;
        }
        self.gui_checking = true;
        self.gui_check_error = None;
        let tx = self.update_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = updates::fetch_latest_release();
            let _ = tx.send(UpdateEvent::GuiCheckDone(result));
            ctx.request_repaint();
        });
    }

    fn start_gui_download(&mut self, ctx: &egui::Context) {
        if self.gui_downloading || self.gui_prepared.is_some() {
            return;
        }
        let Some(release) = self.gui_latest.clone() else {
            return;
        };
        let Some(asset) = updates::gui_asset(&release).cloned() else {
            self.gui_update_error = Some(
                tr(
                    self.lang,
                    "В релизе нет сборки GUI для этого способа запуска",
                    "The release has no GUI build for this launch method",
                )
                .to_string(),
            );
            return;
        };
        let target = match updates::gui_target_path() {
            Ok(target) => target,
            Err(err) => {
                self.gui_update_error = Some(err);
                return;
            }
        };
        let new_path = match updates::gui_new_path(&target) {
            Ok(path) => path,
            Err(err) => {
                self.gui_update_error = Some(err);
                return;
            }
        };
        let version = release.tag.clone();
        self.gui_downloading = true;
        self.gui_download_progress = (0, None);
        self.gui_update_error = None;
        let expected = asset.size;
        let tx = self.update_tx.clone();
        let ctx = ctx.clone();

        std::thread::spawn(move || {
            let result = (|| -> Result<PreparedGuiUpdate, String> {
                let progress_tx = tx.clone();
                let progress_ctx = ctx.clone();
                let mut last = std::time::Instant::now();
                let expected = if expected > 0 { Some(expected) } else { None };
                let mut progress = |downloaded: u64, total: Option<u64>| {
                    let total = total.or(expected);
                    if downloaded >= total.unwrap_or(u64::MAX)
                        || last.elapsed() >= Duration::from_millis(100)
                    {
                        let _ = progress_tx.send(UpdateEvent::GuiDownloadProgress {
                            downloaded,
                            total,
                        });
                        progress_ctx.request_repaint();
                        last = std::time::Instant::now();
                    }
                };
                let downloaded =
                    updates::download_asset(&asset.url, &new_path, &mut progress)?;
                if asset.size > 0 && downloaded != asset.size {
                    return Err(format!(
                        "GUI download is incomplete: {downloaded}/{} bytes",
                        asset.size
                    ));
                }
                Ok(PreparedGuiUpdate {
                    version,
                    target,
                    new_path: new_path.clone(),
                })
            })();

            if result.is_err() {
                let _ = std::fs::remove_file(&new_path);
            }
            let _ = tx.send(UpdateEvent::GuiDownloadDone(result));
            ctx.request_repaint();
        });
    }

    fn start_firmware_update(&mut self, ctx: &egui::Context) {
        if self.fw_downloading || self.fw_flashing {
            return;
        }
        self.fw_downloading = true;
        self.fw_download_progress = (0, None);
        self.fw_prepared = None;
        self.fw_flash_phase = None;
        self.fw_flash_done = false;
        self.fw_flash_error = None;
        self.fw_cancelling = false;
        self.fw_last_tag = None;
        let tx = self.update_tx.clone();
        let ctx = ctx.clone();

        std::thread::spawn(move || {
            let path = updates::firmware_temp_path();
            let result = (|| -> Result<PreparedFirmware, String> {
                let release = updates::fetch_latest_release()?;
                let asset = release
                    .firmware_asset()
                    .ok_or_else(|| {
                        "the latest GitHub release does not contain ptt-pedal.uf2".to_string()
                    })?
                    .clone();
                let progress_tx = tx.clone();
                let progress_ctx = ctx.clone();
                let mut last = std::time::Instant::now();
                let expected = if asset.size > 0 { Some(asset.size) } else { None };
                let mut progress = |downloaded: u64, total: Option<u64>| {
                    let total = total.or(expected);
                    if downloaded >= total.unwrap_or(u64::MAX)
                        || last.elapsed() >= Duration::from_millis(100)
                    {
                        let _ = progress_tx.send(UpdateEvent::FwDownloadProgress {
                            downloaded,
                            total,
                        });
                        progress_ctx.request_repaint();
                        last = std::time::Instant::now();
                    }
                };
                let downloaded = updates::download_asset(&asset.url, &path, &mut progress)?;
                if asset.size > 0 && downloaded != asset.size {
                    return Err(format!(
                        "firmware download is incomplete: {downloaded}/{} bytes",
                        asset.size
                    ));
                }
                Ok(PreparedFirmware {
                    tag: release.tag,
                    path: path.clone(),
                })
            })();

            if result.is_err() {
                let _ = std::fs::remove_file(&path);
            }
            let _ = tx.send(UpdateEvent::FwDownloadDone(result));
            ctx.request_repaint();
        });
    }

    fn start_firmware_flash(&mut self, ctx: &egui::Context) {
        if self.fw_flashing || self.fw_downloading {
            return;
        }
        let Some(firmware) = self.fw_prepared.clone() else {
            self.fw_flash_error = Some("firmware is not downloaded".to_string());
            return;
        };

        let dfu_result = match self.pedal.as_mut() {
            Some(pedal) => Some(pedal.dfu()),
            None => None,
        };
        match dfu_result {
            Some(Ok(_)) => self.log("firmware: rebooting into the UF2 bootloader"),
            Some(Err(err)) => self.log(format!("firmware: DFU command failed: {err}")),
            None => self.log("firmware: pedal not connected; waiting for the UF2 bootloader"),
        }

        self.pedal = None;
        self.info = None;
        self.hosts = None;
        self.reconnect_at = None;
        self.status = tr(
            self.lang,
            "Перевожу педаль в загрузчик UF2…",
            "Switching the pedal into the UF2 bootloader…",
        )
        .to_string();
        self.fw_flash_phase = Some(FlashPhase::Waiting);
        self.fw_flash_done = false;
        self.fw_flash_error = None;
        self.fw_cancelling = false;
        let cancel = Arc::new(AtomicBool::new(false));
        self.fw_cancel = Some(cancel.clone());
        self.fw_flashing = true;
        let tx = self.update_tx.clone();
        let ctx = ctx.clone();
        let path = firmware.path;

        std::thread::spawn(move || {
            let result = updates::wait_for_uf2_and_flash(
                &path,
                Duration::from_secs(180),
                &cancel,
                |phase| {
                    let _ = tx.send(UpdateEvent::FwFlashStatus(phase));
                    ctx.request_repaint();
                },
            );
            let _ = tx.send(UpdateEvent::FwFlashDone(result));
            ctx.request_repaint();
        });
    }

    fn cancel_firmware_flash(&mut self) {
        if let Some(cancel) = &self.fw_cancel {
            cancel.store(true, Ordering::Relaxed);
            self.fw_cancelling = true;
        }
    }

    fn restart_for_update(&mut self) -> Result<(), String> {
        if self.fw_downloading || self.fw_flashing {
            return Err("firmware update is in progress".to_string());
        }
        let Some(update) = self.gui_prepared.clone() else {
            return Err("no update has been downloaded".to_string());
        };

        #[cfg(windows)]
        {
            if !update.new_path.is_file() {
                return Err(format!("{} is missing", update.new_path.display()));
            }
            updates::spawn_windows_update(&update, &self.port)?;
            std::process::exit(0);
        }

        #[cfg(not(windows))]
        {
            if !update.target.is_file() {
                return Err(format!("{} is missing", update.target.display()));
            }
            let mut args: Vec<std::ffi::OsString> =
                std::env::args_os().skip(1).collect();
            if !self.port.is_empty()
                && !args.iter().any(|arg| arg.to_string_lossy() == self.port)
            {
                args.push(self.port.clone().into());
            }
            let mut command = std::process::Command::new(&update.target);
            command.args(&args);
            #[cfg(target_os = "linux")]
            {
                use std::os::unix::process::CommandExt;
                let fds = inherited_fds();
                if !fds.is_empty() {
                    unsafe {
                        command.pre_exec(move || {
                            for fd in &fds {
                                libc::close(*fd);
                            }
                            Ok(())
                        });
                    }
                }
            }
            command
                .spawn()
                .map_err(|err| format!("restart {}: {err}", update.target.display()))?;
            std::process::exit(0);
        }
    }

    fn service_updates_ui(&mut self, ui: &mut egui::Ui) {
        let busy = self.gui_downloading || self.fw_downloading || self.fw_flashing;
        let error_color = egui::Color32::from_rgb(220, 90, 90);
        let warning_color = egui::Color32::from_rgb(220, 160, 60);

        ui.heading(tr(self.lang, "Прошивка педали", "Pedal firmware"));
        let firmware_version = self
            .info
            .as_ref()
            .and_then(|info| info.get("fw"))
            .and_then(Value::as_str)
            .map(str::to_string);
        ui.label(match firmware_version {
            Some(version) => format!(
                "{}: {version}",
                tr(self.lang, "Прошивка в педали", "Firmware on the pedal")
            ),
            None => format!(
                "{}: {}",
                tr(self.lang, "Прошивка в педали", "Firmware on the pedal"),
                tr(self.lang, "не подключена", "not connected")
            ),
        });
        ui.weak(tr(
            self.lang,
            "Скачивается ptt-pedal.uf2 из последнего релиза GitHub. Педаль сама перейдёт в загрузчик UF2; не отключайте USB. Если загрузчик не появился — дважды нажмите Reset.",
            "Downloads ptt-pedal.uf2 from the latest GitHub release. The pedal switches to the UF2 bootloader by itself; do not unplug USB. If the bootloader does not appear, double-press Reset.",
        ));

        if self.fw_downloading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr(self.lang, "Скачивание прошивки…", "Downloading firmware…"));
            });
            update_progress_bar(
                ui,
                self.fw_download_progress.0,
                self.fw_download_progress.1,
            );
        } else if self.fw_flashing {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(match self.fw_flash_phase {
                    Some(FlashPhase::Waiting) => tr(
                        self.lang,
                        "Ожидаю загрузчик UF2… Если его нет — дважды нажмите Reset",
                        "Waiting for the UF2 bootloader… if it is absent, double-press Reset",
                    ),
                    Some(FlashPhase::Found) => {
                        tr(self.lang, "Загрузчик найден", "Bootloader found")
                    }
                    Some(FlashPhase::Writing) => {
                        tr(self.lang, "Записываю прошивку…", "Writing firmware…")
                    }
                    Some(FlashPhase::Rebooting) | None => {
                        tr(self.lang, "Педаль перезагружается…", "The pedal is rebooting…")
                    }
                });
                if self.fw_cancelling {
                    ui.weak(tr(self.lang, "Отмена…", "Cancelling…"));
                } else if ui
                    .add_enabled(
                        self.fw_cancel.is_some(),
                        egui::Button::new(tr(self.lang, "Отмена", "Cancel")),
                    )
                    .clicked()
                {
                    self.cancel_firmware_flash();
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                if let Some(prepared) = self.fw_prepared.clone() {
                    if ui
                        .add_enabled(
                            !busy && !self.gui_checking,
                            egui::Button::new(tr(
                                self.lang,
                                "Повторить прошивку",
                                "Retry firmware flash",
                            )),
                        )
                        .clicked()
                    {
                        self.start_firmware_flash(ui.ctx());
                    }
                    if ui
                        .add_enabled(
                            !busy && !self.gui_checking,
                            egui::Button::new(tr(self.lang, "Скачать заново", "Download again")),
                        )
                        .clicked()
                    {
                        self.start_firmware_update(ui.ctx());
                    }
                    ui.weak(format!(
                        "{} {}",
                        tr(self.lang, "Загружено:", "Downloaded:"),
                        prepared.tag
                    ));
                } else if ui
                    .add_enabled(
                        !busy && !self.gui_checking,
                        egui::Button::new(tr(
                            self.lang,
                            "Скачать и прошить последнюю прошивку",
                            "Download and flash the latest firmware",
                        )),
                    )
                    .clicked()
                {
                    self.start_firmware_update(ui.ctx());
                }
            });
        }

        if let Some(err) = &self.fw_flash_error {
            ui.colored_label(
                error_color,
                format!("{}: {err}", tr(self.lang, "Ошибка", "Error")),
            );
        }
        if self.fw_flash_done {
            if let Some(tag) = &self.fw_last_tag {
                ui.colored_label(
                    egui::Color32::from_rgb(90, 200, 90),
                    format!(
                        "{} {}",
                        tr(
                            self.lang,
                            "Прошивка записана из релиза",
                            "Firmware written from release"
                        ),
                        tag
                    ),
                );
            }
        }

        ui.add_space(8.0);
        ui.separator();
        ui.heading(tr(self.lang, "Обновление GUI", "GUI update"));
        ui.label(format!(
            "{}: {}",
            tr(self.lang, "Установлена версия", "Installed version"),
            updates::current_gui_version()
        ));

        ui.horizontal(|ui| {
            if self.gui_checking {
                ui.spinner();
                ui.label(tr(self.lang, "Проверяю обновления…", "Checking for updates…"));
            } else if ui
                .add_enabled(
                    !busy && !self.gui_checking,
                    egui::Button::new(tr(self.lang, "Проверить обновления", "Check for updates")),
                )
                .clicked()
            {
                self.start_gui_check(ui.ctx());
            }
        });
        if let Some(err) = &self.gui_check_error {
            ui.colored_label(
                error_color,
                format!("{}: {err}", tr(self.lang, "Ошибка", "Error")),
            );
        }

        if let Some(release) = self.gui_latest.clone() {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{}:",
                    tr(self.lang, "Последний релиз", "Latest release")
                ));
                if release.html_url.is_empty() {
                    ui.monospace(&release.tag);
                } else {
                    ui.hyperlink_to(&release.tag, &release.html_url);
                }
            });
            let current = updates::current_gui_version();
            if updates::is_newer(&release.tag, current) {
                if updates::gui_asset(&release).is_some() {
                    if self.gui_prepared.is_none() {
                        if ui
                            .add_enabled(
                                !busy && !self.gui_checking,
                                egui::Button::new(format!(
                                    "{} {}",
                                    tr(self.lang, "Обновить до", "Update to"),
                                    release.tag
                                )),
                            )
                            .clicked()
                        {
                            self.start_gui_download(ui.ctx());
                        }
                    }
                } else {
                    ui.colored_label(
                        warning_color,
                        tr(
                            self.lang,
                            "В релизе нет сборки GUI для этого способа запуска.",
                            "The release has no GUI build for this launch method.",
                        ),
                    );
                }
            } else if updates::compare_versions(&release.tag, current)
                == std::cmp::Ordering::Equal
            {
                ui.weak(tr(self.lang, "Установлена последняя версия", "Up to date"));
            } else {
                ui.weak(tr(
                    self.lang,
                    "Установленная версия новее последнего релиза",
                    "Installed version is newer than the latest release",
                ));
            }
        }

        if self.gui_downloading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr(self.lang, "Скачивание обновления GUI…", "Downloading the GUI update…"));
            });
            update_progress_bar(ui, self.gui_download_progress.0, self.gui_download_progress.1);
        }
        if let Some(err) = &self.gui_update_error {
            ui.colored_label(
                error_color,
                format!("{}: {err}", tr(self.lang, "Ошибка", "Error")),
            );
        }
        if let Some(update) = self.gui_prepared.clone() {
            let installed = if cfg!(windows) {
                tr(self.lang, "Обновление загружено:", "Update downloaded:")
            } else {
                tr(self.lang, "Обновление установлено:", "Update installed:")
            };
            ui.label(format!("{installed} {}", update.version));
            if ui
                .add_enabled(
                    !self.fw_downloading && !self.fw_flashing,
                    egui::Button::new(tr(
                        self.lang,
                        "Перезапустить для обновления",
                        "Restart to update",
                    )),
                )
                .clicked()
            {
                if let Err(err) = self.restart_for_update() {
                    self.gui_update_error = Some(err);
                }
            }
        }
    }

    fn service_device_ui(&mut self, ui: &mut egui::Ui) {
            if let Some(info) = &self.info {
                ui.separator();
                egui::Grid::new("info_grid")
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        for key in [
                            "fw", "hw", "hid", "hid_err", "ble", "ble_err", "conn", "slot",
                            "pairing", "sec", "adv_err", "tx", "up", "reset",
                        ] {
                            if let Some(value) = info.get(key) {
                                ui.label(key);
                                ui.label(value.to_string());
                                ui.end_row();
                            }
                        }
                    });
            }

    }

    fn help_ui(&mut self, ui: &mut egui::Ui) {
                        ui.weak(tr(
                            self.lang,
                            "Проще всего собирать макрос кликами в визуальном редакторе: клавиатура, кнопки мыши, паузы, движение и колесо; список шагов можно очистить или удалить шаг по одному. JSON ниже — для точной ручной настройки.",
                            "The easiest way is to click keys in the visual editor: keyboard, mouse buttons, delays, movement and wheel; the step list can be cleared or edited step by step. The JSON below is for manual fine-tuning.",
                        ));
                        ui.add_space(6.0);
                        ui.label(tr(
                            self.lang,
                            "Макрос — это JSON-массив из одного объекта:\n[{\"steps\": [ ... ]}]\nДо 64 шагов; шаг — объект с полем \"op\":",
                            "A macro is a JSON array with one object:\n[{\"steps\": [ ... ]}]\nUp to 64 steps; every step is an object with an \"op\" field:",
                        ));
                        ui.add_space(6.0);
                        ui.monospace(tr(
                            self.lang,
                            "key   {\"op\":\"key\",\"down\":1|0,\"usage\":0..255,\"mods\":0..255}\nmouse {\"op\":\"mouse\",\"down\":1|0,\"button\":1..5}\nmove  {\"op\":\"move\",\"dx\":-127..127,\"dy\":-127..127}\nwheel {\"op\":\"wheel\",\"delta\":-127..127}\ndelay {\"op\":\"delay\",\"ms\":0..60000}",
                            "key   {\"op\":\"key\",\"down\":1|0,\"usage\":0..255,\"mods\":0..255}\nmouse {\"op\":\"mouse\",\"down\":1|0,\"button\":1..5}\nmove  {\"op\":\"move\",\"dx\":-127..127,\"dy\":-127..127}\nwheel {\"op\":\"wheel\",\"delta\":-127..127}\ndelay {\"op\":\"delay\",\"ms\":0..60000}",
                        ));
                        ui.add_space(6.0);
                        ui.label(tr(
                            self.lang,
                            "down — 1 нажать, 0 отпустить. usage — HID-код клавиши (4 = A, 104 = F13, 30 = 1). mods — биты: 1 Ctrl, 2 Shift, 4 Alt, 8 Gui; 16/32/64/128 — правые Ctrl/Shift/Alt/Gui.",
                            "down — 1 press, 0 release. usage — HID key code (4 = A, 104 = F13, 30 = 1). mods — bits: 1 Ctrl, 2 Shift, 4 Alt, 8 Gui; 16/32/64/128 are the right Ctrl/Shift/Alt/Gui.",
                        ));
                        ui.label(tr(
                            self.lang,
                            "Шаги выполняются по порядку. Нажатые клавиши и кнопки остаются нажатыми до шага с down:0; в конце макроса всё отпускается. Нажатие педали запускает макрос, и он выполняется до конца; отпускание педали его не останавливает.",
                            "Steps run in order. Keys and buttons stay pressed until a step with down:0; at the end of the macro everything is released. Pressing the pedal starts the macro and it runs to the end; releasing the pedal does not stop it.",
                        ));
                        ui.label(tr(
                            self.lang,
                            "Нажми «Начать редактирование», измени шаги и затем «Закончить и сохранить» — макрос уйдёт в память педали. Галочка «нажатие педали запускает макрос» назначит его на нажатие педали.",
                            "Press Start editing, change the steps and then Finish and save — the macro is written to the pedal. The checkbox 'pedal press runs the macro' assigns it to the pedal press.",
                        ));
                        ui.add_space(6.0);
                        ui.label(tr(self.lang, "Пример / Example:", "Example:"));
                        ui.monospace(tr(
                            self.lang,
                            "[{\"steps\":[\n  {\"op\":\"key\",\"down\":1,\"usage\":4,\"mods\":0},\n  {\"op\":\"delay\",\"ms\":120},\n  {\"op\":\"key\",\"down\":0,\"usage\":4},\n  {\"op\":\"mouse\",\"down\":1,\"button\":1},\n  {\"op\":\"mouse\",\"down\":0,\"button\":1}\n]}]",
                            "[{\"steps\":[\n  {\"op\":\"key\",\"down\":1,\"usage\":4,\"mods\":0},\n  {\"op\":\"delay\",\"ms\":120},\n  {\"op\":\"key\",\"down\":0,\"usage\":4},\n  {\"op\":\"mouse\",\"down\":1,\"button\":1},\n  {\"op\":\"mouse\",\"down\":0,\"button\":1}\n]}]",
                        ));
    }

    fn service_window_ui(&mut self, ui: &mut egui::Ui) {
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut self.service_tab,
                            ServiceTab::Device,
                            tr(self.lang, "Устройство", "Device"),
                        );
                        ui.selectable_value(
                            &mut self.service_tab,
                            ServiceTab::Updates,
                            tr(self.lang, "Обновления", "Updates"),
                        );
                        ui.selectable_value(
                            &mut self.service_tab,
                            ServiceTab::Settings,
                            tr(self.lang, "Настройки", "Settings"),
                        );
                        ui.selectable_value(
                            &mut self.service_tab,
                            ServiceTab::Hosts,
                            tr(self.lang, "Хосты", "Hosts"),
                        );
                        ui.selectable_value(
                            &mut self.service_tab,
                            ServiceTab::Log,
                            tr(self.lang, "Журнал", "Log"),
                        );
                    });
                    ui.separator();

                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            match self.service_tab {
                                ServiceTab::Device => self.service_device_ui(ui),
                                ServiceTab::Updates => self.service_updates_ui(ui),
                                ServiceTab::Settings => self.service_settings_ui(ui),
                                ServiceTab::Hosts => self.service_hosts_ui(ui),
                                ServiceTab::Log => self.service_log_ui(ui),
                            }
                        });
    }

    fn macro_editor_ui(&mut self, ui: &mut egui::Ui) {
                            let macros_check = check_macros(&self.macros_text, self.lang);
                            let macros_valid = macros_check.json_error.is_none()
                                && macros_check.problems.is_empty();

                            ui.add_enabled_ui(self.pedal.is_some(), |ui| {
                                ui.horizontal(|ui| {
                                    if ui.button(tr(self.lang, "Помощь", "Help")).clicked() {
                                        self.help_open = true;
                                    }

                                    if !self.macro_edit {
                                        if ui
                                            .button(tr(
                                                self.lang,
                                                "Начать редактирование",
                                                "Start editing",
                                            ))
                                            .clicked()
                                        {
                                            self.start_macro_edit();
                                        }
                                        ui.weak(tr(
                                            self.lang,
                                            "макрос из памяти педали; изменения не отправляются",
                                            "macro loaded from the pedal; changes are not sent",
                                        ));
                                    } else {
                                        if ui
                                            .add_enabled(
                                                macros_valid,
                                                egui::Button::new(tr(
                                                    self.lang,
                                                    "Закончить и сохранить",
                                                    "Finish and save",
                                                )),
                                            )
                                            .clicked()
                                        {
                                            self.finish_macro_edit();
                                        }
                                        if ui.button(tr(self.lang, "Отмена", "Cancel")).clicked() {
                                            self.cancel_macro_edit();
                                        }
                                        ui.checkbox(
                                            &mut self.macro_assign_press,
                                            tr(
                                                self.lang,
                                                "нажатие педали запускает макрос",
                                                "pedal press runs the macro",
                                            ),
                                        );
                                    }
                                });

                                ui.separator();

                                ui.add_enabled_ui(self.macro_edit, |ui| {
                                    self.macro_visual_ui(ui);

                                    egui::CollapsingHeader::new(tr(
                                        self.lang,
                                        "JSON (дополнительно)",
                                        "JSON (advanced)",
                                    ))
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut self.macros_text)
                                                .code_editor()
                                                .desired_rows(6)
                                                .desired_width(f32::INFINITY),
                                        );
                                        ui.weak(tr(
                                            self.lang,
                                            "Лимиты: 1 макрос, до 64 шагов.\nkey: down, usage 0..255, mods 0..255\nmouse: down, button 1..5 (1 ЛКМ, 2 ПКМ, 3 СКМ, 4 назад, 5 вперёд)\nmove: dx/dy -127..127\nwheel: delta -127..127\ndelay: ms 0..60000",
                                            "Limits: 1 macro, up to 64 steps.\nkey: down, usage 0..255, mods 0..255\nmouse: down, button 1..5 (1 LMB, 2 RMB, 3 MMB, 4 back, 5 forward)\nmove: dx/dy -127..127\nwheel: delta -127..127\ndelay: ms 0..60000",
                                        ));
                                    });
                                });

                                if let Some(err) = &macros_check.json_error {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(220, 90, 90),
                                        format!("JSON: {err}"),
                                    );
                                } else {
                                    for problem in &macros_check.problems {
                                        ui.colored_label(
                                            egui::Color32::from_rgb(220, 90, 90),
                                            problem,
                                        );
                                    }
                                }

                                if !self.macro_edit {
                                    ui.weak(tr(
                                        self.lang,
                                        "Нажмите «Начать редактирование», чтобы менять шаги; «Закончить и сохранить» отправит макрос в педаль.",
                                        "Press Start editing to change steps; Finish and save sends the macro to the pedal.",
                                    ));
                                }
                            });
    }

    fn service_settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(tr(self.lang, "Тема", "Theme"));
            let theme = if self.dark {
                tr(self.lang, "Светлая", "Light")
            } else {
                tr(self.lang, "Тёмная", "Dark")
            };
            if ui.button(theme).clicked() {
                self.dark = !self.dark;
            }
            ui.separator();
            ui.label(tr(self.lang, "Язык", "Language"));
            if ui.button("EN / RU").clicked() {
                self.lang = match self.lang {
                    Lang::Ru => Lang::En,
                    Lang::En => Lang::Ru,
                };
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(tr(self.lang, "Порт", "Port"));
            let ports = self.ports.clone();
            egui::ComboBox::from_id_salt("port")
                .selected_text(if self.port.is_empty() {
                    "-".to_string()
                } else {
                    self.port.clone()
                })
                .show_ui(ui, |ui| {
                    for path in &ports {
                        ui.selectable_value(&mut self.port, path.clone(), path);
                    }
                });

            if ui.button(tr(self.lang, "Обновить", "Refresh")).clicked() {
                self.refresh_ports();
            }

            if self.pedal.is_none() {
                if ui
                    .button(tr(self.lang, "Подключить", "Connect"))
                    .clicked()
                {
                    self.connect();
                }
            } else if ui
                .button(tr(self.lang, "Отключить", "Disconnect"))
                .clicked()
            {
                self.disconnect();
            }
        });

        if !self.status.is_empty() {
            ui.colored_label(egui::Color32::from_rgb(220, 160, 60), &self.status);
        }

        ui.add_space(6.0);
        ui.add_enabled_ui(self.pedal.is_some(), |ui| {
            ui.horizontal(|ui| {
                ui.label(tr(self.lang, "Имя", "Name"));
                ui.add(egui::TextEdit::singleline(&mut self.cfg.name).desired_width(200.0));
            });
            ui.horizontal(|ui| {
                ui.label(tr(
                    self.lang,
                    "Устранение дребезга, мс",
                    "Debounce, ms",
                ));
                ui.add(egui::DragValue::new(&mut self.cfg.debounce_ms).range(2..=50));
            });

            ui.weak(tr(
                self.lang,
                "Изменения отправляются кнопкой «Применить»",
                "Changes are sent with the Apply button",
            ));

            ui.horizontal(|ui| {
                if ui.button(tr(self.lang, "Прочитать", "Read")).clicked() {
                    self.load_cfg();
                }
                ui.weak(tr(
                    self.lang,
                    "перечитать конфигурацию из педали",
                    "reload the configuration from the pedal",
                ));
            });
        });
    }

    fn service_hosts_ui(&mut self, ui: &mut egui::Ui) {
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(tr(self.lang, "Хосты", "Hosts"));
                if ui.button(tr(self.lang, "Обновить", "Refresh")).clicked() {
                    self.refresh_hosts();
                }
                let pairing = self
                    .info
                    .as_ref()
                    .and_then(|info| info.get("pairing"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    == 1;
                if pairing {
                    ui.colored_label(
                        egui::Color32::from_rgb(220, 180, 70),
                        tr(self.lang, "режим спаривания", "pairing mode"),
                    );
                }
            });

            if let Some(hosts) = self.hosts.clone() {
                let active = hosts.get("active").and_then(Value::as_u64).unwrap_or(0) as usize;
                let peers = hosts
                    .get("peers")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let conns = hosts
                    .get("conn")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut action: Option<(u8, SlotAction)> = None;

                for i in 0..3usize {
                    let peer = peers
                        .get(i)
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let connected = conns
                        .get(i)
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        == 1;
                    let slot_name = self
                        .cfg
                        .base
                        .get("slots")
                        .and_then(|slots| slots.get(i))
                        .and_then(|slot| slot.get("name"))
                        .and_then(Value::as_str)
                        .filter(|name| !name.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| {
                            format!("{} {}", tr(self.lang, "Слот", "Slot"), i + 1)
                        });

                    ui.horizontal(|ui| {
                        let marker = if connected { "●" } else { "○" };
                        let color = if connected {
                            egui::Color32::from_rgb(90, 200, 90)
                        } else if i == active {
                            egui::Color32::from_rgb(220, 180, 70)
                        } else {
                            egui::Color32::GRAY
                        };
                        ui.colored_label(color, marker);
                        ui.label(slot_name);
                        if peer.is_empty() {
                            ui.weak(tr(self.lang, "не спарен", "not paired"));
                        } else {
                            ui.monospace(&peer);
                        }
                        if ui.button(tr(self.lang, "Выбрать", "Select")).clicked() {
                            action = Some((i as u8, SlotAction::Select));
                        }
                        if ui.button(tr(self.lang, "Спарить", "Pair")).clicked() {
                            action = Some((i as u8, SlotAction::Pair));
                        }
                        if !peer.is_empty()
                            && ui.button(tr(self.lang, "Отвязать", "Unpair")).clicked()
                        {
                            action = Some((i as u8, SlotAction::Unpair));
                        }
                    });
                }

                if let Some((slot, slot_action)) = action {
                    let result = match self.pedal.as_mut() {
                        Some(pedal) => match slot_action {
                            SlotAction::Select => pedal.select_slot(slot),
                            SlotAction::Pair => pedal.pair_slot(slot),
                            SlotAction::Unpair => pedal.unpair_slot(slot),
                        },
                        None => Ok(Value::Null),
                    };

                    match result {
                        Ok(_) => {
                            self.log(format!(
                                "slot {slot}: {}",
                                match slot_action {
                                    SlotAction::Select => "selected",
                                    SlotAction::Pair => "pairing",
                                    SlotAction::Unpair => "unpaired",
                                }
                            ));
                            self.refresh_hosts();
                        }
                        Err(err) => self.fail("slot", err),
                    }
                }
            }

    }

    fn service_log_ui(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr(self.lang, "Очистить", "Clear")).clicked() {
            self.log.clear();
        }
            ui.separator();
            ui.label(tr(self.lang, "Журнал", "Log"));
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .max_height(140.0)
                .show(ui, |ui| {
                    for line in &self.log {
                        ui.monospace(line);
                    }
                });
    }

    fn refresh_ports(&mut self) {
        self.ports = candidate_ports();
        if self.port.is_empty() {
            self.port = self.ports.first().cloned().unwrap_or_default();
        }
        self.log("ports refreshed");
    }

    fn keyboard_ui(
        lang: Lang,
        ui: &mut egui::Ui,
        action: &mut ActionForm,
        ru: bool,
        id: &str,
    ) {
        if let Some(usage) =
            Self::classic_keyboard(lang, ui, ru, &mut action.mods, Some(action.usage), id)
        {
            action.usage = usage;
        }
    }


/// Draw a classic 104-key keyboard. Returns the HID usage of the clicked
/// regular key; modifier keys toggle bits in `mods` instead.
fn shifted_label(base: &str, ru: bool) -> String {
    let mut chars = base.chars();
    let Some(c) = chars.next() else {
        return base.to_string();
    };
    if chars.next().is_some() {
        return base.to_string();
    }
    if c.is_alphabetic() {
        return c.to_uppercase().collect();
    }
    let shifted = match c {
        '`' => "~",
        '1' => "!",
        '2' => if ru { "\"" } else { "@" },
        '3' => if ru { "№" } else { "#" },
        '4' => if ru { ";" } else { "$" },
        '5' => "%",
        '6' => if ru { ":" } else { "^" },
        '7' => if ru { "?" } else { "&" },
        '8' => "*",
        '9' => "(",
        '0' => ")",
        '-' => "_",
        '=' => "+",
        '[' => "{",
        ']' => "}",
        '\\' => "|",
        ';' => ":",
        '\'' => "\"",
        ',' => "<",
        '.' => if ru { "," } else { ">" },
        '/' => if ru { "," } else { "?" },
        _ => return base.to_string(),
    };
    shifted.to_string()
}

fn classic_keyboard(
    lang: Lang,
    ui: &mut egui::Ui,
    ru: bool,
    mods: &mut u32,
    selected: Option<u32>,
    id_salt: &str,
) -> Option<u32> {
    const DIGITS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
    const FKEYS: [&str; 12] = [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    ];
    const QWERTY: [(&str, &str, u32); 10] = [
        ("q", "й", 20), ("w", "ц", 26), ("e", "у", 8), ("r", "к", 21),
        ("t", "е", 23), ("y", "н", 28), ("u", "г", 24), ("i", "ш", 12),
        ("o", "щ", 18), ("p", "з", 19),
    ];
    const HOME: [(&str, &str, u32); 9] = [
        ("a", "ф", 4), ("s", "ы", 22), ("d", "в", 7), ("f", "а", 9),
        ("g", "п", 10), ("h", "р", 11), ("j", "о", 13), ("k", "л", 14),
        ("l", "д", 15),
    ];
    const EXTRA: [&str; 12] = [
        "F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24",
    ];
    const ZXCV: [(&str, &str, u32); 7] = [
        ("z", "я", 29), ("x", "ч", 27), ("c", "с", 6), ("v", "м", 25),
        ("b", "и", 5), ("n", "т", 17), ("m", "ь", 16),
    ];

    let mut keys: Vec<KbKey> = Vec::with_capacity(110);
    macro_rules! k {
        ($en:expr, $ru:expr, $usage:expr, $x:expr, $y:expr, $w:expr, $h:expr, $modbit:expr) => {
            keys.push(KbKey {
                en: $en,
                ru: $ru,
                usage: $usage,
                x: $x,
                y: $y,
                w: $w,
                h: $h,
                modbit: $modbit,
            });
        };
    }

    // Function row
    k!("Esc", "Esc", 41, 0.0, 0.0, 1.0, 1.0, 0);
    for i in 0..12usize {
        let x = if i < 4 {
            2.0 + i as f32
        } else if i < 8 {
            6.5 + (i - 4) as f32
        } else {
            11.0 + (i - 8) as f32
        };
        k!(FKEYS[i], FKEYS[i], 58 + i as u32, x, 0.0, 1.0, 1.0, 0);
    }
    k!("PrtSc", "PrtSc", 70, 15.25, 0.0, 1.0, 1.0, 0);
    k!("ScrLk", "ScrLk", 71, 16.25, 0.0, 1.0, 1.0, 0);
    k!("Pause", "Pause", 72, 17.25, 0.0, 1.0, 1.0, 0);

    // Number row
    k!("`", "ё", 53, 0.0, 1.25, 1.0, 1.0, 0);
    for i in 0..10usize {
        k!(DIGITS[i], DIGITS[i], 30 + i as u32, 1.0 + i as f32, 1.25, 1.0, 1.0, 0);
    }
    k!("-", "-", 45, 11.0, 1.25, 1.0, 1.0, 0);
    k!("=", "=", 46, 12.0, 1.25, 1.0, 1.0, 0);
    k!("Bksp", "Bksp", 42, 13.0, 1.25, 2.0, 1.0, 0);

    // QWERTY row
    k!("Tab", "Tab", 43, 0.0, 2.25, 1.5, 1.0, 0);
    for (i, (en, ru_label, usage)) in QWERTY.iter().enumerate() {
        k!(en, ru_label, *usage, 1.5 + i as f32, 2.25, 1.0, 1.0, 0);
    }
    k!("[", "х", 47, 11.5, 2.25, 1.0, 1.0, 0);
    k!("]", "ъ", 48, 12.5, 2.25, 1.0, 1.0, 0);
    k!("\\", "\\", 49, 13.5, 2.25, 1.5, 1.0, 0);

    // Home row
    k!("Caps", "Caps", 57, 0.0, 3.25, 1.75, 1.0, 0);
    for (i, (en, ru_label, usage)) in HOME.iter().enumerate() {
        k!(en, ru_label, *usage, 1.75 + i as f32, 3.25, 1.0, 1.0, 0);
    }
    k!(";", "ж", 51, 10.75, 3.25, 1.0, 1.0, 0);
    k!("'", "э", 52, 11.75, 3.25, 1.0, 1.0, 0);
    k!("Enter", "Enter", 40, 12.75, 3.25, 2.25, 1.0, 0);

    // Bottom letter row
    k!("Shift", "Shift", 0, 0.0, 4.25, 2.25, 1.0, 0x02);
    for (i, (en, ru_label, usage)) in ZXCV.iter().enumerate() {
        k!(en, ru_label, *usage, 2.25 + i as f32, 4.25, 1.0, 1.0, 0);
    }
    k!(",", "б", 54, 9.25, 4.25, 1.0, 1.0, 0);
    k!(".", "ю", 55, 10.25, 4.25, 1.0, 1.0, 0);
    k!("/", ".", 56, 11.25, 4.25, 1.0, 1.0, 0);
    k!("Shift", "Shift", 0, 12.25, 4.25, 2.75, 1.0, 0x20);

    // Space row
    k!("Ctrl", "Ctrl", 0, 0.0, 5.25, 1.25, 1.0, 0x01);
    k!("Win", "Win", 0, 1.25, 5.25, 1.25, 1.0, 0x08);
    k!("Alt", "Alt", 0, 2.5, 5.25, 1.25, 1.0, 0x04);
    k!("Space", "Space", 44, 3.75, 5.25, 6.25, 1.0, 0);
    k!("Alt", "Alt", 0, 10.0, 5.25, 1.25, 1.0, 0x40);
    k!("Win", "Win", 0, 11.25, 5.25, 1.25, 1.0, 0x80);
    k!("Menu", "Menu", 101, 12.5, 5.25, 1.25, 1.0, 0);
    k!("Ctrl", "Ctrl", 0, 13.75, 5.25, 1.25, 1.0, 0x10);

    // Navigation cluster
    k!("Ins", "Ins", 73, 15.25, 1.25, 1.0, 1.0, 0);
    k!("Home", "Home", 74, 16.25, 1.25, 1.0, 1.0, 0);
    k!("PgUp", "PgUp", 75, 17.25, 1.25, 1.0, 1.0, 0);
    k!("Del", "Del", 76, 15.25, 2.25, 1.0, 1.0, 0);
    k!("End", "End", 77, 16.25, 2.25, 1.0, 1.0, 0);
    k!("PgDn", "PgDn", 78, 17.25, 2.25, 1.0, 1.0, 0);
    k!("Up", "Up", 82, 16.25, 4.25, 1.0, 1.0, 0);
    k!("Left", "Left", 80, 15.25, 5.25, 1.0, 1.0, 0);
    k!("Down", "Down", 81, 16.25, 5.25, 1.0, 1.0, 0);
    k!("Right", "Right", 79, 17.25, 5.25, 1.0, 1.0, 0);

    // Numeric keypad
    k!("Num", "Num", 83, 18.5, 1.25, 1.0, 1.0, 0);
    k!("/", "/", 84, 19.5, 1.25, 1.0, 1.0, 0);
    k!("*", "*", 85, 20.5, 1.25, 1.0, 1.0, 0);
    k!("-", "-", 86, 21.5, 1.25, 1.0, 1.0, 0);
    k!("7", "7", 95, 18.5, 2.25, 1.0, 1.0, 0);
    k!("8", "8", 96, 19.5, 2.25, 1.0, 1.0, 0);
    k!("9", "9", 97, 20.5, 2.25, 1.0, 1.0, 0);
    k!("+", "+", 87, 21.5, 2.25, 1.0, 2.0, 0);
    k!("4", "4", 92, 18.5, 3.25, 1.0, 1.0, 0);
    k!("5", "5", 93, 19.5, 3.25, 1.0, 1.0, 0);
    k!("6", "6", 94, 20.5, 3.25, 1.0, 1.0, 0);
    k!("1", "1", 89, 18.5, 4.25, 1.0, 1.0, 0);
    k!("2", "2", 90, 19.5, 4.25, 1.0, 1.0, 0);
    k!("3", "3", 91, 20.5, 4.25, 1.0, 1.0, 0);
    k!("Enter", "Enter", 88, 21.5, 4.25, 1.0, 2.0, 0);
    k!("0", "0", 98, 18.5, 5.25, 2.0, 1.0, 0);
    k!(".", ".", 99, 20.5, 5.25, 1.0, 1.0, 0);

    let avail = ui.available_width();
    let unit = if avail.is_finite() {
        (avail / 22.5).clamp(18.0, 40.0)
    } else {
        40.0
    };
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(22.5 * unit, 6.25 * unit),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals().clone();
    let text_color = visuals.text_color();
    let outline = visuals.weak_text_color();
    let key_fill = visuals.widgets.inactive.bg_fill;
    let hover_fill = visuals.widgets.hovered.bg_fill;
    let selected_fill = egui::Color32::from_rgb(70, 110, 170);

    painter.rect_filled(rect, 0.2 * unit, visuals.extreme_bg_color);

    let mut clicked = None;

    for (index, key) in keys.iter().enumerate() {
        let area = egui::Rect::from_min_size(
            rect.min + egui::vec2(key.x * unit, key.y * unit),
            egui::vec2(key.w * unit, key.h * unit),
        )
        .shrink(0.055 * unit);
        let is_mod = key.modbit != 0;
        let selected = if is_mod {
            *mods & key.modbit as u32 != 0
        } else {
            selected.map_or(false, |usage| usage == key.usage)
        };
        let response = ui.interact(
            area,
            ui.id().with((id_salt, "kb", index)),
            egui::Sense::click(),
        );
        let fill = if selected {
            selected_fill
        } else if response.hovered() {
            hover_fill
        } else {
            key_fill
        };
        painter.rect_filled(area, 0.12 * unit, fill);
        painter.rect_stroke(
            area,
            0.12 * unit,
            egui::Stroke::new(1.0_f32, outline),
            egui::StrokeKind::Inside,
        );

        let base = if ru { key.ru } else { key.en };
        let shifted = *mods & (0x02 | 0x20) != 0;
        let label = if shifted {
            Self::shifted_label(base, ru)
        } else {
            base.to_string()
        };
        let chars = label.chars().count();
        let size = (unit * 0.30).clamp(6.5, 11.5)
            * if chars > 4 {
                0.72
            } else if chars > 2 {
                0.85
            } else {
                1.0
            };
        painter.text(
            area.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(size),
            if selected { egui::Color32::WHITE } else { text_color },
        );

        if response.clicked() {
            if is_mod {
                *mods ^= key.modbit as u32;
            } else {
                clicked = Some(key.usage);
            }
        }
    }

    ui.horizontal(|ui| {
        ui.weak(tr(lang, "Доп. F13–F24:", "Extra F13–F24:"));
        for (i, label) in EXTRA.iter().enumerate() {
            let usage = 104 + i as u32;
            let selected = selected == Some(usage);
            let mut button = egui::Button::new(*label).min_size(egui::vec2(38.0, 22.0));
            if selected {
                button = button.fill(selected_fill);
            }
            if ui.add(button).clicked() {
                clicked = Some(usage);
            }
        }
    });

    clicked
}

fn mouse_ui(lang: Lang, ui: &mut egui::Ui, action: &mut ActionForm) {
    if let Some(button) = Self::mouse_widget(lang, ui, Some(action.button)) {
        action.button = button;
    }
}

fn point_in_polygon(p: egui::Pos2, poly: &[egui::Pos2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if (a.y > p.y) != (b.y > p.y)
            && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
        {
            inside = !inside;
        }
    }
    inside
}

fn stroke_polygon(painter: &egui::Painter, poly: &[egui::Pos2], stroke: egui::Stroke) {
    if poly.len() < 2 {
        return;
    }
    let mut points = poly.to_vec();
    points.push(poly[0]);
    painter.add(egui::Shape::line(points, stroke));
}

fn mouse_widget(_lang: Lang, ui: &mut egui::Ui, selected: Option<u32>) -> Option<u32> {
    let mut clicked = None;
    let avail = ui.available_width();
    let offset = ((avail - 300.0) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        ui.add_space(offset);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(300.0, 360.0), egui::Sense::click());
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals().clone();
        let weak = visuals.weak_text_color();
        let outline = weak;
        let bg = visuals.extreme_bg_color;
        let body_fill = visuals.widgets.noninteractive.bg_fill;
        let button_fill = visuals.widgets.hovered.bg_fill;
        let strip_fill = visuals.widgets.inactive.bg_fill;
        let hover_fill = visuals.widgets.active.bg_fill;
        let selected_fill = egui::Color32::from_rgb(70, 110, 170);

        let cx = 170.0;
        let cy = 195.0;
        let rx = 76.0;
        let ry = 140.0;
        let body_top = cy - ry;
        let seam_center = cy - 0.24 * ry;
        let seam_side = cy - 0.04 * ry;
        let tau = std::f32::consts::TAU;

        let egg = |t: f32| -> egui::Pos2 {
            let s = t.sin();
            let c = t.cos();
            let k = if c >= 0.0 { 1.0 } else { 0.75 };
            let sx = s.signum() * s.abs().powf(k);
            let sy = c.signum() * c.abs().powf(k);
            let taper = 0.98 + 0.16 * c;
            rect.min + egui::vec2(cx + rx * sx * taper, cy - ry * sy)
        };
        let body: Vec<egui::Pos2> = (0..=96).map(|i| egg(i as f32 / 96.0 * tau)).collect();

        let side_sc = ((cy - seam_side) / ry).clamp(-1.0, 1.0);
        let side_c = side_sc.signum() * side_sc.abs().powf(1.0 / 1.0);
        let t_seam = side_c.acos();
        let t_seam_left = tau - t_seam;

        let mut left_poly: Vec<egui::Pos2> = (0..=96)
            .map(|i| egg(tau - (tau - t_seam_left) * (i as f32 / 96.0)))
            .collect();
        let outer_left = *left_poly.last().unwrap();
        for i in 1..=16 {
            let u = i as f32 / 16.0;
            let x = outer_left.x + (rect.min.x + cx - outer_left.x) * u;
            let y = rect.min.y + seam_side + (seam_center - seam_side) * u * u;
            left_poly.push(egui::pos2(x, y));
        }
        let mut right_poly: Vec<egui::Pos2> = (0..=96)
            .map(|i| egg(t_seam * (i as f32 / 96.0)))
            .collect();
        let outer_right = *right_poly.last().unwrap();
        for i in 1..=16 {
            let u = i as f32 / 16.0;
            let x = outer_right.x + (rect.min.x + cx - outer_right.x) * u;
            let y = rect.min.y + seam_side + (seam_center - seam_side) * u * u;
            right_poly.push(egui::pos2(x, y));
        }
        let wheel = egui::Rect::from_min_size(
            rect.min + egui::vec2(cx - 12.0, body_top + 42.0),
            egui::vec2(24.0, 74.0),
        );
        let strip = egui::Rect::from_min_size(
            rect.min + egui::vec2(cx - 24.0, body_top + 4.0),
            egui::vec2(48.0, seam_center + 22.0 - (body_top + 4.0)),
        );

        let body_left_at = |y: f32| -> f32 {
            let sc = ((cy - y) / ry).clamp(-1.0, 1.0);
            let k = if sc >= 0.0 { 1.0 } else { 0.75 };
            let c = sc.signum() * sc.abs().powf(1.0 / k);
            let half = rx
                * (1.0 - c * c).max(0.0).sqrt().powf(k)
                * (0.98 + 0.16 * c);
            cx - half
        };
        let side_w = 15.0;
        let make_side = |top: f32, height: f32| -> egui::Rect {
            let right = body_left_at(top + height / 2.0) + 3.0;
            egui::Rect::from_min_max(
                rect.min + egui::vec2(right - side_w, top),
                rect.min + egui::vec2(right, top + height),
            )
        };
        let side5 = make_side(cy - 28.0, 38.0);
        let side4 = make_side(cy + 24.0, 24.0);

        let pointer = response.hover_pos();
        let hovered = pointer.and_then(|p| {
            if side5.contains(p) {
                Some(5)
            } else if side4.contains(p) {
                Some(4)
            } else if wheel.contains(p) {
                Some(3)
            } else if Self::point_in_polygon(p, &right_poly) {
                Some(2)
            } else if Self::point_in_polygon(p, &left_poly) {
                Some(1)
            } else {
                None
            }
        });
        let fill_for = |button: u32, normal: egui::Color32| -> egui::Color32 {
            if selected == Some(button) {
                selected_fill
            } else if hovered == Some(button) {
                hover_fill
            } else {
                normal
            }
        };

        painter.rect_filled(rect, 14.0, bg);

        // Cord and plug
        let cord = egui::Stroke::new(2.0_f32, outline);
        painter.line_segment(
            [
                rect.min + egui::vec2(cx - 2.5, 8.0),
                rect.min + egui::vec2(cx - 2.5, body_top - 26.0),
            ],
            cord,
        );
        painter.line_segment(
            [
                rect.min + egui::vec2(cx + 2.5, 8.0),
                rect.min + egui::vec2(cx + 2.5, body_top - 26.0),
            ],
            cord,
        );
        let relief = egui::Rect::from_min_size(
            rect.min + egui::vec2(cx - 5.0, body_top - 26.0),
            egui::vec2(10.0, 8.0),
        );
        painter.rect_filled(relief, 3.0, strip_fill);
        painter.rect_stroke(
            relief,
            3.0,
            egui::Stroke::new(1.0_f32, outline),
            egui::StrokeKind::Inside,
        );
        let plug = egui::Rect::from_min_size(
            rect.min + egui::vec2(cx - 9.0, body_top - 18.0),
            egui::vec2(18.0, 16.0),
        );
        painter.rect_filled(plug, 5.0, strip_fill);
        painter.rect_stroke(
            plug,
            5.0,
            egui::Stroke::new(1.0_f32, outline),
            egui::StrokeKind::Inside,
        );

        painter.add(egui::Shape::convex_polygon(
            body.clone(),
            body_fill,
            egui::Stroke::new(1.4_f32, outline),
        ));

        // Inner contour of the palm
        let center = rect.min + egui::vec2(cx, cy);
        let mut inner: Vec<egui::Pos2> = body
            .iter()
            .map(|p| center + (*p - center) * 0.86)
            .collect();
        inner.push(inner[0]);
        painter.add(egui::Shape::line(
            inner,
            egui::Stroke::new(
                1.0_f32,
                egui::Color32::from_rgba_unmultiplied(128, 128, 128, 80),
            ),
        ));

        // Main buttons
        for (button, poly) in [(1u32, &left_poly), (2u32, &right_poly)] {
            let fill = fill_for(button, button_fill);
            painter.add(egui::Shape::convex_polygon(
                poly.clone(),
                fill,
                egui::Stroke::NONE,
            ));
            Self::stroke_polygon(&painter, poly, egui::Stroke::new(1.0_f32, outline));
        }

        // Wheel housing strip
        painter.rect_filled(strip, 20.0, strip_fill);
        painter.rect_stroke(
            strip,
            20.0,
            egui::Stroke::new(1.0_f32, outline),
            egui::StrokeKind::Inside,
        );

        // Scroll wheel
        painter.rect_filled(wheel, 10.0, fill_for(3, body_fill));
        painter.rect_stroke(
            wheel,
            10.0,
            egui::Stroke::new(1.0_f32, outline),
            egui::StrokeKind::Inside,
        );
        let rib_color = if selected == Some(3) {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 170)
        } else {
            weak
        };
        for i in 0..5 {
            let y = wheel.top() + wheel.height() * (0.18 + i as f32 * 0.16);
            painter.line_segment(
                [
                    egui::pos2(wheel.left() + 5.0, y),
                    egui::pos2(wheel.right() - 5.0, y),
                ],
                egui::Stroke::new(1.0_f32, rib_color),
            );
        }

        // Side buttons
        for (button, area) in [(5u32, side5), (4u32, side4)] {
            painter.rect_filled(area, 7.0, fill_for(button, strip_fill));
            painter.rect_stroke(
                area,
                7.0,
                egui::Stroke::new(1.0_f32, outline),
                egui::StrokeKind::Inside,
            );
        }

        if response.clicked() {
            clicked = hovered;
        }
    });
    clicked
}

fn action_ui(
    lang: Lang,
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    action: &mut ActionForm,
    keyboard_ru: bool,
) {

    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(id)
            .selected_text(action.kind.label(lang))
            .show_ui(ui, |ui| {
                for kind in ALL_ACTIONS {
                    ui.selectable_value(&mut action.kind, kind, kind.label(lang));
                }
            });
    });

    match action.kind {
        ActionKind::Key => {
            App::keyboard_ui(lang, ui, action, keyboard_ru, id);
        }
        ActionKind::Consumer => {
            ui.horizontal(|ui| {
                ui.label(tr(lang, "Медиа-клавиша", "Media key"));
                let known = CONSUMER_KEYS
                    .iter()
                    .any(|(_, _, usage)| *usage == action.usage);
                let text = CONSUMER_KEYS
                    .iter()
                    .find(|(_, _, usage)| *usage == action.usage)
                    .map(|(ru, en, _)| tr(lang, ru, en).to_string())
                    .unwrap_or_else(|| {
                        format!("{} {}", tr(lang, "код", "code"), action.usage)
                    });
                egui::ComboBox::from_id_salt(format!("{id}_consumer"))
                    .selected_text(text)
                    .show_ui(ui, |ui| {
                        for (ru, en, usage) in CONSUMER_KEYS {
                            ui.selectable_value(
                                &mut action.usage,
                                usage,
                                tr(lang, ru, en),
                            );
                        }
                    });
                if !known {
                    ui.colored_label(
                        egui::Color32::from_rgb(220, 90, 90),
                        tr(lang, "код не поддерживается", "unsupported code"),
                    );
                }
            });
        }
        ActionKind::Mouse => {
            App::mouse_ui(lang, ui, action);
        }
        ActionKind::Macro => {
            action.macro_id = 0;
            ui.weak(tr(
                lang,
                "шаги — в окне «Макрос»",
                "steps are in the Macro window",
            ));
        }
        ActionKind::None => {}
    }

    ui.separator();
}


}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.set_visuals(if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });

        self.poll_update_events(ctx);

        if self.pedal.is_none() {
            if let Some(at) = self.reconnect_at {
                let now = std::time::Instant::now();

                if now >= at {
                    self.reconnect_at = None;
                    match Pedal::open_auto_path() {
                        Ok((pedal, path)) => {
                            let load = !self.have_config;
                            self.port = path;
                            self.attach(pedal, load);
                        }
                        Err(err) => {
                            self.status = format!(
                                "{}: {err}",
                                tr(self.lang, "переподключение", "reconnect")
                            );
                        }
                    }

                    if self.pedal.is_none() {
                        self.reconnect_at = Some(
                            now + std::time::Duration::from_millis(1000),
                        );
                    }
                }

                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("PTT on Steroids");
            });
            ui.horizontal(|ui| {
                if ui
                    .button(tr(self.lang, "Редактор макроса", "Macro editor"))
                    .clicked()
                {
                    self.macro_open = true;
                }
                ui.menu_button(tr(self.lang, "Сервис", "Service"), |ui| {
                    if ui
                        .button(tr(self.lang, "Информация об устройстве", "Device information"))
                        .clicked()
                    {
                        self.service_tab = ServiceTab::Device;
                        self.service_open = true;
                        ui.close_menu();
                    }
                    if ui.button(tr(self.lang, "Обновления", "Updates")).clicked() {
                        self.service_tab = ServiceTab::Updates;
                        self.service_open = true;
                        ui.close_menu();
                    }
                    if ui.button(tr(self.lang, "Настройки", "Settings")).clicked() {
                        self.service_tab = ServiceTab::Settings;
                        self.service_open = true;
                        ui.close_menu();
                    }
                    if ui.button(tr(self.lang, "Хосты", "Hosts")).clicked() {
                        self.service_tab = ServiceTab::Hosts;
                        self.service_open = true;
                        ui.close_menu();
                    }
                    if ui.button(tr(self.lang, "Журнал", "Log")).clicked() {
                        self.service_tab = ServiceTab::Log;
                        self.service_open = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(tr(
                            self.lang,
                            "Перезагрузить в загрузчик (DFU)",
                            "Reboot to bootloader (DFU)",
                        ))
                        .clicked()
                    {
                        self.confirm = Some(ServiceAction::Dfu);
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(self.lang, "Новый BLE ID", "New BLE identity"))
                        .clicked()
                    {
                        self.confirm = Some(ServiceAction::NewIdentity);
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(
                            self.lang,
                            "Отвязать все слоты",
                            "Unpair all slots",
                        ))
                        .clicked()
                    {
                        self.confirm = Some(ServiceAction::UnpairAll);
                        ui.close_menu();
                    }
                    if ui
                        .button(tr(
                            self.lang,
                            "Сбросить настройки",
                            "Reset configuration",
                        ))
                        .clicked()
                    {
                        self.confirm = Some(ServiceAction::ResetConfig);
                        ui.close_menu();
                    }
                });
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if !self.status.is_empty() {
                ui.colored_label(egui::Color32::from_rgb(220, 160, 60), &self.status);
            }

            let scroll_height = ui.available_height();
            egui::ScrollArea::vertical()
                .max_height(scroll_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
            ui.add_enabled_ui(self.pedal.is_some(), |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr(self.lang, "Раскладка клавиатуры", "Keyboard layout"));
                    ui.selectable_value(&mut self.keyboard_ru, false, "EN");
                    ui.selectable_value(&mut self.keyboard_ru, true, "RU");
                    ui.weak(tr(
                        self.lang,
                        "(меняет подписи; код клавиши физический)",
                        "(changes labels; the key code is physical)",
                    ));
                });

                ui.horizontal(|ui| {
                    ui.label(tr(self.lang, "Макс. удержание, мин", "Max hold, min"));
                    let mut minutes = self.cfg.max_hold_ms as f64 / 60_000.0;
                    if ui
                        .add(
                            egui::DragValue::new(&mut minutes)
                                .range(0.0..=60.0)
                                .speed(1.0)
                                .max_decimals(2),
                        )
                        .changed()
                    {
                        self.cfg.max_hold_ms = (minutes * 60_000.0).round() as u32;
                    }
                    ui.weak(tr(self.lang, "0 — без ограничения", "0 — unlimited"));
                });

                ui.add_space(6.0);
                App::action_ui(
                    self.lang,
                    ui,
                    "press",
                    tr(self.lang, "Действие при нажатии", "Action on press"),
                    &mut self.cfg.press,
                    self.keyboard_ru,
                );
                App::action_ui(
                    self.lang,
                    ui,
                    "release",
                    tr(self.lang, "Действие при отпускании", "Action on release"),
                    &mut self.cfg.release,
                    self.keyboard_ru,
                );
                            let action_check = check_macros(&self.macros_text, self.lang);
                            let can_apply = action_check.json_error.is_none()
                                && action_check.problems.is_empty();
                if self.form_snapshot() != self.saved_form {
                    ui.colored_label(
                        egui::Color32::from_rgb(220, 160, 60),
                        tr(self.lang, "есть несохранённые изменения", "unsaved changes"),
                    );
                }

                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(can_apply, egui::Button::new(tr(self.lang, "Применить", "Apply")))
                        .clicked()
                    {
                        self.apply_cfg();
                    }
                });

                        });
                });
        });


        if self.macro_open {
            let mut close_viewport = false;
            let title = tr(self.lang, "Редактор макроса", "Macro editor").to_string();
            let builder = egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([760.0, 700.0])
                .with_min_inner_size([520.0, 400.0])
                .with_resizable(true);

            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("ptt_macro"),
                builder,
                |ctx, _class| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            self.macro_editor_ui(ui);
                        });
                    });
                    if ctx.input(|i| i.viewport().close_requested()) {
                        close_viewport = true;
                    }
                },
            );

            if close_viewport {
                self.macro_open = false;
            }
        }

        if self.help_open {
            let mut close_viewport = false;
            let title = tr(self.lang, "Помощь: макросы", "Help: macros").to_string();
            let builder = egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([640.0, 480.0])
                .with_min_inner_size([420.0, 320.0])
                .with_resizable(true);

            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("ptt_help"),
                builder,
                |ctx, _class| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            self.help_ui(ui);
                        });
                    });
                    if ctx.input(|i| i.viewport().close_requested()) {
                        close_viewport = true;
                    }
                },
            );

            if close_viewport {
                self.help_open = false;
            }
        }

        if self.service_open {
            let mut close_viewport = false;
            let title = tr(self.lang, "Сервис", "Service").to_string();
            let mut builder = egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([660.0, 600.0])
                .with_min_inner_size([420.0, 360.0])
                .with_resizable(true);
            if std::env::var("PTT_GUI_TOPMOST").is_ok() {
                builder = builder.with_always_on_top();
            }

            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("ptt_service"),
                builder,
                |ctx, _class| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        self.service_window_ui(ui);
                    });
                    if ctx.input(|i| i.viewport().close_requested()) {
                        close_viewport = true;
                    }
                },
            );

            if close_viewport {
                self.service_open = false;
            }
        }

        if let Some(action) = self.confirm {
            let mut close_viewport = false;
            let title = tr(self.lang, "Подтверждение", "Confirm").to_string();
            let builder = egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([380.0, 160.0])
                .with_min_inner_size([300.0, 120.0])
                .with_resizable(false);

            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("ptt_confirm"),
                builder,
                |ctx, _class| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.label(confirm_text(self.lang, action));
                        ui.horizontal(|ui| {
                            if ui.button(tr(self.lang, "Да", "Yes")).clicked() {
                                self.confirm = None;
                                self.run_service(action);
                            }
                            if ui.button(tr(self.lang, "Отмена", "Cancel")).clicked() {
                                self.confirm = None;
                            }
                        });
                    });
                    if ctx.input(|i| i.viewport().close_requested()) {
                        close_viewport = true;
                    }
                },
            );

            if close_viewport {
                self.confirm = None;
            }
        }

        if self.gui_checking
            || self.gui_downloading
            || self.fw_downloading
            || self.fw_flashing
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "noto".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/NotoSans-Regular.ttf"
        ))),
    );

    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        family.insert(0, "noto".to_owned());
    }
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        family.push("noto".to_owned());
    }

    ctx.set_fonts(fonts);
}

#[cfg(windows)]
fn windows_log_path() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("PTT on Steroids").join("gui.log")
}

#[cfg(windows)]
fn report_windows_error(message: &str) {
    use std::io::Write as _;

    let path = windows_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "{message}\n");
    }

    let text = format!("{message}\n\nЛог: {}", path.display());
    let title: Vec<u16> = "PTT on Steroids"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let text: Vec<u16> = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            windows_sys::Win32::UI::WindowsAndMessaging::MB_OK
                | windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
        );
    }
}

#[cfg(windows)]
fn install_windows_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default_hook(info);
        report_windows_error(&format!("panic: {info}"));
    }));
}

fn main() -> eframe::Result<()> {
    #[cfg(windows)]
    install_windows_panic_hook();

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([760.0, 760.0])
        .with_min_inner_size([600.0, 520.0]);

    if std::env::var("PTT_GUI_TOPMOST").is_ok() {
        viewport = viewport.with_always_on_top();
    }

    #[cfg(windows)]
    let renderer = if std::env::var("PTT_GUI_RENDERER").as_deref() == Ok("glow") {
        eframe::Renderer::Glow
    } else {
        eframe::Renderer::Wgpu
    };
    #[cfg(not(windows))]
    let renderer = eframe::Renderer::Glow;

    let options = eframe::NativeOptions {
        viewport,
        renderer,
        ..Default::default()
    };

    let result = eframe::run_native(
        "PTT Pedal",
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            let port = std::env::args().skip(1).find(|a| !a.starts_with('-'));
            Ok(Box::new(App::new(port)))
        }),
    );

    #[cfg(windows)]
    if let Err(err) = &result {
        report_windows_error(&format!(
            "PTT on Steroids не удалось запустить / failed to start:\n{err}"
        ));
    }

    result
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_preserves_macros_and_slots() {
        let value = json!({
            "schema": 1,
            "name": "X",
            "macros": [{"steps": [{"op": "delay", "ms": 10}]}],
            "slots": [{"name": "PC A", "color": 1}]
        });

        let form = CfgForm::from_json(&value);
        let out = form.to_json();

        assert_eq!(out["name"], "X");
        assert_eq!(out["macros"][0]["steps"][0]["op"], "delay");
        assert_eq!(out["slots"][0]["name"], "PC A");
    }

    #[test]
    fn action_roundtrip() {
        let action = ActionForm {
            kind: ActionKind::Key,
            usage: 104,
            mods: 2,
            button: 1,
            macro_id: 0,
        };

        let back = ActionForm::from_json(&action.to_json());

        assert_eq!(back.kind, ActionKind::Key);
        assert_eq!(back.usage, 104);
        assert_eq!(back.mods, 2);
    }

    #[test]
    fn macro_steps_roundtrip() {
        let steps = vec![
            MacroStep::key(true, 4, 0x01),
            MacroStep::delay(120),
            MacroStep::key(false, 4, 0),
            MacroStep::mouse(true, 1),
            MacroStep::mouse(false, 1),
            MacroStep::wheel(1),
            MacroStep::move_by(-10, 5),
        ];

        let back = parse_macro_steps(&macro_steps_json(&steps)).unwrap();
        assert_eq!(steps, back);
    }

    #[test]
    fn macro_limits_are_checked() {
        let mut steps = Vec::new();
        for _ in 0..65 {
            steps.push(json!({"op": "delay", "ms": 10}));
        }
        let over = json!([{"steps": steps}]).to_string();
        let check = check_macros(&over, Lang::En);
        assert!(check.problems.iter().any(|p| p.contains("65") && p.contains("64")));

        let bad = json!([{"steps": [{"op": "delay", "ms": 70000}]}]).to_string();
        let check = check_macros(&bad, Lang::En);
        assert!(check.problems.iter().any(|p| p.contains("ms=70000")));

        let five = json!([[], [], [], [], []]).to_string();
        let check = check_macros(&five, Lang::En);
        assert!(check.problems.iter().any(|p| p.contains("5")));

        let good = json!([{"steps": [{"op": "key", "down": 1, "usage": 4, "mods": 0}]}]).to_string();
        let check = check_macros(&good, Lang::En);
        assert!(check.json_error.is_none() && check.problems.is_empty());
    }

    #[test]
    fn macro_action_roundtrip() {
        let action = ActionForm {
            kind: ActionKind::Macro,
            usage: 0,
            mods: 0,
            button: 1,
            macro_id: 2,
        };

        let back = ActionForm::from_json(&action.to_json());

        assert_eq!(back.kind, ActionKind::Macro);
        assert_eq!(back.macro_id, 2);
    }

    #[test]
    fn key_picker_tables() {
        assert_eq!(key_name(104), "F13");
        assert_eq!(key_name(4), "A");
        assert_eq!(egui_key_usage(egui::Key::F13), Some(104));
        assert_eq!(egui_key_usage(egui::Key::A), Some(4));
    }

    #[test]
    fn default_form_is_valid_json() {
        let value = CfgForm::default().to_json();

        assert_eq!(value["schema"], 1);
        assert!(value["press"].is_object());
    }
}
