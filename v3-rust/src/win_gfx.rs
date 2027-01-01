#[cfg(target_os = "windows")]
use std::ptr::null_mut;
#[cfg(target_os = "windows")]
use std::sync::{Once, OnceLock};
#[cfg(target_os = "windows")]
use windows_sys::Win32::Foundation::{COLORREF, HWND, RECT};
#[cfg(target_os = "windows")]
use windows_sys::Win32::Graphics::GdiPlus::{
    FillModeAlternate, FontStyleBold, FontStyleRegular, GdipAddPathArc, GdipAddPathEllipse,
    GdipAddPathPolygon, GdipAddPathRectangle, GdipCloneStringFormat, GdipClosePathFigure, GdipCreateFont,
    GdipCreateFontFamilyFromName, GdipCreateLineBrushFromRect, GdipCreatePath,
    GdipCreatePathGradientFromPath, GdipCreatePen1, GdipCreateSolidFill, GdipCreateStringFormat,
    GdipDeleteBrush, GdipDeleteFont, GdipDeleteFontFamily, GdipDeletePath, GdipDeletePen,
    GdipDeleteStringFormat, GdipDrawEllipse, GdipDrawLine, GdipDrawPath,
    GdipDrawString, GdipFillEllipse, GdipFillPath, GdipFillPolygon, GdipFillRectanglesI,
    GdipMeasureString, GdipSetPathGradientCenterColor, GdipSetPathGradientCenterPoint,
    GdipSetPathGradientSurroundColorsWithCount, GdipSetPenEndCap, GdipSetPenStartCap,
    GdipSetPixelOffsetMode, GdipSetSmoothingMode, GdipSetStringFormatAlign,
    GdipSetStringFormatFlags, GdipSetStringFormatLineAlign, GdipSetStringFormatTrimming,
    GdipSetTextRenderingHint, GdipStringFormatGetGenericTypographic, GdiplusStartup,
    GdiplusStartupInput, GpBrush, GpFont, GpFontFamily, GpGraphics, GpLineGradient, GpPath,
    GpPathGradient, GpPen, GpStringFormat, LineCapRound, LinearGradientModeHorizontal,
    LinearGradientModeVertical, PixelOffsetModeDefault, PixelOffsetModeNone, PointF,
    Rect as GpRect, RectF, SmoothingModeAntiAlias8x8, SmoothingModeNone, StringAlignmentCenter,
    StringAlignmentFar, StringAlignmentNear, StringFormatFlagsNoWrap,
    StringTrimmingEllipsisCharacter, StringTrimmingWord, TextRenderingHintAntiAlias, UnitPixel,
    WrapModeTileFlipXY,
};
#[cfg(target_os = "windows")]
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;

/// Strict Agnaa Minimal Palette:
/// Dark mode  = 70% Neutral Charcoal Gray + 20% Dark Blue + 10% Violet highlight
/// Light mode = 70% Crisp Minimal White  + 20% Dark Blue + 10% Violet highlight
#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: (u8, u8, u8),
    pub glass_top: u32,
    pub glass_bot: u32,
    pub glass_hover_top: u32,
    pub pill_top: u32,
    pub pill_bot: u32,
    pub pill_hover_top: u32,
    pub pill_hover_bot: u32,
    pub active_c1: u32,
    pub active_c2: u32,
    pub glass_highlight: u32,
    pub shadow: u32,
    pub border: u32,
    pub border_hover: u32,
    pub divider: u32,
    pub ink: (u8, u8, u8),
    pub muted: (u8, u8, u8),
    pub blue: (u8, u8, u8),
    pub blue_deep: (u8, u8, u8),
    pub violet: (u8, u8, u8),
    pub violet_deep: (u8, u8, u8),
    pub scroll_track: u32,
    pub scroll_thumb: u32,
}

#[cfg(target_os = "windows")]
pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: (8, 9, 12), // 70% Deep Pure Black (#08090C)
            glass_top: argb(242, 16, 17, 22),
            glass_bot: argb(238, 11, 12, 16),
            glass_hover_top: argb(248, 22, 25, 36),
            pill_top: argb(240, 22, 24, 32),
            pill_bot: argb(235, 16, 17, 23),
            pill_hover_top: argb(244, 30, 58, 138),
            pill_hover_bot: argb(238, 23, 37, 84),
            active_c1: argb(255, 30, 58, 138),  // 20% Dark Blue anchor
            active_c2: argb(255, 34, 100, 229),
            glass_highlight: argb(22, 255, 255, 255),
            shadow: argb(90, 0, 0, 0),
            border: argb(28, 255, 255, 255),
            border_hover: argb(185, 37, 99, 235),
            divider: argb(24, 255, 255, 255),
            ink: (255, 255, 255),
            muted: (168, 175, 192),
            blue: (96, 165, 250),
            blue_deep: (30, 58, 138),
            violet: (167, 139, 250), // 10% Violet highlight
            violet_deep: (109, 40, 217),
            scroll_track: argb(120, 18, 20, 26),
            scroll_thumb: argb(195, 37, 99, 235),
        }
    } else {
        Palette {
            bg: (255, 255, 255), // 70% Crisp Pure White (#FFFFFF)
            glass_top: argb(255, 255, 255, 255),
            glass_bot: argb(252, 249, 250, 253),
            glass_hover_top: argb(255, 255, 255, 255),
            pill_top: argb(255, 255, 255, 255),
            pill_bot: argb(250, 245, 247, 252),
            pill_hover_top: argb(255, 239, 246, 255),
            pill_hover_bot: argb(248, 226, 234, 255),
            active_c1: argb(255, 30, 58, 138),
            active_c2: argb(255, 34, 100, 229),
            glass_highlight: argb(255, 255, 255, 255),
            shadow: argb(16, 0, 0, 0),
            border: argb(225, 222, 226, 236),
            border_hover: argb(195, 30, 58, 138),
            divider: argb(190, 224, 228, 238),
            ink: (10, 12, 16), // Deep Black text
            muted: (92, 100, 118),
            blue: (30, 58, 138),      // 20% Crisp Dark Blue
            blue_deep: (30, 58, 138),
            violet: (109, 40, 217),   // 10% Crisp Violet highlight
            violet_deep: (109, 40, 217),
            scroll_track: argb(145, 236, 239, 245),
            scroll_thumb: argb(195, 30, 58, 138),
        }
    }
}

#[cfg(target_os = "windows")]
static GDIP_INIT: Once = Once::new();

#[cfg(target_os = "windows")]
pub fn ensure_gdiplus() {
    GDIP_INIT.call_once(|| unsafe {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 0,
        };
        let mut token: usize = 0;
        let _ = GdiplusStartup(&mut token, &input, null_mut());
    });
}

#[cfg(target_os = "windows")]
unsafe fn create_round_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
    let d = (r * 2.0).min(w).min(h).max(1.0);
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    if !path.is_null() {
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
    }
    path
}


#[cfg(target_os = "windows")]
pub unsafe fn gp_draw_toggle_pill(
    gp: *mut GpGraphics,
    rc: RECT,
    enabled: bool,
    pal: &Palette,
) {
    let x = rc.left as f32;
    let y = rc.top as f32;
    let w = (rc.right - rc.left) as f32;
    let h = (rc.bottom - rc.top) as f32;
    let r = h * 0.5;
    if enabled {
        gp_fill_gradient_round_rect(
            gp,
            x,
            y,
            w,
            h,
            r,
            argb(255, 30, 58, 138),
            argb(255, 107, 37, 214),
            true,
            Some(argb(90, 255, 255, 255)),
        );
    } else {
        gp_fill_round_rect(gp, x, y, w, h, r, pal.pill_bot, Some(pal.border));
    }
    let pad = (h * 0.16).max(2.0);
    let ks = (h - pad * 2.0).max(6.0);
    let kx = if enabled { x + w - pad - ks } else { x + pad };
    gp_fill_round_rect(gp, kx, y + pad, ks, ks, ks * 0.5, argb(255, 255, 255, 255), None);
}

