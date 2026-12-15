use embedded_graphics::{pixelcolor::Rgb565, prelude::Size};
use embedded_graphics_simulator::{
    sdl2::Keycode, OutputSettingsBuilder, SimulatorDisplay, SimulatorEvent, Window,
};

use bosch_display_rp2040::{
    protocol::{BatteryLayout, BoschState, RideMode, BARS_MAX},
    ui::{self, DistanceMode, UiError},
};

fn main() -> Result<(), &'static str> {
    let mut display = SimulatorDisplay::<Rgb565>::new(Size::new(240, 240));
    let output_settings = OutputSettingsBuilder::new().scale(3).build();
    let mut window = Window::new("Bosch e-bike display preview", &output_settings);
    let mut state = demo_state();
    let mut distance_mode = DistanceMode::Trip;

    redraw(&mut display, &state, distance_mode)?;

    loop {
        window.update(&display);
        let mut changed = false;

        for event in window.events() {
            match event {
                SimulatorEvent::Quit => return Ok(()),
                SimulatorEvent::KeyDown { keycode, .. } => match keycode {
                    Keycode::Escape | Keycode::Q => return Ok(()),
                    Keycode::Left => {
                        state.speed_kmh = (state.speed_kmh - 1.0).max(0.0);
                        state.speed_stat_tenths = (state.speed_kmh * 10.0 + 0.5) as u16;
                        changed = true;
                    }
                    Keycode::Right => {
                        state.speed_kmh = (state.speed_kmh + 1.0).min(50.0);
                        state.speed_stat_tenths = (state.speed_kmh * 10.0 + 0.5) as u16;
                        changed = true;
                    }
                    Keycode::Up => {
                        state.battery_bars = (state.battery_bars + 1).min(BARS_MAX);
                        changed = true;
                    }
                    Keycode::Down => {
                        state.battery_bars = state.battery_bars.saturating_sub(1);
                        changed = true;
                    }
                    Keycode::M => {
                        state.ride_mode = next_mode(state.ride_mode);
                        state.assist_level = state.assist_level.clamp(1, 3);
                        changed = true;
                    }
                    Keycode::O => {
                        state.assist_level = 0;
                        changed = true;
                    }
                    Keycode::PageUp => {
                        state.assist_level = (state.assist_level + 1).min(3);
                        changed = true;
                    }
                    Keycode::PageDown => {
                        state.assist_level = state.assist_level.saturating_sub(1);
                        changed = true;
                    }
                    Keycode::T => {
                        distance_mode = distance_mode.next(&state);
                        changed = true;
                    }
                    Keycode::F => {
                        state.drive_unit_faults[0] = if state.drive_unit_faults[0] == 0 {
                            0x21
                        } else {
                            0
                        };
                        changed = true;
                    }
                    Keycode::B => {
                        state.battery_faults[0] = if state.battery_faults[0] == 0 {
                            0x31
                        } else {
                            0
                        };
                        changed = true;
                    }
                    Keycode::I => {
                        state.settings ^= 0x08;
                        changed = true;
                    }
                    Keycode::C => {
                        state.can_available = !state.can_available;
                        changed = true;
                    }
                    Keycode::L => {
                        state.light_on = !state.light_on;
                        changed = true;
                    }
                    _ => {}
                },
                _ => {}
            }
        }

        if changed {
            redraw(&mut display, &state, distance_mode)?;
        }
    }
}

fn demo_state() -> BoschState {
    let mut state = BoschState::new();
    state.can_available = false;
    state.du_initialized = true;
    state.speed_kmh = 24.0;
    state.odometer_m = 123_456_000;
    state.trip_m = 22_123_800;
    state.range_km = 65;
    state.speed_stat_tenths = 216;
    state.battery_layout = BatteryLayout::FirmwareGauge;
    state.battery_bars = 4;
    state.assist_level = 2;
    state.ride_mode = RideMode::Tour;
    state.light_installed = true;
    state.light_on = true;
    state
}

fn next_mode(mode: RideMode) -> RideMode {
    match mode {
        RideMode::Eco => RideMode::Sport,
        RideMode::Sport => RideMode::Speed,
        RideMode::Speed => RideMode::Tour,
        RideMode::Tour | RideMode::Unknown(_) => RideMode::Eco,
    }
}

fn redraw(
    display: &mut SimulatorDisplay<Rgb565>,
    state: &BoschState,
    distance_mode: DistanceMode,
) -> Result<(), &'static str> {
    match ui::render_with_distance_mode(display, state, distance_mode) {
        Ok(()) => Ok(()),
        Err(UiError::Gui) => Err("dashboard widget creation failed"),
        Err(UiError::Draw(error)) => match error {},
    }
}
