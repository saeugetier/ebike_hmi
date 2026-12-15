//! Bosch Classic Gen1 Pedelec – Embedded display firmware
//!
//! Target: Waveshare RP2040-LCD-1.28 (GC9A01A 240×240 round display)
//!
//! # Hardware wiring
//!
//! ## Built-in LCD (GC9A01A) – SPI1
//! | Signal | GPIO |
//! |--------|------|
//! | SCK    | GP10 |
//! | MOSI   | GP11 |
//! | CS     | GP9  |
//! | DC     | GP8  |
//! | RST    | GP12 |
//! | BL     | GP25 |
//! | MISO   | GP28 (dummy – tied to GND or floating; LCD never reads back) |
//!
//! ## On-board buttons
//! | Button | Signal | Notes |
//! |--------|--------|-------|
//! | BOOT   | GP15   | UF2 bootloader; not used as a UI input |
//! | RESET  | RUN    | Dedicated RP2040 reset signal, not GP13 |
//!
//! ## External MCP2515 CAN controller – SPI0
//! | Signal | GPIO | Notes |
//! |--------|------|-------|
//! | SCK    | GP2  | |
//! | MOSI   | GP3  | |
//! | MISO   | GP4  | |
//! | CS     | GP5  | active-low |
//! | INT    | GP0  | active-low, not used in polling mode |
//! | VDD    | 3.3V | |
//! | GND    | GND  | |
//!
//! The MCP2515 needs a crystal.  Common modules use 8 MHz or 16 MHz –
//! select the matching `OscFreq` constant below.
//!
//! # Feature flags (edit `SIMULATE_HMI` below)
//! Set `SIMULATE_HMI = true` to send a 0x40 HMI control frame every 100 ms
//! once the DU startup frame 0x20 has been received.  This lets the firmware
//! act as a full drop-in replacement for the original Bosch Classic handlebar
//! display.  The real Drive Unit must still be present to handle battery
//! keepalive (0x23) and authentication (0x29/0x35).

#![no_std]
#![no_main]
#![allow(async_fn_in_trait)]

use embassy_executor::Spawner;
use embassy_rp::executor::Executor;
use embassy_rp::gpio::{Input, Level, Output, Pull};
use embassy_rp::multicore::{spawn_core1, Stack};
use embassy_rp::peripherals::{PIN_2, PIN_3, PIN_4, PIN_5, SPI0};
use embassy_rp::pwm::{Config as PwmConfig, Pwm, PwmOutput, SetDutyCycle};
use embassy_rp::Peri;
use static_cell::StaticCell;
use embassy_rp::spi::{Blocking, Config as SpiConfig, Spi};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_time::{Delay, Duration, Timer};
use embedded_graphics::{
    draw_target::DrawTarget,
    pixelcolor::Rgb565,
    prelude::{Point, RgbColor, Size},
    primitives::Rectangle,
};
use embedded_graphics_framebuf::FrameBuf;
use embedded_hal_bus::spi::ExclusiveDevice;
use portable_atomic::{AtomicBool, AtomicU8, Ordering};
use {defmt_rtt as _, panic_probe as _};

// embassy-usb-driver (transitive dep of embassy-rp) uses defmt 1.x and expects
// _defmt_panic; panic-probe does not provide that hook, so we define it here.
#[no_mangle]
unsafe extern "C" fn _defmt_panic() -> ! {
    core::panic!();
}

mod mcp2515;
use mcp2515::{Mcp2515, OscFreq};
use bosch_display_rp2040::{protocol, ui};
use protocol::{
    build_hmi_payload, parse_frame, BoschState, BARS_MAX, DU_POWER_MAX, HMI_INTERVAL_MS,
};

// ─── Configuration ───────────────────────────────────────────────────────────

/// Set to `true` to act as an HMI replacement (sends 0x40 every 100 ms).
/// The Drive Unit must still be present on the bus.
const SIMULATE_HMI: bool = true;

