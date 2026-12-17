//! Dashboard UI for the Waveshare RP2040-LCD-1.28 round display.

use core::fmt::Write as FmtWrite;

use embedded_graphics::{
    draw_target::DrawTarget,
    pixelcolor::{Rgb565, RgbColor},
    prelude::{Point, Size},
    primitives::{Circle, Line, Primitive, PrimitiveStyle, Rectangle},
    Drawable,
};
use embedded_gui::{font::FontId, geometry::Rect, style::Style, GuiContext, GuiError};
use heapless::String;
#[cfg(all(not(test), any(target_arch = "arm", not(feature = "simulator"))))]
use micromath::F32Ext;

use crate::protocol::{BatteryLayout, BoschState, RideMode, BARS_MAX};

const BLACK: Rgb565 = Rgb565::BLACK;
const GREEN: Rgb565 = Rgb565::new(0, 63, 0);
const YELLOW: Rgb565 = Rgb565::new(31, 63, 0);
const RED: Rgb565 = Rgb565::new(31, 0, 0);
const CYAN: Rgb565 = Rgb565::new(0, 63, 31);
const DARK_GRAY: Rgb565 = Rgb565::new(8, 16, 8);
const LIGHT_BLUE: Rgb565 = Rgb565::new(10, 30, 31);
const SOFT_WHITE: Rgb565 = Rgb565::WHITE;
const DIVIDER: Rgb565 = Rgb565::new(4, 12, 15);

const DISPLAY_WIDTH: u32 = 240;
const DISPLAY_HEIGHT: u32 = 240;
const CENTER_X: i32 = 120;
const DIAL_CENTER: Point = Point::new(120, 120);
const DIAL_RADIUS: u32 = 110;
const PROGRESS_RADIUS: u32 = 92;
const NEEDLE_PIVOT: Point = DIAL_CENTER;
const NEEDLE_LENGTH: f32 = 94.0;
const SPEED_READOUT_CENTER_Y: i32 = 78;
const MODE_CENTERS: [i32; 4] = [40, 82, 158, 200];

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum DistanceMode {
    Trip,
    Total,
    Range,
}

impl DistanceMode {
    pub fn from_index(index: u8) -> Self {
        match index {
            1 => Self::Total,
            2 => Self::Range,
            _ => Self::Trip,
        }
    }

    pub fn next(self, state: &BoschState) -> Self {
        if active_fault(state).is_some() {
            return self;
        }
        match self {
            Self::Trip => Self::Total,
            Self::Total => Self::Range,
            Self::Range => Self::Trip,
        }
    }

    pub fn reset_trip_if_visible(self, state: &mut BoschState) -> bool {
        if self != Self::Trip || active_fault(state).is_some() {
            return false;
        }
        state.trip_m = 0;
        true
    }
}

pub fn active_fault(state: &BoschState) -> Option<(&'static str, u8)> {
    state
        .drive_unit_faults
        .iter()
        .copied()
        .find(|code| *code != 0)
        .map(|code| ("DU", code))
        .or_else(|| {
            state
                .battery_faults
                .iter()
                .copied()
                .find(|code| *code != 0)
                .map(|code| ("BAT", code))
        })
}

pub enum UiError<E> {
    Gui,
    Draw(E),
}

struct DistancePanelLabels<'a> {
    mode: DistanceMode,
    trip_value: &'a str,
    trip_unit_x: i32,
    average_speed: &'a str,
    total_distance: &'a str,
    range: &'a str,
    distance_unit: &'a str,
    speed_unit: &'a str,
    fault: Option<(&'a str, &'a str)>,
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
    render_with_distance_mode(display, state, DistanceMode::Trip)
}

