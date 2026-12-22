// Dokey for macOS - drawing into bitmaps and saving them as PNG files.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::ptr;

use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage, NSView,
};
use objc2_foundation::{NSData, NSDictionary, NSSize};

use super::util::ns;

/// An empty 8-bit RGBA bitmap of `pixels_wide` x `pixels_high` pixels.
pub fn new_rep(pixels_wide: isize, pixels_high: isize) -> Option<Retained<NSBitmapImageRep>> {
    // SAFETY: without planes the rep allocates its own pixels; the other
    // arguments describe an ordinary 8-bit RGBA bitmap, and the colour space
    // name is a constant of AppKit.
    unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            ptr::null_mut(),
            pixels_wide,
            pixels_high,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }
}

/// A bitmap of `size` points with `scale` pixels per point.
pub fn scaled_rep(size: NSSize, scale: f64) -> Option<Retained<NSBitmapImageRep>> {
    // Whole pixels, rounded down like the sizes AppKit works with.
    let rep = new_rep((size.width * scale) as isize, (size.height * scale) as isize)?;
    rep.setSize(size);
    Some(rep)
}

/// Makes `rep` the place where AppKit draws while `body` runs.
pub fn draw_into(rep: &NSBitmapImageRep, body: impl FnOnce()) -> Option<()> {
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(rep)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    body();
    NSGraphicsContext::restoreGraphicsState_class();
    Some(())
}

/// Draws into a bitmap of `size` points at `scale`.
pub fn draw(size: NSSize, scale: f64, body: impl FnOnce()) -> Option<Retained<NSImage>> {
    let rep = scaled_rep(size, scale)?;
    draw_into(&rep, body)?;
    Some(image_of(&rep, size))
}

/// An image of `size` points showing `rep`.
pub fn image_of(rep: &NSBitmapImageRep, size: NSSize) -> Retained<NSImage> {
    let image = NSImage::initWithSize(NSImage::alloc(), size);
    image.addRepresentation(rep);
    image
}

/// The view drawn at `scale`.
pub fn snapshot(view: &NSView, scale: f64) -> Option<Retained<NSImage>> {
    let bounds = view.bounds();
    let rep = scaled_rep(bounds.size, scale)?;
    view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
    Some(image_of(&rep, bounds.size))
}

/// The view drawn at the resolution of the screen it would be shown on.
pub fn cached(view: &NSView) -> Option<Retained<NSBitmapImageRep>> {
    let bounds = view.bounds();
    let rep = view.bitmapImageRepForCachingDisplayInRect(bounds)?;
    view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
    Some(rep)
}

pub fn png(rep: &NSBitmapImageRep) -> Option<Retained<NSData>> {
    // SAFETY: PNG needs no properties, so the dictionary is empty.
    unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }
}

pub fn write_png(rep: &NSBitmapImageRep, path: &str) -> bool {
    png(rep).is_some_and(|data| data.writeToFile_atomically(&ns(path), false))
}

/// Saves the first representation of `image`, which must be a bitmap.
pub fn write_image(image: &NSImage, path: &str) -> bool {
    let Some(first) = image.representations().firstObject() else { return false };
    first.downcast_ref::<NSBitmapImageRep>().is_some_and(|rep| write_png(rep, path))
}
