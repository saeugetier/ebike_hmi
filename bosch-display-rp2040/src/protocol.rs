//! Bosch Classic Gen1 Pedelec – CAN bus protocol definitions and state.
//!
//! Ported from the Python reference implementation.
//! Bus: 125 kbaud, 11-bit standard CAN IDs.

#![allow(dead_code)] // protocol constants kept for completeness

// ─── CAN message IDs ────────────────────────────────────────────────────────

/// Drive Unit (motor) → all  – sent ×2 at start-up
pub const CAN_ID_DU_INIT: u32 = 0x20;
/// DU: Speed (bytes 1-2 /10 = km/h), odometer (bytes 3-6 /1000 = km) @ 100 ms
pub const CAN_ID_DU_SPEED: u32 = 0x21;
/// DU: Remaining range byte 0 [km] @ 500 ms
pub const CAN_ID_DU_RANGE: u32 = 0x22;
/// DU: Battery keepalive heartbeat @ 500 ms (DU's responsibility)
pub const CAN_ID_DU_KEEPALIVE: u32 = 0x23;
/// DU: Operating time (bytes 0-3) + motor power indicator (byte 7) @ 500 ms
pub const CAN_ID_DU_STATS: u32 = 0x24;
/// DU → BP: Auth challenge (4 bytes)
pub const CAN_ID_DU_CHALLENGE: u32 = 0x29;

/// Battery Pack → all: capacity, bars, SOC, temp, voltage @ 500 ms
pub const CAN_ID_BP_STATUS: u32 = 0x30;
/// BP → all: byte 0 = 1 (running) or 2 (shutdown request) @ 500 ms
pub const CAN_ID_BP_CONTROL: u32 = 0x31;
/// BP → DU: Auth response (4 bytes)
pub const CAN_ID_BP_RESPONSE: u32 = 0x35;

/// HMI → all: assist level + light flag @ 100 ms (old Classic) / 500 ms (Intuvia)
pub const CAN_ID_HMI_CONTROL: u32 = 0x40;
/// HMI → all: Intuvia key press event (not emitted by old 2011/2012 HMI)
pub const CAN_ID_HMI_KEYPRESS: u32 = 0x131;

// ─── Assist level encoding ──────────────────────────────────────────────────

/// Bit 6 of byte 0 in CAN_ID_HMI_CONTROL: OR with assist code to turn light on.
pub const LIGHT_FLAG: u8 = 0x40;

/// Maximum raw value of the DU motor-power indicator (byte 7 of 0x24).
pub const DU_POWER_MAX: u8 = 24; // 0x18

/// Interval for first-generation Classic HMI (2011/2012): 100 ms.
pub const HMI_INTERVAL_MS: u64 = 100;

/// Constant suffix bytes 1-2 of every 0x40 HMI control frame.
pub const HMI_SUFFIX: [u8; 2] = [0xE0, 0x00];

/// Maximum battery bar count.
pub const BARS_MAX: u8 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AssistLevel {
    Off,
    Eco,
    Tour,
    Sport,
    Turbo,
    Unknown(u8),
}

impl AssistLevel {
    /// Decode from the low 6 bits of byte 0 of a 0x40 frame.
    pub const fn from_code(code: u8) -> Self {
        match code {
            0x08 => Self::Off,
            0x09 => Self::Eco,
            0x22 => Self::Tour,
            0x13 => Self::Sport,
            0x1B => Self::Turbo,
            other => Self::Unknown(other),
        }
    }

    /// Encode to the low 6 bits of byte 0.
    pub const fn to_code(self) -> u8 {
        match self {
            Self::Off         => 0x08,
            Self::Eco         => 0x09,
            Self::Tour        => 0x22,
            Self::Sport       => 0x13,
            Self::Turbo       => 0x1B,
            Self::Unknown(c)  => c,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off        => "OFF  ",
            Self::Eco        => "ECO  ",
            Self::Tour       => "TOUR ",
            Self::Sport      => "SPORT",
            Self::Turbo      => "TURBO",
            Self::Unknown(_) => "?????",
        }
    }

