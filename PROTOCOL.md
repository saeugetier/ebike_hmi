# Bosch Classic (Gen 1) Pedelec – CAN Bus Protocol Specification

This document covers the Bosch Classic Gen 1 / Classic+ CAN system. It does not
claim that these layouts apply to Bosch Active Line, Performance Line, or later
generations. The RP2040 firmware and Python reference use the **target firmware
profile** below. The extended packet descriptions are retained as a separate
Classic-era profile; overlapping IDs do not always have the same byte layout.

---

## Physical Layer

| Parameter | Value |
|---|---|
| Bus type | CAN 2.0A (11-bit standard IDs) |
| Bitrate | **125 kbaud** |
| Topology | Single bus, all nodes share CAN-H / CAN-L |

### Wire colours (pre-2013 bikes)

| Colour | Signal |
|---|---|
| Green | CAN-H |
| Yellow | CAN-L |
| Black | GND |
| Red | +12 V supply (max 1 A) |

### Connector pin-outs

**HMI / Head-unit connector**

```
top-left  (large pin) = GND
bottom-left           = +12 V
top-right             = CAN-H
bottom-right          = CAN-L
```

**Battery tube-connector** (viewed from the front, battery on the down-tube)

```
far-left = CAN-H    left = Bat−    middle = charge / temp sense    right = Bat+    far-right = CAN-L
```

---

## Nodes

| Node | Abbreviation | Description |
|---|---|---|
| Drive Unit (motor) | DU | Mid-drive motor controller |
| Battery Pack | BP | Lithium-ion battery with integrated BMS |
| Human-Machine Interface | HMI | Handlebar display / Intuvia / original head-unit |

## Target Firmware Profile

This profile describes the Bosch Classic Gen 1 target display firmware. It is
the source for the embedded and Python decoders in this repository. All IDs are
standard 11-bit IDs, and multi-byte values are big-endian.

| CAN ID | DLC | Period / trigger | Firmware interpretation |
|---|---:|---|---|
| `0x20` | 4 | startup/configuration | HMI state and available features |
| `0x21` | 7 | 100 ms while running | Odometer, speed, actual light/status flags |
| `0x22` | 7 | periodic | Trip distance, range, average-or-maximum speed statistic |
| `0x23` | 8 | periodic | Six fault-code slots in bytes 2–7 |
| `0x30` | 8 | periodic | Firmware reads byte 5 as battery bars |
| `0x31` | 8 | periodic | Six fault-code slots in bytes 2–7 |
| `0x40` | 3 | every 100 ms after `0x20` | HMI control/state |

### `0x20` – Startup Configuration

| Byte | Bits | Meaning |
|---|---|---|
| 0 | 0–2 | Assist level, 0–3 |
| 0 | 3–5 | Riding-mode ID: 1 ECO, 2 SPORT, 3 SPEED, 4 TOUR |
| 0 | 6 | Light state; cleared when the firmware seeds its outgoing control state |
| 0 | 7 | Walk/push assist active |
| 1 | 0–3 | ECO, SPORT, SPEED, TOUR availability flags |
| 1 | 4 | Walk-assist feature enabled |
| 2 | 0 | Light installed |
| 3 | 3 | Imperial units when set; other settings are echoed |

When bit 3 is set, the firmware converts displayed kilometres and km/h to
miles and mph using a factor of approximately `0.6214`.

### `0x21` – Odometer, Speed, and Status

| Bytes | Type | Meaning |
|---|---|---|
| 0–3 | uint32 BE | Odometer in metres |
| 4–5 | uint16 BE | Speed in 0.1 km/h |
| 6 bit 0 | flag | Actual light state |
| 6 bit 1 | flag | Assist suppressed; display blinks the assist indication |

### `0x22` – Trip Computer

| Bytes | Type | Meaning |
|---|---|---|
| 0–1 | uint16 BE | Average or maximum speed statistic, in 0.1 km/h |
| 2–5 | uint32 BE | Trip distance in metres |
| 6 | uint8 | Remaining range in km |

### `0x23` and `0x31` – Fault Codes

Both frames use bytes 2–7 as six one-byte fault-code slots. The display firmware
shows a newly observed nonzero code as an error. `0x31` is **not** interpreted
as battery running/shutdown state by this firmware profile.

### `0x30` – Battery Gauge Used by Firmware

