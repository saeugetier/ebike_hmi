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

impl Default for BoschState {
    fn default() -> Self {
        Self::new()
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
        CAN_ID_DU_INIT => parse_du_init(frame, state),
        CAN_ID_DU_SPEED => parse_du_speed(frame, state),
        CAN_ID_DU_RANGE => parse_du_range(frame, state),
        CAN_ID_DU_STATS => parse_du_stats(frame, state),
        CAN_ID_DU_FAULTS => parse_faults(frame, &mut state.drive_unit_faults),
        CAN_ID_DU_CHALLENGE => parse_auth(frame, &mut state.last_challenge),
        CAN_ID_BP_STATUS => parse_bp_status(frame, state),
        CAN_ID_BP_FAULTS => parse_faults(frame, &mut state.battery_faults),
        CAN_ID_BP_RESPONSE => parse_auth(frame, &mut state.last_response),
        CAN_ID_HMI_CONTROL => parse_hmi_control(frame, state),
        _ => return false,
    }
    true
}

// ─── Private sub-parsers ────────────────────────────────────────────────────

/// 0x21: odometer (0..4), speed (4..6), actual light/status flags (6).
fn parse_du_speed(f: &CanFrame, s: &mut BoschState) {
    if f.dlc < 7 {
        return;
    }
    let d = &f.data;
    s.odometer_m = read_u32_be(d, 0);
    let raw_speed = read_u16_be(d, 4);
    s.speed_kmh = raw_speed as f32 / 10.0;
    s.light_on = d[6] & 0x01 != 0;
    s.assist_suppressed = d[6] & 0x02 != 0;
}

/// 0x22: speed statistic (0..2), trip distance (2..6), range (6).
fn parse_du_range(f: &CanFrame, s: &mut BoschState) {
    if f.dlc >= 7 {
        let d = &f.data;
        s.speed_stat_tenths = read_u16_be(d, 0);
        s.trip_m = read_u32_be(d, 2);
        s.range_km = d[6];
    }
}