pub fn render_with_distance_mode<D>(
    display: &mut D,
    state: &BoschState,
    distance_mode: DistanceMode,
) -> Result<(), UiError<D::Error>>
where
    D: DrawTarget<Color = Rgb565>,
{
    clear_screen(display).map_err(UiError::Draw)?;

    let imperial = state.settings & 0x08 != 0;
    let speed_tenths = speed_tenths(state.speed_kmh, imperial);
    let speed = format_speed(speed_tenths);
    let speed_unit = if imperial { "mph" } else { "km/h" };
    let (battery_level, _, battery_color) = battery_display(state);
    let demo_mode = !state.can_available;
    let active_mode = active_mode_index(state);
    let trip_value = format_distance_value(state.trip_km(), imperial);
    let trip_unit_x = 23 + trip_value.len() as i32 * FontId::Vector(2).advance() as i32 + 4;
    let average_speed_value = format_speed_value(state.speed_stat_kmh(), imperial);
    let total_distance = format_odometer_value(state, imperial);
    let distance_unit = if imperial { "mi" } else { "km" };
    let mut range_value = String::<12>::new();
    if imperial {
        write!(range_value, "{:.1}", state.range_km as f32 * 0.6214).ok();
    } else {
        write!(range_value, "{}", state.range_km).ok();
    }
    let fault = active_fault(state);
    let mut fault_label = String::<16>::new();
    let mut fault_code = String::<8>::new();
    if let Some((source, code)) = fault {
        write!(fault_label, "{} ERROR", source).ok();
        write!(fault_code, "0x{:02X}", code).ok();
    }

    let panel_labels = DistancePanelLabels {
        mode: distance_mode,
        trip_value: trip_value.as_str(),
        trip_unit_x,
        average_speed: average_speed_value.as_str(),
        total_distance: total_distance.as_str(),
        range: range_value.as_str(),
        distance_unit,
        speed_unit,
        fault: fault.map(|_| (fault_label.as_str(), fault_code.as_str())),
    };
    let mut gui = GuiContext::<40, 4, 32>::new(Rect::new(0, 0, DISPLAY_WIDTH, DISPLAY_HEIGHT));

    add_speedometer_labels(&mut gui, speed.as_str(), speed_unit, imperial, demo_mode)?;
    add_distance_panel_labels(&mut gui, &panel_labels)?;
    add_assist_labels(&mut gui, state, active_mode)?;
    gui.render(display).map_err(UiError::Draw)?;
    draw_dashboard_art(
        display,
        state.speed_kmh,
        state.light_on,
        distance_mode == DistanceMode::Trip && fault.is_none(),
        active_mode,
        battery_level,
        battery_color,
    )
    .map_err(UiError::Draw)
}

fn add_speedometer_labels<'a, const NODES: usize, const EVENTS: usize, const DIRTY: usize>(
    gui: &mut GuiContext<'a, NODES, EVENTS, DIRTY>,
    speed: &'a str,
    speed_unit: &'a str,
    imperial: bool,
    demo_mode: bool,
) -> Result<(), GuiError> {
    if demo_mode {
        add_label(gui, 64, 106, "DEMO", YELLOW, FontId::Medium4x7)?;
    }

    let speed_font = FontId::Vector(3);
    add_centered_label(
        gui,
        speed,
        SPEED_READOUT_CENTER_Y - speed_font.line_height() as i32 / 2,
        SOFT_WHITE,
        speed_font,
    )?;
    add_centered_label(gui, speed_unit, 105, LIGHT_BLUE, FontId::Medium4x7)?;

    let tick_labels = if imperial {
        ["0", "6", "12", "19", "25", "31"]
    } else {
        ["0", "10", "20", "30", "40", "50"]
    };
    for (tick, label) in tick_labels.iter().enumerate() {
        let kmh = tick * 10;
        let angle = 180.0 + kmh as f32 / 50.0 * 180.0;
        let point = polar(DIAL_CENTER, 83, angle);
        add_centered_label_at(
            gui,
            point.x,
            point.y - FontId::Medium4x7.line_height() as i32 / 2,
            label,
            SOFT_WHITE,
            FontId::Medium4x7,
        )?;
    }
    Ok(())
}