/// Crystal frequency of your MCP2515 module.  Most cheap breakout boards use
/// 8 MHz; some use 16 MHz – check the crystal marking.
const CAN_OSC: OscFreq = OscFreq::Mhz8;

/// Show synthetic dashboard values when CAN hardware is unavailable.
const DEMO_WHEN_NO_CAN: bool = true;

// ─── Shared state ────────────────────────────────────────────────────────────

static STATE: Mutex<CriticalSectionRawMutex, BoschState> = Mutex::new(BoschState::new());
static DISTANCE_MODE: AtomicU8 = AtomicU8::new(ui::DistanceMode::Trip as u8);
static TRIP_RESET_REQUESTED: AtomicBool = AtomicBool::new(false);
const BRIGHTNESS_LEVELS: [u8; 4] = [100, 50, 12, 5];

static mut CORE1_STACK: Stack<8192> = Stack::new();
static CORE1_EXECUTOR: StaticCell<Executor> = StaticCell::new();

// Off-screen framebuffer (240x240xRgb565): draw full UI here, then flush once.
static mut FRAMEBUFFER: [Rgb565; 240 * 240] = [Rgb565::BLACK; 240 * 240];

type LcdSpi = embassy_rp::spi::Spi<
    'static,
    embassy_rp::peripherals::SPI1,
    embassy_rp::spi::Blocking,
>;
type LcdDevice = embedded_hal_bus::spi::ExclusiveDevice<
    LcdSpi,
    embassy_rp::gpio::Output<'static>,
    embedded_hal_bus::spi::NoDelay,
>;
type LcdInterface = display_interface_spi::SPIInterface<
    LcdDevice,
    embassy_rp::gpio::Output<'static>,
>;
type LcdDisplay = mipidsi::Display<
    LcdInterface,
    mipidsi::models::GC9A01,
    embassy_rp::gpio::Output<'static>,
>;

struct ButtonInputs {
    sw1: Input<'static>,
    sw2: Input<'static>,
    sw3: Input<'static>,
    sw4: Input<'static>,
    sw5: Input<'static>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonEvent {
    None,
    Pressed,
    ShortPress,
    LongPress,
}

struct ButtonDebouncer {
    raw_pressed: bool,
    stable_pressed: bool,
    debounce_ticks: u8,
    held_ticks: u16,
    long_press_sent: bool,
}

impl ButtonDebouncer {
    const fn new() -> Self {
        Self {
            raw_pressed: false,
            stable_pressed: false,
            debounce_ticks: 0,
            held_ticks: 0,
            long_press_sent: false,
        }
    }

    fn update(&mut self, pressed: bool) -> ButtonEvent {
        if pressed != self.raw_pressed {
            self.raw_pressed = pressed;
            self.debounce_ticks = 0;
        } else {
            self.debounce_ticks = self.debounce_ticks.saturating_add(1);
        }

        if self.debounce_ticks >= 3 && self.stable_pressed != self.raw_pressed {
            self.stable_pressed = self.raw_pressed;
            self.debounce_ticks = 0;
            if self.stable_pressed {
                self.held_ticks = 0;
                self.long_press_sent = false;
                return ButtonEvent::Pressed;
            }
            if !self.long_press_sent {
                self.held_ticks = 0;
                return ButtonEvent::ShortPress;
            }
            return ButtonEvent::None;
        }

        if self.stable_pressed && !self.long_press_sent {
            self.held_ticks = self.held_ticks.saturating_add(1);
            if self.held_ticks >= 75 {
                self.long_press_sent = true;
                return ButtonEvent::LongPress;
            }
        }

        ButtonEvent::None
    }
}

// ─── Embassy entry point ─────────────────────────────────────────────────────

