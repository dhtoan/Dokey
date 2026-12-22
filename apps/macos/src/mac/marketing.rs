// Dokey for macOS - `Dokey --render-marketing <dir>`: draws the README banner
// and window screenshots from the real control panel, with sample data.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::rc::Rc;

use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSAffineTransformNSAppKitAdditions, NSApplicationActivationPolicy, NSAttributedStringNSStringDrawing, NSBezierPath,
    NSColor, NSGradient, NSGradientDrawingOptions, NSImage, NSShadow,
};
use objc2_foundation::{NSAffineTransform, NSArray, NSSize};

use super::bitmap::{cached, draw, image_of, snapshot, write_image};
use super::control_panel::{ControlPanel, FrontApp, PanelDelegate};
use super::controls::{
    gradient, palette, restore_graphics_state, rounded, save_graphics_state, BadgeShape, BadgeSymbol, GlossyBadge,
};
use super::util::{app, point, rect, rgb, size, styled, system_font, white, RectExt, Weight};
use crate::apps::AppKind;
use crate::l10n::{self, tr};

struct SampleData;

impl PanelDelegate for SampleData {
    fn toggle_mode(&self) {}

    fn settings_changed(&self) {}

    fn show_permission(&self) {}

    /// A neutral example: no third-party icons in promotional images.
    fn front_app(&self) -> Option<FrontApp> {
        Some(FrontApp { name: "Chrome".to_string(), kind: AppKind::Browser, icon: None })
    }

    fn tap_running(&self) -> bool {
        true
    }

    fn clear_excluded(&self) {}

    fn check_updates(&self) {}

    fn set_language(&self, _code: &str) {}

    fn edit_count(&self) -> usize {
        1284
    }
}

/// Pixels per point: sharp on Retina screens, still light enough for a README.
const SCALE: f64 = 1.5;

/// Returns the exit code of the process.
pub fn render(mtm: MainThreadMarker, directory: &str) -> i32 {
    match render_all(mtm, directory) {
        Some(()) => 0,
        None => 1,
    }
}

fn render_all(mtm: MainThreadMarker, directory: &str) -> Option<()> {
    app(mtm).setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    let panel = ControlPanel::new(mtm);
    panel.set_delegate(Rc::new(SampleData));
    panel.set_assume_ready(true);
    let view = panel.content_view()?;
    // A directory that cannot be made shows as a file that cannot be written.
    let _ = std::fs::create_dir_all(directory);

    let mut first_shot = None;
    for (page, name) in ["dashboard", "typing", "quick", "apps", "about"].into_iter().enumerate() {
        panel.refresh();
        panel.show_page(page);
        view.layoutSubtreeIfNeeded();
        let content = snapshot(&view, SCALE)?;
        let shot = window_shot(&content)?;
        if !write_image(&shot, &format!("{directory}/{name}.png")) {
            return None;
        }
        first_shot.get_or_insert(shot);
    }
    let screenshot = first_shot?;
    let readme = banner(mtm, &screenshot, 520.0, true, SCALE)?;
    let social = banner(mtm, &screenshot, 640.0, false, 1.0)?;
    (write_image(&readme, &format!("{directory}/banner.png"))
        && write_image(&social, &format!("{directory}/social.png")))
    .then_some(())
}

/// Rounded window with traffic lights and a soft shadow on a transparent canvas.
fn window_shot(content: &NSImage) -> Option<Retained<NSImage>> {
    let margin = 56.0;
    let inner = content.size();
    draw(size(inner.width + margin * 2.0, inner.height + margin * 2.0), SCALE, || {
        let frame = rect(margin, margin, inner.width, inner.height);
        let shape = rounded(frame, 12.0);
        save_graphics_state();
        let shadow = NSShadow::new();
        shadow.setShadowColor(Some(&white(0.0, 0.45)));
        shadow.setShadowBlurRadius(36.0);
        shadow.setShadowOffset(size(0.0, -14.0));
        shadow.set();
        NSColor::blackColor().setFill();
        shape.fill();
        restore_graphics_state();
        save_graphics_state();
        shape.addClip();
        content.drawInRect(frame);
        restore_graphics_state();
        white(1.0, 0.16).setStroke();
        shape.setLineWidth(1.0);
        shape.stroke();
        let lights = [rgb(1.0, 0.37, 0.34), rgb(1.0, 0.74, 0.18), rgb(0.16, 0.79, 0.25)];
        for (color, x) in lights.iter().zip([14.0, 34.0, 54.0]) {
            color.setFill();
            NSBezierPath::bezierPathWithOvalInRect(rect(frame.min_x() + x, frame.max_y() - 22.0, 12.0, 12.0)).fill();
        }
    })
}