The analyzed display reads byte 5 as a battery bar count: 0–5 are gauge levels,
and values 6 or higher leave the gauge blank. The firmware does not decode the
other bytes of this frame. A separate, richer extended interpretation
is preserved in [Extended Protocol Profile](#extended-protocol-profile).
The decoder supports both interpretations and defaults to the target firmware
layout: Rust uses `BatteryLayout::FirmwareGauge`, and Python uses
`--battery-layout firmware`. Select `BatteryLayout::CommunityExtended` in Rust
or `--battery-layout community` in Python to opt into the extended mapping and
display SOC, voltage, temperature, and capacity.

### `0x40` – HMI Control

| Byte | Bits | Meaning |
|---|---|---|
| 0 | 0–2 | Requested assist level, 0–3 |
| 0 | 3–5 | Requested riding-mode ID |
| 0 | 6 | Light request |
| 0 | 7 | Walk/push assist active |
| 1 | 0 | One-shot trip reset |
| 1 | 1 | One-shot average/maximum-speed reset |
| 1 | 7 | Always set |
| 2 | all | Echo of startup settings byte `0x20[3]` |

The firmware enables cyclic `0x40` transmission after receiving startup `0x20`.
It stops transmitting after startup or running communication timeouts and
resumes when valid `0x21` traffic returns. The real Drive Unit remains
responsible for its own battery keepalive and authentication traffic.
The decoder also retains `0x29` challenge and `0x35` response capture for
authentication monitoring; the display does not generate either frame.

### Startup and Timeouts

The display waits until `0x20`, `0x21`, and `0x22` have each been received
before rendering its normal screen. A missing startup `0x20` within 2 seconds,
or a missing running `0x21` for 300 ms, is treated as lost communication; the
firmware stops `0x40` transmission until `0x21` traffic resumes.

## Extended Protocol Profile

The following tables preserve additional Bosch Classic Gen 1 / Classic+ and
Intuvia-era packet information. They are useful reference material, but
overlapping IDs and fields may differ from the target firmware profile above.

### Message Overview

| CAN ID | Sender | DLC | Period | Description |
|---|---|---|---|---|
| `0x20` | DU | 3 | 2× at start-up | Start-up info: last assist level, stored errors |
| `0x21` | DU | 8 | 100 ms | Speed + odometer |
| `0x22` | DU | 1 | 500 ms | Remaining range |
| `0x23` | DU | 8 | 500 ms | Battery keepalive heartbeat |
| `0x24` | DU | 8 | 500 ms | Operating time + motor power |
| `0x29` | DU | 4 | on demand | Auth challenge (DU → BP) |
| `0x30` | BP | 8 | 500 ms | Battery status |
| `0x31` | BP | 8 | 500 ms | Battery control / system state |
| `0x35` | BP | 4 | on demand | Auth response (BP → DU) |
| `0x40` | HMI | 3 | 100 ms on early HMI; 500 ms observed later | HMI status/control frame |
| `0x131` | HMI | 3 | on key press | Intuvia key events; not expected on the original 2011 Classic HMI |

---

## Message Definitions

Byte indices are **0-based**.  
Multi-byte integers are **big-endian** unless noted otherwise.
Forum prose sometimes numbers payload bytes starting at 1; the tables below
convert those references to 0-based data offsets and exclude the CAN ID, RTR
flag, and DLC fields shown in raw logs.

---

### `0x20` – DU Start-up Info

Sent twice by the Drive Unit immediately after power-on.

| Byte | Field | Type | Notes |
|---|---|---|---|
| 0 | Last assist level | uint8 | See [Assist Level Codes](#assist-level-codes) |
| 1 | Unknown | uint8 | Observed value: `0x0F` |
| 2 | Stored error code | uint8 | `0x00` = no error; `0x02` = HMI key stuck |

---

### `0x21` – DU Speed & Odometer

| Byte | Field | Type | Scale | Unit |
|---|---|---|---|---|
| 0 | Reserved | uint8 | — | — |
| 1–2 | Speed | uint16 BE | ÷ 10 | km/h |
| 3–6 | Odometer | uint32 BE | ÷ 1000 | km (0.001 km resolution) |
| 7 | Reserved | uint8 | — | — |

**Example:** speed bytes `0x00 0xFA` → 250 ÷ 10 = **25.0 km/h**  
**Example:** odometer bytes `0x00 0xBC 0x61 0x4E` → 12345678 ÷ 1000 = **12 345.678 km**

---

### `0x22` – DU Remaining Range

| Byte | Field | Type | Unit |
|---|---|---|---|
| 0 | Remaining range | uint8 | km |

---

### `0x23` – DU Battery Keepalive

Sending this frame every 500 ms is sufficient to keep the battery pack active
and drawing current.  Without it the battery will eventually shut down.

| Byte | Value | Notes |
|---|---|---|
| 0 | `0x01` | |
| 1 | `0x00` | |
| 2 | `0x64` | |
| 3–7 | `0x00` | |

> **Note:** This frame is normally emitted by the Drive Unit.  When simulating
> a full controller without a real motor present, this frame must also be sent
> by the replacement controller.  A display-only replacement must not take over
> this message; the real Drive Unit remains responsible for it.

---

### `0x24` – DU Operating Time & Motor Power

| Byte | Field | Type | Scale | Unit |
|---|---|---|---|---|
| 0–3 | Total operating time | uint32 BE | × 1 | seconds |
| 4–6 | Reserved | — | — | — |
| 7 | Motor power indicator | uint8 | — | 0–24 (raw) |

The motor power indicator has a range of `0x00`–`0x18` (0–24).  
Percentage = `raw × 100 / 24`.

---

### `0x29` – DU Auth Challenge

Part of the challenge–response authentication between the Drive Unit and the
Battery Pack. The exact response rule is not established here.

| Byte | Field | Type |
|---|---|---|
| 0–3 | Challenge value | bytes[4] |

---

### `0x30` – BP Battery Status

The thread contains an initial tentative reading and later refinements for
this ID. The target firmware profile above reads data byte 5 as bars. The
initial interpretation below was partly revised by later posts; use the later
mapping for the extended decoder and verify against the specific bike.

#### Initial tentative interpretation

An early sample was `00 C8 27 00 50 05 00 50`. The first reading tentatively
identified data byte 2 as voltage, byte 4 as state of charge, and byte 5 as
bars. Later posts revised the meanings of bytes 3 and 4, so this should not be
treated as a separate confirmed layout.

| Data byte (0-based) | Field | Example / note |
|---:|---|---|
| 0–1 | Unknown | Early sample: `00 C8` |
| 2 | Voltage | Integer volts; sample: `0x27` (39 V) |
| 3 | Unknown initially | Later posts assign charge percentage here |
| 4 | Initially guessed as charge percentage | Later posts identify temperature here |
| 5 | Bar count | Sample: `5` |
| 6–7 | Unknown | Early sample: `00 50` |

#### Later reported layout

Later TinyCAN observations report capacity in data byte 0, bars in byte 2,
state of charge in byte 3, signed temperature in byte 4, and integer voltage
in byte 5. In this layout, capacity examples are `0x6E` = 110 / 10 = 11 Ah
and `0x50` = 80 / 10 = 8 Ah. This is the extended layout used by the
`CommunityExtended` decoder setting.

The bar thresholds are not consistent enough in the thread to document as a
single exact table. One early estimate gave transitions near 70%, 40%, 25%,
15%, and 5%; a later test reported two bars at 20%, one below 20%, and support
cutoff around 5%. Another observation placed the four-to-five-bar transition
near 80%. Treat thresholds as approximate and battery-dependent.

---

### `0x31` – BP Battery Control / System State

| Byte | Field | Type | Values |
|---|---|---|---|
| 0 | System state | uint8 | `0x01` = running; `0x02` = shutdown request |
| 1–7 | Reserved | — | — |

Sending `0x31` with byte 0 = `0x02` shuts the system down.  
The Drive Unit confirms shutdown via message `0x35` with byte 0 = `0x08`.

---

### `0x35` – BP Auth Response

| Byte | Field | Type |
|---|---|---|
| 0–3 | Response value | bytes[4] |

---

### `0x40` – HMI Assist Level & Light Control

For the original old-style Bosch Classic HMI / first firmware generation
(2011/2012), this is the only HMI frame seen during normal operation.  The HMI
starts transmitting it after receiving the DU startup frame `0x20`, and early
logs report a **100 ms** period.

Later Intuvia-era observations report a 500 ms period and the exact assist
codes listed below.  For a strict 2011 HMI replacement, capture your original
HMI's three payload bytes and replay them as `0x40` if the later assist table
does not match your bike.

| Byte | Field | Type | Notes |
|---|---|---|---|
| 0 | Control byte | uint8 | Bits 5–0: assist level code; bit 6: light flag |
| 1 | Constant | uint8 | Always `0xE0` |
| 2 | Constant | uint8 | Always `0x00` |

#### Assist Level Codes

These exact values were observed in later Classic/Intuvia-compatible traces.
The early 2011 HMI traces show `0x40` payloads such as `10 80 01` and
`11 F0 82`; the first byte changes with the selected support mode, but the
complete old-HMI assist mapping is not fully documented in the fetched forum
text.

| Code (hex) | Code (bin) | Level | Light-on variant |
|---|---|---|---|
| `0x08` | `0b00001000` | OFF | `0x48` |
| `0x09` | `0b00001001` | ECO | `0x49` |
| `0x22` | `0b00100010` | TOUR | `0x62` |
| `0x13` | `0b00010011` | SPORT | `0x53` |
| `0x1B` | `0b00011011` | TURBO | `0x5B` |

Light flag is bit 6 (`0x40`): OR the assist code with `0x40` to activate the
light at the same time.

**Examples:**

```
0x1B 0xE0 0x00  →  TURBO, light OFF
0x5B 0xE0 0x00  →  TURBO, light ON
0x09 0xE0 0x00  →  ECO,   light OFF
0x49 0xE0 0x00  →  ECO,   light ON
```

---

### `0x131` – HMI Key Press (Intuvia)

Sent once per key press event on Intuvia-style displays; not sent continuously.
This is **not expected for the original old-style Bosch Classic HMI** from the
first firmware generation.  The old HMI appears to report its button/mode state
through the cyclic `0x40` frame instead.

| Byte | Field | Notes |
|---|---|---|
| 0–1 | Unknown | — |
| 2 | Key code | See table below |

#### Key Codes (byte 2)

| Code | Key |
|---|---|
| `0x0A` | Light |
| `0x09` | Info / "i" |
| `0x08` | Reset |
| `0x0B` | Power off |

---

## Start-up Sequence

The thread records the following example sequence after an explicit CAN
transmission; it should not be read as proof that every system starts
identically:

```
1.  A tester transmits 0x31 with payload `01 00 00 00 00 00 00 00`
2.  DU sends 0x29 challenge; BP replies with 0x35 response
3.  DU sends 0x20 twice (last assist level, unknown byte, optional error)
4.  HMI starts sending 0x40 after receiving 0x20
5.  System enters periodic operation:
      DU  → 0x21 every 100 ms   (speed + odometer)
      DU  → 0x22, 0x23, 0x24 every 500 ms
      BP  → 0x30, 0x31 every 500 ms
      HMI → 0x40 every 100 ms on early HMI
```

### Replacement display checklist

When substituting **only the display** (Drive Unit remains on the bus):

- [ ] For first-generation 2011/2012 HMI behavior, send `0x40` every 100 ms after DU `0x20`
- [ ] Prefer a captured raw 3-byte `0x40` payload from your original HMI for exact old-firmware compatibility
- [ ] Listen to `0x21` for speed and odometer
- [ ] Listen to `0x22` for remaining range
- [ ] Listen to `0x24` for operating time and motor power
- [ ] Listen to `0x30` for battery SOC, voltage, temperature, and bar count
- [ ] **Nothing else required** — the DU handles `0x23` keepalive and `0x29`/`0x35` auth

## Shut-down Sequence

```
1.  Transmit `0x31` with byte 0 = `0x02` to request shutdown
2.  DU confirmation was observed as `0x35` with byte 0 = `0x08`
3.  DU stores the last assist level and any errors; nodes then go silent
```

---

## Authentication (Challenge–Response)

The Drive Unit sends a 4-byte challenge (`0x29`) and the Battery Pack replies
with a 4-byte response (`0x35`). One measured exchange took about 319 ms.

- Repeated tests report the same response for a given challenge, but no general
  response formula is established here. Participants reported collecting a
  large lookup table instead.
- Some challenges show redundant bits in the fourth byte. Proposed checksum
  formulas do not fit every later sample, so no universal byte formula should
  be assumed.
- The thread identifies an STM8-family controller and discusses missing or
  inaccessible code regions, but does not establish where the response routine
  resides.

> **Important:** A replacement display does **not** need to participate in the
> challenge–response exchange. Auth occurs exclusively between the Drive Unit
> and the Battery Pack. When the real Drive Unit is present (display-only
> replacement), the old-style display sends only `0x40` every 100 ms after DU
> startup.

## Timing Summary

| Message | Period |
|---|---|
| `0x21` (speed/odo) | 100 ms |
| `0x20` (startup) | twice at startup |
| `0x22`, `0x23`, `0x24` | 500 ms |
| `0x30`, `0x31` | 500 ms |
| `0x40` | 100 ms on early old-style HMI; 500 ms observed later |
| `0x29` / `0x35` (auth) | on demand; response within ~320 ms |
| `0x131` (key press) | on event |

---

## Known Limitations & Caveats

- Packet layouts can vary between system generations and firmware versions.
- Byte mappings were verified on **Classic / Classic+** motor units from 2012–2015.
  Active Line and Performance Line units may differ.
- The exact encoding of battery voltage may vary by firmware version; the
  integer-volt field (`0x30` byte 5) was observed on Tiny CAN hardware in 2015.
- No general `0x29`/`0x35` response formula is established here; lookup data or
  forwarding to a compatible battery are alternatives discussed in the thread.
