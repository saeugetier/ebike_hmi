//! CAN protocol fields decoded from the target display firmware.
//!
//! Bus: 125 kbaud, 11-bit standard CAN IDs.

#![allow(dead_code)] // protocol constants kept for completeness

// ─── Firmware CAN message IDs ───────────────────────────────────────────────

/// Drive Unit configuration/state, received at startup.
pub const CAN_ID_DU_INIT: u32 = 0x20;
/// Odometer, speed, and actual light/status flags.
pub const CAN_ID_DU_SPEED: u32 = 0x21;
/// Trip distance, range, and average-or-maximum speed statistic.
pub const CAN_ID_DU_RANGE: u32 = 0x22;
/// Drive Unit fault-code slots.
pub const CAN_ID_DU_FAULTS: u32 = 0x23;
/// Drive Unit operating time and motor-power indicator.
pub const CAN_ID_DU_STATS: u32 = 0x24;
/// Drive Unit authentication challenge.
pub const CAN_ID_DU_CHALLENGE: u32 = 0x29;

/// Battery gauge; this firmware reads byte 5 as the bar count.
pub const CAN_ID_BP_STATUS: u32 = 0x30;
/// Battery/drive-unit fault-code slots.
pub const CAN_ID_BP_FAULTS: u32 = 0x31;
/// Battery Pack authentication response.
pub const CAN_ID_BP_RESPONSE: u32 = 0x35;

/// HMI control payload sent every 100 ms after receiving 0x20.
pub const CAN_ID_HMI_CONTROL: u32 = 0x40;

const LIGHT_FLAG: u8 = 0x40;

/// HMI transmit interval reported by the analyzed firmware.
pub const HMI_INTERVAL_MS: u64 = 100;