#[cfg(target_os = "windows")]
pub unsafe fn gp_fill_rect(gp: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, color: u32) {
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    if path.is_null() {
        return;
    }
    GdipAddPathRectangle(path, x, y, w, h);
    let mut br = null_mut();
    GdipCreateSolidFill(color, &mut br);
    if !br.is_null() {
        GdipFillPath(gp, br as *mut GpBrush, path);
        GdipDeleteBrush(br as *mut GpBrush);
    }
    GdipDeletePath(path);
}

#[cfg(target_os = "windows")]
pub unsafe fn gp_fill_round_rect(
    gp: *mut GpGraphics,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill_argb: u32,
    border_argb: Option<u32>,
) {
    let path = create_round_rect_path(x, y, w, h, r);
    if path.is_null() {
        return;
    }
    let mut br = null_mut();
    GdipCreateSolidFill(fill_argb, &mut br);
    if !br.is_null() {
        GdipFillPath(gp, br as *mut GpBrush, path);
        GdipDeleteBrush(br as *mut GpBrush);
    }
    if let Some(b_col) = border_argb {
        stroke_path(gp, path, b_col, 1.0);
    }
    GdipDeletePath(path);
}

#[cfg(target_os = "windows")]
pub unsafe fn gp_fill_gradient_round_rect(
    gp: *mut GpGraphics,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    c1: u32,
    c2: u32,
    horizontal: bool,
    border_argb: Option<u32>,
) {
    let path = create_round_rect_path(x, y, w, h, r);
    if path.is_null() {
        return;
    }
    let rf = RectF {
        X: x,
        Y: y,
        Width: w.max(1.0),
        Height: h.max(1.0),
    };
    let mode = if horizontal {
        LinearGradientModeHorizontal
    } else {
        LinearGradientModeVertical
    };
    let mut br: *mut GpLineGradient = null_mut();
    GdipCreateLineBrushFromRect(&rf, c1, c2, mode, WrapModeTileFlipXY, &mut br);
    if !br.is_null() {
        GdipFillPath(gp, br as *mut GpBrush, path);
        GdipDeleteBrush(br as *mut GpBrush);
    }
    if let Some(b_col) = border_argb {
        stroke_path(gp, path, b_col, 1.0);
    }
    GdipDeletePath(path);
}



/// Button styling variants modeled after rust-ui.com (shadcn/Radix primitives).
#[cfg(target_os = "windows")]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RuiBtnVariant {
    Primary,
    Secondary,
    Outline,
    Ghost,
    Destructive,
}

/// Badge tone variants modeled after rust-ui.com/docs/components/badge.
#[cfg(target_os = "windows")]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RuiBadgeTone {
    Muted,
    Blue,
    Violet,
    Live,
    Success,
    Outline,
}

/// Rust/UI `Card`: crisp structural container using neutral slate/white + subtle hairline border.
#[cfg(target_os = "windows")]
pub unsafe fn rui_card(
    gp: *mut GpGraphics,
    rc: RECT,
    r: f32,
    pal: &Palette,
    active: bool,
    hovered: bool,
    left_accent: bool,
) {
    let x = rc.left as f32;
    let y = rc.top as f32;
    let w = (rc.right - rc.left) as f32;
    let h = (rc.bottom - rc.top) as f32;
    let border = if active {
        argb(175, pal.violet.0, pal.violet.1, pal.violet.2)
    } else if hovered {
        pal.border_hover
    } else {
        pal.border
    };
    gp_fill_round_rect(gp, x, y + 1.5, w, h, r, pal.shadow, None);
    gp_fill_gradient_round_rect(gp, x, y, w, h, r, pal.glass_top, pal.glass_bot, false, Some(border));
    draw_top_specular_line(gp, x, y, w, r, pal.glass_highlight);
    if left_accent {
        gp_fill_gradient_round_rect(
            gp,
            x + 5.0,
            y + 12.0,
            2.6,
            (h - 24.0).max(8.0),
            1.3,
            argb(235, pal.blue_deep.0, pal.blue_deep.1, pal.blue_deep.2),
            argb(235, pal.violet_deep.0, pal.violet_deep.1, pal.violet_deep.2),
            false,
            None,
        );
    }
}

/// Rust/UI `TabsList` outer sunken track.
#[cfg(target_os = "windows")]
pub unsafe fn rui_tabs_track(gp: *mut GpGraphics, rc: RECT, r: f32, pal: &Palette) {
    let x = rc.left as f32;
    let y = rc.top as f32;
    let w = (rc.right - rc.left) as f32;
    let h = (rc.bottom - rc.top) as f32;
    gp_fill_round_rect(gp, x, y, w, h, r, pal.pill_bot, Some(pal.border));
}

/// Rust/UI `TabsTrigger` item inside a `TabsList`.
#[cfg(target_os = "windows")]
pub unsafe fn rui_tab_trigger(
    gp: *mut GpGraphics,
    rc: RECT,
    r: f32,
    pal: &Palette,
    active: bool,
    hovered: bool,
) {
    let x = rc.left as f32;
    let y = rc.top as f32;
    let w = (rc.right - rc.left) as f32;
    let h = (rc.bottom - rc.top) as f32;
    if active {
        gp_fill_gradient_round_rect(
            gp,
            x,
            y,
            w,
            h,
            r,
            pal.active_c1,
            pal.active_c2,
            true,
            Some(argb(120, 139, 92, 246)),
        );
    } else if hovered {
        gp_fill_round_rect(gp, x, y, w, h, r, pal.glass_hover_top, Some(pal.border));
    }
}

/// Rust/UI `Button` with semantic variants (`Primary`, `Secondary`, `Outline`, `Ghost`, `Destructive`).
#[cfg(target_os = "windows")]
pub unsafe fn rui_button(
    gp: *mut GpGraphics,
    rc: RECT,
    r: f32,
    pal: &Palette,
    variant: RuiBtnVariant,
    hovered: bool,
) {
    let x = rc.left as f32;
    let y = rc.top as f32;
    let w = (rc.right - rc.left) as f32;
    let h = (rc.bottom - rc.top) as f32;
    match variant {
        RuiBtnVariant::Primary => {
            let c1 = if hovered { argb(255, 34, 100, 229) } else { argb(255, 30, 58, 138) };
            let c2 = if hovered { argb(255, 124, 58, 237) } else { argb(255, 107, 37, 214) };
            gp_fill_gradient_round_rect(gp, x, y, w, h, r, c1, c2, true, Some(argb(95, 139, 92, 246)));
        }
        RuiBtnVariant::Secondary => {
            let fill = if hovered { pal.pill_hover_top } else { pal.pill_top };
            let bdr = if hovered { pal.border_hover } else { pal.border };
            gp_fill_round_rect(gp, x, y, w, h, r, fill, Some(bdr));
        }
        RuiBtnVariant::Outline => {
            let fill = if hovered { pal.pill_hover_bot } else { argb(0, 0, 0, 0) };
            let bdr = if hovered { pal.border_hover } else { pal.border };
            gp_fill_round_rect(gp, x, y, w, h, r, fill, Some(bdr));
        }
        RuiBtnVariant::Ghost => {
            if hovered {
                gp_fill_round_rect(gp, x, y, w, h, r, pal.pill_top, None);
            }
        }
        RuiBtnVariant::Destructive => {
            let a = if hovered { 68 } else { 38 };
            gp_fill_round_rect(gp, x, y, w, h, r, argb(a, 109, 40, 217), Some(argb(175, 139, 92, 246)));
        }
    }
}