    /// Cycle to the next assist level in the standard ordering.
    pub const fn next(self) -> Self {
        match self {
            Self::Off   => Self::Eco,
            Self::Eco   => Self::Tour,
            Self::Tour  => Self::Sport,
            Self::Sport => Self::Turbo,
            Self::Turbo => Self::Turbo,
            Self::Unknown(_) => Self::Off,
        }
    }

    /// Cycle to the previous assist level.
    pub const fn prev(self) -> Self {
        match self {
            Self::Off   => Self::Off,
            Self::Eco   => Self::Off,
            Self::Tour  => Self::Eco,
            Self::Sport => Self::Tour,
            Self::Turbo => Self::Sport,
            Self::Unknown(_) => Self::Off,
        }
    }
}

// ─── Consolidated bus state ─────────────────────────────────────────────────

/// All information gleaned from the Bosch Classic CAN bus.
#[derive(Clone, PartialEq)]
pub struct BoschState {
    // System health
    pub can_available: bool,

    // Drive Unit
    pub du_initialized: bool,
    pub speed_kmh: f32,       // km/h  (×10 raw / 10)
    pub odometer_m: u32,      // meters (raw /1000 → km)
    pub range_km: u8,         // estimated remaining range
    pub power_raw: u8,        // 0–24 raw motor power indicator
    pub op_time_s: u32,       // cumulative operating time in seconds

    // Battery Pack
    pub battery_soc: u8,            // 0–100 %
    pub battery_bars: u8,           // 0–5 (0 = blinking / critical)
    pub battery_voltage: u8,        // V (integer)
    pub battery_temp: i8,           // °C (signed)
    pub battery_capacity_dah: u8,   // nominal capacity × 10 (e.g. 110 = 11.0 Ah)
    pub battery_running: bool,

    // HMI / control
    pub assist_level: AssistLevel,
    pub light_on: bool,

    // Auth monitoring (raw bytes, 4 bytes each)
    pub last_challenge: Option<[u8; 4]>,
    pub last_response:  Option<[u8; 4]>,
}

impl BoschState {
    pub const fn new() -> Self {
        Self {
            can_available: false,
            du_initialized: false,
            speed_kmh: 0.0,
            odometer_m: 0,
            range_km: 0,
            power_raw: 0,
            op_time_s: 0,
            battery_soc: 0,
            battery_bars: 0,
            battery_voltage: 0,
            battery_temp: 0,
            battery_capacity_dah: 0,
            battery_running: false,
            assist_level: AssistLevel::Off,
            light_on: false,
            last_challenge: None,
            last_response: None,
        }
    }

    /// Derived: motor power as 0–100 %.
    pub fn power_pct(&self) -> u8 {
        (self.power_raw as u32 * 100 / DU_POWER_MAX as u32).min(100) as u8
    }

    /// Derived: odometer in km with 0.001 km precision.
    pub fn odometer_km(&self) -> f32 {
        self.odometer_m as f32 / 1000.0
    }

    /// Derived: nominal capacity in Ah.
    pub fn capacity_ah(&self) -> f32 {
        self.battery_capacity_dah as f32 / 10.0
    }
}

// ─── CAN frame type ─────────────────────────────────────────────────────────

/// A received CAN frame (standard 11-bit ID).
#[derive(Clone)]
pub struct CanFrame {
    pub id: u32,
    pub dlc: u8,
    pub data: [u8; 8],
}

// ─── Parser ─────────────────────────────────────────────────────────────────

/// Parse an incoming CAN frame and update `state` in place.
/// Returns `true` if the frame was recognised.
pub fn parse_frame(frame: &CanFrame, state: &mut BoschState) -> bool {
    match frame.id {
        CAN_ID_DU_SPEED     => { parse_du_speed(frame, state);     true }
        CAN_ID_DU_RANGE     => { parse_du_range(frame, state);     true }
        CAN_ID_DU_STATS     => { parse_du_stats(frame, state);     true }
        CAN_ID_DU_INIT      => { parse_du_init(frame, state);      true }
        CAN_ID_BP_STATUS    => { parse_bp_status(frame, state);    true }
        CAN_ID_BP_CONTROL   => { parse_bp_control(frame, state);   true }
        CAN_ID_HMI_CONTROL  => { parse_hmi_control(frame, state);  true }
        CAN_ID_DU_CHALLENGE => {
            if frame.dlc >= 4 {
                let mut b = [0u8; 4];
                b.copy_from_slice(&frame.data[..4]);
                state.last_challenge = Some(b);
            }
            true
        }
        CAN_ID_BP_RESPONSE  => {
            if frame.dlc >= 4 {
                let mut b = [0u8; 4];
                b.copy_from_slice(&frame.data[..4]);
                state.last_response = Some(b);
            }
            true
        }
        _ => false,
    }
}

