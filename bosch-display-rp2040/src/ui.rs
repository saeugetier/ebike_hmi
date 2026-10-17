//! Rendering for the Waveshare RP2040-LCD-1.28 (240×240 round GC9A01A display).
//!
//! The visible area is a circle of radius 120 px; layout is centred so that
//! all text falls well within that circle.
//!
//! Layout (y coordinates are baseline positions):
//!
//! ```text
//!        ┌─────────────────────────────────────────────────┐
//!   y 30 │              TURBO  [L]                         │
//!        │                                                 │
//!   y 80 │             25.1 km/h                           │  ← speed (large)
//!        │                                                 │
//!  y 110 │        ████████████░░░░░░░  85%                 │  ← battery bar + SOC
//!  y 130 │             36V  +22°C                          │  ← voltage + temp
//!        │                                                 │
//!  y 155 │         ← 48 km     75% ⚡                      │  ← range + power
//!  y 175 │         12 345.678 km                           │  ← odometer
//!  y 200 │             02h 15m                             │  ← operating time
//!        └─────────────────────────────────────────────────┘
//! ```

use core::fmt::Write as FmtWrite;

use embedded_graphics::{
    mono_font::{
        ascii::{FONT_6X13, FONT_9X15_BOLD},
        MonoTextStyle,
    },
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, Line, PrimitiveStyle, PrimitiveStyleBuilder, Rectangle},
    text::{Alignment, Text, TextStyleBuilder},
};
use heapless::String;

use crate::protocol::{AssistLevel, BoschState, DU_POWER_MAX};

// ─── Colour palette ──────────────────────────────────────────────────────────

const BLACK:      Rgb565 = Rgb565::BLACK;
const WHITE:      Rgb565 = Rgb565::WHITE;
const GREEN:      Rgb565 = Rgb565::new(0,  63,  0);
const YELLOW:     Rgb565 = Rgb565::new(31, 63,  0);
const RED:        Rgb565 = Rgb565::new(31, 0,   0);
const CYAN:       Rgb565 = Rgb565::new(0,  63, 31);
const DARK_GRAY:  Rgb565 = Rgb565::new(8,  16,  8);
const LIGHT_BLUE: Rgb565 = Rgb565::new(10, 30, 31);
const PANEL_BLUE: Rgb565 = Rgb565::new(1, 8, 10);
const PANEL_EDGE: Rgb565 = Rgb565::new(4, 18, 20);
const SOFT_WHITE: Rgb565 = Rgb565::new(24, 28, 28);

// ─── Geometry ────────────────────────────────────────────────────────────────

const W: i32 = 240;
const H: i32 = 240;
const CX: i32 = 120; // horizontal centre

// ─── Helper macros ───────────────────────────────────────────────────────────

// (text_center macro kept for potential future use)
#[allow(unused_macros)]
macro_rules! text_center {
    ($display:expr, $s:expr, $y:expr, $style:expr) => {
        Text::with_text_style(
            $s,
            Point::new(CX, $y),
            $style,
            TextStyleBuilder::new()
                .alignment(Alignment::Center)
                .build(),
        )
        .draw($display)
        .ok();
    };
}

// ─── Public render function ──────────────────────────────────────────────────

/// Render the complete display from `state`.
///
/// Call this at ~10 Hz (every 100 ms) from the display task.
pub fn clear_screen<D>(display: &mut D)
where
    D: DrawTarget<Color = Rgb565>,
{
    display
        .fill_solid(&Rectangle::new(Point::zero(), Size::new(W as u32, H as u32)), BLACK)
        .ok();
}

pub fn render<D>(display: &mut D, state: &BoschState)
where
    D: DrawTarget<Color = Rgb565>,
{
    draw_static_frame(display);
    draw_speed(display, state);
    draw_header(display, state);
    draw_odo_time(display, state);
    draw_metrics(display, state);
}

// ─── Section renderers ───────────────────────────────────────────────────────

fn clear_rect<D: DrawTarget<Color = Rgb565>>(display: &mut D, x: i32, y: i32, w: u32, h: u32) {
    display
        .fill_solid(&Rectangle::new(Point::new(x, y), Size::new(w, h)), BLACK)
        .ok();
}

