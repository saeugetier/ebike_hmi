//! Dashboard UI for the Waveshare RP2040-LCD-1.28 round display.

use core::fmt::Write as FmtWrite;

use embedded_graphics::{
    draw_target::DrawTarget,
    pixelcolor::{Rgb565, RgbColor},
    prelude::{Point, Size},
    primitives::Rectangle,
};
use embedded_gui::{
    font::FontId,
    geometry::{EdgeInsets, Rect},
    style::{Border, Style},
    GuiContext, GuiError,
};
use heapless::String;

use crate::protocol::{BatteryLayout, BoschState, RideMode, BARS_MAX};

const BLACK: Rgb565 = Rgb565::BLACK;
const GREEN: Rgb565 = Rgb565::new(0, 63, 0);
const YELLOW: Rgb565 = Rgb565::new(31, 63, 0);
const RED: Rgb565 = Rgb565::new(31, 0, 0);
const CYAN: Rgb565 = Rgb565::new(0, 63, 31);
const DARK_GRAY: Rgb565 = Rgb565::new(8, 16, 8);
const LIGHT_BLUE: Rgb565 = Rgb565::new(10, 30, 31);
const PANEL_BLUE: Rgb565 = Rgb565::new(1, 8, 10);
const PANEL_EDGE: Rgb565 = Rgb565::new(4, 18, 20);
const SOFT_WHITE: Rgb565 = Rgb565::new(24, 28, 28);

const DISPLAY_WIDTH: u32 = 240;
const DISPLAY_HEIGHT: u32 = 240;
const CENTER_X: i32 = 120;

pub enum UiError<E> {
    Gui,
    Draw(E),
}

impl<E> From<GuiError> for UiError<E> {
    fn from(_: GuiError) -> Self {
        Self::Gui
    }
}

pub fn clear_screen<D>(display: &mut D) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    display.fill_solid(
        &Rectangle::new(Point::zero(), Size::new(DISPLAY_WIDTH, DISPLAY_HEIGHT)),
        BLACK,
    )
}

/// Render the dashboard into the framebuffer.
pub fn render<D>(display: &mut D, state: &BoschState) -> Result<(), UiError<D::Error>>
where
    D: DrawTarget<Color = Rgb565>,
{
    clear_screen(display).map_err(UiError::Draw)?;

    let imperial = state.settings & 0x08 != 0;
    let speed_tenths = speed_tenths(state.speed_kmh, imperial);
    let speed = format_speed(speed_tenths);
    let speed_unit = if imperial { "mph" } else { "km/h" };
    let (battery_level, battery_label, battery_color) = battery_display(state);
    let range = format_range(state, imperial);
    let power = format_power(state);
    let odometer = format_odometer(state, imperial);
    let trip = format_trip(state, imperial);
    let battery_details = if state.battery_layout == BatteryLayout::CommunityExtended {
        Some(format_battery_details(state))
    } else {
        None
    };

    let mut gui = GuiContext::<24, 4, 8>::new(Rect::new(0, 0, DISPLAY_WIDTH, DISPLAY_HEIGHT));

    let arc_color = if state.speed_kmh > 35.0 {
        RED
    } else if state.speed_kmh > 22.0 {
        YELLOW
    } else {
        CYAN
    };
    gui.add_gauge_needle(
        Rect::new(20, 8, 200, 200),
        state.speed_kmh,
        0.0,
        50.0,
        180,
        360,
        Style::label().with_accent(arc_color),
    )?;

    add_label(
        &mut gui,
        44,
        35,
        "CAN",
        can_color(state.can_available),
        FontId::Tiny3x5,
    )?;
    add_centered_label(
        &mut gui,
        state.ride_mode.label(),
        22,
        assist_color(state.ride_mode),
        FontId::Medium4x7,
    )?;
    add_label(
        &mut gui,
        168,
        35,
        "LIGHT",
        if state.light_on { YELLOW } else { DARK_GRAY },
        FontId::Tiny3x5,
    )?;

    add_centered_label(
        &mut gui,
        speed.as_str(),
        66,
        speed_color(state),
        FontId::Vector(3),
    )?;
    add_centered_label(&mut gui, speed_unit, 105, LIGHT_BLUE, FontId::Medium4x7)?;

    add_label(&mut gui, 39, 121, "BAT", LIGHT_BLUE, FontId::Tiny3x5)?;
    gui.add_progress_bar(
        Rect::new(76, 120, 88, 9),
        battery_level,
        Style::progress()
            .with_bg(PANEL_BLUE)
            .with_gradient(None)
            .with_foreground(battery_color)
            .with_accent(battery_color)
            .with_border(Border::one(PANEL_EDGE))
            .with_corner_radius(2)
            .with_padding(EdgeInsets::all(1)),
    )?;
    add_label(
        &mut gui,
        171,
        121,
        battery_label.as_str(),
        battery_color,
        FontId::Tiny3x5,
    )?;

    add_card(&mut gui, Rect::new(28, 141, 88, 35))?;
    add_card(&mut gui, Rect::new(124, 141, 88, 35))?;
    add_card(&mut gui, Rect::new(28, 184, 88, 38))?;
    add_card(&mut gui, Rect::new(124, 184, 88, 38))?;

    add_label(&mut gui, 36, 147, "RANGE", LIGHT_BLUE, FontId::Tiny3x5)?;
    add_label(
        &mut gui,
        36,
        159,
        range.as_str(),
        SOFT_WHITE,
        FontId::Vector(1),
    )?;

    add_label(&mut gui, 132, 147, "POWER", LIGHT_BLUE, FontId::Tiny3x5)?;
    add_label(
        &mut gui,
        132,
        159,
        power.as_str(),
        SOFT_WHITE,
        FontId::Vector(1),
    )?;

    add_label(&mut gui, 36, 190, "ODO", LIGHT_BLUE, FontId::Tiny3x5)?;
    add_label(
        &mut gui,
        36,
        202,
        odometer.as_str(),
        SOFT_WHITE,
        FontId::Medium4x7,
    )?;

    add_label(&mut gui, 132, 190, "TRIP", LIGHT_BLUE, FontId::Tiny3x5)?;
    add_label(
        &mut gui,
        132,
        202,
        trip.as_str(),
        SOFT_WHITE,
        FontId::Medium4x7,
    )?;

    if let Some(battery_details) = battery_details.as_ref() {
        add_centered_label(
            &mut gui,
            battery_details.as_str(),
            228,
            LIGHT_BLUE,
            FontId::Tiny3x5,
        )?;
    }

    gui.render(display).map_err(UiError::Draw)
}