/// Rust/UI `Badge` container returning its foreground text ARGB color.
#[cfg(target_os = "windows")]
pub unsafe fn rui_badge_bg(
    gp: *mut GpGraphics,
    rc: RECT,
    r: f32,
    pal: &Palette,
    tone: RuiBadgeTone,
) -> u32 {
    let x = rc.left as f32;
    let y = rc.top as f32;
    let w = (rc.right - rc.left) as f32;
    let h = (rc.bottom - rc.top) as f32;
    match tone {
        RuiBadgeTone::Live => {
            gp_fill_gradient_round_rect(
                gp,
                x,
                y,
                w,
                h,
                r,
                argb(255, 30, 58, 138),
                argb(255, 107, 37, 214),
                true,
                None,
            );
            argb(255, 255, 255, 255)
        }
        RuiBadgeTone::Blue => {
            gp_fill_round_rect(gp, x, y, w, h, r, argb(32, 37, 99, 235), Some(argb(85, 59, 130, 246)));
            argb(255, pal.blue.0, pal.blue.1, pal.blue.2)
        }
        RuiBadgeTone::Violet => {
            gp_fill_round_rect(gp, x, y, w, h, r, argb(30, 124, 58, 237), Some(argb(85, 167, 139, 250)));
            argb(255, pal.violet.0, pal.violet.1, pal.violet.2)
        }
        RuiBadgeTone::Success => {
            gp_fill_round_rect(gp, x, y, w, h, r, argb(42, 30, 58, 138), Some(argb(150, 139, 92, 246)));
            argb(255, pal.violet.0, pal.violet.1, pal.violet.2)
        }
        RuiBadgeTone::Outline => {
            gp_fill_round_rect(gp, x, y, w, h, r, pal.pill_bot, Some(pal.border));
            argb(255, pal.muted.0, pal.muted.1, pal.muted.2)
        }
        RuiBadgeTone::Muted => {
            gp_fill_round_rect(gp, x, y, w, h, r, pal.pill_top, None);
            argb(255, pal.muted.0, pal.muted.1, pal.muted.2)
        }
    }
}

/// Rust/UI `Status` presence dot with subtle outer halo ring.
#[cfg(target_os = "windows")]
pub unsafe fn rui_status_dot(gp: *mut GpGraphics, cx: f32, cy: f32, radius: f32, col: (u8, u8, u8), active: bool) {
    let halo_r = if active { radius * 2.3 } else { radius * 1.9 };
    let mut br_halo = null_mut();
    GdipCreateSolidFill(argb(if active { 68 } else { 42 }, col.0, col.1, col.2), &mut br_halo);
    if !br_halo.is_null() {
        GdipFillEllipse(gp, br_halo as *mut GpBrush, cx - halo_r, cy - halo_r, halo_r * 2.0, halo_r * 2.0);
        GdipDeleteBrush(br_halo as *mut GpBrush);
    }
    let mut br_dot = null_mut();
    GdipCreateSolidFill(argb(255, col.0, col.1, col.2), &mut br_dot);
    if !br_dot.is_null() {
        GdipFillEllipse(gp, br_dot as *mut GpBrush, cx - radius, cy - radius, radius * 2.0, radius * 2.0);
        GdipDeleteBrush(br_dot as *mut GpBrush);
    }
}

/// Rust/UI `ThemeToggle` icon button rendering crisp vector Sun (dark) or Crescent Moon (light).
#[cfg(target_os = "windows")]
pub unsafe fn rui_theme_toggle(
    gp: *mut GpGraphics,
    rc: RECT,
    r: f32,
    pal: &Palette,
    dark_mode: bool,
    hovered: bool,
) {
    rui_button(gp, rc, r, pal, RuiBtnVariant::Outline, hovered);
    let cx = (rc.left + rc.right) as f32 * 0.5;
    let cy = (rc.top + rc.bottom) as f32 * 0.5;
    let ink = if hovered {
        argb(255, pal.blue.0, pal.blue.1, pal.blue.2)
    } else {
        argb(255, pal.ink.0, pal.ink.1, pal.ink.2)
    };
    if dark_mode {
        // Sun icon (click switches to Light)
        let cr = 3.4f32;
        let mut pen = null_mut();
        GdipCreatePen1(ink, 1.4, UnitPixel, &mut pen);
        if !pen.is_null() {
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            GdipDrawEllipse(gp, pen, cx - cr, cy - cr, cr * 2.0, cr * 2.0);
            for k in 0..8 {
                let ang = k as f32 * std::f32::consts::FRAC_PI_4;
                let (sa, ca) = ang.sin_cos();
                GdipDrawLine(gp, pen, cx + ca * 5.2, cy + sa * 5.2, cx + ca * 6.8, cy + sa * 6.8);
            }
            GdipDeletePen(pen);
        }
    } else {
        // Crescent Moon icon (click switches to Dark)
        let mr = 5.6f32;
        let mut br = null_mut();
        GdipCreateSolidFill(ink, &mut br);
        if !br.is_null() {
            GdipFillEllipse(gp, br as *mut GpBrush, cx - mr, cy - mr, mr * 2.0, mr * 2.0);
            GdipDeleteBrush(br as *mut GpBrush);
        }
        let cutout_bg = if hovered { pal.pill_hover_bot } else { argb(255, pal.bg.0, pal.bg.1, pal.bg.2) };
        let mut br_cut = null_mut();
        GdipCreateSolidFill(cutout_bg, &mut br_cut);
        if !br_cut.is_null() {
            let cr = 4.6f32;
            GdipFillEllipse(gp, br_cut as *mut GpBrush, cx - cr + 2.6, cy - cr - 2.0, cr * 2.0, cr * 2.0);
            GdipDeleteBrush(br_cut as *mut GpBrush);
        }
    }
}

#[cfg(target_os = "windows")]
pub unsafe fn draw_top_specular_line(gp: *mut GpGraphics, x: f32, y: f32, w: f32, r: f32, col: u32) {
    let inset = r.clamp(4.0, (w * 0.25).max(4.0));
    if w <= inset * 2.0 + 4.0 {
        return;
    }
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(col, 1.0, UnitPixel, &mut pen);
    if !pen.is_null() {
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        GdipDrawLine(gp, pen, x + inset, y + 1.0, x + w - inset, y + 1.0);
        GdipDeletePen(pen);
    }
}

#[cfg(target_os = "windows")]
unsafe fn stroke_path(gp: *mut GpGraphics, path: *mut GpPath, color: u32, width: f32) {
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(color, width, UnitPixel, &mut pen);
    if !pen.is_null() {
        GdipDrawPath(gp, pen, path);
        GdipDeletePen(pen);
    }
}

#[cfg(target_os = "windows")]
unsafe fn draw_soft_orb(
    gp: *mut GpGraphics,
    cx: f32,
    cy: f32,
    radius: f32,
    r: u8,
    g: u8,
    b: u8,
    max_alpha: u8,
) {
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    if path.is_null() {
        return;
    }
    GdipAddPathEllipse(path, cx - radius, cy - radius, radius * 2.0, radius * 2.0);
    let mut pgb: *mut GpPathGradient = null_mut();
    GdipCreatePathGradientFromPath(path, &mut pgb);
    if !pgb.is_null() {
        let center = PointF { X: cx, Y: cy };
        GdipSetPathGradientCenterPoint(pgb, &center);
        GdipSetPathGradientCenterColor(pgb, argb(max_alpha, r, g, b));
        let surround = [argb(0, r, g, b)];
        let mut cnt = 1i32;
        GdipSetPathGradientSurroundColorsWithCount(pgb, surround.as_ptr(), &mut cnt);
        GdipFillEllipse(
            gp,
            pgb as *mut GpBrush,
            cx - radius,
            cy - radius,
            radius * 2.0,
            radius * 2.0,
        );
        GdipDeleteBrush(pgb as *mut GpBrush);
    }
    GdipDeletePath(path);
}

#[cfg(target_os = "windows")]
pub unsafe fn gp_draw_aurora_canvas(gp: *mut GpGraphics, w: f32, h: f32, dark: bool) {
    let pal = palette(dark);
    gp_fill_rect(gp, 0.0, 0.0, w, h, argb(255, pal.bg.0, pal.bg.1, pal.bg.2));
    if dark {
        // 70% Neutral Charcoal Gray + 20% Dark Blue atmospheric glow + 10% subtle Violet highlight
        draw_soft_orb(gp, w * 0.16, h * 0.12, w * 0.56, 30, 58, 138, 62);
        draw_soft_orb(gp, w * 0.86, h * 0.82, w * 0.44, 109, 40, 217, 28);
    } else {
        // 70% Crisp White + 20% Dark Blue whisper + 10% Violet highlight whisper
        draw_soft_orb(gp, w * 0.16, h * 0.12, w * 0.54, 30, 64, 175, 22);
        draw_soft_orb(gp, w * 0.86, h * 0.84, w * 0.42, 109, 40, 217, 13);
    }
}