fn draw_static_frame<D: DrawTarget<Color = Rgb565>>(display: &mut D) {
    let sep = PrimitiveStyle::with_stroke(PANEL_EDGE, 1);
    // Thin separators anchor the dashboard zones without boxing them in.
    Line::new(Point::new(34, 120), Point::new(206, 120))
        .into_styled(sep)
        .draw(display)
        .ok();
    Line::new(Point::new(50, 146), Point::new(190, 146))
        .into_styled(sep)
        .draw(display)
        .ok();
    Line::new(Point::new(56, 24), Point::new(84, 24))
        .into_styled(sep)
        .draw(display)
        .ok();
    Line::new(Point::new(156, 24), Point::new(184, 24))
        .into_styled(sep)
        .draw(display)
        .ok();
}

fn draw_header<D: DrawTarget<Color = Rgb565>>(display: &mut D, state: &BoschState) {
    clear_rect(display, 32, 124, 176, 22);

    let accent = PrimitiveStyleBuilder::new()
        .stroke_color(PANEL_EDGE)
        .stroke_width(1)
        .fill_color(PANEL_BLUE)
        .build();
    Rectangle::new(Point::new(38, 126), Size::new(164, 18))
        .into_styled(accent)
        .draw(display)
        .ok();

    let ts_right = TextStyleBuilder::new().alignment(Alignment::Right).build();

    let color = assist_color(state.assist_level);
    let style = MonoTextStyle::new(&FONT_9X15_BOLD, color);
    let ts_center = TextStyleBuilder::new().alignment(Alignment::Center).build();
    let label = state.assist_level.label();
    Text::with_text_style(label, Point::new(CX, 140), style, ts_center)
        .draw(display)
        .ok();

    let (light_str, light_color) = if state.light_on {
        ("LIGHT", YELLOW)
    } else {
        ("LIGHT", DARK_GRAY)
    };
    Text::with_text_style(
        light_str,
        Point::new(196, 140),
        MonoTextStyle::new(&FONT_6X13, light_color),
        ts_right,
    )
        .draw(display)
        .ok();
}

fn draw_speed<D: DrawTarget<Color = Rgb565>>(display: &mut D, state: &BoschState) {
    clear_rect(display, 8, 0, 224, 120);

    let arc_bg = PrimitiveStyle::with_stroke(DARK_GRAY, 6);
    let arc_color = if state.speed_kmh > 35.0 {
        RED
    } else if state.speed_kmh > 22.0 {
        YELLOW
    } else {
        CYAN
    };
    let arc_fg = PrimitiveStyle::with_stroke(arc_color, 6);

    // Top-half arc hugging the round display rim.
    const ARC_POINTS: [(i32, i32); 13] = [
        (-108, 0), (-104, -28), (-94, -54), (-76, -76), (-54, -94), (-28, -104), (0, -108),
        (28, -104), (54, -94), (76, -76), (94, -54), (104, -28), (108, 0),
    ];
    let center = Point::new(CX, 120);
    for i in 0..(ARC_POINTS.len() - 1) {
        let p0 = Point::new(center.x + ARC_POINTS[i].0, center.y + ARC_POINTS[i].1);
        let p1 = Point::new(center.x + ARC_POINTS[i + 1].0, center.y + ARC_POINTS[i + 1].1);
        Line::new(p0, p1).into_styled(arc_bg).draw(display).ok();
    }

    let speed = state.speed_kmh.clamp(0.0, 50.0);
    let lit_segments = ((speed / 50.0) * ((ARC_POINTS.len() - 1) as f32)) as usize;
    for i in 0..lit_segments {
        let p0 = Point::new(center.x + ARC_POINTS[i].0, center.y + ARC_POINTS[i].1);
        let p1 = Point::new(center.x + ARC_POINTS[i + 1].0, center.y + ARC_POINTS[i + 1].1);
        Line::new(p0, p1).into_styled(arc_fg).draw(display).ok();
    }

    let speed_color = if state.speed_kmh > 0.0 { SOFT_WHITE } else { DARK_GRAY };
    let speed_tenths = (state.speed_kmh * 10.0 + 0.5) as u16;
    draw_big_speed_digits(display, speed_tenths.min(999), speed_color);

    draw_battery_speed_header(display, state);

    let style_small = MonoTextStyle::new(&FONT_6X13, LIGHT_BLUE);
    let ts_left = TextStyleBuilder::new().alignment(Alignment::Left).build();
    Text::with_text_style("km/h", Point::new(182, 104), style_small, ts_left)
        .draw(display)
        .ok();

    // Bus status indicator – small filled circle left of speed digits.
    let bus_col = if state.can_available { GREEN } else { RED };
    Circle::new(Point::new(18, 84), 12)
        .into_styled(
            PrimitiveStyleBuilder::new()
                .fill_color(bus_col)
                .stroke_color(SOFT_WHITE)
                .stroke_width(1)
                .build(),
        )
        .draw(display)
        .ok();
}

