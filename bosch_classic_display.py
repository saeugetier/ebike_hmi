#!/usr/bin/env python3
"""
Bosch Classic (Gen 1) Pedelec – Terminal Display
=================================================
Connects to the 125 kbaud CAN bus of a Bosch Classic motor system, parses all
known periodic messages, and renders a live terminal UI using *curses*.

Optionally simulates the HMI control frame (--simulate-hmi). The real Drive Unit
must still be present and remains responsible for battery keepalive and
authentication.

Usage examples
--------------
# Passive monitor on Linux SocketCAN interface can0
python bosch_classic_display.py

# Passive monitor on a USB CAN adapter (slcan / CANable)
python bosch_classic_display.py --interface slcan --channel /dev/ttyUSB0

# HMI simulation – sends 0x40 every 100 ms after DU 0x20 startup
python bosch_classic_display.py --simulate-hmi

# Replay a captured three-byte 0x40 payload
python bosch_classic_display.py --simulate-hmi --hmi-raw-payload "10 80 01"

# Demo mode – no hardware required, cycles through synthetic data
python bosch_classic_display.py --demo

Keyboard shortcuts (when UI is open)
--------------------------------------
  Q / ESC      quit
    ↑ / ↓        cycle riding mode  (only in --simulate-hmi mode)
  L            toggle light        (only in --simulate-hmi mode)
"""

from __future__ import annotations

import argparse
import curses
import importlib
import math
import sys
import threading
import time
from typing import Any, Optional

from protocol import (
    RIDE_MODE_ORDER,
    BATTERY_LAYOUT_COMMUNITY,
    BATTERY_LAYOUT_FIRMWARE,
    BARS_MAX,
    DU_POWER_MAX,
    FIRMWARE_HMI_INTERVAL,
    BoschClassicParser,
    BoschClassicState,
    HMISimulator,
)

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

def _fmt_time(seconds: int) -> str:
    h = seconds // 3600
    m = (seconds % 3600) // 60
    s = seconds % 60
    return f"{h:04d}h {m:02d}m {s:02d}s"


def _gauge_bar(bars: int) -> str:
    filled = max(0, min(BARS_MAX, bars))
    return "[" + "█" * filled + "░" * (BARS_MAX - filled) + "]"


def _soc_col(soc: int) -> int:
    if soc > 40:
        return _col(1, bold=True)
    if soc > 15:
        return _col(2, bold=True)
    return _col(3, bold=True)


# ---------------------------------------------------------------------------
# Curses UI
# ---------------------------------------------------------------------------

_RIDE_MODE_COLORS = {
    "ECO": 1,
    "SPORT": 2,
    "SPEED": 3,
    "TOUR": 1,
}


def _init_colors() -> None:
    if not curses.has_colors():
        return
    curses.start_color()
    curses.use_default_colors()
    curses.init_pair(1, curses.COLOR_GREEN,   -1)   # good
    curses.init_pair(2, curses.COLOR_YELLOW,  -1)   # warning
    curses.init_pair(3, curses.COLOR_RED,     -1)   # danger / off
    curses.init_pair(4, curses.COLOR_CYAN,    -1)   # header / accent
    curses.init_pair(5, curses.COLOR_WHITE,   -1)   # normal


def _col(pair: int, bold: bool = False) -> int:
    attr = curses.color_pair(pair) if curses.has_colors() else 0
    if bold:
        attr |= curses.A_BOLD
    return attr