#[cfg(target_os = "windows")]
fn font_family_exists(name: &str) -> bool {
    ensure_gdiplus();
    unsafe {
        let wide = to_wide(name);
        let mut fam: *mut GpFontFamily = null_mut();
        let st = GdipCreateFontFamilyFromName(wide.as_ptr(), null_mut(), &mut fam);
        if !fam.is_null() {
            GdipDeleteFontFamily(fam);
        }
        st == 0 && !fam.is_null()
    }
}

#[cfg(target_os = "windows")]
fn resolve_first_font(candidates: &[&'static str]) -> &'static str {
    for &c in candidates {
        if font_family_exists(c) {
            return c;
        }
    }
    "Segoe UI"
}

#[cfg(target_os = "windows")]
pub fn clean_display_font() -> &'static str {
    static DISPLAY: OnceLock<&'static str> = OnceLock::new();
    DISPLAY.get_or_init(|| {
        resolve_first_font(&[
            "SF Pro Display",
            "SF Pro",
            "Inter",
            "Segoe UI Variable Display",
            "Segoe UI",
        ])
    })
}

#[cfg(target_os = "windows")]
pub fn clean_body_font() -> &'static str {
    static BODY: OnceLock<&'static str> = OnceLock::new();
    BODY.get_or_init(|| {
        resolve_first_font(&[
            "SF Pro Text",
            "SF Pro Display",
            "Inter",
            "Segoe UI Variable Text",
            "Segoe UI",
        ])
    })
}

/// Apple-smooth GDI+ typography context using TextRenderingHintAntiAlias + GenericTypographic.
#[cfg(target_os = "windows")]
pub struct AppleTypo {
    pub fam_disp: *mut GpFontFamily,
    pub fam_body: *mut GpFontFamily,
    pub fmt_l: *mut GpStringFormat,
    pub fmt_c: *mut GpStringFormat,
    pub fmt_r: *mut GpStringFormat,
    pub fmt_wrap: *mut GpStringFormat,
}