fn add_distance_panel_labels<'a, const NODES: usize, const EVENTS: usize, const DIRTY: usize>(
    gui: &mut GuiContext<'a, NODES, EVENTS, DIRTY>,
    labels: &DistancePanelLabels<'a>,
) -> Result<(), GuiError> {
    if let Some((title, code)) = labels.fault {
        add_centered_label(gui, title, 140, RED, FontId::Medium4x7)?;
        return add_centered_label(gui, code, 149, RED, FontId::Vector(2));
    }

    match labels.mode {
        DistanceMode::Trip => {
            add_label(gui, 23, 140, "TRIP", LIGHT_BLUE, FontId::Medium4x7)?;
            add_label(
                gui,
                23,
                149,
                labels.trip_value,
                SOFT_WHITE,
                FontId::Vector(2),
            )?;
            add_label(
                gui,
                labels.trip_unit_x,
                163,
                labels.distance_unit,
                LIGHT_BLUE,
                FontId::Medium4x7,
            )?;
            add_label(gui, 128, 140, "Ø SPEED", LIGHT_BLUE, FontId::Medium4x7)?;
            add_label(
                gui,
                128,
                149,
                labels.average_speed,
                SOFT_WHITE,
                FontId::Vector(2),
            )?;
            add_label(
                gui,
                193,
                163,
                labels.speed_unit,
                LIGHT_BLUE,
                FontId::Medium4x7,
            )?;
        }
        DistanceMode::Total | DistanceMode::Range => {
            let (title, distance) = match labels.mode {
                DistanceMode::Total => ("TOTAL", labels.total_distance),
                DistanceMode::Range => ("RANGE", labels.range),
                DistanceMode::Trip => unreachable!(),
            };
            add_centered_label(gui, title, 140, LIGHT_BLUE, FontId::Medium4x7)?;
            let number_width = distance.len() as i32 * FontId::Vector(2).advance() as i32;
            let unit_width = labels.distance_unit.len() as i32 * FontId::Medium4x7.advance() as i32;
            let start_x = CENTER_X - (number_width + 4 + unit_width) / 2;
            add_label(gui, start_x, 149, distance, SOFT_WHITE, FontId::Vector(2))?;
            add_label(
                gui,
                start_x + number_width + 4,
                163,
                labels.distance_unit,
                LIGHT_BLUE,
                FontId::Medium4x7,
            )?;
        }
    }
    Ok(())
}

fn add_assist_labels<'a, const NODES: usize, const EVENTS: usize, const DIRTY: usize>(
    gui: &mut GuiContext<'a, NODES, EVENTS, DIRTY>,
    state: &BoschState,
    active_mode: Option<usize>,
) -> Result<(), GuiError> {
    let mode_names = ["ECO", "SPORT", "SPEED", "TOUR"];
    let level_labels = ["0", "1", "2", "3"];
    for index in 0..mode_names.len() {
        let color = if active_mode == Some(index) {
            CYAN
        } else {
            DARK_GRAY
        };
        add_centered_label_at(
            gui,
            MODE_CENTERS[index],
            181,
            mode_names[index],
            color,
            FontId::Medium4x7,
        )?;
    }
    add_centered_label_at(
        gui,
        CENTER_X,
        177,
        level_labels[state.assist_level.min(3) as usize],
        SOFT_WHITE,
        FontId::Vector(2),
    )
}

fn draw_dashboard_art<D>(
    display: &mut D,
    speed_kmh: f32,
    light_on: bool,
    show_trip_separator: bool,
    active_mode: Option<usize>,
    battery_level: f32,
    battery_color: Rgb565,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    draw_gradient_arc(display, speed_kmh)?;

    for tick in 0..=25 {
        let kmh = tick * 2;
        let major = kmh % 10 == 0;
        let angle = 180.0 + kmh as f32 / 50.0 * 180.0;
        let outer = polar(DIAL_CENTER, DIAL_RADIUS, angle);
        let inner = polar(DIAL_CENTER, DIAL_RADIUS - if major { 9 } else { 4 }, angle);
        draw_line(
            display,
            inner,
            outer,
            if major { SOFT_WHITE } else { LIGHT_BLUE },
            if major { 2 } else { 1 },
        )?;
    }

    let needle_target = needle_tip(speed_kmh);
    draw_line(display, NEEDLE_PIVOT, needle_target, SOFT_WHITE, 3)?;
    Circle::new(Point::new(NEEDLE_PIVOT.x - 4, NEEDLE_PIVOT.y - 4), 8)
        .into_styled(PrimitiveStyle::with_fill(CYAN))
        .draw(display)?;
    Circle::new(Point::new(NEEDLE_PIVOT.x - 2, NEEDLE_PIVOT.y - 2), 4)
        .into_styled(PrimitiveStyle::with_fill(SOFT_WHITE))
        .draw(display)?;

    if light_on {
        draw_headlight_icon(display)?;
    }

    draw_line(
        display,
        Point::new(16, 137),
        Point::new(224, 137),
        DIVIDER,
        1,
    )?;
    if show_trip_separator {
        draw_line(
            display,
            Point::new(120, 140),
            Point::new(120, 172),
            DIVIDER,
            1,
        )?;
    }
    draw_line(
        display,
        Point::new(16, 175),
        Point::new(224, 175),
        DIVIDER,
        1,
    )?;
    draw_line(
        display,
        Point::new(30, 205),
        Point::new(210, 205),
        DIVIDER,
        1,
    )?;

    if let Some(active_mode) = active_mode {
        let mode_center = MODE_CENTERS[active_mode];
        draw_line(
            display,
            Point::new(mode_center - 10, 197),
            Point::new(mode_center + 10, 197),
            CYAN,
            2,
        )?;
    }

    draw_battery(display, battery_level, battery_color)
}