/// 0x24: total operating time (0..4) in seconds and power indicator (7).
fn parse_du_stats(f: &CanFrame, s: &mut BoschState) {
    if f.dlc < 8 {
        return;
    }
    let d = &f.data;
    s.op_time_s = read_u32_be(d, 0);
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

fn read_u16_be(data: &[u8; 8], offset: usize) -> u16 {
    u16::from_be_bytes([data[offset], data[offset + 1]])
}

fn read_u32_be(data: &[u8; 8], offset: usize) -> u32 {
    u32::from_be_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

// ─── HMI frame builder ──────────────────────────────────────────────────────

/// Build the firmware's 3-byte HMI control payload.
pub fn build_hmi_payload(control: u8, reset_flags: u8, settings: u8) -> [u8; 3] {
    [control, 0x80 | (reset_flags & 0x03), settings]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(id: u32, dlc: u8, data: [u8; 8]) -> CanFrame {
        CanFrame { id, dlc, data }
    }

    // Purpose: Verify recognition is based on the CAN ID, not payload length.
    // Precondition: Each supported ID is paired with an empty payload.
    // Test: Parse every known ID with DLC zero and one unknown ID.
    // Evaluation of Results: Known IDs return true, unknown IDs return false, and state is unchanged.
    #[test]
    fn recognizes_supported_ids_even_when_frames_are_empty() {
        let ids = [
            CAN_ID_DU_INIT,
            CAN_ID_DU_SPEED,
            CAN_ID_DU_RANGE,
            CAN_ID_DU_STATS,
            CAN_ID_DU_FAULTS,
            CAN_ID_DU_CHALLENGE,
            CAN_ID_BP_STATUS,
            CAN_ID_BP_FAULTS,
            CAN_ID_BP_RESPONSE,
            CAN_ID_HMI_CONTROL,
        ];
        let mut state = BoschState::new();
        let original = state.clone();
        for id in ids {
            assert!(parse_frame(&frame(id, 0, [0xFF; 8]), &mut state));
            assert!(state == original);
        }
        assert!(!parse_frame(&frame(0x7FF, 0, [0xFF; 8]), &mut state));
        assert!(state == original);
    }

    // Purpose: Verify decoding of odometer, speed, and status flags from a DU speed frame.
    // Precondition: The frame has ID 0x21 and contains all seven required bytes.
    // Test: Parse known big-endian odometer/speed values with both status bits set.
    // Evaluation of Results: All decoded values and flags match the frame payload.
    #[test]
    fn parses_drive_unit_speed_and_status_flags() {
        let frame = frame(
            CAN_ID_DU_SPEED,
            7,
            [0x00, 0x01, 0xE2, 0x40, 0x00, 0xFA, 0x03, 0],
        );
        let mut state = BoschState::new();

        assert!(parse_frame(&frame, &mut state));
        assert_eq!(state.odometer_m, 123_456);
        assert_eq!(state.speed_kmh, 25.0);
        assert!(state.light_on);
        assert!(state.assist_suppressed);
    }

    // Purpose: Ensure incomplete speed frames cannot corrupt the current state.
    // Precondition: The state contains known values and the frame is one byte short.
    // Test: Parse a 0x21 frame with DLC 6.
    // Evaluation of Results: The frame is recognized, but odometer and speed remain unchanged.
    #[test]
    fn ignores_short_speed_frame_without_mutating_state() {
        let mut state = BoschState::new();
        state.odometer_m = 500;
        state.speed_kmh = 12.5;
        let frame = frame(CAN_ID_DU_SPEED, 6, [0xFF; 8]);

        assert!(parse_frame(&frame, &mut state));
        assert_eq!(state.odometer_m, 500);
        assert_eq!(state.speed_kmh, 12.5);
    }

    // Purpose: Verify startup configuration fields are decoded from frame 0x20.
    // Precondition: The frame contains the complete four-byte configuration payload.
    // Test: Parse assist, riding mode, walk-assist, availability, light, and settings bits.
    // Evaluation of Results: BoschState reflects every field encoded in the payload.
    #[test]
    fn parses_startup_configuration() {
        let frame = frame(CAN_ID_DU_INIT, 4, [0x92, 0x15, 0x01, 0x08, 0, 0, 0, 0]);
        let mut state = BoschState::new();

        assert!(parse_frame(&frame, &mut state));
        assert!(state.du_initialized);
        assert_eq!(state.assist_level, 2);
        assert_eq!(state.ride_mode, RideMode::Sport);
        assert!(state.walk_assist_active);
        assert_eq!(state.mode_availability, 5);
        assert!(state.walk_assist_enabled);
        assert!(state.light_installed);
        assert_eq!(state.settings, 0x08);
    }

    // Purpose: Ensure incomplete startup frames leave the state untouched.
    // Precondition: The state has a known assist level and the frame DLC is below 4.
    // Test: Parse a 0x20 frame with DLC 3.
    // Evaluation of Results: The frame ID is recognized, but no state field changes.
    #[test]
    fn ignores_short_startup_frame_without_mutating_state() {
        let mut state = BoschState::new();
        state.assist_level = 2;
        let original = state.clone();

        assert!(parse_frame(
            &frame(CAN_ID_DU_INIT, 3, [0xFF; 8]),
            &mut state
        ));
        assert!(state == original);
    }

    // Purpose: Verify trip distance, range, and speed statistic decoding.
    // Precondition: A complete seven-byte 0x22 payload is available.
    // Test: Parse known big-endian values, then parse a short frame.
    // Evaluation of Results: Valid fields decode correctly and the short frame preserves state.
    #[test]
    fn parses_trip_computer_and_ignores_short_frames() {
        let mut state = BoschState::new();
        let full_frame = frame(
            CAN_ID_DU_RANGE,
            7,
            [0x00, 0xD8, 0x00, 0x00, 0x30, 0x39, 42, 0],
        );

        assert!(parse_frame(&full_frame, &mut state));
        assert_eq!(state.speed_stat_tenths, 216);
        assert_eq!(state.trip_m, 12_345);
        assert_eq!(state.range_km, 42);

        let original = state.clone();
        assert!(parse_frame(
            &frame(CAN_ID_DU_RANGE, 6, [0xFF; 8]),
            &mut state
        ));
        assert!(state == original);
    }

    // Purpose: Verify operating-time decoding and motor-power clamping.
    // Precondition: The complete 0x24 payload includes time and power bytes.
    // Test: Parse an over-range power value, then a frame with DLC 7.
    // Evaluation of Results: Power is capped at DU_POWER_MAX and short input changes nothing.
    #[test]
    fn parses_operating_time_and_clamps_motor_power() {
        let mut state = BoschState::new();
        let full_frame = frame(CAN_ID_DU_STATS, 8, [0, 0, 0, 60, 0, 0, 0, u8::MAX]);

        assert!(parse_frame(&full_frame, &mut state));
        assert_eq!(state.op_time_s, 60);
        assert_eq!(state.power_raw, DU_POWER_MAX);
        assert_eq!(state.power_pct(), 100);

        let original = state.clone();
        assert!(parse_frame(
            &frame(CAN_ID_DU_STATS, 7, [0xFF; 8]),
            &mut state
        ));
        assert!(state == original);
    }

    // Purpose: Verify fault slots are copied for both Drive Unit and Battery Pack frames.
    // Precondition: Each valid fault frame has DLC 8 with six codes in bytes 2 through 7.
    // Test: Parse both node IDs, then submit short versions of each frame.
    // Evaluation of Results: Valid codes are copied and short frames preserve both arrays.
    #[test]
    fn parses_fault_slots_for_both_nodes_and_ignores_short_frames() {
        let mut state = BoschState::new();
        let drive_faults = frame(CAN_ID_DU_FAULTS, 8, [0, 0, 1, 2, 3, 4, 5, 6]);
        let battery_faults = frame(CAN_ID_BP_FAULTS, 8, [0, 0, 7, 8, 9, 10, 11, 12]);

        assert!(parse_frame(&drive_faults, &mut state));
        assert!(parse_frame(&battery_faults, &mut state));
        assert_eq!(state.drive_unit_faults, [1, 2, 3, 4, 5, 6]);
        assert_eq!(state.battery_faults, [7, 8, 9, 10, 11, 12]);

        let original = state.clone();
        assert!(parse_frame(
            &frame(CAN_ID_DU_FAULTS, 7, [0xFF; 8]),
            &mut state
        ));
        assert!(parse_frame(
            &frame(CAN_ID_BP_FAULTS, 7, [0xFF; 8]),
            &mut state
        ));
        assert!(state == original);
    }

    // Purpose: Verify authentication challenge and response capture.
    // Precondition: Both authentication frames contain four payload bytes.
    // Test: Parse valid 0x29/0x35 frames followed by short versions.
    // Evaluation of Results: Valid bytes are stored and short frames do not overwrite them.
    #[test]
    fn captures_auth_challenge_and_response_and_ignores_short_frames() {
        let mut state = BoschState::new();
        assert!(parse_frame(
            &frame(CAN_ID_DU_CHALLENGE, 4, [1, 2, 3, 4, 0, 0, 0, 0]),
            &mut state
        ));
        assert!(parse_frame(
            &frame(CAN_ID_BP_RESPONSE, 4, [5, 6, 7, 8, 0, 0, 0, 0]),
            &mut state
        ));
        assert_eq!(state.last_challenge, Some([1, 2, 3, 4]));
        assert_eq!(state.last_response, Some([5, 6, 7, 8]));

        let original = state.clone();
        assert!(parse_frame(
            &frame(CAN_ID_DU_CHALLENGE, 3, [0xFF; 8]),
            &mut state
        ));
        assert!(parse_frame(
            &frame(CAN_ID_BP_RESPONSE, 3, [0xFF; 8]),
            &mut state
        ));
        assert!(state == original);
    }

    // Purpose: Verify extended battery fields are clamped and signed temperature is decoded.
    // Precondition: Battery layout is CommunityExtended and the frame has six bytes.
    // Test: Parse bars above the maximum, SOC above 100, and a negative temperature byte.
    // Evaluation of Results: Bars/SOC are capped and the remaining fields match the payload.
    #[test]
    fn clamps_extended_battery_fields() {
        let frame = frame(CAN_ID_BP_STATUS, 6, [42, 0, 9, 120, 0xFE, 37, 0, 0]);
        let mut state = BoschState::with_battery_layout(BatteryLayout::CommunityExtended);

        assert!(parse_frame(&frame, &mut state));
        assert_eq!(state.battery_bars, BARS_MAX);
        assert_eq!(state.firmware_battery_bars, 37);
        assert_eq!(state.battery_soc, 100);
        assert_eq!(state.battery_temp, -2);
        assert_eq!(state.battery_voltage, 37);
        assert_eq!(state.battery_capacity_dah, 42);
    }

    // Purpose: Verify firmware battery-gauge decoding and short-frame protection.
    // Precondition: Battery layout defaults to FirmwareGauge; valid input has DLC 6.
    // Test: Parse gauge byte 5 and then submit a five-byte frame.
    // Evaluation of Results: Gauge and extended raw fields decode; short input preserves state.
    #[test]
    fn parses_firmware_battery_gauge_and_ignores_short_frame() {
        let mut state = BoschState::new();
        let full_frame = frame(CAN_ID_BP_STATUS, 6, [12, 0, 4, 50, 5, 4, 0, 0]);

        assert!(parse_frame(&full_frame, &mut state));
        assert_eq!(state.battery_bars, 4);
        assert_eq!(state.firmware_battery_bars, 4);
        assert_eq!(state.battery_soc, 50);
        assert_eq!(state.battery_temp, 5);
        assert_eq!(state.battery_voltage, 4);
        assert_eq!(state.battery_capacity_dah, 12);

        let original = state.clone();
        assert!(parse_frame(
            &frame(CAN_ID_BP_STATUS, 5, [0xFF; 8]),
            &mut state
        ));
        assert!(state == original);
    }

    // Purpose: Verify HMI control bits update assist, mode, light, walk assist, and settings.
    // Precondition: The control frame has all three required bytes.
    // Test: Parse a payload with assist level 3 and all control flags enabled.
    // Evaluation of Results: State fields match the payload and a short frame is ignored.
    #[test]
    fn parses_hmi_control_flags_and_ignores_short_frames() {
        let mut state = BoschState::new();
        let full_frame = frame(CAN_ID_HMI_CONTROL, 3, [0xE3, 0, 0x08, 0, 0, 0, 0, 0]);

        assert!(parse_frame(&full_frame, &mut state));
        assert_eq!(state.hmi_control, 0xE3);
        assert_eq!(state.assist_level, 3);
        assert_eq!(state.ride_mode, RideMode::Tour);
        assert!(state.light_on);
        assert!(state.walk_assist_active);
        assert_eq!(state.settings, 0x08);

        let original = state.clone();
        assert!(parse_frame(
            &frame(CAN_ID_HMI_CONTROL, 2, [0x00; 8]),
            &mut state
        ));
        assert!(state == original);
    }

    // Purpose: Verify unit conversions and the upper bound of the power percentage.
    // Precondition: State fields contain known metric values and motor-power readings.
    // Test: Convert metres/tenths to display units and evaluate normal/over-range power.
    // Evaluation of Results: Conversions are exact and power percentage never exceeds 100.
    #[test]
    fn converts_state_units_and_caps_power_percentage() {
        let mut state = BoschState::new();
        state.odometer_m = 1_234_567;
        state.trip_m = 2_345;
        state.speed_stat_tenths = 216;
        state.power_raw = 12;

        assert_eq!(state.odometer_km(), 1234.567);
        assert_eq!(state.trip_km(), 2.345);
        assert_eq!(state.speed_stat_kmh(), 21.6);
        assert_eq!(state.power_pct(), 50);

        state.power_raw = u8::MAX;
        assert_eq!(state.power_pct(), 100);
    }

    // Purpose: Verify all known ride-mode IDs and preservation of unknown IDs.
    // Precondition: Inputs cover IDs 1 through 4 plus unassigned values.
    // Test: Convert each ID with RideMode::from_id.
    // Evaluation of Results: IDs map to ECO/SPORT/SPEED/TOUR; others remain Unknown(id).
    #[test]
    fn maps_all_known_ride_mode_ids_and_preserves_unknown_ids() {
        assert_eq!(RideMode::from_id(1), RideMode::Eco);
        assert_eq!(RideMode::from_id(2), RideMode::Sport);
        assert_eq!(RideMode::from_id(3), RideMode::Speed);
        assert_eq!(RideMode::from_id(4), RideMode::Tour);
        assert_eq!(RideMode::from_id(0), RideMode::Unknown(0));
        assert_eq!(RideMode::from_id(7), RideMode::Unknown(7));
    }

    // Purpose: Verify HMI payload construction only includes supported reset bits.
    // Precondition: Control, reset flags, and settings are supplied as bytes.
    // Test: Build payloads with all reset bits set and with none set.
    // Evaluation of Results: Byte 1 always sets bit 7 and masks reset bits to bits 0–1.
    #[test]
    fn builds_hmi_payload_with_only_supported_reset_bits() {
        assert_eq!(build_hmi_payload(0xD2, 0xFF, 0x08), [0xD2, 0x83, 0x08]);
        assert_eq!(build_hmi_payload(0x00, 0x00, 0x00), [0x00, 0x80, 0x00]);
    }

    // Purpose: Ensure unknown CAN IDs are rejected without changing state.
    // Precondition: The frame ID is not defined by the target protocol profile.
    // Test: Parse an unknown 0x7FF frame and compare state to its original value.
    // Evaluation of Results: Parsing returns false and BoschState remains identical.
    #[test]
    fn unknown_frame_is_not_recognized() {
        let mut state = BoschState::new();
        let original = state.clone();

        assert!(!parse_frame(&frame(0x7FF, 8, [0xAA; 8]), &mut state));
        assert!(state == original);
    }
}
