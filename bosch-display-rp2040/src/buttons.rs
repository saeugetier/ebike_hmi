use embassy_rp::{
    gpio::Input,
    pwm::{PwmOutput, SetDutyCycle},
};
use embassy_time::{Duration, Timer};
use portable_atomic::Ordering;

use super::{DISTANCE_MODE, STATE, TRIP_RESET_REQUESTED};
use bosch_display_rp2040::{protocol::BoschState, ui};

pub(super) const BRIGHTNESS_LEVELS: [u8; 4] = [100, 50, 12, 5];

pub(super) struct ButtonInputs {
    pub(super) sw1: Input<'static>,
    pub(super) sw2: Input<'static>,
    pub(super) sw3: Input<'static>,
    pub(super) sw4: Input<'static>,
    pub(super) sw5: Input<'static>,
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

#[embassy_executor::task]
pub(super) async fn button_task(buttons: ButtonInputs, mut backlight: PwmOutput<'static>) {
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
        bosch_display_rp2040::protocol::RideMode::Eco => {
            (bosch_display_rp2040::protocol::RideMode::Sport, 2)
        }
        bosch_display_rp2040::protocol::RideMode::Sport => {
            (bosch_display_rp2040::protocol::RideMode::Speed, 3)
        }
        bosch_display_rp2040::protocol::RideMode::Speed => {
            (bosch_display_rp2040::protocol::RideMode::Tour, 4)
        }
        bosch_display_rp2040::protocol::RideMode::Tour
        | bosch_display_rp2040::protocol::RideMode::Unknown(_) => {
            (bosch_display_rp2040::protocol::RideMode::Eco, 1)
        }
    };
    state.ride_mode = mode;
    state.hmi_control = (state.hmi_control & !0x38) | (mode_id << 3);
}