// ─── Private sub-parsers ────────────────────────────────────────────────────

/// 0x21 – DU Speed & Odometer (8 bytes)
/// bytes 1-2 big-endian uint16 / 10 = km/h
/// bytes 3-6 big-endian uint32 / 1000 = km  (stored as raw meters here)
fn parse_du_speed(f: &CanFrame, s: &mut BoschState) {
    if f.dlc < 7 { return; }
    let d = &f.data;
    let raw_speed = u16::from_be_bytes([d[1], d[2]]);
    s.speed_kmh = raw_speed as f32 / 10.0;
    s.odometer_m = u32::from_be_bytes([d[3], d[4], d[5], d[6]]);
}

/// 0x22 – DU Remaining Range (1 byte)
fn parse_du_range(f: &CanFrame, s: &mut BoschState) {
    if f.dlc >= 1 {
        s.range_km = f.data[0];
    }
}

/// 0x24 – DU Operating Time & Motor Power (8 bytes)
/// bytes 0-3 big-endian uint32 = op-time in seconds
/// byte 7    = raw motor power 0-24
fn parse_du_stats(f: &CanFrame, s: &mut BoschState) {
    if f.dlc < 8 { return; }
    let d = &f.data;
    s.op_time_s = u32::from_be_bytes([d[0], d[1], d[2], d[3]]);
    s.power_raw = d[7].min(DU_POWER_MAX);
}

/// 0x20 – DU Start-up Info (3 bytes)
/// byte 0 = last assist level code
fn parse_du_init(f: &CanFrame, s: &mut BoschState) {
    s.du_initialized = true;
    if f.dlc >= 1 {
        s.assist_level = AssistLevel::from_code(f.data[0]);
    }
}

/// 0x30 – BP Battery Status (8 bytes)
/// byte 0 = nominal capacity / 10 Ah
/// byte 2 = bar count 0-5
/// byte 3 = state of charge 0-100 %
/// byte 4 = temperature °C (signed)
/// byte 5 = voltage V
fn parse_bp_status(f: &CanFrame, s: &mut BoschState) {
    if f.dlc < 6 { return; }
    let d = &f.data;
    s.battery_capacity_dah = d[0];
    s.battery_bars = d[2].min(BARS_MAX);
    s.battery_soc  = d[3].min(100);
    s.battery_temp = d[4] as i8;
    s.battery_voltage = d[5];
}

/// 0x31 – BP Battery Control / System State (8 bytes)
/// byte 0: 1 = running, 2 = shutdown
fn parse_bp_control(f: &CanFrame, s: &mut BoschState) {
    if f.dlc >= 1 {
        s.battery_running = f.data[0] == 1;
    }
}

/// 0x40 – HMI Assist Level & Light Control (3 bytes)
/// byte 0 bits 5-0 = assist level code
/// byte 0 bit  6   = light on
fn parse_hmi_control(f: &CanFrame, s: &mut BoschState) {
    if f.dlc >= 1 {
        let raw = f.data[0];
        s.light_on    = (raw & LIGHT_FLAG) != 0;
        s.assist_level = AssistLevel::from_code(raw & !LIGHT_FLAG);
    }
}

// ─── HMI frame builder ──────────────────────────────────────────────────────

/// Build the 3-byte payload for a CAN_ID_HMI_CONTROL frame.
/// OR assist code with LIGHT_FLAG when light is on.
pub fn build_hmi_payload(assist: AssistLevel, light_on: bool) -> [u8; 3] {
    let mut code = assist.to_code();
    if light_on { code |= LIGHT_FLAG; }
    [code, HMI_SUFFIX[0], HMI_SUFFIX[1]]
}