def _handle_key(key: int, state: BoschClassicState, simulate_hmi: bool) -> bool:
    if key in (ord("q"), ord("Q"), 27):
        return False

    if not simulate_hmi:
        return True

    if key == curses.KEY_UP:
        idx = RIDE_MODE_ORDER.index(state.ride_mode) if state.ride_mode in RIDE_MODE_ORDER else 0
        state.ride_mode = RIDE_MODE_ORDER[min(idx + 1, len(RIDE_MODE_ORDER) - 1)]
    elif key == curses.KEY_DOWN:
        idx = RIDE_MODE_ORDER.index(state.ride_mode) if state.ride_mode in RIDE_MODE_ORDER else 0
        state.ride_mode = RIDE_MODE_ORDER[max(idx - 1, 0)]
    if key in (curses.KEY_UP, curses.KEY_DOWN):
        mode_id = RIDE_MODE_ORDER.index(state.ride_mode) + 1
        state.hmi_control = (state.hmi_control & ~0x38) | (mode_id << 3)
    elif key in (ord("l"), ord("L")):
        state.light_on = not state.light_on
        if state.light_on:
            state.hmi_control |= 0x40
        else:
            state.hmi_control &= ~0x40

    return True


def _draw_header(stdscr: curses.window, width: int) -> None:
    title = " Bosch Classic Gen1 · CAN Display "
    stdscr.addstr(0, max(0, (width - len(title)) // 2), title, _col(4, bold=True))


def _draw_speed_control(stdscr: curses.window, row: int, state: BoschClassicState, simulate_hmi: bool) -> int:
    stdscr.addstr(row, 2, "Speed:", _col(5))
    spd_col = _col(1, bold=True) if state.speed_kmh > 0 else _col(5)
    speed = state.speed_kmh * (0.6214 if state.settings & 0x08 else 1.0)
    speed_unit = "mph" if state.settings & 0x08 else "km/h"
    stdscr.addstr(row, 12, f"{speed:5.1f} {speed_unit}", spd_col)
    row += 1

    stdscr.addstr(row, 2, "Mode:", _col(5))
    mode_pair = _RIDE_MODE_COLORS.get(state.ride_mode, 5)
    stdscr.addstr(row, 12, f"{state.ride_mode:<6}", _col(mode_pair, bold=True))
    if simulate_hmi:
        stdscr.addstr(row, 20, "  ↑/↓ to change", _col(5))
    row += 1

    stdscr.addstr(row, 2, "Assist:", _col(5))
    stdscr.addstr(row, 12, f"{state.assist_level}", _col(5))
    row += 1

    stdscr.addstr(row, 2, "Light:", _col(5))
    light_col = _col(1, bold=True) if state.light_on else _col(5)
    stdscr.addstr(row, 12, "ON " if state.light_on else "OFF", light_col)
    if simulate_hmi:
        stdscr.addstr(row, 20, "  L to toggle", _col(5))
    return row + 2


def _draw_battery(stdscr: curses.window, row: int, width: int, state: BoschClassicState) -> int:
    stdscr.addstr(row, 2, "─── Battery ", _col(4, bold=True))
    stdscr.addstr(row, 14, "─" * max(0, width - 16), _col(4))
    row += 1

    if state.battery_layout == BATTERY_LAYOUT_COMMUNITY:
        bar_blink = state.battery_bars == 0 and state.battery_soc < 10
        gauge = "·BLINK·" if bar_blink else _gauge_bar(state.battery_bars)
        stdscr.addstr(row, 2, "SOC:", _col(5))
        stdscr.addstr(row, 12, f"{state.battery_soc:3d}%  {gauge}", _soc_col(state.battery_soc))
        row += 1

        stdscr.addstr(row, 2, "Voltage:", _col(5))
        stdscr.addstr(row, 12, f"{state.battery_voltage:3d} V", _col(5))
        row += 1

        temp_col = _col(2, bold=True) if abs(state.battery_temp) > 40 else _col(5)
        stdscr.addstr(row, 2, "Temp:", _col(5))
        stdscr.addstr(row, 12, f"{state.battery_temp:+4d} °C", temp_col)
        row += 1

        stdscr.addstr(row, 2, "Capacity:", _col(5))
        stdscr.addstr(row, 12, f"{state.battery_capacity_ah:.1f} Ah", _col(5))
    else:
        gauge = "blank" if state.battery_bars > BARS_MAX else _gauge_bar(state.battery_bars)
        stdscr.addstr(row, 2, "Bars:", _col(5))
        value = state.battery_bars if state.battery_bars <= BARS_MAX else "--"
        stdscr.addstr(row, 12, f"{gauge}  {value}", _col(5))
    return row + 2


def _draw_motor_trip(stdscr: curses.window, row: int, width: int, state: BoschClassicState) -> int:
    stdscr.addstr(row, 2, "─── Motor / Trip ", _col(4, bold=True))
    stdscr.addstr(row, 19, "─" * max(0, width - 21), _col(4))
    row += 1

    stdscr.addstr(row, 2, "Range:", _col(5))
    if state.settings & 0x08:
        stdscr.addstr(row, 12, f"{state.range_km * 0.6214:5.1f} mi", _col(5))
    else:
        stdscr.addstr(row, 12, f"{state.range_km:3d} km", _col(5))
    row += 1

    stdscr.addstr(row, 2, "Odometer:", _col(5))
    if state.settings & 0x08:
        stdscr.addstr(row, 12, f"{state.odometer_km * 0.6214:9.3f} mi", _col(5))
    else:
        stdscr.addstr(row, 12, f"{state.odometer_km:9.3f} km", _col(5))
    row += 1

    stdscr.addstr(row, 2, "Trip:", _col(5))
    trip = state.trip_m / 1000.0
    if state.settings & 0x08:
        stdscr.addstr(row, 12, f"{trip * 0.6214:.1f} mi", _col(5))
    else:
        stdscr.addstr(row, 12, f"{trip:.1f} km", _col(5))
    row += 1

    stdscr.addstr(row, 2, "Avg/Max:", _col(5))
    stat_speed = state.speed_stat_kmh * (0.6214 if state.settings & 0x08 else 1.0)
    speed_unit = "mph" if state.settings & 0x08 else "km/h"
    stdscr.addstr(row, 12, f"{stat_speed:.1f} {speed_unit}", _col(5))
    row += 1

    stdscr.addstr(row, 2, "Motor power:", _col(5))
    power_col = _col(1, bold=True) if state.power_raw else _col(5)
    stdscr.addstr(row, 16, f"{state.power_pct:3d}% ({state.power_raw:2d}/24)", power_col)
    row += 1

    stdscr.addstr(row, 2, "Op. time:", _col(5))
    stdscr.addstr(row, 12, _fmt_time(state.op_time_s), _col(5))
    return row + 2


def _draw_auth(stdscr: curses.window, row: int, width: int, state: BoschClassicState) -> int:
    if not state.last_challenge and not state.last_response:
        return row

    stdscr.addstr(row, 2, "─── Auth (monitor) ", _col(4, bold=True))
    stdscr.addstr(row, 21, "─" * max(0, width - 23), _col(4))
    row += 1

    if state.last_challenge:
        stdscr.addstr(row, 2, "Challenge:", _col(5))
        stdscr.addstr(row, 13, state.last_challenge.hex(" ").upper(), _col(5))
        row += 1

    if state.last_response:
        stdscr.addstr(row, 2, "Response:", _col(5))
        stdscr.addstr(row, 13, state.last_response.hex(" ").upper(), _col(5))
        row += 1

    return row + 1


def _draw_status(stdscr: curses.window, row: int, height: int, state: BoschClassicState, simulate_hmi: bool) -> None:
    if state.data_stale:
        status = "⚠  NO DATA – check CAN connection"
        stdscr.addstr(min(row, height - 3), 2, status, _col(3, bold=True))
        row += 1

    mode = "[HMI SIMULATION ACTIVE]" if simulate_hmi else "[PASSIVE MONITOR]"
    mode_col = _col(2, bold=True) if simulate_hmi else _col(4)
    stdscr.addstr(min(row, height - 2), 2, mode, mode_col)

    help_str = "Q/ESC quit"
    if simulate_hmi:
        help_str += "  ·  ↑/↓ mode  ·  L light"
    stdscr.addstr(min(row + 1, height - 1), 2, help_str, _col(5))


def run_display(
    stdscr: curses.window,
    state: BoschClassicState,
    simulate_hmi: bool,
) -> None:
    """Main curses loop."""
    curses.curs_set(0)
    stdscr.nodelay(True)
    stdscr.timeout(150)
    _init_colors()

    while True:
        key = stdscr.getch()
        if not _handle_key(key, state, simulate_hmi):
            break

        stdscr.erase()
        h, w = stdscr.getmaxyx()

        _draw_header(stdscr, w)
        row = _draw_speed_control(stdscr, 2, state, simulate_hmi)
        row = _draw_battery(stdscr, row, w, state)
        row = _draw_motor_trip(stdscr, row, w, state)
        row = _draw_auth(stdscr, row, w, state)
        _draw_status(stdscr, row, h, state, simulate_hmi)

        stdscr.refresh()


# ---------------------------------------------------------------------------
# Demo mode – synthetic data generator
# ---------------------------------------------------------------------------

def _run_demo(state: BoschClassicState, stop: threading.Event) -> None:
    """
    Fills *state* with oscillating synthetic values so the display can be
    tested without real CAN hardware.
    """
    t0 = time.monotonic()
    odo = 12345.678

    while not stop.is_set():
        t = time.monotonic() - t0
        state.last_rx_time = time.monotonic()

        state.speed_kmh = max(0.0, 12.5 + 12.5 * math.sin(t * 0.4))
        odo += state.speed_kmh * 0.05 / 3600  # accumulate at 50 ms ticks
        state.odometer_km = odo

        soc = max(0, 85 - int(t / 6))  # drain 1% every 6 s for demo
        state.battery_soc = soc
        state.battery_bars = min(BARS_MAX, max(0, (soc + 4) // 20))
        state.battery_voltage = 36 + max(0, soc // 14)
        state.battery_temp = 22 + int(3 * math.sin(t * 0.1))
        state.battery_capacity_ah = 11.0
        state.range_km = max(0, int(soc * 0.6))
        state.trip_m = int(t * state.speed_kmh / 3.6)
        state.speed_stat_kmh = state.speed_kmh
        state.power_raw = min(DU_POWER_MAX, int(state.speed_kmh * DU_POWER_MAX / 25.0))
        state.op_time_s = int(t) + 7200
        state.ride_mode = RIDE_MODE_ORDER[int(t / 10) % len(RIDE_MODE_ORDER)]
        state.assist_level = int(t / 5) % 4
        state.hmi_control = ((RIDE_MODE_ORDER.index(state.ride_mode) + 1) << 3) | state.assist_level

        stop.wait(0.05)


# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

def build_arg_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        description="Monitor the analyzed Bosch display firmware CAN profile",
        formatter_class=argparse.ArgumentDefaultsHelpFormatter,
    )
    p.add_argument(
        "--interface", "-i",
        default="socketcan",
        help="python-can interface type",
    )
    p.add_argument(
        "--channel", "-c",
        default="can0",
        help="CAN channel or device path",
    )
    p.add_argument(
        "--bitrate", "-b",
        type=int,
        default=125_000,
        help="CAN bitrate in bps",
    )
    p.add_argument(
        "--battery-layout",
        choices=(BATTERY_LAYOUT_COMMUNITY, BATTERY_LAYOUT_FIRMWARE),
        default=BATTERY_LAYOUT_FIRMWARE,
        help="Battery frame layout: firmware (default) or community extended",
    )
    p.add_argument(
        "--simulate-hmi",
        action="store_true",
        help=(
            f"Send the firmware-format 0x40 frame every "
            f"{FIRMWARE_HMI_INTERVAL * 1000:.0f} ms after DU startup 0x20. "
            "The real Drive Unit remains responsible for keepalive and auth."
        ),
    )
    p.add_argument(
        "--hmi-raw-payload",
        metavar="HEX",
        help=(
            "Raw firmware-format 3-byte payload for 0x40, e.g. '10 80 01'."
        ),
    )
    p.add_argument(
        "--no-wait-du-init",
        action="store_true",
        help="Start sending simulated HMI frames immediately instead of waiting for DU 0x20.",
    )
    p.add_argument(
        "--demo",
        action="store_true",
        help="Demo mode: generate synthetic data, no CAN hardware required",
    )
    return p


def _parse_raw_payload(value: Optional[str]) -> Optional[bytes]:
    if value is None:
        return None

    cleaned = value.replace(",", " ").replace(":", " ").replace("-", " ")
    parts = [part for part in cleaned.split() if part]
    if len(parts) == 1 and len(parts[0]) == 6:
        parts = [parts[0][0:2], parts[0][2:4], parts[0][4:6]]

    if len(parts) != 3:
        raise argparse.ArgumentTypeError("HMI raw payload must contain exactly 3 bytes")

    try:
        return bytes(int(part, 16) for part in parts)
    except ValueError as exc:
        raise argparse.ArgumentTypeError("HMI raw payload must be hexadecimal bytes") from exc


def _start_demo_thread(state: BoschClassicState, stop_event: threading.Event) -> threading.Thread:
    thread = threading.Thread(target=_run_demo, args=(state, stop_event), daemon=True, name="demo")
    thread.start()
    return thread


def _open_can_bus(args: argparse.Namespace) -> Optional[Any]:
    try:
        can = importlib.import_module("can")
    except ImportError:
        print(
            "ERROR: python-can is not installed.\n"
            "  pip install python-can\n"
            "Or use --demo to run without CAN hardware.",
            file=sys.stderr,
        )
        return None

    try:
        return can.interface.Bus(
            interface=args.interface,
            channel=args.channel,
            bitrate=args.bitrate,
        )
    except Exception as exc:  # noqa: BLE001
        print(f"ERROR: Cannot open CAN bus: {exc}", file=sys.stderr)
        return None


def _start_can_reader(bus: Any, state: BoschClassicState, stop_event: threading.Event) -> threading.Thread:
    parser = BoschClassicParser(state)

    def _reader() -> None:
        while not stop_event.is_set():
            msg = bus.recv(timeout=0.1)
            if msg is not None:
                parser.parse(msg)

    thread = threading.Thread(target=_reader, name="can-reader", daemon=True)
    thread.start()
    return thread


def _start_hmi_simulator(
    bus: Any,
    state: BoschClassicState,
    enabled: bool,
    raw_payload: Optional[bytes],
    wait_for_du_init: bool,
) -> Optional[HMISimulator]:
    if not enabled:
        return None
    simulator = HMISimulator(bus, state, raw_payload=raw_payload, wait_for_du_init=wait_for_du_init)
    simulator.start()
    return simulator


def _shutdown(bus: Optional[Any], simulator: Optional[HMISimulator], threads: list[threading.Thread]) -> None:
    if simulator:
        simulator.stop()
    for thread in threads:
        thread.join(timeout=2.0)
    if bus:
        try:
            bus.shutdown()
        except Exception:  # noqa: BLE001
            pass


def main() -> int:
    args = build_arg_parser().parse_args()
    try:
        raw_payload = _parse_raw_payload(args.hmi_raw_payload)
    except argparse.ArgumentTypeError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 1

    state = BoschClassicState(battery_layout=args.battery_layout)
    stop_event = threading.Event()
    threads: list[threading.Thread] = []
    bus: Optional[Any] = None
    simulator: Optional[HMISimulator] = None

    if args.demo:
        threads.append(_start_demo_thread(state, stop_event))
    else:
        bus = _open_can_bus(args)
        if bus is None:
            return 1
        threads.append(_start_can_reader(bus, state, stop_event))
        simulator = _start_hmi_simulator(
            bus,
            state,
            args.simulate_hmi,
            raw_payload,
            wait_for_du_init=not args.no_wait_du_init,
        )

    try:
        curses.wrapper(run_display, state, args.simulate_hmi)
    finally:
        stop_event.set()
        _shutdown(bus, simulator, threads)

    return 0


if __name__ == "__main__":
    sys.exit(main())