/// Maximum battery bar count.
pub const BARS_MAX: u8 = 5;
/// Maximum motor-power indicator value reported by `0x24`.
pub const DU_POWER_MAX: u8 = 24;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BatteryLayout {
    /// Byte 5 is the firmware's bar/gauge value.
    FirmwareGauge,
    /// Byte 2 is bars; byte 5 is voltage and the other extended fields apply.
    CommunityExtended,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RideMode {
    Eco,
    Sport,
    Speed,
    Tour,
    Unknown(u8),
}

impl RideMode {
    pub const fn from_id(id: u8) -> Self {
        match id {
            1 => Self::Eco,
            2 => Self::Sport,
            3 => Self::Speed,
            4 => Self::Tour,
            other => Self::Unknown(other),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Eco => "ECO",
            Self::Sport => "SPORT",
            Self::Speed => "SPEED",
            Self::Tour => "TOUR",
            Self::Unknown(_) => "UNKNOWN",
        }
    }
}

// ─── Consolidated bus state ─────────────────────────────────────────────────

/// State decoded from the analyzed display firmware's CAN traffic.
#[derive(Clone, PartialEq)]
pub struct BoschState {
    // System health
    pub can_available: bool,

    // Drive Unit
    pub du_initialized: bool,
    pub speed_kmh: f32,
    pub odometer_m: u32,
    pub range_km: u8,
    pub trip_m: u32,
    pub speed_stat_tenths: u16,
    pub op_time_s: u32,
    pub power_raw: u8,

    // Selects which interpretation is used for the overlapping 0x30 byte 5.
    pub battery_layout: BatteryLayout,
    pub battery_bars: u8,
    pub firmware_battery_bars: u8,
    // The following fields use the community-extended layout.
    pub battery_soc: u8,
    pub battery_voltage: u8,
    pub battery_temp: i8,
    pub battery_capacity_dah: u8,

    // HMI configuration and feedback
    pub assist_level: u8,
    pub ride_mode: RideMode,
    pub light_on: bool,
    pub light_installed: bool,
    pub walk_assist_active: bool,
    pub walk_assist_enabled: bool,
    pub assist_suppressed: bool,
    pub mode_availability: u8,
    pub settings: u8,
    pub hmi_control: u8,
    pub drive_unit_faults: [u8; 6],
    pub battery_faults: [u8; 6],
    pub last_challenge: Option<[u8; 4]>,
    pub last_response: Option<[u8; 4]>,
}

impl BoschState {
    pub const fn new() -> Self {
        Self::with_battery_layout(BatteryLayout::FirmwareGauge)
    }

    pub const fn with_battery_layout(battery_layout: BatteryLayout) -> Self {
        Self {
            can_available: false,
            du_initialized: false,
            speed_kmh: 0.0,
            odometer_m: 0,
            range_km: 0,
            trip_m: 0,
            speed_stat_tenths: 0,
            op_time_s: 0,
            power_raw: 0,
            battery_layout,
            battery_bars: 0,
            firmware_battery_bars: 0,
            battery_soc: 0,
            battery_voltage: 0,
            battery_temp: 0,
            battery_capacity_dah: 0,
            assist_level: 0,
            ride_mode: RideMode::Unknown(0),
            light_on: false,
            light_installed: false,
            walk_assist_active: false,
            walk_assist_enabled: false,
            assist_suppressed: false,
            mode_availability: 0,
            settings: 0,
            hmi_control: 0,
            drive_unit_faults: [0; 6],
            battery_faults: [0; 6],
            last_challenge: None,
            last_response: None,
        }
    }

    pub fn odometer_km(&self) -> f32 {
        self.odometer_m as f32 / 1000.0
    }

    pub fn trip_km(&self) -> f32 {
        self.trip_m as f32 / 1000.0
    }

    pub fn speed_stat_kmh(&self) -> f32 {
        self.speed_stat_tenths as f32 / 10.0
    }

    pub fn power_pct(&self) -> u8 {
        (self.power_raw as u16 * 100 / DU_POWER_MAX as u16).min(100) as u8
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
        CAN_ID_DU_INIT => {
            parse_du_init(frame, state);
            true
        }
        CAN_ID_DU_SPEED => {
            parse_du_speed(frame, state);
            true
        }
        CAN_ID_DU_RANGE => {
            parse_du_range(frame, state);
            true
        }
        CAN_ID_DU_STATS => {
            parse_du_stats(frame, state);
            true
        }
        CAN_ID_DU_FAULTS => {
            parse_faults(frame, &mut state.drive_unit_faults);
            true
        }
        CAN_ID_DU_CHALLENGE => {
            parse_auth(frame, &mut state.last_challenge);
            true
        }
        CAN_ID_BP_STATUS => {
            parse_bp_status(frame, state);
            true
        }
        CAN_ID_BP_FAULTS => {
            parse_faults(frame, &mut state.battery_faults);
            true
        }
        CAN_ID_BP_RESPONSE => {
            parse_auth(frame, &mut state.last_response);
            true
        }
        CAN_ID_HMI_CONTROL => {
            parse_hmi_control(frame, state);
            true
        }
        _ => false,
    }
}

// ─── Private sub-parsers ────────────────────────────────────────────────────

/// 0x21: odometer (0..4), speed (4..6), actual light/status flags (6).
fn parse_du_speed(f: &CanFrame, s: &mut BoschState) {
    if f.dlc < 7 {
        return;
    }
    let d = &f.data;
    s.odometer_m = u32::from_be_bytes([d[0], d[1], d[2], d[3]]);
    let raw_speed = u16::from_be_bytes([d[4], d[5]]);
    s.speed_kmh = raw_speed as f32 / 10.0;
    s.light_on = d[6] & 0x01 != 0;
    s.assist_suppressed = d[6] & 0x02 != 0;
}

/// 0x22: speed statistic (0..2), trip distance (2..6), range (6).
fn parse_du_range(f: &CanFrame, s: &mut BoschState) {
    if f.dlc >= 7 {
        let d = &f.data;
        s.speed_stat_tenths = u16::from_be_bytes([d[0], d[1]]);
        s.trip_m = u32::from_be_bytes([d[2], d[3], d[4], d[5]]);
        s.range_km = d[6];
    }
}

/// 0x24: total operating time (0..4) in seconds and power indicator (7).
fn parse_du_stats(f: &CanFrame, s: &mut BoschState) {
    if f.dlc < 8 {
        return;
    }
    let d = &f.data;
    s.op_time_s = u32::from_be_bytes([d[0], d[1], d[2], d[3]]);
    s.power_raw = d[7].min(DU_POWER_MAX);
}

/// 0x20 startup configuration also seeds the initial HMI payload.
fn parse_du_init(f: &CanFrame, s: &mut BoschState) {
    if f.dlc < 4 {
        return;
    }
    let d = &f.data;
    s.du_initialized = true;
    s.hmi_control = d[0] & !LIGHT_FLAG;
    s.assist_level = d[0] & 0x07;
    s.ride_mode = RideMode::from_id((d[0] >> 3) & 0x07);
    s.walk_assist_active = d[0] & 0x80 != 0;
    s.mode_availability = d[1] & 0x0f;
    s.walk_assist_enabled = d[1] & 0x10 != 0;
    s.light_installed = d[2] & 0x01 != 0;
    s.settings = d[3];
}

fn parse_faults(f: &CanFrame, faults: &mut [u8; 6]) {
    if f.dlc >= 8 {
        faults.copy_from_slice(&f.data[2..8]);
    }
}

fn parse_auth(f: &CanFrame, value: &mut Option<[u8; 4]>) {
    if f.dlc >= 4 {
        let mut bytes = [0; 4];
        bytes.copy_from_slice(&f.data[..4]);
        *value = Some(bytes);
    }
}

/// 0x30 has two documented layouts; byte 5 is voltage or the firmware gauge.
fn parse_bp_status(f: &CanFrame, s: &mut BoschState) {
    if f.dlc < 6 {
        return;
    }
    let d = &f.data;
    s.firmware_battery_bars = d[5];
    s.battery_capacity_dah = d[0];
    s.battery_bars = match s.battery_layout {
        BatteryLayout::FirmwareGauge => d[5],
        BatteryLayout::CommunityExtended => d[2].min(BARS_MAX),
    };
    s.battery_soc = d[3].min(100);
    s.battery_temp = d[4] as i8;
    s.battery_voltage = d[5];
}

/// 0x40 control byte: assist level, ride mode, light request, and walk assist.
fn parse_hmi_control(f: &CanFrame, s: &mut BoschState) {
    if f.dlc >= 3 {
        let control = f.data[0];
        s.hmi_control = control;
        s.assist_level = control & 0x07;
        s.ride_mode = RideMode::from_id((control >> 3) & 0x07);
        s.light_on = control & LIGHT_FLAG != 0;
        s.walk_assist_active = control & 0x80 != 0;
        s.settings = f.data[2];
    }
}

// ─── HMI frame builder ──────────────────────────────────────────────────────

/// Build the firmware's 3-byte HMI control payload.
pub fn build_hmi_payload(control: u8, reset_flags: u8, settings: u8) -> [u8; 3] {
    [control, 0x80 | (reset_flags & 0x03), settings]
}