#[embassy_executor::main(
    executor = "embassy_rp::executor::Executor",
    entry = "cortex_m_rt::entry"
)]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    // ── LCD SPI1 ─────────────────────────────────────────────────────────────
    // The GC9A01A only needs MOSI; we use GP28 as a dummy MISO because the
    // embassy-rp full-duplex constructor requires a MISO pin.  GP28 maps to
    // SPI1_RX on the RP2040 and can be left unconnected on the PCB.
    let mut lcd_spi_cfg = SpiConfig::default();
    lcd_spi_cfg.frequency = 62_500_000; // 62.5 MHz – max practical for GC9A01A

    let lcd_spi: Spi<'_, _, Blocking> = Spi::new_blocking(
        p.SPI1,
        p.PIN_10, // SCK  – GP10
        p.PIN_11, // MOSI – GP11
        p.PIN_28, // MISO – GP28 (dummy)
        lcd_spi_cfg,
    );

    let lcd_cs  = Output::new(p.PIN_9,  Level::High); // CS  – active-low
    let lcd_dc  = Output::new(p.PIN_8,  Level::Low);  // DC/RS
    let lcd_rst = Output::new(p.PIN_12, Level::High); // RST – active-low

    // Wrap the SPI bus in an ExclusiveDevice so mipidsi can drive CS
    let spi_dev = ExclusiveDevice::new_no_delay(lcd_spi, lcd_cs).unwrap();

    // Initialise the GC9A01A display
    use display_interface_spi::SPIInterface;
    use mipidsi::{
        models::GC9A01,
        options::{ColorInversion, ColorOrder},
        Builder,
    };

    let di = SPIInterface::new(spi_dev, lcd_dc);
    let display = Builder::new(GC9A01, di)
        // Waveshare RP2040-LCD-1.28 commonly needs BGR + inverted color mode.
        .color_order(ColorOrder::Bgr)
        .invert_colors(ColorInversion::Inverted)
        .reset_pin(lcd_rst)
        .init(&mut Delay)
        .unwrap();

    // GP25 is PWM4B; start at full brightness and let SW5 cycle dimmer levels.
    let backlight_pwm = Pwm::new_output_b(p.PWM_SLICE4, p.PIN_25, PwmConfig::default());
    let (_, backlight_channel) = backlight_pwm.split();
    let mut backlight = backlight_channel.unwrap();
    backlight.set_duty_cycle_percent(100).unwrap();

    let buttons = ButtonInputs {
        sw1: Input::new(p.PIN_16, Pull::Up),
        sw2: Input::new(p.PIN_17, Pull::Up),
        sw3: Input::new(p.PIN_18, Pull::Up),
        sw4: Input::new(p.PIN_19, Pull::Up),
        sw5: Input::new(p.PIN_20, Pull::Up),
    };

    // ── Spawn tasks ───────────────────────────────────────────────────────────
    // CAN (SPI0, MCP2515) runs on core 1 so the blocking LCD transfers on
    // core 0 can never delay the 100 ms HMI frame or the RX buffer polling.
    spawner.spawn(display_task(display).unwrap());
    spawner.spawn(button_task(buttons, backlight).unwrap());

    let core1_stack = unsafe { &mut *core::ptr::addr_of_mut!(CORE1_STACK) };
    // Core 1 owns SPI0, its pins and the MCP2515; they are created there.
    let can_res = CanResources {
        spi: p.SPI0,
        sck: p.PIN_2,
        mosi: p.PIN_3,
        miso: p.PIN_4,
        cs: p.PIN_5,
    };
    spawn_core1(p.CORE1, core1_stack, move || {
        let executor = CORE1_EXECUTOR.init(Executor::new());
        executor.run(|spawner| spawner.spawn(can_core_task(can_res).unwrap()));
    });
    defmt::info!("LCD GC9A01A ready (240×240); CAN task started on core 1");

    loop {
        Timer::after(Duration::from_millis(1000)).await;
    }
}