/// The README banner (rounded) or, with `height` 640 and no rounding, the
/// 1280x640 social preview used by GitHub, Facebook, Zalo and X.
fn banner(
    mtm: MainThreadMarker,
    screenshot: &NSImage,
    height: f64,
    is_rounded: bool,
    pixel_scale: f64,
) -> Option<Retained<NSImage>> {
    let extent = size(1280.0, height);
    draw(extent, pixel_scale, || {
        let bounds = rect(0.0, 0.0, extent.width, extent.height);
        if is_rounded {
            rounded(bounds, 28.0).addClip();
        }
        let colors = NSArray::from_retained_slice(&[
            palette::background_top(),
            palette::background_middle(),
            palette::background_bottom(),
        ]);
        if let Some(background) = NSGradient::initWithColors(NSGradient::alloc(), &colors) {
            background.drawInRect_angle(bounds, -25.0);
        }
        for (color, center, radius) in
            [(palette::glow_pink(), point(1050.0, 80.0), 520.0), (palette::glow_blue(), point(180.0, 520.0), 460.0)]
        {
            let start = color.colorWithAlphaComponent(0.40);
            let end = color.colorWithAlphaComponent(0.0);
            if let Some(glow) = gradient(&start, &end) {
                glow.drawFromCenter_radius_toCenter_radius_options(
                    center,
                    0.0,
                    center,
                    radius,
                    NSGradientDrawingOptions::empty(),
                );
            }
        }

        // Centre the 520-point-high composition vertically.
        let shift = NSAffineTransform::transform();
        shift.translateXBy_yBy(0.0, (height - 520.0) / 2.0);
        shift.concat();

        // Product screenshot on the right, cropped by the banner edge.
        let shot = screenshot.size();
        let shot_height = 470.0;
        let shot_width = shot.width * shot_height / shot.height;
        screenshot.drawInRect(rect(extent.width - shot_width * 0.80, -60.0, shot_width, shot_height));

        let badge = GlossyBadge::new(
            mtm,
            BadgeShape::Squircle,
            rgb(0.98, 0.45, 0.86),
            rgb(0.45, 0.20, 0.95),
            BadgeSymbol::Text("đ".to_string()),
        );
        badge.setFrame(rect(0.0, 0.0, 150.0, 150.0));
        if let Some(rep) = cached(&badge) {
            image_of(&rep, badge.bounds().size).drawInRect(rect(56.0, 300.0, 150.0, 150.0));
        }

        let text = |string: &str, font_size: f64, weight: Weight, alpha: f64, x: f64, y: f64| {
            styled(string, &system_font(font_size, weight), &white(1.0, alpha)).drawAtPoint(point(x, y));
        };
        text("Dokey", 76.0, Weight::Heavy, 1.0, 72.0, 196.0);
        text(
            tr("Bộ gõ tiếng Việt thế hệ mới", "글자가 사라지지 않는 한국어 입력기"),
            30.0,
            Weight::Semibold,
            0.95,
            76.0,
            150.0,
        );
        text(
            tr(
                "Gõ đúng ngay lần đầu. Không nhảy chữ, kể cả trong Chrome và Claude.",
                "두벌식 · Chrome, Claude, VS Code에서도 정확하게. 베트남어도 지원합니다.",
            ),
            17.0,
            Weight::Regular,
            0.72,
            77.0,
            116.0,
        );

        let chips = if l10n::korean() {
            ["macOS", "두벌식", "한국어 · Tiếng Việt", "개인 무료"]
        } else {
            ["macOS", "Windows", "Telex · VNI", "Mã nguồn mới 100%"]
        };
        let chip_font = system_font(14.0, Weight::Semibold);
        let mut x = 76.0;
        for chip in chips {
            let attributed = styled(chip, &chip_font, &NSColor::whiteColor());
            let NSSize { width: text_width, height: text_height } = attributed.size();
            let width = text_width + 28.0;
            let pill = rounded(rect(x, 58.0, width, 32.0), 16.0);
            white(1.0, 0.14).setFill();
            pill.fill();
            white(1.0, 0.22).setStroke();
            pill.stroke();
            attributed.drawAtPoint(point(x + 14.0, 58.0 + (32.0 - text_height) / 2.0));
            x += width + 10.0;
        }
    })
}
