// Dokey for macOS - `Dokey --make-iconset <output.iconset>`: draws the Dokey
// app icon into an .iconset folder (build.sh turns it into AppIcon.icns).
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::path::Path;

use objc2::rc::Retained;
use objc2_app_kit::{NSAttributedStringNSStringDrawing, NSBezierPath, NSBitmapImageRep, NSColor, NSLineCapStyle};

use super::bitmap::{draw_into, new_rep, write_png};
use super::controls::{gradient, restore_graphics_state, rounded, save_graphics_state};
use super::util::{point, rect, rgb, size, styled, system_font, RectExt, Weight};

/// The icon as a square bitmap with `pixels` pixels on each side.
fn draw_icon(pixels: u32) -> Option<Retained<NSBitmapImageRep>> {
    let s = f64::from(pixels);
    let rep = new_rep(isize::try_from(pixels).ok()?, isize::try_from(pixels).ok()?)?;
    draw_into(&rep, || {
        // Rounded tile with a blue-to-indigo gradient, inset like other macOS icons.
        let tile = rect(s * 0.1, s * 0.1, s * 0.8, s * 0.8);
        let path = rounded(tile, tile.width() * 0.225);
        let shadow = objc2_app_kit::NSShadow::new();
        shadow.setShadowColor(Some(&NSColor::blackColor().colorWithAlphaComponent(0.3)));
        shadow.setShadowOffset(size(0.0, -s * 0.012));
        shadow.setShadowBlurRadius(s * 0.025);
        save_graphics_state();
        shadow.set();
        rgb(0.04, 0.52, 1.0).setFill();
        path.fill();
        restore_graphics_state();
        if let Some(fill) = gradient(&rgb(0.20, 0.62, 1.0), &rgb(0.37, 0.36, 0.90)) {
            fill.drawInBezierPath_angle(&path, -60.0);
        }

        // A white "đ" with a small tone mark: Vietnamese at a glance.
        let font = system_font(s * 0.52, Weight::Bold);
        let text = styled("đ", &font, &NSColor::whiteColor());
        let extent = text.size();
        text.drawAtPoint(point(
            tile.mid_x() - extent.width / 2.0 - s * 0.03,
            tile.mid_y() - extent.height / 2.0 + s * 0.02,
        ));

        let accent = NSBezierPath::bezierPath();
        accent.moveToPoint(point(s * 0.63, s * 0.66));
        accent.lineToPoint(point(s * 0.70, s * 0.75));
        accent.setLineWidth(s * 0.045);
        accent.setLineCapStyle(NSLineCapStyle::Round);
        NSColor::whiteColor().colorWithAlphaComponent(0.9).setStroke();
        accent.stroke();
    })?;
    Some(rep)
}

/// Writes the ten PNG files `iconutil` wants into `directory`. Returns the
/// exit code of the process.
pub fn make_iconset(directory: &str) -> i32 {
    if let Err(error) = std::fs::create_dir_all(directory) {
        eprintln!("{directory}: {error}");
        return 1;
    }
    for points in [16u32, 32, 128, 256, 512] {
        for scale in [1u32, 2] {
            let name = if scale == 1 {
                format!("icon_{points}x{points}.png")
            } else {
                format!("icon_{points}x{points}@2x.png")
            };
            let path = Path::new(directory).join(&name);
            let written = draw_icon(points * scale).is_some_and(|icon| write_png(&icon, &path.to_string_lossy()));
            if !written {
                eprintln!("could not write {}", path.display());
                return 1;
            }
        }
    }
    0
}