fn draw_battery_speed_header<D: DrawTarget<Color = Rgb565>>(display: &mut D, state: &BoschState) {
    let soc = state.battery_soc;
    let soc_col = soc_color(soc);

    // Compact battery widget below the arc and above speed digits.
    let bx = 103;
    let by = 44;
    let bw = 34u32;
    let bh = 14u32;

    Rectangle::new(Point::new(bx, by), Size::new(bw, bh))
        .into_styled(PrimitiveStyle::with_stroke(SOFT_WHITE, 1))
        .draw(display)
        .ok();
    Rectangle::new(Point::new(bx + bw as i32, by + 4), Size::new(3, 6))
        .into_styled(PrimitiveStyle::with_stroke(SOFT_WHITE, 1))
        .draw(display)
        .ok();

    let fill = ((soc as u32 * (bw - 4)) / 100).max(1);
    display
        .fill_solid(
            &Rectangle::new(Point::new(bx + 2, by + 2), Size::new(fill, bh - 4)),
            soc_col,
        )
        .ok();

    let mut bat_s: String<12> = String::new();
    write!(bat_s, "{:3}%", soc).ok();
    Text::new(
        bat_s.as_str(),
        Point::new(64, 56),
        MonoTextStyle::new(&FONT_9X15_BOLD, soc_col),
    )
    .draw(display)
    .ok();

    let mut t_s: String<8> = String::new();
    write!(t_s, "{:+}C", state.battery_temp).ok();
    Text::new(
        t_s.as_str(),
        Point::new(142, 56),
        MonoTextStyle::new(&FONT_6X13, CYAN),
    )
    .draw(display)
    .ok();

    Text::new("BAT", Point::new(92, 42), MonoTextStyle::new(&FONT_6X13, DARK_GRAY))
        .draw(display)
        .ok();
}

fn draw_big_speed_digits<D: DrawTarget<Color = Rgb565>>(display: &mut D, speed_tenths: u16, color: Rgb565) {
    let int_part = speed_tenths / 10;
    let frac = (speed_tenths % 10) as u8;
    let d0 = ((int_part / 10) % 10) as u8;
    let d1 = (int_part % 10) as u8;

    let digit_w = 30;
    let digit_h = 56;
    let thickness = 6;
    let gap = 6;
    let count = 3;
    let total_w = count * digit_w + (count - 1) * gap;
    let start_x = CX - total_w / 2;
    let y = 62;

    // Fixed 00.0 format: two integer digits (with leading zero) + one decimal digit.
    draw_7seg_digit(display, start_x, y, d0, color, digit_w, digit_h, thickness);
    draw_7seg_digit(
        display,
        start_x + digit_w + gap,
        y,
        d1,
        color,
        digit_w,
        digit_h,
        thickness,
    );
    draw_7seg_digit(
        display,
        start_x + (digit_w + gap) * 2,
        y,
        frac,
        color,
        digit_w,
        digit_h,
        thickness,
    );

    // Decimal point between second and third digit.
    let dp_x = start_x + (digit_w + gap) * 2 - (gap / 2 + 3);
    let dp_y = y + digit_h - 8;
    display
        .fill_solid(&Rectangle::new(Point::new(dp_x, dp_y), Size::new(6, 6)), color)
        .ok();
}