fn add_card<const NODES: usize, const EVENTS: usize, const DIRTY: usize>(
    gui: &mut GuiContext<'_, NODES, EVENTS, DIRTY>,
    rect: Rect,
) -> Result<(), GuiError> {
    gui.add_panel(
        rect,
        Style::panel()
            .with_bg(PANEL_BLUE)
            .with_gradient(None)
            .with_border(Border::one(PANEL_EDGE))
            .with_corner_radius(5)
            .with_shadow(None)
            .with_padding(EdgeInsets::all(4)),
    )?;
    Ok(())
}

fn add_centered_label<'a, const NODES: usize, const EVENTS: usize, const DIRTY: usize>(
    gui: &mut GuiContext<'a, NODES, EVENTS, DIRTY>,
    text: &'a str,
    y: i32,
    color: Rgb565,
    font: FontId,
) -> Result<(), GuiError> {
    let width = text.len() as u32 * font.advance();
    add_label(gui, CENTER_X - width as i32 / 2, y, text, color, font)
}

fn add_label<'a, const NODES: usize, const EVENTS: usize, const DIRTY: usize>(
    gui: &mut GuiContext<'a, NODES, EVENTS, DIRTY>,
    x: i32,
    y: i32,
    text: &'a str,
    color: Rgb565,
    font: FontId,
) -> Result<(), GuiError> {
    gui.add_label(
        Rect::new(x, y, text.len() as u32 * font.advance(), font.line_height()),
        text,
        label_style(color, font),
    )?;
    Ok(())
}

fn label_style(color: Rgb565, font: FontId) -> Style {
    Style::label().with_text(color).with_font_id(font)
}

fn speed_tenths(speed_kmh: f32, imperial: bool) -> u16 {
    let metric_tenths = (speed_kmh.max(0.0) * 10.0 + 0.5) as u32;
    let tenths = if imperial {
        metric_tenths * 6214 / 10_000
    } else {
        metric_tenths
    };
    tenths.min(999) as u16
}

fn format_speed(speed_tenths: u16) -> String<8> {
    let mut value = String::new();
    write!(value, "{:02}.{}", speed_tenths / 10, speed_tenths % 10).ok();
    value
}

fn format_range(state: &BoschState, imperial: bool) -> String<16> {
    let mut value = String::new();
    if imperial {
        write!(value, "{:.1} mi", state.range_km as f32 * 0.6214).ok();
    } else {
        write!(value, "{} km", state.range_km).ok();
    }
    value
}

fn format_power(state: &BoschState) -> String<8> {
    let mut value = String::new();
    write!(value, "{}%", state.power_pct()).ok();
    value
}

fn format_odometer(state: &BoschState, imperial: bool) -> String<16> {
    let mut value = String::new();
    if imperial {
        write!(value, "{:.1} mi", state.odometer_km() * 0.6214).ok();
    } else {
        write!(value, "{} km", state.odometer_km() as u32).ok();
    }
    value
}

