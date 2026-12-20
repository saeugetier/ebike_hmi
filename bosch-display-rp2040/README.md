# Bosch Classic Gen1 Pedelec – Rust display firmware

Embedded Rust firmware for the **Waveshare RP2040-LCD-1.28** board that
connects to a Bosch Classic (Gen 1) pedelec CAN bus and displays live bike
data on the board's built-in 240 × 240 round LCD.

## Safety Notes

This project is intended for private educational use. It is an experimental,
unverified recreation based on unverified observations. It is not an official
Bosch product or replacement part and is not endorsed by Bosch.

Bosch and other brand or product names are used only to describe the systems,
components, or standards that this project references or attempts to emulate.
Their use does not indicate compatibility, sponsorship, approval, affiliation,
or any right to use the respective trademarks.

The intended purpose is to display information and adjust the assistance level
while emulating aspects of the original display. The firmware also transmits
control messages, including ride mode, light and trip reset requests. Unintended
effects on the drive system cannot be ruled out, including when a function is
intended only for display.

Users are responsible for assessing the risks and taking appropriate safety
measures. Test only in a controlled environment and do not rely on this project
for safe vehicle operation.

The project is provided without warranty or guarantee. See the applicable
[license terms](../LICENSE.md) for warranty and liability provisions.

## License

Project software and documentation are licensed under GPL-3.0-or-later;
hardware designs are licensed under CERN-OHL-S-2.0. 
See [LICENSE.md](../LICENSE.md) for details and third-party material.

## Hardware

| Component | Details |
|---|---|
| MCU | RP2040 (dual-core Cortex-M0+, 125 MHz) |
| Display | GC9A01A, 240 × 240 round IPS, SPI |
| CAN | External **MCP2515** module (not on-board) |
| CAN bus spec | 125 kbaud, 11-bit standard IDs |

### Wiring

![RP2040 board pinout](assets/pinning.png)

#### Built-in LCD (no extra wiring needed)
| Signal | GPIO |
|--------|------|
| SCK    | GP10 |
| MOSI   | GP11 |
| CS     | GP9  |
| DC/RS  | GP8  |
| RST    | GP12 |
| Backlight | GP25 |

#### On-board buttons (no extra wiring)
| Button | Signal | Function |
|--------|--------|----------|
| BOOT   | GP15   | Hold while connecting USB to enter the UF2 bootloader. Not used as a UI input by this firmware. |
| RESET  | RUN    | Resets the RP2040; this is the dedicated RUN/reset signal, not GP13. |

To enter the bootloader while the board is already connected, hold **BOOT**,
press and release **RESET**, then release **BOOT**.

#### External MCP2515 CAN controller
| MCP2515 | GPIO | Notes |
|---------|------|-------|
| SCK     | GP2  | SPI0 |
| SI (MOSI) | GP3 | SPI0 |
| SO (MISO) | GP4 | SPI0 |
| CS      | GP5  | active-low |
| VDD     | 3.3 V | |
| GND     | GND  | |

Connect MCP2515 CANH/CANL to the bike's CAN bus (green/yellow wires).  
The MCP2515 module must have an oscillator crystal; edit `CAN_OSC` in
`src/main.rs` to match (`OscFreq::Mhz8` or `OscFreq::Mhz16`).

## Display functions

The round display is organized into four information areas:

- **Speedometer:** Analog 0–50 km/h needle, colored progress arc, tick marks,
  and a large digital speed readout.
- **Distance:** TRIP shows trip distance and the reported average/maximum speed
  statistic, TOTAL shows the odometer, and RANGE shows the remaining range.
  An active fault replaces this area with its source (DU or BAT) and raw
  hexadecimal error code. Drive Unit faults take precedence over battery
  faults; within each list, the first nonzero code is shown. Distance-mode
  switching is disabled until all reported fault codes clear, after which the
  previously selected mode returns.
- **Assist:** ECO, SPORT, SPEED, and TOUR are shown together. The selected
  riding mode is highlighted and the assist level (0–3) is shown prominently
  between SPORT and SPEED. Assist level 0 represents OFF.
- **Battery:** Five charge bars show the battery gauge; no percentage is shown.

## Buttons

The five display buttons are assigned as follows:

| Button | GPIO | J2 pin | Position | Function |
|---|---:|---:|---|---|
| SW1 | GPIO16 | 1 | Bottom right | Increase assist level |
| SW2 | GPIO17 | 3 | Bottom left | Decrease assist level |
| SW3 | GPIO18 | 5 | Left | Short press: cycle TRIP, ODO/TOTAL, and RANGE (disabled while a fault is active). Long press: reset trip distance only while TRIP is visible. |
| SW4 | GPIO19 | 7 | Right | Short press: change display brightness. Long press: turn the light on, when supported. |
| SW5 | GPIO20 | 9 | Top | Cycle through ECO, SPORT, SPEED, and TOUR |

Configure these GPIOs as inputs with pull-ups. Each button connects its GPIO to
GND when pressed, so the input reads HIGH when released and LOW when pressed.

The firmware polls the buttons every 10 ms and debounces input. Long presses
are recognized after approximately 750 ms. SW5 short presses cycle backlight
brightness through approximately logarithmic 100%, 50%, 12%, and 5%
stages; its long press requests the headlight only when the Drive Unit reports
that a light is installed. While TRIP is visible and no fault is displayed,
SW3 long press clears the trip value and queues the one-shot trip-reset flag
for the next HMI `0x40` frame. The PC preview also supports keyboard controls
for testing.

## HMI simulation (optional)

`SIMULATE_HMI` is `true` by default in `src/main.rs` and emulates aspects of
the original 2011/2012 Bosch Classic handlebar display.
The firmware will send `0x40` HMI control frames every 100 ms once the Drive
Unit startup frame `0x20` has been received.  
**The real Drive Unit must still be present** to handle battery keepalive
(`0x23`) and DU ↔ BP authentication (`0x29`/`0x35`).

## Building

```bash
# Host commands also work from the repository root workspace.

# Install Rust (https://rustup.rs) and add the target
rustup target add thumbv6m-none-eabi

# Install probe-rs (flash + RTT logging)
cargo install probe-rs-tools

# Host unit tests (protocol and display formatting)
cargo test --target x86_64-unknown-linux-gnu
cargo clippy --all-targets -- -D warnings

# Desktop UI preview (requires SDL2 development libraries)
cargo run --bin ui-preview --features simulator --target x86_64-unknown-linux-gnu

# Run firmware commands from this directory so .cargo/config.toml is applied.
cargo check --target thumbv6m-none-eabi --features firmware
cargo clippy --target thumbv6m-none-eabi --features firmware -- -D warnings
cargo build --release --target thumbv6m-none-eabi --features firmware

# Flash via USB/SWD probe
cargo run --release --target thumbv6m-none-eabi --features firmware
```

The UI preview opens a 3× scaled display window. Use left/right to change speed,
up/down to change battery bars, `M` to cycle assist modes, `O` for OFF,
Page Up/Down to change assist level, `T` to cycle TRIP/TOTAL/RANGE, `I` to toggle
metric/imperial units, `C` to toggle CAN/demo status, `L` to toggle the light,
`F` and `B` to toggle Drive Unit and battery faults, and Escape or `Q` to quit.

### Manual flashing (no probe, USB mass-storage)

```bash
cargo build --release --target thumbv6m-none-eabi --features firmware
# Convert ELF → UF2
elf2uf2-rs ../target/thumbv6m-none-eabi/release/bosch-display-rp2040 bosch-display.uf2
# Hold BOOT button, connect USB → copy bosch-display.uf2 to the RPI-RP2 drive
```

## Project structure

```
src/
  main.rs       – Embassy entry point, hardware initialization, task coordination
  buttons.rs    – active-low button debounce, actions, and backlight control
  demo.rs       – synthetic display state when CAN is unavailable
  protocol.rs   – CAN message IDs, parser, shared state (BoschState)
  mcp2515.rs    – Blocking SPI driver for the MCP2515 CAN controller
  ui.rs         – embedded-gui dashboard for the round LCD
```

## Dependencies

- [Embassy](https://embassy.dev) – async embedded runtime for RP2040  
- [mipidsi](https://docs.rs/mipidsi) – display driver (GC9A01A)  
- [embedded-graphics](https://docs.rs/embedded-graphics) – 2-D drawing  
- [embedded-gui](https://github.com/leftger/embedded-gui) – no_std dashboard widgets and rendering
- [embedded-hal-bus](https://docs.rs/embedded-hal-bus) – SPI bus sharing  