#[cfg(target_os = "windows")]
impl AppleTypo {
    pub unsafe fn new() -> Self {
        let mut fam_disp = null_mut();
        let mut fam_body = null_mut();
        let dw = to_wide(clean_display_font());
        let bw = to_wide(clean_body_font());
        GdipCreateFontFamilyFromName(dw.as_ptr(), null_mut(), &mut fam_disp);
        GdipCreateFontFamilyFromName(bw.as_ptr(), null_mut(), &mut fam_body);

        let mut base_typ: *mut GpStringFormat = null_mut();
        GdipStringFormatGetGenericTypographic(&mut base_typ);
        let make_fmt = |align_h: i32, v_center: bool, wrap: bool| -> *mut GpStringFormat {
            let mut fmt: *mut GpStringFormat = null_mut();
            if !base_typ.is_null() {
                GdipCloneStringFormat(base_typ, &mut fmt);
            } else {
                GdipCreateStringFormat(0, 0, &mut fmt);
            }
            if !fmt.is_null() {
                GdipSetStringFormatAlign(fmt, align_h);
                GdipSetStringFormatLineAlign(
                    fmt,
                    if v_center { StringAlignmentCenter } else { StringAlignmentNear },
                );
                if wrap {
                    GdipSetStringFormatFlags(fmt, 0);
                    GdipSetStringFormatTrimming(fmt, StringTrimmingWord);
                } else {
                    GdipSetStringFormatFlags(fmt, StringFormatFlagsNoWrap);
                    GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);
                }
            }
            fmt
        };
        Self {
            fam_disp,
            fam_body,
            fmt_l: make_fmt(StringAlignmentNear, true, false),
            fmt_c: make_fmt(StringAlignmentCenter, true, false),
            fmt_r: make_fmt(StringAlignmentFar, true, false),
            fmt_wrap: make_fmt(StringAlignmentNear, false, true),
        }
    }

    pub unsafe fn font(&self, px_size: f32, bold: bool) -> *mut GpFont {
        let fam = if bold {
            if !self.fam_disp.is_null() { self.fam_disp } else { self.fam_body }
        } else {
            if !self.fam_body.is_null() { self.fam_body } else { self.fam_disp }
        };
        if fam.is_null() {
            return null_mut();
        }
        let mut f: *mut GpFont = null_mut();
        let style = if bold { FontStyleBold } else { FontStyleRegular };
        GdipCreateFont(fam, px_size.max(8.0), style, UnitPixel, &mut f);
        f
    }

    pub unsafe fn draw_single(
        &self,
        gp: *mut GpGraphics,
        font: *mut GpFont,
        text: &str,
        rc: RECT,
        col_argb: u32,
        align_h: i32,
    ) {
        if gp.is_null() || font.is_null() || text.is_empty() {
            return;
        }
        let fmt = match align_h {
            1 => self.fmt_c,
            2 => self.fmt_r,
            _ => self.fmt_l,
        };
        let mut br = null_mut();
        GdipCreateSolidFill(col_argb, &mut br);
        if !br.is_null() {
            GdipSetTextRenderingHint(gp, TextRenderingHintAntiAlias);
            let rf = RectF {
                X: rc.left as f32,
                Y: rc.top as f32,
                Width: (rc.right - rc.left).max(1) as f32,
                Height: (rc.bottom - rc.top).max(1) as f32,
            };
            let wide = to_wide(text);
            GdipDrawString(gp, wide.as_ptr(), -1, font, &rf, fmt, br as *mut GpBrush);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }

    pub unsafe fn draw_wrapped(
        &self,
        gp: *mut GpGraphics,
        font: *mut GpFont,
        text: &str,
        rc: RECT,
        col_argb: u32,
    ) {
        if gp.is_null() || font.is_null() || text.is_empty() {
            return;
        }
        let mut br = null_mut();
        GdipCreateSolidFill(col_argb, &mut br);
        if !br.is_null() {
            GdipSetTextRenderingHint(gp, TextRenderingHintAntiAlias);
            let rf = RectF {
                X: rc.left as f32,
                Y: rc.top as f32,
                Width: (rc.right - rc.left).max(1) as f32,
                Height: (rc.bottom - rc.top).max(1) as f32,
            };
            let wide = to_wide(text);
            GdipDrawString(gp, wide.as_ptr(), -1, font, &rf, self.fmt_wrap, br as *mut GpBrush);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }

    pub unsafe fn measure_wrapped_h(&self, gp: *mut GpGraphics, font: *mut GpFont, text: &str, max_w: i32) -> i32 {
        if gp.is_null() || font.is_null() || text.is_empty() {
            return 18;
        }
        let layout = RectF {
            X: 0.0,
            Y: 0.0,
            Width: max_w.max(40) as f32,
            Height: 8000.0,
        };
        let mut bbox = RectF { X: 0.0, Y: 0.0, Width: 0.0, Height: 0.0 };
        let wide = to_wide(text);
        GdipMeasureString(
            gp,
            wide.as_ptr(),
            -1,
            font,
            &layout,
            self.fmt_wrap,
            &mut bbox,
            null_mut(),
            null_mut(),
        );
        bbox.Height.ceil().max(18.0) as i32
    }
}

#[cfg(target_os = "windows")]
impl Drop for AppleTypo {
    fn drop(&mut self) {
        unsafe {
            for f in [self.fmt_l, self.fmt_c, self.fmt_r, self.fmt_wrap] {
                if !f.is_null() {
                    GdipDeleteStringFormat(f);
                }
            }
            if !self.fam_disp.is_null() {
                GdipDeleteFontFamily(self.fam_disp);
            }
            if !self.fam_body.is_null() {
                GdipDeleteFontFamily(self.fam_body);
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub unsafe fn gp_draw_text(
    gp: *mut GpGraphics,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pt_size: f32,
    bold: bool,
    color_argb: u32,
    align_center: bool,
) {
    let typo = AppleTypo::new();
    let font = typo.font((pt_size * 96.0 / 72.0).max(9.0), bold);
    let rc = RECT {
        left: x.round() as i32,
        top: y.round() as i32,
        right: (x + w).round() as i32,
        bottom: (y + h).round() as i32,
    };
    typo.draw_single(gp, font, text, rc, color_argb, if align_center { 1 } else { 0 });
    if !font.is_null() {
        GdipDeleteFont(font);
    }
}


/// Pure rigid-body + uniform scale pose for the 3 AVA triangles (`90%-110%` equilateral lock).
#[derive(Clone, Copy, Debug)]
pub struct AvaPose {
    pub scale: [f32; 3],
    pub dx: [f32; 3],
    pub dy: [f32; 3],
    pub rot_deg: [f32; 3],
    pub glow: [f32; 3],
}

/// Computes subtle living Pixar pose (70% calm idle breathing, 30% organic thinking/nod/wink
/// while open; attentive spring ear-perk on voice; elliptical thinking on process; staggered
/// delight hop on success; quizzical head-cock on quiet/error). All scales remain 0.90..=1.10.
pub fn compute_ava_pose(kind: u8, level: f32, bands: [f32; 3], phase: u32) -> AvaPose {
    let pi = std::f32::consts::PI;
    let lvl = level.clamp(0.0, 1.0);
    let b0 = bands[0].clamp(0.0, 1.0);
    let b1 = bands[1].clamp(0.0, 1.0);
    let b2 = bands[2].clamp(0.0, 1.0);

    match kind {
        // 1: Recording, 3: Speaking -> Attentive Listening / Voice Modulation
        1 | 3 => {
            let s0 = (0.90 + b0 * 0.20).clamp(0.90, 1.10);
            let s1 = (0.90 + b1 * 0.20).clamp(0.90, 1.10);
            let s2 = (0.90 + b2 * 0.20).clamp(0.90, 1.10);
            let spread = b1 * 3.8;
            let lean = (b2 - b0) * 5.0;
            AvaPose {
                scale: [s0, s1, s2],
                dx: [-spread, lean * 0.22, spread],
                dy: [-b0 * 2.4, b1 * 1.6, -b2 * 2.4],
                rot_deg: [-b0 * 3.6, lean, b2 * 3.6],
                glow: [
                    if b0 > 0.20 { (0.18 + b0 * 0.55).max(lvl * 0.3) } else { 0.0 },
                    if b1 > 0.16 { (0.24 + b1 * 0.65).max(lvl * 0.4) } else { 0.0 },
                    if b2 > 0.20 { (0.18 + b2 * 0.55).max(lvl * 0.3) } else { 0.0 },
                ],
            }
        }
        // 2: Processing / Thinking -> Overlapping elliptical orbital arcs & gentle ponderous lean
        2 => {
            let t = phase as f32 * 0.15;
            let w0 = t;
            let w1 = t - 1.05;
            let w2 = t - 2.10;
            AvaPose {
                scale: [
                    (1.0 + w0.sin() * 0.075).clamp(0.90, 1.10),
                    (1.0 + w1.sin() * 0.085).clamp(0.90, 1.10),
                    (1.0 + w2.sin() * 0.075).clamp(0.90, 1.10),
                ],
                dx: [w0.cos() * 2.0, w1.cos() * 2.6, w2.cos() * 2.0],
                dy: [w0.sin() * -2.6 - 0.6, w1.sin() * -3.4 - 0.9, w2.sin() * -2.6 - 0.6],
                rot_deg: [w0.cos() * -3.2, w1.cos() * 3.8, w2.cos() * 3.2],
                glow: [0.10, 0.35 + (w1.sin() * 0.5 + 0.5) * 0.30, 0.10],
            }
        }
        // 4: Success / Pasted -> One-shot 1-2-3 staggered buoyant hop & violet shimmer (phase 0..36)
        4 => {
            if phase == 0 || phase >= 36 {
                return AvaPose {
                    scale: [1.0, 1.0, 1.0],
                    dx: [0.0; 3],
                    dy: [0.0; 3],
                    rot_deg: [0.0; 3],
                    glow: [0.0; 3],
                };
            }
            let t = phase as f32 * 0.018; // seconds
            let offsets = [0.0f32, 0.09, 0.18];
            let mut scale = [1.0f32; 3];
            let mut dx = [0.0f32; 3];
            let mut dy = [0.0f32; 3];
            let mut rot_deg = [0.0f32; 3];
            let mut glow = [0.0f32; 3];
            for i in 0..3 {
                let loc = t - offsets[i];
                if loc > 0.0 && loc < 0.42 {
                    let p = ((loc / 0.42) * pi).sin();
                    scale[i] = (1.0 + 0.085 * p).clamp(0.90, 1.10);
                    dy[i] = -5.4 * p;
                    rot_deg[i] = match i {
                        0 => -4.0 * p,
                        2 => 4.0 * p,
                        _ => 2.8 * p,
                    };
                    dx[i] = match i {
                        0 => -1.4 * p,
                        2 => 1.4 * p,
                        _ => 0.0,
                    };
                    glow[i] = 0.20 + p * 0.55;
                }
            }
            AvaPose { scale, dx, dy, rot_deg, glow }
        }
        // 5: Error / Quiet Mic -> One-shot Quizzical ("Hmm?") shake + curious 5.5 deg head-cock
        5 => {
            if phase == 0 || phase >= 46 {
                return AvaPose {
                    scale: [1.0, 1.0, 1.0],
                    dx: [0.0; 3],
                    dy: [0.0; 3],
                    rot_deg: [0.0; 3],
                    glow: [0.0; 3],
                };
            }
            let t = phase as f32 * 0.018;
            let shake = if t < 0.36 {
                let u = t / 0.36;
                (u * pi * 3.0).sin() * (1.0 - u) * 3.8
            } else {
                0.0
            };
            let cock = if (0.14..0.82).contains(&t) {
                (((t - 0.14) / 0.68) * pi).sin()
            } else {
                0.0
            };
            AvaPose {
                scale: [
                    (1.0 - cock * 0.045).clamp(0.90, 1.10),
                    (1.0 + cock * 0.055).clamp(0.90, 1.10),
                    (1.0 + cock * 0.030).clamp(0.90, 1.10),
                ],
                dx: [shake * 0.75, shake, shake * 0.75],
                dy: [cock * 2.0, -cock * 1.4, -cock * 2.2],
                rot_deg: [cock * 2.8, cock * 5.6, cock * 2.6],
                glow: [0.0, cock * 0.35, 0.0],
            }
        }
        // 0: Idle / 6: Warm Nod (6 can also be triggered explicitly for UI showcase)
        6 => {
            // Explicit Warm Nod showcase frame or one-shot
            let t = (phase as f32 * 0.033) % 1.1;
            let (dy_m, dy_s, tuck, s_m, s_s) = if t < 0.24 {
                let p = ((t / 0.24) * pi * 0.5).sin();
                (-2.2 * p, -1.4 * p, 0.0, 1.04, 1.02)
            } else if t < 0.62 {
                let p = (((t - 0.24) / 0.38) * pi).sin();
                (5.2 * p, 2.8 * p, 3.2 * p, 0.95, 1.03)
            } else {
                let u = (t - 0.62) / 0.48;
                let damp = (-u * 4.5).exp() * (u * pi * 2.0).sin();
                (-2.0 * damp, -1.0 * damp, 0.0, 1.0, 1.0)
            };
            AvaPose {
                scale: [s_s, s_m, s_s],
                dx: [tuck * 0.35, 0.0, -tuck * 0.35],
                dy: [dy_s, dy_m, dy_s],
                rot_deg: [tuck, 0.0, -tuck],
                glow: [0.0, (dy_m.max(0.0) / 5.2) * 0.40, 0.0],
            }
        }
        // Default 0: Living Awake Idle -> 70% calm staggered breath, 15% curious think, 8% nod, 7% smile/blink
        _ => {
            if phase == 0 {
                return AvaPose {
                    scale: [1.0, 1.0, 1.0],
                    dx: [0.0; 3],
                    dy: [0.0; 3],
                    rot_deg: [0.0; 3],
                    glow: [0.0; 3],
                };
            }
            let t = phase as f32 * 0.033;
            let cycle = t % 10.0;
            if cycle < 7.0 {
                // 70%: Calm staggered diaphragm breathing (~100% poised)
                let bm = (t * 1.9).sin();
                let bl = (t * 1.9 - 0.55).sin();
                let br = (t * 1.9 - 0.80).sin();
                AvaPose {
                    scale: [
                        (1.0 + bl * 0.030).clamp(0.90, 1.10),
                        (1.0 + bm * 0.040).clamp(0.90, 1.10),
                        (1.0 + br * 0.030).clamp(0.90, 1.10),
                    ],
                    dx: [0.0; 3],
                    dy: [-bl * 1.3, -bm * 1.9, -br * 1.3],
                    rot_deg: [0.0; 3],
                    glow: [0.0, 0.08 + (bm * 0.5 + 0.5) * 0.12, 0.0],
                }
            } else if cycle < 8.5 {
                // 15%: Subtle curious Thinking drift
                let u = (cycle - 7.0) / 1.5;
                let env = (u * pi).sin();
                let w = u * pi * 2.0;
                AvaPose {
                    scale: [
                        (1.0 + w.sin() * 0.055 * env).clamp(0.90, 1.10),
                        (1.0 + (w - 0.9).sin() * 0.065 * env).clamp(0.90, 1.10),
                        (1.0 + (w - 1.8).sin() * 0.055 * env).clamp(0.90, 1.10),
                    ],
                    dx: [w.cos() * 1.8 * env, (w - 0.9).cos() * 2.4 * env, (w - 1.8).cos() * 1.8 * env],
                    dy: [w.sin() * -2.2 * env, (w - 0.9).sin() * -2.8 * env, (w - 1.8).sin() * -2.2 * env],
                    rot_deg: [-2.6 * env * w.cos(), 4.2 * env, 2.6 * env * w.cos()],
                    glow: [0.0, 0.28 * env, 0.0],
                }
            } else if cycle < 9.3 {
                // 8%: Subtle Warm Affirming Nod
                let u = (cycle - 8.5) / 0.8;
                let nod = if u < 0.28 {
                    -((u / 0.28) * pi * 0.5).sin() * 1.8
                } else {
                    (((u - 0.28) / 0.72) * pi).sin() * 4.4
                };
                let env = (u * pi).sin();
                AvaPose {
                    scale: [1.0 + 0.025 * env, 1.0 - 0.03 * (nod.max(0.0) / 4.4), 1.0 + 0.025 * env],
                    dx: [1.1 * env, 0.0, -1.1 * env],
                    dy: [nod * 0.55, nod, nod * 0.55],
                    rot_deg: [2.4 * env, 0.0, -2.4 * env],
                    glow: [0.0, 0.24 * env, 0.0],
                }
            } else {
                // 7%: Subtle Joyful Micro-Hop & Calm Settle
                let u = (cycle - 9.3) / 0.7;
                let hop = (u * pi).sin();
                AvaPose {
                    scale: [
                        (1.0 + 0.05 * hop).clamp(0.90, 1.10),
                        (1.0 + 0.065 * hop).clamp(0.90, 1.10),
                        (1.0 + 0.05 * hop).clamp(0.90, 1.10),
                    ],
                    dx: [-1.2 * hop, 0.0, 1.2 * hop],
                    dy: [-2.6 * hop, -3.4 * hop, -2.6 * hop],
                    rot_deg: [-2.8 * hop, 1.8 * hop, 2.8 * hop],
                    glow: [0.12 * hop, 0.36 * hop, 0.12 * hop],
                }
            }
        }
    }
}

/// Iconic 3-triangle geometric AVA emblem (`A` up, `V` down, `A` up) with exact 60-60-60 equilateral
/// proportions scaled around each triangle's true geometric centroid, frozen strictly at 90%-110%.
#[cfg(target_os = "windows")]
pub unsafe fn gp_draw_ava_triangles(
    gp: *mut GpGraphics,
    cx: f32,
    cy: f32,
    width: f32,
    kind: u8,
    level: f32,
    bands: [f32; 3],
    phase: u32,
    dark_mode: bool,
) {
    let _ = dark_mode;
    let pose = compute_ava_pose(kind, level, bands, phase);

    // Immutable brand colors matching AVA SVG (#2264E5 Dark Blue, #6B25D6 Violet, #2264E5 Dark Blue).
    let cols = [
        (34u8, 100u8, 229u8),
        (107u8, 37u8, 214u8),
        (34u8, 100u8, 229u8),
    ];

    let k = width / 128.0;
    let base_side = 52.0 * k;
    let sqrt3_half = 0.8660254f32;
    let base_h = base_side * sqrt3_half;
    let base_gap = 32.0 * k;
    let base_x = [cx - base_gap, cx, cx + base_gap];
    let up_flag = [true, false, true];

    for i in 0..3 {
        let g = pose.glow[i];
        if g > 0.04 {
            let gx = base_x[i] + pose.dx[i] * k;
            let gy = cy + pose.dy[i] * k;
            draw_soft_orb(
                gp,
                gx,
                gy,
                width * if i == 1 { 0.36 } else { 0.30 },
                cols[i].0,
                cols[i].1,
                cols[i].2,
                (g * 72.0).clamp(0.0, 90.0) as u8,
            );
        }
    }

    // Rotate rigidly and scale uniformly around each triangle's true geometric centroid.
    for i in 0..3 {
        let s = pose.scale[i];
        let th = base_h * s;
        let hw = (base_side * s) * 0.5;
        let up = up_flag[i];
        let centroid_x = base_x[i] + pose.dx[i] * k;
        let centroid_y = if up {
            cy + base_h * (1.0 / 6.0) + pose.dy[i] * k
        } else {
            cy - base_h * (1.0 / 6.0) + pose.dy[i] * k
        };

        let local_pts = if up {
            [
                (-hw, th * (1.0 / 3.0)),
                (0.0, -th * (2.0 / 3.0)),
                (hw, th * (1.0 / 3.0)),
            ]
        } else {
            [
                (-hw, -th * (1.0 / 3.0)),
                (0.0, th * (2.0 / 3.0)),
                (hw, -th * (1.0 / 3.0)),
            ]
        };

        let rad = pose.rot_deg[i] * (std::f32::consts::PI / 180.0);
        let (sa, ca) = rad.sin_cos();
        let pts: [PointF; 3] = local_pts.map(|(vx, vy)| PointF {
            X: centroid_x + vx * ca - vy * sa,
            Y: centroid_y + vx * sa + vy * ca,
        });

        let mut br = null_mut();
        GdipCreateSolidFill(argb(255, cols[i].0, cols[i].1, cols[i].2), &mut br);
        if !br.is_null() {
            GdipFillPolygon(gp, br as *mut GpBrush, pts.as_ptr(), 3, FillModeAlternate);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }
}


/// Exact 49x49 Version-8 UPI QR bitmask (center circle r <= 5.5 modules cleared for Agnaa emblem).
/// Decodes to: upi://pay?pa=8826214348@ybl&pn=M%20%20SRIDHAR&mc=0000&mode=02&purpose=00
#[cfg(target_os = "windows")]
pub const AGNAA_UPI_QR_ROWS: [u64; 49] = [
    0x1FD210997297F, 0x104ED4FB63741, 0x175D6484AE35D, 0x174CE43C3B25D, 0x1750D5FC7205D, 0x10426144F2441, 0x1FD555555557F,
    0x001C9FC4A5F00, 0x00C9CB7E46255, 0x1D2EED03F84EB, 0x024A61FBF2278, 0x1A8AF4F49DC83, 0x117F1EC0E1CDE, 0x138CB4ABCB243,
    0x06DD4502689C2, 0x0200BE2D776B6, 0x08D492F713A21, 0x003AFAFE923B8, 0x02F6A27CE66E7, 0x0DBE1A81E1339, 0x005BB400AB005,
    0x103EDA002FC72, 0x0FF31C005D7F7, 0x071804004091B, 0x07585C004BD50, 0x1B1CC40058311, 0x01F36C007F3FE, 0x03BB56001E504,
    0x18687A008522A, 0x03A0E0814BD85, 0x1CE241FE329D1, 0x179D9C34E7E0A, 0x0072FC6581162, 0x1EAD2C1477449, 0x014ECACF0122A,
    0x1410AAE14F594, 0x0265FA127C33D, 0x0C07C47D41C7C, 0x08D171BFFA84E, 0x0E1638A35BB48, 0x1C49607D2C7FB, 0x001569452FF13,
    0x1FCC26572ED5F, 0x1059AC47C331B, 0x174E87FCC29FE, 0x17462DDDB5F95, 0x1746F20A67EED, 0x104504A20BAF5, 0x1FC53705B2355,
];

/// Authentic AGNAA™ Foundation vector brand mark from `assets/agnaa_brand_tm_bw.svg`.
/// Renders in pure `col` (`#FFFFFF` white on dark surfaces) with transparent cutouts via `FillModeAlternate`.
/// Returns total rendered pixel width including the superscript `™`.
#[cfg(target_os = "windows")]
pub unsafe fn gp_draw_agnaa_brand_mark(
    gp: *mut GpGraphics,
    typo: &AppleTypo,
    x: f32,
    y: f32,
    height: f32,
    col: u32,
) -> f32 {
    const MIN_X: f32 = 104.5;
    const MIN_Y: f32 = 603.8;
    const RAW_W: f32 = 3895.5 - MIN_X;
    const RAW_H: f32 = 3397.1 - MIN_Y;

    let k = height / RAW_H;
    let pt = |px: f32, py: f32| PointF {
        X: x + (px - MIN_X) * k,
        Y: y + (py - MIN_Y) * k,
    };

    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    if !path.is_null() {
        let letter_a1 = [
            pt(104.5, 3397.1), pt(104.5, 1340.9), pt(703.1, 1108.1), pt(703.1, 3397.1),
            pt(503.5, 3397.1), pt(503.5, 2200.0), pt(304.0, 2200.0), pt(304.0, 3397.1),
        ];
        let letter_g = [
            pt(902.6, 3197.6), pt(902.6, 3397.1), pt(1501.1, 3397.1), pt(1501.1, 797.7),
            pt(902.6, 1030.5), pt(902.6, 2200.0), pt(1301.6, 2200.0), pt(1301.6, 3197.6),
        ];
        let letter_n = [
            pt(1700.7, 3397.1), pt(1900.2, 3397.1), pt(1900.2, 856.7), pt(1999.9, 817.8),
            pt(2099.7, 856.7), pt(2099.7, 3397.1), pt(2299.2, 3397.1), pt(2299.2, 720.1),
            pt(1999.9, 603.8), pt(1700.7, 720.1),
        ];
        let letter_a2 = [
            pt(2498.9, 1011.8), pt(2897.9, 1167.0), pt(2897.9, 2000.4), pt(2498.9, 2000.4),
            pt(2498.9, 3397.1), pt(3097.4, 3397.1), pt(3097.4, 1030.5), pt(2498.9, 797.7),
        ];
        let letter_a3 = [
            pt(3296.9, 1108.1), pt(3895.5, 1340.9), pt(3895.5, 3397.1), pt(3696.0, 3397.1),
            pt(3696.0, 2200.0), pt(3496.5, 2200.0), pt(3496.5, 3397.1), pt(3296.9, 3397.1),
        ];
        let cut_1 = [pt(304.0, 2000.4), pt(503.5, 2000.4), pt(503.5, 1399.8), pt(304.0, 1477.3)];
        let cut_2 = [pt(3496.5, 1399.8), pt(3696.0, 1477.3), pt(3696.0, 2000.4), pt(3496.5, 2000.4)];
        let cut_3 = [pt(2698.4, 2200.0), pt(2897.9, 2200.0), pt(2897.9, 3197.6), pt(2698.4, 3197.6)];
        let cut_4 = [pt(1102.1, 1167.0), pt(1301.6, 1089.4), pt(1301.6, 2000.4), pt(1102.1, 2000.4)];

        for poly in [
            letter_a1.as_slice(),
            letter_g.as_slice(),
            letter_n.as_slice(),
            letter_a2.as_slice(),
            letter_a3.as_slice(),
            cut_1.as_slice(),
            cut_2.as_slice(),
            cut_3.as_slice(),
            cut_4.as_slice(),
        ] {
            GdipAddPathPolygon(path, poly.as_ptr(), poly.len() as i32);
        }

        let mut br = null_mut();
        GdipCreateSolidFill(col, &mut br);
        if !br.is_null() {
            GdipFillPath(gp, br as *mut GpBrush, path);
            GdipDeleteBrush(br as *mut GpBrush);
        }
        GdipDeletePath(path);
    }

    let letter_w = RAW_W * k;
    let tm_sz = (height * 0.34).clamp(7.5, 18.0);
    let tm_x = (x + letter_w + (height * 0.06).max(1.5)).round() as i32;
    let tm_y = (y + (1160.0 - MIN_Y) * k - tm_sz * 0.2).round() as i32;
    let tm_w = (tm_sz * 1.15).ceil() as i32;
    let f_tm = typo.font(tm_sz, true);
    if !f_tm.is_null() {
        typo.draw_single(gp, f_tm, "™", rect(tm_x, tm_y, tm_w + 4, (tm_sz * 1.4).ceil() as i32), col, 0);
        GdipDeleteFont(f_tm);
    }
    letter_w + tm_w as f32 + (height * 0.08).max(1.5)
}

/// Crisp 3-triangle Agnaa Delta Prism emblem matching assets/ava_delta_prism.svg.
#[cfg(target_os = "windows")]
pub unsafe fn gp_draw_agnaa_delta_logo(gp: *mut GpGraphics, cx: f32, cy: f32, size: f32) {
    let sc_k = size / 128.0;
    let pt = |x: f32, y: f32| PointF {
        X: cx + (x - 64.0) * sc_k,
        Y: cy + (y - 64.0) * sc_k,
    };
    let tris: [([PointF; 3], u32); 3] = [
        ([pt(6.0, 86.52), pt(32.0, 41.48), pt(58.0, 86.52)], argb(255, 34, 100, 229)),
        ([pt(38.0, 41.48), pt(64.0, 86.52), pt(90.0, 41.48)], argb(255, 107, 37, 214)),
        ([pt(70.0, 86.52), pt(96.0, 41.48), pt(122.0, 86.52)], argb(255, 34, 100, 229)),
    ];
    for (pts, col) in tris {
        let mut br = null_mut();
        GdipCreateSolidFill(col, &mut br);
        if !br.is_null() {
            GdipFillPolygon(gp, br as *mut GpBrush, pts.as_ptr(), 3, FillModeAlternate);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }
}

/// Strictly monochrome White-Gray-White 3-triangle AVA mark for pure Black QR circle centers.
#[cfg(target_os = "windows")]
unsafe fn gp_draw_agnaa_delta_logo_bw(gp: *mut GpGraphics, cx: f32, cy: f32, size: f32) {
    let sc_k = size / 128.0;
    let pt = |x: f32, y: f32| PointF {
        X: cx + (x - 64.0) * sc_k,
        Y: cy + (y - 64.0) * sc_k,
    };
    let white = argb(255, 255, 255, 255);
    let gray = argb(255, 142, 142, 142);

    let polys: [([PointF; 3], u32); 3] = [
        ([pt(6.0, 86.52), pt(32.0, 41.48), pt(58.0, 86.52)], white),
        ([pt(38.0, 41.48), pt(64.0, 86.52), pt(90.0, 41.48)], gray),
        ([pt(70.0, 86.52), pt(96.0, 41.48), pt(122.0, 86.52)], white),
    ];
    for (pts, col) in polys {
        let mut br = null_mut();
        GdipCreateSolidFill(col, &mut br);
        if !br.is_null() {
            GdipFillPolygon(gp, br as *mut GpBrush, pts.as_ptr(), 3, FillModeAlternate);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }
}

/// Crisp integer-snapped strictly Black & White Agnaa UPI QR card (`8826214348@ybl`).
#[cfg(target_os = "windows")]
pub unsafe fn gp_draw_agnaa_upi_qr(
    gp: *mut GpGraphics,
    x: f32,
    y: f32,
    size: f32,
    dark_mode: bool,
) {
    let card_bg = argb(255, 255, 255, 255);
    let card_border = if dark_mode { None } else { Some(argb(255, 212, 212, 212)) };
    let mod_col = argb(255, 0, 0, 0);
    gp_fill_round_rect(gp, x, y, size, size, 14.0, card_bg, card_border);

    // Snap module size to crisp whole pixels for 100% camera scan fidelity across DPIs
    let cell_i = ((size * 0.84) / 49.0).floor().max(2.0) as i32;
    let cell = cell_i as f32;
    let qr_px_i = cell_i * 49;
    let qr_px = qr_px_i as f32;
    let qx0_i = (x + (size - qr_px) * 0.5).round() as i32;
    let qy0_i = (y + (size - qr_px) * 0.5).round() as i32;
    let qx0 = qx0_i as f32;
    let qy0 = qy0_i as f32;

    let mut rects = Vec::with_capacity(1400);
    for (r, &bits) in AGNAA_UPI_QR_ROWS.iter().enumerate() {
        for c in 0..49usize {
            if (bits >> (48 - c)) & 1 == 1 {
                rects.push(GpRect {
                    X: qx0_i + (c as i32) * cell_i,
                    Y: qy0_i + (r as i32) * cell_i,
                    Width: cell_i,
                    Height: cell_i,
                });
            }
        }
    }
    if !rects.is_empty() {
        GdipSetSmoothingMode(gp, SmoothingModeNone);
        GdipSetPixelOffsetMode(gp, PixelOffsetModeNone);
        let mut br = null_mut();
        GdipCreateSolidFill(mod_col, &mut br);
        if !br.is_null() {
            GdipFillRectanglesI(gp, br as *mut GpBrush, rects.as_ptr(), rects.len() as i32);
            GdipDeleteBrush(br as *mut GpBrush);
        }
        GdipSetSmoothingMode(gp, SmoothingModeAntiAlias8x8);
        GdipSetPixelOffsetMode(gp, PixelOffsetModeDefault);
    }

    // Strictly Black & White center circular Agnaa medallion inside cleared white halo
    let qcx = qx0 + qr_px * 0.5;
    let qcy = qy0 + qr_px * 0.5;
    let med_r = cell * 5.25;
    let outer_r = med_r + 2.2;

    let mut br_pad = null_mut();
    GdipCreateSolidFill(card_bg, &mut br_pad);
    if !br_pad.is_null() {
        GdipFillEllipse(gp, br_pad as *mut GpBrush, qcx - outer_r, qcy - outer_r, outer_r * 2.0, outer_r * 2.0);
        GdipDeleteBrush(br_pad as *mut GpBrush);
    }
    let mut br_med = null_mut();
    GdipCreateSolidFill(mod_col, &mut br_med);
    if !br_med.is_null() {
        GdipFillEllipse(gp, br_med as *mut GpBrush, qcx - med_r, qcy - med_r, med_r * 2.0, med_r * 2.0);
        GdipDeleteBrush(br_med as *mut GpBrush);
    }
    gp_draw_agnaa_delta_logo_bw(gp, qcx, qcy, med_r * 1.48);
}

#[cfg(target_os = "windows")]
pub unsafe fn gp_draw_rank_shield(
    gp: *mut GpGraphics,
    cx: f32,
    cy: f32,
    size: f32,
    level: u8,
    dark_mode: bool,
) {
    let r = (size * 0.5).max(3.0);
    let outline: [PointF; 6] = [
        PointF { X: cx, Y: cy - r * 0.94 },
        PointF { X: cx + r * 0.80, Y: cy - r * 0.66 },
        PointF { X: cx + r * 0.72, Y: cy + r * 0.16 },
        PointF { X: cx, Y: cy + r * 0.96 },
        PointF { X: cx - r * 0.72, Y: cy + r * 0.16 },
        PointF { X: cx - r * 0.80, Y: cy - r * 0.66 },
    ];
    let left_facet: [PointF; 4] = [
        PointF { X: cx, Y: cy - r * 0.88 },
        PointF { X: cx, Y: cy + r * 0.90 },
        PointF { X: cx - r * 0.66, Y: cy + r * 0.15 },
        PointF { X: cx - r * 0.74, Y: cy - r * 0.62 },
    ];

    let (top_col, bot_col, rim_col, emblem_col) = if level >= 7 {
        (
            argb(255, 250, 204, 21),
            argb(255, 139, 92, 246),
            argb(255, 254, 240, 138),
            argb(255, 255, 255, 255),
        )
    } else if level >= 6 {
        (
            argb(255, 167, 139, 250),
            argb(255, 59, 130, 246),
            if dark_mode { argb(245, 224, 231, 255) } else { argb(255, 109, 40, 217) },
            argb(255, 255, 255, 255),
        )
    } else {
        (
            argb(255, 139, 92, 246),
            argb(255, 37, 99, 235),
            if dark_mode { argb(210, 196, 181, 253) } else { argb(230, 91, 33, 182) },
            argb(245, 255, 255, 255),
        )
    };

    let rc_grad = RectF {
        X: cx - r,
        Y: cy - r,
        Width: r * 2.0,
        Height: r * 2.0,
    };
    let mut grad: *mut GpLineGradient = null_mut();
    GdipCreateLineBrushFromRect(
        &rc_grad,
        top_col,
        bot_col,
        LinearGradientModeVertical,
        WrapModeTileFlipXY,
        &mut grad,
    );
    if !grad.is_null() {
        GdipFillPolygon(gp, grad as *mut GpBrush, outline.as_ptr(), 6, FillModeAlternate);
        GdipDeleteBrush(grad as *mut GpBrush);
    }

    let mut sheen = null_mut();
    GdipCreateSolidFill(argb(46, 255, 255, 255), &mut sheen);
    if !sheen.is_null() {
        GdipFillPolygon(gp, sheen as *mut GpBrush, left_facet.as_ptr(), 4, FillModeAlternate);
        GdipDeleteBrush(sheen as *mut GpBrush);
    }

    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    if !path.is_null() {
        GdipAddPathPolygon(path, outline.as_ptr(), 6);
        let mut pen: *mut GpPen = null_mut();
        GdipCreatePen1(rim_col, (size * 0.10).max(1.0), UnitPixel, &mut pen);
        if !pen.is_null() {
            GdipDrawPath(gp, pen, path);
            GdipDeletePen(pen);
        }
        GdipDeletePath(path);
    }

    let star_r = r * if level >= 6 { 0.40 } else { 0.28 };
    let spark: [PointF; 8] = [
        PointF { X: cx, Y: cy - star_r },
        PointF { X: cx + star_r * 0.28, Y: cy - star_r * 0.28 },
        PointF { X: cx + star_r, Y: cy },
        PointF { X: cx + star_r * 0.28, Y: cy + star_r * 0.28 },
        PointF { X: cx, Y: cy + star_r },
        PointF { X: cx - star_r * 0.28, Y: cy + star_r * 0.28 },
        PointF { X: cx - star_r, Y: cy },
        PointF { X: cx - star_r * 0.28, Y: cy - star_r * 0.28 },
    ];
    let mut emb = null_mut();
    GdipCreateSolidFill(emblem_col, &mut emb);
    if !emb.is_null() {
        GdipFillPolygon(gp, emb as *mut GpBrush, spark.as_ptr(), 8, FillModeAlternate);
        GdipDeleteBrush(emb as *mut GpBrush);
    }
}

#[cfg(target_os = "windows")]
pub unsafe fn dpi_scale(hwnd: HWND) -> f32 {
    let dpi = GetDpiForWindow(hwnd);
    if dpi > 0 {
        dpi as f32 / 96.0
    } else {
        1.0
    }
}

#[cfg(target_os = "windows")]
pub fn sc(v: i32, s: f32) -> i32 {
    (v as f32 * s).round() as i32
}

#[cfg(target_os = "windows")]
pub const fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

#[cfg(target_os = "windows")]
pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[cfg(target_os = "windows")]
pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[cfg(target_os = "windows")]
pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[test]
    fn all_ava_poses_preserve_90_to_110_uniform_scale() {
        for kind in 0..=6u8 {
            for phase in [0u32, 8, 18, 28, 75, 225, 270, 295] {
                let pose = compute_ava_pose(kind, 0.8, [0.25, 1.0, 0.6], phase);
                for s in pose.scale {
                    assert!(
                        (0.899..=1.101).contains(&s),
                        "kind={kind} phase={phase} scale={s} out of 90%-110%"
                    );
                }
            }
        }
    }
}