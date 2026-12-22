// Dokey for macOS - menu bar icon, drawn in code.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_app_kit::{
    NSAttributedStringNSStringDrawing, NSBezierPath, NSColor, NSCompositingOperation, NSGraphicsContext, NSImage,
};
use objc2_foundation::NSRect;

use super::util::{ns, point, size, styled, system_font, RectExt, Weight};
use crate::l10n::tr;

/// A small rounded badge: filled with the letter cut out for Vietnamese ("V"),
/// outlined for English ("E"). Template images follow the menu bar's light/dark look.
///
/// `vietnamese`: typing is on (filled badge); `korean`: the badge shows 한 instead of V.
pub fn image(vietnamese: bool, korean: bool) -> Retained<NSImage> {
    let draw = RcBlock::new(move |rect: NSRect| -> Bool {
        let badge = rect.inset(1.5, 1.0);
        let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(badge, 3.5, 3.5);
        let letter = match (vietnamese, korean) {
            (true, true) => "한",
            (true, false) => "V",
            (false, _) => "E",
        };
        let font = system_font(if letter == "한" { 10.5 } else { 11.5 }, Weight::Heavy);
        let black = NSColor::blackColor();
        black.set();
        if vietnamese {
            path.fill();
        } else {
            path.setLineWidth(1.4);
            path.stroke();
        }
        let text = styled(letter, &font, &black);
        let extent = text.size();
        let origin = point(badge.mid_x() - extent.width / 2.0, badge.mid_y() - extent.height / 2.0 + 0.5);
        match NSGraphicsContext::currentContext() {
            Some(context) if vietnamese => {
                context.setCompositingOperation(NSCompositingOperation::DestinationOut);
                text.drawAtPoint(origin);
                context.setCompositingOperation(NSCompositingOperation::SourceOver);
            }
            _ => text.drawAtPoint(origin),
        }
        Bool::YES
    });
    let image = NSImage::imageWithSize_flipped_drawingHandler(size(20.0, 16.0), false, &draw);
    image.setTemplate(true);
    let description = match (vietnamese, korean) {
        (true, true) => tr("Dokey: tiếng Hàn", "Dokey: 한국어"),
        (true, false) => tr("Dokey: tiếng Việt", "Dokey: 베트남어"),
        (false, _) => tr("Dokey: tiếng Anh", "Dokey: 영어"),
    };
    image.setAccessibilityDescription(Some(&ns(description)));
    image
}
