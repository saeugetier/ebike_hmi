"""
Bosch display firmware – CAN protocol decoder
=============================================
Packet IDs and layouts follow the target display firmware profile. The separate
extended protocol profile and its battery interpretation are
documented in PROTOCOL.md.

Bus spec: 125 kbaud, 11-bit standard CAN IDs.

Wiring colours (pre-2013):
  Green  = CAN-H    Yellow = CAN-L    Black = GND    Red = +12 V (max 1 A)

HMI connector pin-out:
  top-left  (large) = GND        bottom-left  = +12 V
  top-right         = CAN-H      bottom-right = CAN-L

Battery tube-connector pin-out (viewed from front):
  far-left = CAN-H   left = Bat−   middle = charge/temp   right = Bat+   far-right = CAN-L
"""

from __future__ import annotations

import importlib
import struct
import sys
import threading
import time
from dataclasses import dataclass, field

# ---------------------------------------------------------------------------
# CAN Message IDs
# ---------------------------------------------------------------------------

# Target firmware profile
CAN_ID_DU_INIT       = 0x20  # Four-byte startup configuration
CAN_ID_DU_SPEED      = 0x21  # Odometer, speed, and status flags
CAN_ID_DU_RANGE      = 0x22  # Trip distance, speed statistic, and range
CAN_ID_DU_FAULTS     = 0x23  # Six fault-code slots in bytes 2-7
CAN_ID_DU_STATS      = 0x24  # Operating time and motor-power indicator
CAN_ID_DU_CHALLENGE  = 0x29  # Four-byte challenge
CAN_ID_BP_STATUS     = 0x30  # This firmware reads byte 5 as battery bars
CAN_ID_BP_FAULTS     = 0x31  # Six fault-code slots in bytes 2-7
CAN_ID_BP_RESPONSE   = 0x35  # Four-byte response
CAN_ID_HMI_CONTROL   = 0x40  # Three-byte cyclic HMI control frame

# ---------------------------------------------------------------------------
# HMI control byte 0: level[2:0], ride mode[5:3], light[6], walk assist[7].
# ---------------------------------------------------------------------------

LIGHT_FLAG = 0x40  # bit 6 of byte 0 in 0x40 frame
RIDE_MODE_BY_ID: dict[int, str] = {1: "ECO", 2: "SPORT", 3: "SPEED", 4: "TOUR"}
RIDE_MODE_ORDER = ["ECO", "SPORT", "SPEED", "TOUR"]
FIRMWARE_HMI_INTERVAL = 0.1

# ---------------------------------------------------------------------------
# Firmware battery-gauge range (CAN_ID_BP_STATUS byte 5)
# ---------------------------------------------------------------------------
BARS_MAX = 5
DU_POWER_MAX = 0x18
BATTERY_LAYOUT_FIRMWARE = "firmware"
BATTERY_LAYOUT_COMMUNITY = "community"


# ---------------------------------------------------------------------------
# Data model
# ---------------------------------------------------------------------------