#[embassy_executor::task]
async fn button_task(buttons: ButtonInputs, mut backlight: PwmOutput<'static>) {
    let mut debouncers = [
        ButtonDebouncer::new(),
        ButtonDebouncer::new(),
        ButtonDebouncer::new(),
        ButtonDebouncer::new(),
        ButtonDebouncer::new(),
    ];
    let mut brightness_index = 0;

    loop {
        Timer::after(Duration::from_millis(10)).await;

        let events = [
            debouncers[0].update(buttons.sw1.is_low()),
            debouncers[1].update(buttons.sw2.is_low()),
            debouncers[2].update(buttons.sw3.is_low()),
            debouncers[3].update(buttons.sw4.is_low()),
            debouncers[4].update(buttons.sw5.is_low()),
        ];

        if events[0] == ButtonEvent::Pressed {
            let mut state = STATE.lock().await;
            let level = state.assist_level.saturating_add(1);
            set_assist_level(&mut state, level);
        }
        if events[1] == ButtonEvent::Pressed {
            let mut state = STATE.lock().await;
            let level = state.assist_level.saturating_sub(1);
            set_assist_level(&mut state, level);
        }
        match events[2] {
            ButtonEvent::ShortPress => {
                let state = STATE.lock().await;
                let current = ui::DistanceMode::from_index(DISTANCE_MODE.load(Ordering::Relaxed));
                DISTANCE_MODE.store(current.next(&state) as u8, Ordering::Relaxed);
            }
            ButtonEvent::LongPress => {
                let mut state = STATE.lock().await;
                let current = ui::DistanceMode::from_index(DISTANCE_MODE.load(Ordering::Relaxed));
                if current.reset_trip_if_visible(&mut state) {
                    TRIP_RESET_REQUESTED.store(true, Ordering::Relaxed);
                }
            }
            _ => {}
        }
        if events[3] == ButtonEvent::Pressed {
            let mut state = STATE.lock().await;
            cycle_ride_mode(&mut state);
        }
        match events[4] {
            ButtonEvent::ShortPress => {
                brightness_index =
                    ((brightness_index as usize + 1) % BRIGHTNESS_LEVELS.len()) as u8;
                backlight
                    .set_duty_cycle_percent(BRIGHTNESS_LEVELS[brightness_index as usize])
                    .unwrap();
            }
            ButtonEvent::LongPress => {
                let mut state = STATE.lock().await;
                if state.light_installed {
                    state.light_on = true;
                    state.hmi_control |= 0x40;
                }
            }
            _ => {}
        }
    }
}

fn set_assist_level(state: &mut BoschState, level: u8) {
    let level = level.min(3);
    state.assist_level = level;
    state.hmi_control = (state.hmi_control & !0x07) | level;
}

fn cycle_ride_mode(state: &mut BoschState) {
    let (mode, mode_id) = match state.ride_mode {
        protocol::RideMode::Eco => (protocol::RideMode::Sport, 2),
        protocol::RideMode::Sport => (protocol::RideMode::Speed, 3),
        protocol::RideMode::Speed => (protocol::RideMode::Tour, 4),
        protocol::RideMode::Tour | protocol::RideMode::Unknown(_) => {
            (protocol::RideMode::Eco, 1)
        }
    };
    state.ride_mode = mode;
    state.hmi_control = (state.hmi_control & !0x38) | (mode_id << 3);
}

struct CanResources {
    spi: Peri<'static, SPI0>,
    sck: Peri<'static, PIN_2>,
    mosi: Peri<'static, PIN_3>,
    miso: Peri<'static, PIN_4>,
    cs: Peri<'static, PIN_5>,
}

