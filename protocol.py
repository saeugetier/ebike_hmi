"""
Bosch Classic (Gen 1) Pedelec – CAN Bus Protocol
=================================================
All message IDs, field mappings, and business logic derived from community
reverse-engineering documented at:
  https://www.pedelecforum.de/forum/index.php?threads/classic-can-bus-daten-usw.17799/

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

# Drive Unit (motor) → all
CAN_ID_DU_INIT       = 0x20  # Sent ×2 at start-up: last assist level + stored errors
CAN_ID_DU_SPEED      = 0x21  # Speed (bytes 1-2 / 10 = km/h), odometer (bytes 3-6 / 1000 = km), 100 ms
CAN_ID_DU_RANGE      = 0x22  # Byte 0: remaining range in km, 500 ms
CAN_ID_DU_KEEPALIVE  = 0x23  # Battery keepalive heartbeat, 500 ms
CAN_ID_DU_STATS      = 0x24  # Bytes 0-3: op-time in s, byte 7: motor power 0-24, 500 ms
CAN_ID_DU_CHALLENGE  = 0x29  # Auth challenge (4 bytes) motor → battery

# Battery Pack → all
CAN_ID_BP_STATUS     = 0x30  # Capacity, bars, SOC, temperature, voltage; 500 ms
CAN_ID_BP_CONTROL    = 0x31  # Byte 0: 1 = running, 2 = shutdown; 500 ms
CAN_ID_BP_RESPONSE   = 0x35  # Auth response (4 bytes) battery → motor

# HMI (head unit / display) → all
CAN_ID_HMI_CONTROL   = 0x40  # HMI status/control; 100 ms on old Classic HMI
CAN_ID_HMI_KEYPRESS  = 0x131 # Intuvia key events, not expected on old Classic HMI

# ---------------------------------------------------------------------------
# Assist-level encoding  (byte 0 of CAN_ID_HMI_CONTROL, low 6 bits)
# OR byte 0 with LIGHT_FLAG to switch the light on simultaneously.
# ---------------------------------------------------------------------------

LIGHT_FLAG = 0x40  # bit 6 of byte 0 in 0x40 frame

ASSIST_BY_CODE: dict[int, str] = {
    0x08: "OFF",
    0x09: "ECO",
    0x22: "TOUR",
    0x13: "SPORT",
    0x1B: "TURBO",
}
ASSIST_BY_NAME: dict[str, int] = {v: k for k, v in ASSIST_BY_CODE.items()}
ASSIST_ORDER = ["OFF", "ECO", "TOUR", "SPORT", "TURBO"]

# HMI control frame is always 3 bytes: [assist_byte, 0xE0, 0x00]
HMI_CONTROL_SUFFIX = bytes([0xE0, 0x00])

# Keepalive payload for CAN_ID_DU_KEEPALIVE (8 bytes).
# Sending this every 500 ms is enough to keep the battery pack active.
KEEPALIVE_PAYLOAD = bytes([0x01, 0x00, 0x64, 0x00, 0x00, 0x00, 0x00, 0x00])

# Intuvia key codes (last byte of CAN_ID_HMI_KEYPRESS)
KEY_LIGHT  = 0x0A
KEY_INFO   = 0x09
KEY_RESET  = 0x08
KEY_POWER  = 0x0B

# Maximum value of the DU motor-power indicator (byte 7 of 0x24)
DU_POWER_MAX = 0x18  # = 24

# First-generation Classic HMI observations (2011/2012) report that the HMI
# starts sending status after the DU 0x20 startup frame, at a 100 ms period.
CLASSIC_2011_HMI_INTERVAL = 0.1

# ---------------------------------------------------------------------------
# Battery bar-count thresholds (derived from CAN_ID_BP_STATUS byte 2)
# ---------------------------------------------------------------------------
# 5 bars = full … 1 bar = ≥ 5 % … 0 = blinking bar (< 5 %, cut-off soon)
BARS_MAX = 5


# ---------------------------------------------------------------------------
# Data model
# ---------------------------------------------------------------------------

@dataclass
class BoschClassicState:
    """Consolidated view of the Bosch Classic bus state."""

    # --- Drive Unit ---
    du_initialized: bool = False  # True once DU startup frame 0x20 has been seen
    speed_kmh: float = 0.0       # Current speed in km/h
    odometer_km: float = 0.0     # Total distance in km
    range_km: int = 0            # Remaining estimated range in km
    power_raw: int = 0           # Motor power indicator 0-24 (raw DU value)
    op_time_s: int = 0           # Cumulative operating time in seconds

    # --- Battery Pack ---
    battery_soc: int = 0         # State of charge 0-100 %
    battery_bars: int = 0        # Segment bar count 0-5 (0 = blinking)
    battery_voltage: int = 0     # Voltage in V (integer)
    battery_temp: int = 0        # Temperature in °C (signed)
    battery_capacity_ah: float = 0.0  # Nominal capacity in Ah
    battery_running: bool = False     # True when battery pack reports active

    # --- HMI / Control ---
    assist_level: str = "OFF"    # OFF / ECO / TOUR / SPORT / TURBO
    light_on: bool = False

    # --- Auth monitoring (challenge–response) ---
    last_challenge: bytes = field(default_factory=bytes)
    last_response: bytes = field(default_factory=bytes)

    # --- Misc ---
    last_rx_time: float = field(default_factory=time.monotonic)

    @property
    def power_pct(self) -> int:
        """Motor power as 0-100 %."""
        return min(100, int(self.power_raw * 100 / DU_POWER_MAX))

    @property
    def data_stale(self) -> bool:
        """True when no CAN frame has been received for more than 2 seconds."""
        return (time.monotonic() - self.last_rx_time) > 2.0


# ---------------------------------------------------------------------------
# CAN Frame Parser
# ---------------------------------------------------------------------------

class BoschClassicParser:
    """
    Parses incoming CAN messages and updates a BoschClassicState instance.

    Note on byte numbering: the forum uses 1-based byte indices; this code
    uses standard 0-based Python indexing.  The mapping is:
        forum "1. Byte" → data[0]
        forum "2. Byte" → data[1]  etc.
    """

    def __init__(self, state: BoschClassicState) -> None:
        self._state = state

    def parse(self, msg: "can.Message") -> None:  # type: ignore[name-defined]
        d = msg.data
        s = self._state
        s.last_rx_time = time.monotonic()

        if msg.arbitration_id == CAN_ID_DU_SPEED:
            self._parse_du_speed(d)
        elif msg.arbitration_id == CAN_ID_DU_RANGE:
            self._parse_du_range(d)
        elif msg.arbitration_id == CAN_ID_DU_STATS:
            self._parse_du_stats(d)
        elif msg.arbitration_id == CAN_ID_DU_INIT:
            self._parse_du_init(d)
        elif msg.arbitration_id == CAN_ID_BP_STATUS:
            self._parse_bp_status(d)
        elif msg.arbitration_id == CAN_ID_BP_CONTROL:
            self._parse_bp_control(d)
        elif msg.arbitration_id == CAN_ID_HMI_CONTROL:
            self._parse_hmi_control(d)
        elif msg.arbitration_id == CAN_ID_DU_CHALLENGE and len(d) >= 4:
            s.last_challenge = bytes(d[:4])
        elif msg.arbitration_id == CAN_ID_BP_RESPONSE and len(d) >= 4:
            s.last_response = bytes(d[:4])

    # --- Private parsers ---

    def _parse_du_speed(self, d: bytes) -> None:
        """
        0x21: DU → all, 100 ms
          data[1:3]  big-endian uint16: raw_speed / 10 = km/h
          data[3:7]  big-endian uint32: raw_odo  / 1000 = km (0.001 km precision)
        """
        if len(d) < 7:
            return
        raw_speed = struct.unpack_from(">H", d, 1)[0]
        self._state.speed_kmh = raw_speed / 10.0
        raw_odo = struct.unpack_from(">I", d, 3)[0]
        self._state.odometer_km = raw_odo / 1000.0

    def _parse_du_range(self, d: bytes) -> None:
        """0x22: data[0] = remaining range in km."""
        if len(d) >= 1:
            self._state.range_km = d[0]

    def _parse_du_stats(self, d: bytes) -> None:
        """
        0x24: DU → all, 500 ms
          data[0:4] big-endian uint32: total operating time in seconds
          data[7]   motor power indicator 0-0x18 (= 0-24)
        """
        if len(d) < 8:
            return
        self._state.op_time_s = struct.unpack_from(">I", d, 0)[0]
        self._state.power_raw = d[7]

    def _parse_du_init(self, d: bytes) -> None:
        """0x20: sent twice at start-up; data[0] = last assist level code."""
        self._state.du_initialized = True
        if len(d) >= 1:
            self._state.assist_level = ASSIST_BY_CODE.get(d[0], f"0x{d[0]:02X}")

    def _parse_bp_status(self, d: bytes) -> None:
        """
        0x30: BP → all, 500 ms  (8 bytes)
          data[0]  battery capacity / 10 = Ah  (e.g. 0x6E=110 → 11.0 Ah)
          data[1]  reserved / unknown
          data[2]  bar count 0-5  (0 = blinking bar, i.e. < 5 % remaining)
          data[3]  state of charge 0-100 %
          data[4]  temperature °C (signed byte, 2's-complement)
          data[5]  voltage V (integer)
        """
        if len(d) < 6:
            return
        self._state.battery_capacity_ah = d[0] / 10.0
        self._state.battery_bars = d[2]
        self._state.battery_soc = d[3]
        self._state.battery_temp = struct.unpack_from("b", d, 4)[0]  # signed
        self._state.battery_voltage = d[5]

    def _parse_bp_control(self, d: bytes) -> None:
        """0x31: data[0] = 1 (running) or 2 (shutdown request)."""
        if len(d) >= 1:
            self._state.battery_running = (d[0] == 1)

    def _parse_hmi_control(self, d: bytes) -> None:
        """
                0x40: HMI → all; 100 ms on old Classic HMI, 500 ms observed later
          data[0] bits 5-0 = assist level code
          data[0] bit  6   = light on (LIGHT_FLAG = 0x40)
        """
        if len(d) >= 1:
            raw = d[0]
            self._state.light_on = bool(raw & LIGHT_FLAG)
            code = raw & ~LIGHT_FLAG
            self._state.assist_level = ASSIST_BY_CODE.get(code, f"0x{code:02X}")


# ---------------------------------------------------------------------------
# HMI Simulator
# ---------------------------------------------------------------------------

class HMISimulator:
    """
    Simulates the HMI head-unit on the CAN bus.

    Sends every 100 ms, matching the original Bosch Classic HMI timing
    reported for the first-generation 2011/2012 display:
      • 0x40  assist level + light status  (HMI → all)

    By default the simulator waits until the DU startup frame 0x20 has been
    observed, because the old HMI was reported to start transmitting only after
    receiving that frame.

    The real Drive Unit (motor) remains on the bus and continues to send
    0x23 (battery keepalive) and handle the 0x29/0x35 challenge–response
    authentication with the battery — none of that is the display's concern.

    Thread-safe: reads assist_level and light_on from the shared state object;
    those fields are written only by this class or the curses input handler,
    never by the parser, so no additional locking is required.
    """

    INTERVAL = CLASSIC_2011_HMI_INTERVAL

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
            code = ASSIST_BY_NAME.get(self._state.assist_level, 0x08)
            if self._state.light_on:
                code |= LIGHT_FLAG
            payload = bytes([code]) + HMI_CONTROL_SUFFIX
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
