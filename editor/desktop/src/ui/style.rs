use eframe::egui::{Color32, Margin, Vec2, vec2};
use std::ops::RangeInclusive;

pub const BG: Color32 = Color32::from_rgb(16, 22, 30);
pub const PANEL: Color32 = Color32::from_rgb(23, 31, 42);
pub const CARD: Color32 = Color32::from_rgb(29, 39, 52);
pub const LINE: Color32 = Color32::from_rgb(48, 62, 79);
pub const MUTED: Color32 = Color32::from_rgb(158, 176, 198);
pub const TEXT: Color32 = Color32::from_rgb(228, 235, 244);
pub const ACCENT: Color32 = Color32::from_rgb(255, 190, 115);
pub const SELECTED_CELL: Color32 = Color32::from_rgb(100, 174, 248);
pub const MINT: Color32 = Color32::from_rgb(102, 223, 189);
pub const DANGER: Color32 = Color32::from_rgb(255, 145, 140);

pub const SELECTION_FILL: Color32 = Color32::from_rgb(52, 70, 86);
pub const HOVER_FILL: Color32 = Color32::from_rgb(43, 58, 75);
pub const HEAT_COLORS: [Color32; 4] = [
    Color32::from_rgb(240, 78, 75),
    Color32::from_rgb(247, 145, 55),
    Color32::from_rgb(245, 218, 85),
    Color32::from_rgb(204, 234, 176),
];

pub const WINDOW_SIZE: [f32; 2] = [1440.0, 900.0];
pub const WINDOW_MIN_SIZE: [f32; 2] = [900.0, 620.0];
const PANEL_PADDING: i8 = 12;
const SPACE_SMALL: i8 = 4;
const SPACE_MEDIUM: i8 = 8;
pub const GAP_COMPACT: f32 = SPACE_SMALL as f32;
pub const GAP_SECTION: f32 = SPACE_MEDIUM as f32;

pub const PANEL_MARGIN: Margin = Margin::same(PANEL_PADDING);
pub const MENU_MARGIN: Margin = Margin::symmetric(PANEL_PADDING, SPACE_SMALL);
pub const STATUS_MARGIN: Margin = Margin::symmetric(PANEL_PADDING, SPACE_MEDIUM);
pub const NAVIGATION_WIDTH: f32 = 230.0;
pub const NAVIGATION_WIDTH_RANGE: RangeInclusive<f32> = 180.0..=330.0;
pub const INSPECTOR_WIDTH: f32 = 264.0;
pub const INSPECTOR_WIDTH_RANGE: RangeInclusive<f32> = 235.0..=350.0;
pub const NAVIGATION_ROW_HEIGHT: f32 = 32.0;

pub const ITEM_SPACING: Vec2 = Vec2::splat(GAP_SECTION);
pub const BUTTON_PADDING: Vec2 = vec2(GAP_SECTION, GAP_COMPACT);
pub const CONTROL_HEIGHT: f32 = 28.0;
pub const COMPACT_CONTROL_HEIGHT: f32 = 18.0;
pub const BORDER: f32 = 1.0;
pub const PANEL_RADIUS: u8 = 8;
pub const BODY_TEXT: f32 = 14.0;
pub const CAPTION_TEXT: f32 = 12.0;
pub const TITLE_TEXT: f32 = 24.0;
pub const VALUE_INPUT_WIDTH: f32 = 100.0;
pub const STATUS_DOT_SIZE: Vec2 = vec2(7.0, 7.0);
pub const STATUS_DOT_RADIUS: f32 = 3.0;
const GRID_COLUMN_GAP: f32 = PANEL_PADDING as f32;
pub const DETAILS_GRID_SPACING: [f32; 2] = [GRID_COLUMN_GAP, GAP_COMPACT];
pub const PASSPORT_GRID_SPACING: [f32; 2] = [GRID_COLUMN_GAP, GAP_SECTION];
pub const PASSPORT_INPUT_SIZE: Vec2 = vec2(180.0, 0.0);

pub const DIALOG_WIDTH: f32 = 420.0;
pub const LINKS_DIALOG_WIDTH: f32 = 550.0;
pub const LINKS_LIST_HEIGHT: f32 = 280.0;

pub mod table {
    use super::{Vec2, vec2};

    pub const MAX_ROW_HEIGHT: f32 = 32.0;
    pub const KNOWN_GRID_RESERVE: f32 = 55.0;
    pub const KNOWN_GRID_MIN_HEIGHT: f32 = 120.0;
    pub const KNOWN_ROW_RESERVE: f32 = 28.0;
    pub const MAPPED_GRID_RESERVE: f32 = 38.0;
    pub const MIN_AXIS_WIDTH: f32 = 49.0;
    pub const MIN_CELL_WIDTH: f32 = 41.0;
    pub const SCALAR_WIDTH: f32 = 112.0;
    pub const CELL_RADIUS: u8 = 2;
    pub const CELL_INSET: f32 = 1.0;
    pub const FOCUS_INSET: f32 = 0.5;
    pub const FOCUS_BORDER: f32 = 2.0;
    pub const CHANGE_DOT_OFFSET: Vec2 = vec2(-5.0, 5.0);
    pub const CHANGE_DOT_RADIUS: f32 = 2.2;
    pub const LEGEND_SIZE: Vec2 = vec2(124.0, 10.0);
    pub const LEGEND_SEGMENTS: usize = 32;
    pub const LEGEND_SEGMENT_OVERLAP: f32 = 0.1;
}