fn format_trip(state: &BoschState, imperial: bool) -> String<16> {
    let mut value = String::new();
    if imperial {
        write!(value, "{:.1} mi", state.trip_km() * 0.6214).ok();
    } else {
        write!(value, "{:.1} km", state.trip_km()).ok();
    }
    value
}

fn format_battery_details(state: &BoschState) -> String<24> {
    let mut value = String::new();
    write!(
        value,
        "{}V {:.1}Ah {:+}C",
        state.battery_voltage,
        state.battery_capacity_dah as f32 / 10.0,
        state.battery_temp
    )
    .ok();
    value
}

fn battery_display(state: &BoschState) -> (f32, String<12>, Rgb565) {
    match state.battery_layout {
        BatteryLayout::CommunityExtended => {
            let soc = state.battery_soc.min(100);
            (soc as f32 / 100.0, format_soc(soc), soc_color(soc))
        }
        BatteryLayout::FirmwareGauge if state.battery_bars <= BARS_MAX => {
            let bars = state.battery_bars;
            (
                bars as f32 / BARS_MAX as f32,
                format_bars(bars),
                bars_color(bars),
            )
        }
        BatteryLayout::FirmwareGauge => (0.0, format_unknown_battery(), DARK_GRAY),
    }
}

fn format_soc(soc: u8) -> String<12> {
    let mut label = String::new();
    write!(label, "{}%", soc).ok();
    label
}

fn format_bars(bars: u8) -> String<12> {
    let mut label = String::new();
    write!(label, "{}/5", bars).ok();
    label
}

fn format_unknown_battery() -> String<12> {
    let mut label = String::new();
    label.push_str("--").ok();
    label
}

fn speed_color(state: &BoschState) -> Rgb565 {
    if state.speed_kmh > 0.0 {
        SOFT_WHITE
    } else {
        DARK_GRAY
    }
}

fn can_color(available: bool) -> Rgb565 {
    if available {
        GREEN
    } else {
        RED
    }
}

fn assist_color(mode: RideMode) -> Rgb565 {
    match mode {
        RideMode::Eco | RideMode::Tour => GREEN,
        RideMode::Sport => YELLOW,
        RideMode::Speed => RED,
        RideMode::Unknown(_) => DARK_GRAY,
    }
}

fn bars_color(bars: u8) -> Rgb565 {
    if bars <= 1 {
        RED
    } else if bars <= 3 {
        YELLOW
    } else {
        GREEN
    }
}

fn soc_color(soc: u8) -> Rgb565 {
    if soc > 40 {
        GREEN
    } else if soc > 15 {
        YELLOW
    } else {
        RED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_conversion_rounds_and_clamps() {
        assert_eq!(speed_tenths(25.04, false), 250);
        assert_eq!(speed_tenths(25.06, false), 251);
        assert_eq!(speed_tenths(-1.0, false), 0);
        assert_eq!(speed_tenths(100.0, false), 999);
        assert_eq!(speed_tenths(10.0, true), 62);
    }

    #[test]
    fn formats_speed_and_distances_in_both_unit_systems() {
        let mut state = BoschState::new();
        state.range_km = 50;
        state.odometer_m = 123_456;
        state.trip_m = 12_340;

        assert_eq!(format_speed(251).as_str(), "25.1");
        assert_eq!(format_range(&state, false).as_str(), "50 km");
        assert_eq!(format_range(&state, true).as_str(), "31.1 mi");
        assert_eq!(format_odometer(&state, false).as_str(), "123 km");
        assert_eq!(format_odometer(&state, true).as_str(), "76.7 mi");
        assert_eq!(format_trip(&state, false).as_str(), "12.3 km");
        assert_eq!(format_trip(&state, true).as_str(), "7.7 mi");
    }

    #[test]
    fn displays_battery_gauge_and_extended_soc_correctly() {
        let mut state = BoschState::new();
        state.battery_bars = 4;
        let (level, label, color) = battery_display(&state);
        assert_eq!(level, 0.8);
        assert_eq!(label.as_str(), "4/5");
        assert_eq!(color, GREEN);

        state.battery_bars = BARS_MAX + 1;
        let (level, label, color) = battery_display(&state);
        assert_eq!(level, 0.0);
        assert_eq!(label.as_str(), "--");
        assert_eq!(color, DARK_GRAY);

        state.battery_layout = BatteryLayout::CommunityExtended;
        state.battery_soc = 40;
        let (level, label, color) = battery_display(&state);
        assert_eq!(level, 0.4);
        assert_eq!(label.as_str(), "40%");
        assert_eq!(color, YELLOW);
    }

    #[test]
    fn formats_power_and_battery_details() {
        let mut state = BoschState::new();
        state.power_raw = 12;
        state.battery_voltage = 36;
        state.battery_capacity_dah = 75;
        state.battery_temp = -3;

        assert_eq!(format_power(&state).as_str(), "50%");
        assert_eq!(format_battery_details(&state).as_str(), "36V 7.5Ah -3C");
    }
}
