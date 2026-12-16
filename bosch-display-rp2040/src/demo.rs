use embassy_time::{Duration, Timer};

use super::STATE;
use bosch_display_rp2040::protocol::{self, BARS_MAX, DU_POWER_MAX};

pub(super) async fn demo_task() {
    let mut speed_tenths: i16 = 0;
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
            let mut state = STATE.lock().await;
            state.can_available = false;
            state.du_initialized = true;

            speed_tenths += speed_dir;
            if speed_tenths >= 350 {
                speed_tenths = 350;
                speed_dir = -1;
            } else if speed_tenths <= 0 {
                speed_tenths = 0;
                speed_dir = 1;
            }
            state.speed_kmh = speed_tenths as f32 / 10.0;

            tick_100ms = tick_100ms.wrapping_add(1);
            let phase = (tick_100ms / 8) % 100;
            let soc = if phase < 50 {
                95 - phase as u8
            } else {
                45 + (phase as u8 - 50)
            };
            state.battery_bars = (soc as u16 * BARS_MAX as u16).div_ceil(100) as u8;
            state.range_km = 35 + (soc / 2);
            state.trip_m = state
                .trip_m
                .wrapping_add((1 + (speed_tenths as u32 / 70)).max(1));
            state.speed_stat_tenths = speed_tenths as u16;
            state.power_raw = ((speed_tenths as u32 * DU_POWER_MAX as u32) / 350) as u8;
            if tick_100ms.is_multiple_of(10) {
                state.op_time_s = state.op_time_s.wrapping_add(1);
            }
            state.odometer_m = state
                .odometer_m
                .wrapping_add((1 + (speed_tenths as u32 / 70)).max(1));
        }

        Timer::after(Duration::from_millis(100)).await;
    }
}
