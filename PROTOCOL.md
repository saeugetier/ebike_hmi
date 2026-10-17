# Bosch Classic (Gen 1) Pedelec – CAN Bus Protocol Specification

Reverse-engineered by the community at  
<https://www.pedelecforum.de/forum/index.php?threads/classic-can-bus-daten-usw.17799/>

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

---

## Message Overview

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
Battery Pack.  The exact algorithm has not been publicly reversed as of the
date of this document.

| Byte | Field | Type |
|---|---|---|
| 0–3 | Challenge value | bytes[4] |

---

### `0x30` – BP Battery Status

| Byte | Field | Type | Scale | Unit | Notes |
|---|---|---|---|---|---|
| 0 | Nominal capacity | uint8 | ÷ 10 | Ah | `0x6E` (110) → 11.0 Ah (400 Wh pack); `0x50` (80) → 8.0 Ah (300 Wh pack) |
| 1 | Reserved | uint8 | — | — | |
| 2 | Bar count | uint8 | — | bars | 0–5; `0` = blinking bar (< 5 % remaining, cut-off imminent) |
| 3 | State of charge | uint8 | — | % | 0–100 |
| 4 | Temperature | int8 | — | °C | Signed (2's complement); negative values possible |
| 5 | Voltage | uint8 | — | V | Integer volts |
| 6–7 | Reserved | — | — | — | |

**Bar count thresholds** (observed):

| Bars | SOC range |
|---|---|
| 5 | > 80 % |
| 4 | 60 – 80 % |
| 3 | 40 – 60 % |
| 2 | 20 – 40 % |
| 1 | 5 – 20 % |
| 0 (blinking) | < 5 % — motor support cut off |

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

```
1.  Power applied → battery sends 0x31 with byte 0 = 0x01
2.  DU sends 0x20 × 2 (last assist level + errors)
3.  HMI (or replacement display) starts sending 0x40 every 100 ms on early HMI
4.  DU sends 0x23 every 500 ms  →  battery stays active      ← DU's responsibility
5.  DU issues 0x29 challenge; BP replies with 0x35 response   ← DU ↔ BP only
6.  System enters normal operation:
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
1.  User presses the display power key / battery power key
2.  Battery/system shutdown is observed on `0x31` with byte 0 = `0x02`
3.  DU stores last assist level and any error codes internally
4.  All nodes go silent; battery powers down
```

---

## Authentication (Challenge–Response)

The Drive Unit sends a 4-byte challenge (`0x29`) and the Battery Pack must
reply with the correct 4-byte response (`0x35`) within ~320 ms.

- The response function is proprietary and has **not** been publicly reversed.
- The algorithm resides in a protected flash region of the battery BMS MCU
  (STM8 family).
- The last byte of the challenge appears to be a checksum: `b[3] = b[0] XOR b[2]`.
- Responses are deterministic: the same challenge always produces the same
  response (no timestamp / nonce component observed).

> **Important:** A replacement display does **not** need to participate in the
> challenge–response exchange.  Auth occurs exclusively between the Drive Unit
> and the Battery Pack.  When the real Drive Unit is present (display-only
> replacement), the old-style display sends only `0x40` every 100 ms after DU
> startup — nothing else.

---

## Timing Summary

| Message | Period |
|---|---|
| `0x21` (speed/odo) | 100 ms |
| `0x20`, `0x22`, `0x23`, `0x24` | 500 ms |
| `0x30`, `0x31` | 500 ms |
| `0x40` | 100 ms on early old-style HMI; 500 ms observed later |
| `0x29` / `0x35` (auth) | on demand; response within ~320 ms |
| `0x131` (key press) | on event |

---

## Known Limitations & Caveats

- All information is community-derived; no official Bosch documentation was used.
- Byte mappings were verified on **Classic / Classic+** motor units from 2012–2015.
  Active Line and Performance Line units may differ.
- The exact encoding of battery voltage may vary by firmware version; the
  integer-volt field (`0x30` byte 5) was observed on Tiny CAN hardware in 2015.
- The authentication algorithm has not been cracked; a full standalone
  replacement therefore requires an original Bosch battery to handle `0x29/0x35`.