fn draw_7seg_digit<D: DrawTarget<Color = Rgb565>>(
    display: &mut D,
    x: i32,
    y: i32,
    digit: u8,
    color: Rgb565,
    w: i32,
    h: i32,
    t: i32,
) {
    let on = match digit {
        0 => [true, true, true, true, true, true, false],
        1 => [false, true, true, false, false, false, false],
        2 => [true, true, false, true, true, false, true],
        3 => [true, true, true, true, false, false, true],
        4 => [false, true, true, false, false, true, true],
        5 => [true, false, true, true, false, true, true],
        6 => [true, false, true, true, true, true, true],
        7 => [true, true, true, false, false, false, false],
        8 => [true, true, true, true, true, true, true],
        9 => [true, true, true, true, false, true, true],
        _ => [false, false, false, false, false, false, false],
    };

    // Horizontal: a, g, d
    if on[0] {
        display
            .fill_solid(&Rectangle::new(Point::new(x + t, y), Size::new((w - 2 * t) as u32, t as u32)), color)
            .ok();
    }
    if on[6] {
        display
            .fill_solid(
                &Rectangle::new(
                    Point::new(x + t, y + h / 2 - t / 2),
                    Size::new((w - 2 * t) as u32, t as u32),
                ),
                color,
            )
            .ok();
    }
    if on[3] {
        display
            .fill_solid(
                &Rectangle::new(
                    Point::new(x + t, y + h - t),
                    Size::new((w - 2 * t) as u32, t as u32),
                ),
                color,
            )
            .ok();
    }

    // Vertical: f, b, e, c
    let vh = h / 2 - t;
    if on[5] {
        display
            .fill_solid(&Rectangle::new(Point::new(x, y + t), Size::new(t as u32, vh as u32)), color)
            .ok();
    }
    if on[1] {
        display
            .fill_solid(
                &Rectangle::new(Point::new(x + w - t, y + t), Size::new(t as u32, vh as u32)),
                color,
            )
            .ok();
    }
    if on[4] {
        display
            .fill_solid(
                &Rectangle::new(Point::new(x, y + h / 2 + t / 2), Size::new(t as u32, vh as u32)),
                color,
            )
            .ok();
    }
    if on[2] {
        display
            .fill_solid(
                &Rectangle::new(
                    Point::new(x + w - t, y + h / 2 + t / 2),
                    Size::new(t as u32, vh as u32),
                ),
                color,
            )
            .ok();
    }
}

fn draw_metrics<D: DrawTarget<Color = Rgb565>>(display: &mut D, state: &BoschState) {
    clear_rect(display, 24, 158, 192, 38);

    let card_style = PrimitiveStyleBuilder::new()
        .stroke_color(PANEL_EDGE)
        .stroke_width(1)
        .fill_color(PANEL_BLUE)
        .build();
    Rectangle::new(Point::new(34, 160), Size::new(100, 34))
        .into_styled(card_style)
        .draw(display)
        .ok();
    Rectangle::new(Point::new(136, 160), Size::new(64, 34))
        .into_styled(card_style)
        .draw(display)
        .ok();

    Text::new("RANGE", Point::new(42, 172), MonoTextStyle::new(&FONT_6X13, DARK_GRAY))
        .draw(display)
        .ok();

    let mut rng_s: String<12> = String::new();
    write!(rng_s, "{:3} km", state.range_km).ok();
    Text::new(
        rng_s.as_str(),
        Point::new(42, 188),
        MonoTextStyle::new(&FONT_9X15_BOLD, SOFT_WHITE),
    )
    .draw(display)
    .ok();

    Text::new("POWER", Point::new(140, 172), MonoTextStyle::new(&FONT_6X13, LIGHT_BLUE))
        .draw(display)
        .ok();

    draw_power_bar(display, state.power_raw, Point::new(176, 165));
}