/// Core 1 entry: set up SPI0 + MCP2515, then run the CAN loop. Without CAN
/// hardware the UI keeps running (optionally with demo data).
#[embassy_executor::task]
async fn can_core_task(res: CanResources) {
    let mut can_spi_cfg = SpiConfig::default();
    can_spi_cfg.frequency = 8_000_000; // well within MCP2515 spec (max 10 MHz)
    let can_spi: Spi<'static, _, Blocking> =
        Spi::new_blocking(res.spi, res.sck, res.mosi, res.miso, can_spi_cfg);
    let can_cs = Output::new(res.cs, Level::High);
    let mut can = Mcp2515::new(can_spi, can_cs);

    match can.init(CAN_OSC) {
        Ok(()) => {
            STATE.lock().await.can_available = true;
            defmt::info!("MCP2515 initialised at 125 kbaud");
            can_task(can).await;
        }
        Err(_) => {
            STATE.lock().await.can_available = false;
            defmt::warn!("MCP2515 missing or misconfigured; UI continues without CAN");
            if DEMO_WHEN_NO_CAN {
                defmt::info!("Demo mode active (no CAN)");
                demo_task().await;
            }
        }
    }
}

// ─── CAN receive + optional HMI simulation task ──────────────────────────────

/// Poll the MCP2515 for incoming frames, update shared state, and optionally
/// send the 0x40 HMI frame every 100 ms.
async fn can_task<SPI, CS>(mut can: Mcp2515<SPI, CS>)
where
    SPI: embedded_hal::spi::SpiBus<u8>,
    CS:  embedded_hal::digital::OutputPin,
{
    let mut ticker = embassy_time::Ticker::every(Duration::from_millis(1));
    let mut hmi_tick: u32 = 0;
    let mut diag_tick: u32 = 0;
    let mut since_0x21_ms: u32 = 0;
    let mut tx_ok: u32 = 0;
    let mut tx_fail: u32 = 0;

    loop {
        // ── Receive: drain both RX buffers every ms ──────────────────────────
        loop {
            match can.receive() {
                Ok(Some(frame)) => {
                    if frame.id == protocol::CAN_ID_DU_SPEED {
                        since_0x21_ms = 0;
                    }
                    let mut state = STATE.lock().await;
                    parse_frame(&frame, &mut state);
                    defmt::debug!(
                        "CAN rx  id=0x{:03X} dlc={} data={=[u8]:02X}",
                        frame.id,
                        frame.dlc,
                        &frame.data[..frame.dlc as usize],
                    );
                }
                Ok(None) => break,
                Err(_) => {
                    defmt::warn!("MCP2515 receive error");
                    break;
                }
            }
        }
        since_0x21_ms = since_0x21_ms.saturating_add(1);

        // ── HMI simulation (optional) ─────────────────────────────────────
        if SIMULATE_HMI {
            hmi_tick += 1;
            if hmi_tick >= HMI_INTERVAL_MS as u32 {
                hmi_tick = 0;
                let (du_init, control, settings) = {
                    let s = STATE.lock().await;
                    (s.du_initialized, s.hmi_control, s.settings)
                };
                if du_init {
                    let trip_reset = TRIP_RESET_REQUESTED.swap(false, Ordering::Relaxed);
                    let payload = build_hmi_payload(control, u8::from(trip_reset), settings);
                    match can.transmit(protocol::CAN_ID_HMI_CONTROL, &payload) {
                        Ok(()) => tx_ok += 1,
                        Err(_) => {
                            tx_fail += 1;
                            if trip_reset {
                                TRIP_RESET_REQUESTED.store(true, Ordering::Relaxed);
                            }
                        }
                    }
                }
            }
        }

        // ── Diagnostics once per second ─────────────────────────────────────
        diag_tick += 1;
        if diag_tick >= 1000 {
            diag_tick = 0;
            if let Ok((tec, rec, eflg, txb0)) = can.diagnostics() {
                defmt::info!(
                    "CAN diag: tx_ok={} tx_fail={} TEC={} REC={} EFLG=0x{:02X} TXB0CTRL=0x{:02X} ms_since_0x21={}",
                    tx_ok, tx_fail, tec, rec, eflg, txb0, since_0x21_ms
                );
            }
        }

        ticker.next().await;
    }
}