@dataclass
class BoschClassicState:
    """State decoded from the target display firmware's CAN traffic."""

    # --- Drive Unit ---
    du_initialized: bool = False  # True once DU startup frame 0x20 has been seen
    speed_kmh: float = 0.0
    odometer_km: float = 0.0
    range_km: int = 0
    trip_m: int = 0
    speed_stat_kmh: float = 0.0
    op_time_s: int = 0
    power_raw: int = 0

    # 0x30 differs between the target firmware and extended frame layouts.
    battery_layout: str = BATTERY_LAYOUT_FIRMWARE
    battery_bars: int = 0
    firmware_battery_bars: int = 0
    battery_soc: int = 0
    battery_voltage: int = 0
    battery_temp: int = 0
    battery_capacity_ah: float = 0.0

    # --- HMI configuration and feedback ---
    assist_level: int = 0
    ride_mode: str = "UNKNOWN"
    light_on: bool = False
    light_installed: bool = False
    walk_assist_active: bool = False
    walk_assist_enabled: bool = False
    assist_suppressed: bool = False
    mode_availability: int = 0
    settings: int = 0
    hmi_control: int = 0
    drive_unit_faults: bytes = field(default_factory=lambda: bytes(6))
    battery_faults: bytes = field(default_factory=lambda: bytes(6))
    last_challenge: bytes = field(default_factory=bytes)
    last_response: bytes = field(default_factory=bytes)

    # --- Misc ---
    last_rx_time: float = field(default_factory=time.monotonic)

    @property
    def data_stale(self) -> bool:
        """True when no CAN frame has been received for more than 2 seconds."""
        return (time.monotonic() - self.last_rx_time) > 2.0

    @property
    def power_pct(self) -> int:
        return min(100, self.power_raw * 100 // DU_POWER_MAX)


# ---------------------------------------------------------------------------
# CAN Frame Parser
# ---------------------------------------------------------------------------

class BoschClassicParser:
    """
    Parses incoming CAN messages and updates a BoschClassicState instance.

    Packet offsets follow the target firmware profile and use 0-based indexing.
    """

    def __init__(self, state: BoschClassicState) -> None:
        self._state = state

    def parse(self, msg: "can.Message") -> None:  # type: ignore[name-defined]
        d = msg.data
        s = self._state
        s.last_rx_time = time.monotonic()

        if msg.arbitration_id == CAN_ID_DU_INIT:
            self._parse_du_init(d)
        elif msg.arbitration_id == CAN_ID_DU_SPEED:
            self._parse_du_speed(d)
        elif msg.arbitration_id == CAN_ID_DU_RANGE:
            self._parse_du_range(d)
        elif msg.arbitration_id == CAN_ID_DU_STATS:
            self._parse_du_stats(d)
        elif msg.arbitration_id == CAN_ID_DU_FAULTS and len(d) >= 8:
            s.drive_unit_faults = bytes(d[2:8])
        elif msg.arbitration_id == CAN_ID_DU_CHALLENGE and len(d) >= 4:
            s.last_challenge = bytes(d[:4])
        elif msg.arbitration_id == CAN_ID_BP_STATUS:
            self._parse_bp_status(d)
        elif msg.arbitration_id == CAN_ID_BP_FAULTS and len(d) >= 8:
            s.battery_faults = bytes(d[2:8])
        elif msg.arbitration_id == CAN_ID_BP_RESPONSE and len(d) >= 4:
            s.last_response = bytes(d[:4])
        elif msg.arbitration_id == CAN_ID_HMI_CONTROL:
            self._parse_hmi_control(d)

    # --- Private parsers ---

    def _parse_du_speed(self, d: bytes) -> None:
        """
        0x21: uint32 odometer metres, uint16 speed in 0.1 km/h, status byte.
        """
        if len(d) < 7:
            return
        raw_odo = struct.unpack_from(">I", d, 0)[0]
        raw_speed = struct.unpack_from(">H", d, 4)[0]
        self._state.speed_kmh = raw_speed / 10.0
        self._state.odometer_km = raw_odo / 1000.0
        self._state.light_on = bool(d[6] & 0x01)
        self._state.assist_suppressed = bool(d[6] & 0x02)

    def _parse_du_range(self, d: bytes) -> None:
        """0x22: speed statistic, trip distance in metres, and range."""
        if len(d) >= 7:
            self._state.speed_stat_kmh = struct.unpack_from(">H", d, 0)[0] / 10.0
            self._state.trip_m = struct.unpack_from(">I", d, 2)[0]
            self._state.range_km = d[6]

    def _parse_du_stats(self, d: bytes) -> None:
        """0x24: total operating time in seconds and motor-power value 0-24."""
        if len(d) >= 8:
            self._state.op_time_s = struct.unpack_from(">I", d, 0)[0]
            self._state.power_raw = min(DU_POWER_MAX, d[7])

    def _parse_du_init(self, d: bytes) -> None:
        """0x20: startup assist, ride mode, feature flags, and settings."""
        if len(d) < 4:
            return
        s = self._state
        s.du_initialized = True
        s.hmi_control = d[0] & ~LIGHT_FLAG
        s.assist_level = d[0] & 0x07
        s.ride_mode = RIDE_MODE_BY_ID.get((d[0] >> 3) & 0x07, "UNKNOWN")
        s.walk_assist_active = bool(d[0] & 0x80)
        s.mode_availability = d[1] & 0x0f
        s.walk_assist_enabled = bool(d[1] & 0x10)
        s.light_installed = bool(d[2] & 0x01)
        s.settings = d[3]

    def _parse_bp_status(self, d: bytes) -> None:
        """Decode the extended fields and retain the target byte-5 gauge value."""
        if len(d) < 6:
            return
        s = self._state
        s.firmware_battery_bars = d[5]
        s.battery_capacity_ah = d[0] / 10.0
        s.battery_bars = d[5] if s.battery_layout == BATTERY_LAYOUT_FIRMWARE else min(BARS_MAX, d[2])
        s.battery_soc = min(100, d[3])
        s.battery_temp = struct.unpack_from("b", d, 4)[0]
        s.battery_voltage = d[5]

    def _parse_hmi_control(self, d: bytes) -> None:
        """0x40: control byte, one-shot reset flags, and echoed settings."""
        if len(d) >= 3:
            s = self._state
            control = d[0]
            s.hmi_control = control
            s.assist_level = control & 0x07
            s.ride_mode = RIDE_MODE_BY_ID.get((control >> 3) & 0x07, "UNKNOWN")
            s.light_on = bool(control & LIGHT_FLAG)
            s.walk_assist_active = bool(control & 0x80)
            s.settings = d[2]


# ---------------------------------------------------------------------------
# HMI Simulator
# ---------------------------------------------------------------------------

class HMISimulator:
    """
    Simulates the HMI head-unit with the firmware's 100 ms 0x40 payload.

    By default the simulator waits until the DU startup frame 0x20 has been
    observed, because the firmware enables transmission after receiving it.

    The real Drive Unit remains responsible for battery keepalive and
    authentication traffic.
    """

    INTERVAL = FIRMWARE_HMI_INTERVAL

    def __init__(
        self,
        bus: "can.BusABC",  # type: ignore[name-defined]
        state: BoschClassicState,
        raw_payload: bytes | None = None,
        wait_for_du_init: bool = True,
    ) -> None:
        self._bus = bus
        self._state = state
        self._raw_payload = raw_payload
        self._wait_for_du_init = wait_for_du_init
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._run, name="hmi-sim", daemon=True)

    def start(self) -> None:
        self._thread.start()

    def stop(self) -> None:
        self._stop.set()
        self._thread.join(timeout=2.0)

    # --- Private ---

    def _hmi_frame(self) -> "can.Message":  # type: ignore[name-defined]
        can = importlib.import_module("can")
        if self._raw_payload is not None:
            payload = self._raw_payload
        else:
            payload = bytes([self._state.hmi_control, 0x80, self._state.settings])
        return can.Message(  # type: ignore[name-defined]
            arbitration_id=CAN_ID_HMI_CONTROL,
            data=payload,
            is_extended_id=False,
        )

    def _run(self) -> None:
        while not self._stop.is_set():
            if self._wait_for_du_init and not self._state.du_initialized:
                self._stop.wait(self.INTERVAL)
                continue
            try:
                self._bus.send(self._hmi_frame())
            except Exception as exc:  # noqa: BLE001
                print(f"HMI simulator send failed: {exc}", file=sys.stderr)
            self._stop.wait(self.INTERVAL)