fn draw_headlight_icon<D>(display: &mut D) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    Circle::new(Point::new(151, 106), 8)
        .into_styled(PrimitiveStyle::with_stroke(YELLOW, 2))
        .draw(display)?;
    draw_line(
        display,
        Point::new(160, 107),
        Point::new(166, 104),
        YELLOW,
        1,
    )?;
    draw_line(
        display,
        Point::new(160, 110),
        Point::new(168, 110),
        YELLOW,
        1,
    )?;
    draw_line(
        display,
        Point::new(160, 113),
        Point::new(166, 116),
        YELLOW,
        1,
    )
}

fn draw_gradient_arc<D>(display: &mut D, speed_kmh: f32) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    const SEGMENTS: i32 = 48;

    for segment in 0..SEGMENTS {
        let start = 180.0 + segment as f32 / SEGMENTS as f32 * 180.0;
        let end = 180.0 + (segment + 1) as f32 / SEGMENTS as f32 * 180.0;
        draw_line(
            display,
            polar(DIAL_CENTER, PROGRESS_RADIUS, start),
            polar(DIAL_CENTER, PROGRESS_RADIUS, end),
            DARK_GRAY,
            3,
        )?;
    }

    let progress = (speed_kmh.clamp(0.0, 50.0) / 50.0) * SEGMENTS as f32;
    for segment in 0..(progress.ceil() as i32) {
        let start = 180.0 + segment as f32 / SEGMENTS as f32 * 180.0;
        let end_fraction = ((segment + 1) as f32 / SEGMENTS as f32).min(progress / SEGMENTS as f32);
        let end = 180.0 + end_fraction * 180.0;
        draw_line(
            display,
            polar(DIAL_CENTER, PROGRESS_RADIUS, start),
            polar(DIAL_CENTER, PROGRESS_RADIUS, end),
            speed_arc_color((segment as f32 + 0.5) / SEGMENTS as f32),
            3,
        )?;
    }
    Ok(())
}

fn speed_arc_color(position: f32) -> Rgb565 {
    let position = position.clamp(0.0, 1.0);
    Rgb565::new((position * 31.0) as u8, ((1.0 - position) * 63.0) as u8, 0)
}

fn needle_tip(speed_kmh: f32) -> Point {
    let angle =
        (180.0 + speed_kmh.clamp(0.0, 50.0) / 50.0 * 180.0) * (core::f32::consts::PI / 180.0);
    Point::new(
        NEEDLE_PIVOT.x + (NEEDLE_LENGTH * angle.cos()) as i32,
        NEEDLE_PIVOT.y + (NEEDLE_LENGTH * angle.sin()) as i32,
    )
}

fn polar(center: Point, radius: u32, angle_degrees: f32) -> Point {
    let radians = angle_degrees * (core::f32::consts::PI / 180.0);
    Point::new(
        center.x + (radius as f32 * radians.cos()) as i32,
        center.y + (radius as f32 * radians.sin()) as i32,
    )
}

fn draw_line<D>(
    display: &mut D,
    start: Point,
    end: Point,
    color: Rgb565,
    width: u32,
) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    Line::new(start, end)
        .into_styled(PrimitiveStyle::with_stroke(color, width))
        .draw(display)
}

fn draw_battery<D>(display: &mut D, level: f32, color: Rgb565) -> Result<(), D::Error>
where
    D: DrawTarget<Color = Rgb565>,
{
    Rectangle::new(Point::new(84, 211), Size::new(68, 15))
        .into_styled(PrimitiveStyle::with_stroke(SOFT_WHITE, 2))
        .draw(display)?;
    Rectangle::new(Point::new(152, 215), Size::new(4, 7))
        .into_styled(PrimitiveStyle::with_fill(SOFT_WHITE))
        .draw(display)?;

    let filled = (level.clamp(0.0, 1.0) * 5.0 + 0.5) as u8;
    for index in 0..5 {
        let cell_color = if index < filled { color } else { DARK_GRAY };
        Rectangle::new(Point::new(88 + index as i32 * 12, 214), Size::new(11, 9))
            .into_styled(PrimitiveStyle::with_fill(cell_color))
            .draw(display)?;
    }
    Ok(())
}