// ─── Display refresh task ────────────────────────────────────────────────────

#[embassy_executor::task]
async fn display_task(
    mut display: LcdDisplay,
) {
    let mut last_state: Option<BoschState> = None;
    let mut last_distance_mode: Option<ui::DistanceMode> = None;
    let full_area = Rectangle::new(Point::zero(), Size::new(240, 240));

    let fb_mem: &mut [Rgb565; 240 * 240] = unsafe { &mut *core::ptr::addr_of_mut!(FRAMEBUFFER) };
    let mut fb = FrameBuf::new(fb_mem, 240, 240);

    match ui::clear_screen(&mut fb) {
        Ok(()) => {
            if display
                .fill_contiguous(&full_area, fb.data.iter().copied())
                .is_err()
            {
                defmt::warn!("LCD update failed");
            }
        }
        Err(_) => defmt::warn!("Framebuffer clear failed"),
    }

    loop {
        let state = {
            let guard = STATE.lock().await;
            guard.clone()
        };
        let distance_mode = ui::DistanceMode::from_index(DISTANCE_MODE.load(Ordering::Relaxed));

        if last_state.as_ref() != Some(&state) || last_distance_mode != Some(distance_mode) {
            match ui::render_with_distance_mode(&mut fb, &state, distance_mode) {
                Ok(()) => match display.fill_contiguous(&full_area, fb.data.iter().copied()) {
                    Ok(()) => {
                        last_state = Some(state);
                        last_distance_mode = Some(distance_mode);
                    }
                    Err(_) => defmt::warn!("LCD update failed"),
                },
                Err(ui::UiError::Gui) => defmt::warn!("GUI widget creation failed"),
                Err(ui::UiError::Draw(_)) => defmt::warn!("GUI rendering failed"),
            }
        }

        // Refresh scan at 20 Hz; redraw still happens only on state changes.
        Timer::after(Duration::from_millis(50)).await;
    }
}

// ─── Demo mode task (no CAN attached) ───────────────────────────────────────

async fn demo_task() {
    let mut speed_tenths: i16 = 0; // 0.1 km/h units
    let mut speed_dir: i16 = 1;
    let mut tick_100ms: u32 = 0;

    {
        let mut state = STATE.lock().await;
        state.assist_level = 2;
        state.ride_mode = protocol::RideMode::Tour;
        state.light_installed = true;
    }

    loop {
        {
            let mut s = STATE.lock().await;

            s.can_available = false;
            s.du_initialized = true;

            // Triangular waveform from 0.0 .. 35.0 km/h
            speed_tenths += speed_dir;
            if speed_tenths >= 350 {
                speed_tenths = 350;
                speed_dir = -1;
            } else if speed_tenths <= 0 {
                speed_tenths = 0;
                speed_dir = 1;
            }
            s.speed_kmh = speed_tenths as f32 / 10.0;

            tick_100ms = tick_100ms.wrapping_add(1);

            // Slow-changing synthetic metrics.
            let phase = (tick_100ms / 8) % 100;
            let soc = if phase < 50 {
                95 - phase as u8
            } else {
                45 + (phase as u8 - 50)
            };
            s.battery_bars = (soc as u16 * BARS_MAX as u16).div_ceil(100) as u8;
            s.range_km = 35 + (soc / 2);
            s.trip_m = s.trip_m.wrapping_add((1 + (speed_tenths as u32 / 70)).max(1));
            s.speed_stat_tenths = speed_tenths as u16;
            s.power_raw = ((speed_tenths as u32 * DU_POWER_MAX as u32) / 350) as u8;
            if tick_100ms.is_multiple_of(10) {
                s.op_time_s = s.op_time_s.wrapping_add(1);
            }
            s.odometer_m = s.odometer_m.wrapping_add((1 + (speed_tenths as u32 / 70)).max(1));
        }

        Timer::after(Duration::from_millis(100)).await;
    }
}
