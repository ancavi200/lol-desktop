//! Colores, piezas comunes y nombres en español.

use gpui::{Div, SharedString, Stateful, div, prelude::*, px, rgb};
use lol_core::champions::{Position, RankFilter};

pub const BACKGROUND: u32 = 0x0a1220;
pub const SURFACE: u32 = 0x101b2d;
pub const PANEL: u32 = 0x1b2a43;
pub const TEXT: u32 = 0xe9e4d6;
pub const MUTED: u32 = 0x8695ad;
pub const ACCENT: u32 = 0x2fb8c6;
pub const GOLD: u32 = 0xc8a45c;
pub const WIN: u32 = 0x4cc38a;
pub const ERROR: u32 = 0xe5646e;

pub fn button(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    active: bool,
) -> Stateful<Div> {
    let (background, color) = if active {
        (ACCENT, BACKGROUND)
    } else {
        (PANEL, TEXT)
    };
    div()
        .id(id.into())
        .px_3()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .bg(rgb(background))
        .text_color(rgb(color))
        .hover(|style| style.opacity(0.85))
        .child(title.into())
}

/// Un bloque con título.
pub fn card(title: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .p_3()
        .mb_3()
        .rounded_lg()
        .bg(rgb(SURFACE))
        .child(div().pb_1().text_color(rgb(GOLD)).child(title.into()))
}

/// Verde si gana más de la mitad con margen, rojo si pierde.
pub fn rate_color(win_rate: f64) -> u32 {
    if win_rate >= 0.515 {
        WIN
    } else if win_rate < 0.49 {
        ERROR
    } else {
        TEXT
    }
}

/// Distintivo del nivel de la tier list (0 es el mejor).
pub fn tier_badge(tier: u8) -> Div {
    let color = match tier {
        0 => GOLD,
        1 => ACCENT,
        2 => WIN,
        _ => MUTED,
    };
    div()
        .w(px(28.))
        .flex()
        .justify_center()
        .rounded_md()
        .border_1()
        .border_color(rgb(color))
        .text_color(rgb(color))
        .child(tier.to_string())
}

pub fn rank_name(tier: &str) -> &str {
    match tier {
        "IRON" => "Hierro",
        "BRONZE" => "Bronce",
        "SILVER" => "Plata",
        "GOLD" => "Oro",
        "PLATINUM" => "Platino",
        "EMERALD" => "Esmeralda",
        "DIAMOND" => "Diamante",
        "MASTER" => "Maestro",
        "GRANDMASTER" => "Gran Maestro",
        "CHALLENGER" => "Aspirante",
        other => other,
    }
}

pub fn position_name(position: Position) -> &'static str {
    match position {
        Position::Top => "Superior",
        Position::Jungle => "Jungla",
        Position::Mid => "Central",
        Position::Adc => "Tirador",
        Position::Support => "Apoyo",
    }
}

pub fn rank_title(rank: RankFilter) -> &'static str {
    match rank {
        RankFilter::Iron => "Hierro",
        RankFilter::Bronze => "Bronce",
        RankFilter::Silver => "Plata",
        RankFilter::Gold => "Oro",
        RankFilter::GoldPlus => "Oro+",
        RankFilter::Platinum => "Platino",
        RankFilter::PlatinumPlus => "Platino+",
        RankFilter::Emerald => "Esmeralda",
        RankFilter::EmeraldPlus => "Esmeralda+",
        RankFilter::DiamondPlus => "Diamante+",
        RankFilter::Master => "Maestro",
        RankFilter::Grandmaster => "Gran Maestro",
        RankFilter::Challenger => "Aspirante",
    }
}