fn add_centered_label<'a, const NODES: usize, const EVENTS: usize, const DIRTY: usize>(
    gui: &mut GuiContext<'a, NODES, EVENTS, DIRTY>,
    text: &'a str,
    y: i32,
    color: Rgb565,
    font: FontId,
) -> Result<(), GuiError> {
    add_centered_label_at(gui, CENTER_X, y, text, color, font)
}

fn add_centered_label_at<'a, const NODES: usize, const EVENTS: usize, const DIRTY: usize>(
    gui: &mut GuiContext<'a, NODES, EVENTS, DIRTY>,
    center_x: i32,
    y: i32,
    text: &'a str,
    color: Rgb565,
    font: FontId,
) -> Result<(), GuiError> {
    let width = text.len() as u32 * font.advance();
    add_label(gui, center_x - width as i32 / 2, y, text, color, font)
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

#[cfg(test)]
fn format_speed_with_unit(speed_kmh: f32, imperial: bool) -> String<16> {
    let mut value = String::new();
    let speed = format_speed_value(speed_kmh, imperial);
    write!(
        value,
        "{} {}",
        speed.as_str(),
        if imperial { "mph" } else { "km/h" }
    )
    .ok();
    value
}

fn format_speed_value(speed_kmh: f32, imperial: bool) -> String<8> {
    format_speed(speed_tenths(speed_kmh, imperial))
}

fn format_distance_value(distance_km: f32, imperial: bool) -> String<8> {
    let mut value = String::new();
    let distance = if imperial {
        distance_km * 0.6214
    } else {
        distance_km
    };
    if distance >= 1000.0 {
        write!(value, "{}", distance as u32).ok();
    } else {
        write!(value, "{:.1}", distance).ok();
    }
    value
}

fn active_mode_index(state: &BoschState) -> Option<usize> {
    if state.assist_level == 0 {
        return None;
    }
    match state.ride_mode {
        RideMode::Eco => Some(0),
        RideMode::Sport => Some(1),
        RideMode::Speed => Some(2),
        RideMode::Tour => Some(3),
        RideMode::Unknown(_) => None,
    }
}

fn format_odometer_value(state: &BoschState, imperial: bool) -> String<12> {
    let mut value = String::new();
    if imperial {
        write!(value, "{:.1}", state.odometer_km() * 0.6214).ok();
    } else {
        write!(value, "{}", state.odometer_km() as u32).ok();
    }
    value
}

#[cfg(test)]
fn format_odometer(state: &BoschState, imperial: bool) -> String<16> {
    let mut value = String::new();
    if imperial {
        write!(value, "{:.1} mi", state.odometer_km() * 0.6214).ok();
    } else {
        write!(value, "{} km", state.odometer_km() as u32).ok();
    }
    value
}

#[cfg(test)]
fn format_trip(state: &BoschState, imperial: bool) -> String<16> {
    let mut value = String::new();
    if imperial {
        write!(value, "{:.1} mi", state.trip_km() * 0.6214).ok();
    } else {
        write!(value, "{:.1} km", state.trip_km()).ok();
    }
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
            let percent = bars * (100 / BARS_MAX);
            (
                bars as f32 / BARS_MAX as f32,
                format_soc(percent),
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

fn format_unknown_battery() -> String<12> {
    let mut label = String::new();
    label.push_str("--").ok();
    label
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
    fn trip_reset_requires_visible_trip_without_faults() {
        let mut state = BoschState::new();
        for mode in [DistanceMode::Total, DistanceMode::Range] {
            state.trip_m = 12_345;
            assert!(!mode.reset_trip_if_visible(&mut state));
            assert_eq!(state.trip_m, 12_345);
        }
        for battery_fault in [false, true] {
            state.trip_m = 12_345;
            if battery_fault {
                state.drive_unit_faults[0] = 0;
                state.battery_faults[0] = 2;
            } else {
                state.drive_unit_faults[0] = 1;
            }
            assert!(!DistanceMode::Trip.reset_trip_if_visible(&mut state));
            assert_eq!(state.trip_m, 12_345);
        }
        state.battery_faults[0] = 0;
        assert!(DistanceMode::Trip.reset_trip_if_visible(&mut state));
        assert_eq!(state.trip_m, 0);
    }
    use core::convert::Infallible;
    use embedded_graphics::{prelude::OriginDimensions, Pixel};

    struct DistancePanelProbe {
        separator: Rgb565,
        error_pixels: usize,
    }

    impl OriginDimensions for DistancePanelProbe {
        fn size(&self) -> Size {
            Size::new(DISPLAY_WIDTH, DISPLAY_HEIGHT)
        }
    }

    impl DrawTarget for DistancePanelProbe {
        type Color = Rgb565;
        type Error = Infallible;

        fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
        where
            I: IntoIterator<Item = Pixel<Self::Color>>,
        {
            for Pixel(point, color) in pixels {
                if point == Point::new(120, 171) {
                    self.separator = color;
                }
                if (140..175).contains(&point.y) && color == RED {
                    self.error_pixels += 1;
                }
            }
            Ok(())
        }
    }

    #[test]
    fn distance_panel_draws_separator_only_for_trip_without_faults() {
        let mut state = BoschState::new();
        for mode in [DistanceMode::Trip, DistanceMode::Total, DistanceMode::Range] {
            let mut display = DistancePanelProbe {
                separator: BLACK,
                error_pixels: 0,
            };
            assert!(render_with_distance_mode(&mut display, &state, mode).is_ok());
            assert_eq!(display.separator == DIVIDER, mode == DistanceMode::Trip);
            assert_eq!(display.error_pixels, 0);
        }
        state.battery_faults[0] = 0x31;
        let mut display = DistancePanelProbe {
            separator: BLACK,
            error_pixels: 0,
        };
        assert!(render_with_distance_mode(&mut display, &state, DistanceMode::Trip).is_ok());
        assert_ne!(display.separator, DIVIDER);
        assert!(display.error_pixels > 0);
    }

    #[test]
    fn distance_modes_cycle_and_are_locked_while_a_fault_is_active() {
        let mut state = BoschState::new();
        assert!(DistanceMode::Trip.next(&state) == DistanceMode::Total);
        assert!(DistanceMode::Total.next(&state) == DistanceMode::Range);
        assert!(DistanceMode::Range.next(&state) == DistanceMode::Trip);

        state.battery_faults[2] = 42;
        assert_eq!(active_fault(&state), Some(("BAT", 42)));
        for mode in [DistanceMode::Trip, DistanceMode::Total, DistanceMode::Range] {
            assert!(mode.next(&state) == mode);
        }
        state.drive_unit_faults[3] = 17;
        assert_eq!(active_fault(&state), Some(("DU", 17)));
        state.drive_unit_faults[3] = 0;
        state.battery_faults[2] = 0;
        assert_eq!(active_fault(&state), None);
        assert!(DistanceMode::Range.next(&state) == DistanceMode::Trip);
    }

    #[test]
    fn speed_conversion_rounds_and_clamps() {
        assert_eq!(speed_tenths(25.04, false), 250);
        assert_eq!(speed_tenths(25.06, false), 251);
        assert_eq!(speed_tenths(-1.0, false), 0);
        assert_eq!(speed_tenths(100.0, false), 999);
        assert_eq!(speed_tenths(10.0, true), 62);
    }

    #[test]
    fn needle_length_stays_constant_from_its_pivot() {
        for speed in [0.0, 10.0, 25.0, 40.0, 50.0] {
            let tip = needle_tip(speed);
            let dx = (tip.x - NEEDLE_PIVOT.x) as f32;
            let dy = (tip.y - NEEDLE_PIVOT.y) as f32;
            let squared_length = dx * dx + dy * dy;
            let expected = NEEDLE_LENGTH * NEEDLE_LENGTH;
            assert!((squared_length - expected).abs() < 100.0);
        }
    }

    #[test]
    fn speed_arc_runs_from_green_to_red() {
        assert_eq!(speed_arc_color(0.0), GREEN);
        assert_eq!(speed_arc_color(0.5), Rgb565::new(15, 31, 0));
        assert_eq!(speed_arc_color(1.0), RED);
        assert_eq!(speed_arc_color(-0.5), GREEN);
        assert_eq!(speed_arc_color(1.5), RED);
    }

    #[test]
    fn dial_top_and_side_margins_match() {
        let top_margin = DIAL_CENTER.y - DIAL_RADIUS as i32;
        let left_margin = DIAL_CENTER.x - DIAL_RADIUS as i32;
        let right_margin = DISPLAY_WIDTH as i32 - DIAL_CENTER.x - DIAL_RADIUS as i32;

        assert_eq!(top_margin, 10);
        assert_eq!(left_margin, top_margin);
        assert_eq!(right_margin, top_margin);
    }

    #[test]
    fn formats_speed_and_distances_in_both_unit_systems() {
        let mut state = BoschState::new();
        state.odometer_m = 123_456;
        state.trip_m = 12_340;

        assert_eq!(format_speed(251).as_str(), "25.1");
        assert_eq!(format_speed_with_unit(21.6, false).as_str(), "21.6 km/h");
        assert_eq!(format_speed_with_unit(21.6, true).as_str(), "13.4 mph");
        assert_eq!(format_odometer_value(&state, false).as_str(), "123");
        assert_eq!(format_odometer_value(&state, true).as_str(), "76.7");
        assert_eq!(format_odometer(&state, false).as_str(), "123 km");
        assert_eq!(format_odometer(&state, true).as_str(), "76.7 mi");
        assert_eq!(format_trip(&state, false).as_str(), "12.3 km");
        assert_eq!(format_trip(&state, true).as_str(), "7.7 mi");
        assert_eq!(format_distance_value(99.9, false).as_str(), "99.9");
        assert_eq!(format_distance_value(100.9, false).as_str(), "100.9");
        assert_eq!(format_distance_value(999.9, false).as_str(), "999.9");
        assert_eq!(format_distance_value(1000.9, false).as_str(), "1000");
        assert_eq!(format_distance_value(161.0, true).as_str(), "100.0");
        assert_eq!(format_distance_value(1610.0, true).as_str(), "1000");
    }

    #[test]
    fn displays_battery_gauge_and_extended_soc_correctly() {
        let mut state = BoschState::new();
        state.battery_bars = 4;
        let (level, label, color) = battery_display(&state);
        assert_eq!(level, 0.8);
        assert_eq!(label.as_str(), "80%");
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
    fn maps_every_firmware_battery_bar_level() {
        let expected = [
            (0.0, "0%", RED),
            (0.2, "20%", RED),
            (0.4, "40%", YELLOW),
            (0.6, "60%", YELLOW),
            (0.8, "80%", GREEN),
            (1.0, "100%", GREEN),
        ];

        for (bars, (expected_level, expected_label, expected_color)) in
            expected.into_iter().enumerate()
        {
            let mut state = BoschState::new();
            state.battery_bars = bars as u8;

            let (level, label, color) = battery_display(&state);
            assert_eq!(level, expected_level);
            assert_eq!(label.as_str(), expected_label);
            assert_eq!(color, expected_color);
        }
    }

    #[test]
    fn clamps_extended_soc_to_full_charge() {
        let mut state = BoschState::with_battery_layout(BatteryLayout::CommunityExtended);
        state.battery_soc = u8::MAX;

        let (level, label, color) = battery_display(&state);
        assert_eq!(level, 1.0);
        assert_eq!(label.as_str(), "100%");
        assert_eq!(color, GREEN);
    }

    #[test]
    fn maps_all_protocol_modes_and_ignores_unknown_modes() {
        let mut state = BoschState::new();
        assert_eq!(active_mode_index(&state), None);

        state.assist_level = 2;
        state.ride_mode = RideMode::Eco;
        assert_eq!(active_mode_index(&state), Some(0));

        state.ride_mode = RideMode::Sport;
        assert_eq!(active_mode_index(&state), Some(1));

        state.ride_mode = RideMode::Speed;
        assert_eq!(active_mode_index(&state), Some(2));

        state.ride_mode = RideMode::Tour;
        assert_eq!(active_mode_index(&state), Some(3));

        state.ride_mode = RideMode::Unknown(7);
        assert_eq!(active_mode_index(&state), None);

        state.ride_mode = RideMode::Eco;
        state.assist_level = 0;
        assert_eq!(active_mode_index(&state), None);
    }
}
