# Bosch Classic Gen1 Pedelec Project

Experimental software, CAN protocol observations, and CAD housing files for
researching a Bosch Classic (Gen 1) pedelec display. This repository is not an
official Bosch product and is not endorsed by or affiliated with Bosch.

![Experimental housing assembly](housing/output/bike_hmi_mit_oberteil.png)

*Render of the experimental housing assembly. Not an official or verified replacement part.*

## Project Areas

- [`bosch-display-rp2040/`](bosch-display-rp2040/) - Rust firmware for the
  Waveshare RP2040-LCD-1.28 board with GC9A01A display and MCP2515 CAN
  controller.
- [`bosch_classic_display.py`](bosch_classic_display.py) - Python terminal
  display and CAN monitor.
- [`protocol.py`](protocol.py) - Shared Python protocol implementation.
- [`PROTOCOL.md`](PROTOCOL.md) - Observed CAN protocol documentation. These
  interpretations are based on reverse-engineering and are not officially
  verified.
- [`housing/`](housing/) - build123d/CAD models for the housing, cover,
  seals, and buttons.
- [`can-extension-board/`](can-extension-board/) - files for the CAN extension
  board, where available.

## Source files and provenance

- [`housing/bike_hmi_3.stl`](housing/bike_hmi_3.stl) originates from the
  [Bosch eBike HMI display backplate model on MakerWorld](https://makerworld.com/de/models/1516024-bosch-ebike-hmi-display-backplate#profileId-1588105).
  The derived models in `housing/bike_hmi_*.py` and `housing/output/` are
  modifications or reconstructions based on that mesh and have not been
  independently verified against an original Bosch part.
- The RP2040-LCD-1.28 board data, pinout, and manufacturer resources originate
  from [Waveshare's RP2040-LCD-1.28 documentation](https://www.waveshare.com/wiki/RP2040-LCD-1.28).
  The firmware and housing integration were developed from these references.

The provenance above is not a license statement. Third-party source files and
materials remain subject to their respective terms and must not be assumed to
fall under this project's GPL or CERN-OHL-S-2.0 licenses.

## Safety Notes

This project is intended for private educational use. It is experimental and
based on observations that have not been independently verified. The software
and CAD files do not constitute official replacement parts or certified
components.

The firmware is also an HMI experiment. It can transmit control messages such
as assistance level, ride mode, light, and trip-reset requests. A display issue
or software error can therefore have unintended effects on the vehicle system,
and compatibility cannot be guaranteed. Users must assess the risks and ensure
appropriate physical, electrical, and operational safety measures before use.

Performance parameters are assumed to be compiled into firmware as fixed
constants and are therefore very unlikely to be externally changeable through
this project. No known supported method for changing them is provided or
verified. It is explicitly not the goal of this project to influence or modify 
any performance parameters.

Test only in a controlled environment. Do not rely on this project for safe
vehicle operation. There is no warranty or guarantee; use is entirely at the
user's risk.

Brand and product names are used only to describe the systems or standards that
this project references or attempts to emulate. Their use does not indicate
compatibility, sponsorship, approval, affiliation, or a right to use trademarks.

## Firmware

The Rust firmware requires a thumbv6m target:

```bash
rustup target add thumbv6m-none-eabi
cargo test --target x86_64-unknown-linux-gnu
cargo check --manifest-path bosch-display-rp2040/Cargo.toml \
  --target thumbv6m-none-eabi --features firmware
cargo build --release --manifest-path bosch-display-rp2040/Cargo.toml \
  --target thumbv6m-none-eabi --features firmware
```

For wiring, hardware configuration, desktop preview, flashing, and display
controls, see [`bosch-display-rp2040/README.md`](bosch-display-rp2040/README.md).

## Python Tools

Install the Python dependencies:

```bash
python -m pip install -r requirements.txt
```

Run the terminal display with demo data or against a SocketCAN interface:

```bash
python bosch_classic_display.py --demo
python bosch_classic_display.py --interface socketcan --channel can0
```

## CAD Housing

The housing models are built with `cad` and `build123d`. Follow
[`housing/CAD_BUILD.md`](housing/CAD_BUILD.md) for prerequisites and build
commands.

Generated STEP and STL files are written to `housing/output/`. Inspect and test
all generated parts before manufacturing or installation.

## Documentation

- [`bosch-display-rp2040/README.md`](bosch-display-rp2040/README.md) - firmware
  hardware and build guide.
- [`PROTOCOL.md`](PROTOCOL.md) - CAN protocol notes.
- [`housing/CAD_BUILD.md`](housing/CAD_BUILD.md) - CAD build and verification
  guide.
- [`LICENSE.md`](LICENSE.md) - project license overview.

## License

Project-authored software and documentation are licensed under
GPL-3.0-or-later. Project-authored hardware design files are licensed under
CERN-OHL-S-2.0. Third-party dependencies and materials remain subject to their
own licenses. See [`LICENSE.md`](LICENSE.md) for details.