fn draw_odo_time<D: DrawTarget<Color = Rgb565>>(display: &mut D, state: &BoschState) {
    clear_rect(display, 40, 147, 160, 13);

    let odo_km = state.odometer_km() as u32;
    let h = state.op_time_s / 3600;
    let m = (state.op_time_s % 3600) / 60;

    let mut odo_s: String<16> = String::new();
    write!(odo_s, "{} km", odo_km).ok();
    Text::with_text_style(
        odo_s.as_str(),
        Point::new(48, 147),
        MonoTextStyle::new(&FONT_6X13, SOFT_WHITE),
        TextStyleBuilder::new().alignment(Alignment::Left).build(),
    )
    .draw(display)
    .ok();

    let mut time_s: String<12> = String::new();
    write!(time_s, "{:02}h{:02}m", h, m).ok();
    Text::with_text_style(
        time_s.as_str(),
        Point::new(192, 147),
        MonoTextStyle::new(&FONT_6X13, DARK_GRAY),
        TextStyleBuilder::new().alignment(Alignment::Right).build(),
    )
    .draw(display)
    .ok();
}

fn draw_power_bar<D: DrawTarget<Color = Rgb565>>(display: &mut D, raw: u8, origin: Point) {
    let bar_w: i32 = 16;
    let bar_h: i32 = 24;

    // Clean vertical track.
    display
        .fill_solid(
            &Rectangle::new(origin, Size::new(bar_w as u32, bar_h as u32)),
            BLACK,
        )
        .ok();

    // Subtle fixed zones in the background for orientation.
    let zone_h = bar_h / 3;
    display
        .fill_solid(
            &Rectangle::new(Point::new(origin.x + 2, origin.y + 2 * zone_h), Size::new((bar_w - 4) as u32, (zone_h - 1) as u32)),
            Rgb565::new(0, 14, 4),
        )
        .ok();
    display
        .fill_solid(
            &Rectangle::new(Point::new(origin.x + 2, origin.y + zone_h), Size::new((bar_w - 4) as u32, (zone_h - 1) as u32)),
            Rgb565::new(14, 10, 0),
        )
        .ok();
    display
        .fill_solid(
            &Rectangle::new(Point::new(origin.x + 2, origin.y), Size::new((bar_w - 4) as u32, (zone_h - 1) as u32)),
            Rgb565::new(14, 0, 0),
        )
        .ok();

    let filled = (raw as i32 * bar_h) / DU_POWER_MAX as i32;
    if filled > 0 {
        let pwr_color = if raw > DU_POWER_MAX * 3 / 4 {
            RED
        } else if raw > DU_POWER_MAX / 2 {
            YELLOW
        } else {
            GREEN
        };
        display
            .fill_solid(
                &Rectangle::new(
                    Point::new(origin.x + 2, origin.y + bar_h - filled),
                    Size::new((bar_w - 4) as u32, filled as u32),
                ),
                pwr_color,
            )
            .ok();
    }

    Rectangle::new(origin, Size::new(bar_w as u32, bar_h as u32))
        .into_styled(PrimitiveStyle::with_stroke(SOFT_WHITE, 1))
        .draw(display)
        .ok();

    // Simple small ticks.
    for offset in [0, zone_h, 2 * zone_h, bar_h] {
        let y = origin.y + offset;
        Line::new(Point::new(origin.x - 3, y), Point::new(origin.x - 1, y))
            .into_styled(PrimitiveStyle::with_stroke(WHITE, 1))
            .draw(display)
            .ok();
    }
}

// ─── Colour helpers ──────────────────────────────────────────────────────────

fn assist_color(level: AssistLevel) -> Rgb565 {
    match level {
        AssistLevel::Off          => RED,
        AssistLevel::Eco          => GREEN,
        AssistLevel::Tour         => GREEN,
        AssistLevel::Sport        => YELLOW,
        AssistLevel::Turbo        => RED,
        AssistLevel::Unknown(_)   => DARK_GRAY,
    }
}

fn soc_color(soc: u8) -> Rgb565 {
    if soc > 40 { GREEN }
    else if soc > 15 { YELLOW }
    else { RED }
}