pub mod plot {
    use super::{Vec2, vec2};

    pub struct Layout {
        pub height: (f32, f32),
        pub reserved_height: f32,
        pub top_left: Vec2,
        pub bottom_right: Vec2,
    }

    pub const POINT_HANDLE_SIZE: Vec2 = vec2(16.0, 16.0);
    pub const Y_LABEL_INSET: f32 = 8.0;
    pub const AXIS_LABEL_GAP: f32 = 6.0;
    pub const Y_AXIS_MIN_WIDTH: f32 = 58.0;
    pub const MAPPED_LAYOUT: Layout = Layout {
        height: (235.0, 520.0),
        reserved_height: 86.0,
        top_left: vec2(0.0, 40.0),
        bottom_right: vec2(21.0, 48.0),
    };
    pub const MAPPED_Y_PADDING_RATIO: f64 = 0.06;
    pub const Y_TICK_SPACING: f32 = 36.0;
    pub const Y_TICK_COUNT: (f32, f32) = (3.0, 12.0);
    pub const X_TICK_SPACING: f32 = 48.0;
    pub const X_TICK_OFFSET: f32 = 10.0;
    pub const X_LABEL_OFFSET: f32 = 30.0;
    pub const CURVE_LINE_WIDTH: f32 = 1.8;
    pub const CURVE_POINT_RADIUS: f32 = 2.2;
    pub const MAPPED_POINT_SPACING: f32 = 5.0;
    pub const MAPPED_CLICK_MARGIN: f32 = 6.0;

    pub const IDLE_LAYOUT: Layout = Layout {
        height: (200.0, 400.0),
        reserved_height: 102.0,
        top_left: vec2(0.0, 32.0),
        bottom_right: vec2(24.0, 39.0),
    };
    pub const IDLE_Y_PADDING_RATIO: f64 = 0.10;
    pub const IDLE_Y_MIN_PADDING: f64 = 50.0;
    pub const IDLE_Y_INTERVALS: u32 = 5;
    pub const IDLE_X_TICKS: [usize; 6] = [0, 8, 16, 24, 32, 38];
    pub const IDLE_X_TICK_OFFSET: f32 = 14.0;
    pub const IDLE_X_UNIT_INSET: Vec2 = vec2(11.0, 12.0);
    pub const IDLE_CLICK_MARGIN: f32 = 10.0;
}

pub mod surface {
    use super::{Color32, Vec2, vec2};

    pub const HEIGHT: (f32, f32) = (230.0, 540.0);
    pub const HEIGHT_RESERVE: f32 = 40.0;
    pub const INITIAL_AZIMUTH: f32 = -0.55;
    pub const INITIAL_ELEVATION: f32 = 0.64;
    pub const AZIMUTH_PER_PIXEL: f32 = 0.009;
    pub const ELEVATION_PER_PIXEL: f32 = 0.008;
    pub const ELEVATION_RANGE: (f32, f32) = (0.19, 1.48);
    pub const CENTER_OFFSET_RATIO: f32 = 0.12;
    pub const WIDTH_SCALE: f32 = 0.64;
    pub const HEIGHT_SCALE: f32 = 0.73;
    pub const GRID_INTERVALS: u32 = 5;
    pub const BASE_HALF_WIDTH: f32 = 0.5;
    pub const FLOOR_LABEL_OFFSET: f32 = -0.62;
    pub const Z_AXIS_HEIGHT: f32 = 0.64;
    pub const Z_LABEL_HEIGHT: f32 = 0.69;
    pub const X_COLOR: Color32 = Color32::from_rgb(245, 125, 124);
    pub const Y_COLOR: Color32 = Color32::from_rgb(123, 212, 143);
    pub const MESH_BORDER: f32 = 0.6;
    pub const MESH_LINE: Color32 = Color32::from_black_alpha(65);
    pub const AXIS_OUTLINE: f32 = 3.0;
    pub const OVERLAY_LINE_WIDTH: f32 = 1.5;
    pub const AXIS_LABEL_PADDING: Vec2 = vec2(3.0, 1.0);
    pub const AXIS_LABEL_RADIUS: u8 = 2;
    pub const SELECTED_POINT_RADIUS: f32 = 5.0;
    pub const NODE_BASE_HEIGHT: f32 = 0.07;
    pub const NODE_HEIGHT_SCALE: f32 = 0.55;
    pub const HIT_RADIUS: f32 = 15.0;
}
