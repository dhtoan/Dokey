// Dokey for macOS - controls for the control panel, all drawn in code
// (macOS 10.13 compatible: no NSSwitch, no SF Symbols, no image assets).
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::cell::{Cell, RefCell};
use std::f64::consts::PI;

use objc2::rc::Retained;
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAttributedStringNSStringDrawing, NSBezierPath, NSColor, NSColorSpace, NSControl, NSEvent, NSGradient,
    NSGradientDrawingOptions, NSGraphicsContext, NSImage, NSLineCapStyle, NSLineJoinStyle, NSShadow, NSTextField,
    NSView,
};
use objc2_core_graphics::CGPath;
use objc2_foundation::{NSArray, NSNumber, NSPoint, NSRect, NSSize};
use objc2_quartz_core::{
    kCAMediaTimingFunctionEaseInEaseOut, kCAMediaTimingFunctionEaseOut, CAAnimation, CAAnimationGroup,
    CABasicAnimation, CAMediaTiming, CAMediaTimingFunction, CAShapeLayer,
};

use super::util::{ns, point, rect, rgb, size, styled, system_font, white, RectExt, Weight};

pub mod palette {
    use objc2::rc::Retained;
    use objc2_app_kit::NSColor;

    use super::{rgb, white};

    pub fn background_top() -> Retained<NSColor> {
        rgb(0.16, 0.06, 0.38)
    }

    pub fn background_middle() -> Retained<NSColor> {
        rgb(0.31, 0.11, 0.62)
    }

    pub fn background_bottom() -> Retained<NSColor> {
        rgb(0.45, 0.15, 0.70)
    }

    pub fn glow_pink() -> Retained<NSColor> {
        rgb(0.93, 0.30, 0.85)
    }

    pub fn glow_blue() -> Retained<NSColor> {
        rgb(0.30, 0.45, 1.00)
    }

    pub fn accent_start() -> Retained<NSColor> {
        rgb(0.98, 0.36, 0.85)
    }

    pub fn accent_end() -> Retained<NSColor> {
        rgb(0.60, 0.22, 0.95)
    }

    pub fn success() -> Retained<NSColor> {
        rgb(0.38, 0.90, 0.55)
    }

    pub fn warning() -> Retained<NSColor> {
        rgb(1.00, 0.74, 0.35)
    }

    pub fn off() -> Retained<NSColor> {
        white(1.0, 0.20)
    }

    pub fn card() -> Retained<NSColor> {
        white(1.0, 0.07)
    }

    pub fn card_border() -> Retained<NSColor> {
        white(1.0, 0.11)
    }

    pub fn text() -> Retained<NSColor> {
        NSColor::whiteColor()
    }

    pub fn secondary_text() -> Retained<NSColor> {
        white(1.0, 0.62)
    }
}

/// How a label looks; `Default` is regular white text on one line.
pub struct LabelStyle {
    pub weight: Weight,
    pub color: Retained<NSColor>,
    pub wrapping: bool,
}

impl Default for LabelStyle {
    fn default() -> Self {
        LabelStyle { weight: Weight::Regular, color: palette::text(), wrapping: false }
    }
}

impl LabelStyle {
    pub fn weight(weight: Weight) -> LabelStyle {
        LabelStyle { weight, ..LabelStyle::default() }
    }

    /// Dimmed text.
    pub fn secondary() -> LabelStyle {
        LabelStyle { color: palette::secondary_text(), ..LabelStyle::default() }
    }

    /// Dimmed text that wraps over several lines.
    pub fn note() -> LabelStyle {
        LabelStyle { wrapping: true, ..LabelStyle::secondary() }
    }
}

pub fn label(mtm: MainThreadMarker, text: &str, size: f64, style: LabelStyle) -> Retained<NSTextField> {
    let field = if style.wrapping {
        NSTextField::wrappingLabelWithString(&ns(text), mtm)
    } else {
        NSTextField::labelWithString(&ns(text), mtm)
    };
    field.setFont(Some(&system_font(size, style.weight)));
    field.setTextColor(Some(&style.color));
    field.setBackgroundColor(Some(&NSColor::clearColor()));
    field.setSelectable(false);
    field
}

pub fn gradient(start: &NSColor, end: &NSColor) -> Option<Retained<NSGradient>> {
    NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), start, end)
}

pub fn save_graphics_state() {
    NSGraphicsContext::saveGraphicsState_class();
}

pub fn restore_graphics_state() {
    NSGraphicsContext::restoreGraphicsState_class();
}

fn shadow(color: &NSColor, blur: f64, offset_y: f64) -> Retained<NSShadow> {
    let shadow = NSShadow::new();
    shadow.setShadowColor(Some(color));
    shadow.setShadowBlurRadius(blur);
    shadow.setShadowOffset(size(0.0, offset_y));
    shadow
}

/// Asks AppKit to draw the view again. (On a control, `setNeedsDisplay` would
/// resolve to NSControl's deprecated method without an argument.)
fn redraw(view: &NSView) {
    view.setNeedsDisplay(true);
}

pub fn rounded(r: NSRect, radius: f64) -> Retained<NSBezierPath> {
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, radius, radius)
}

/// Draws `text` so that its middle is at `center`.
fn draw_centered(text: &objc2_foundation::NSAttributedString, center: NSPoint) {
    let extent = text.size();
    text.drawAtPoint(point(center.x - extent.width / 2.0, center.y - extent.height / 2.0));
}

pub struct GradientIvars {
    colors: RefCell<Vec<Retained<NSColor>>>,
    angle: Cell<f64>,
    glows: Cell<bool>,
}

define_class!(
    /// The window background: a violet gradient with two soft glows.
    // SAFETY: NSView may be subclassed, and the class does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyGradientView"]
    #[ivars = GradientIvars]
    pub struct GradientView;

    impl GradientView {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            let colors = self.ivars().colors.borrow();
            if colors.len() < 2 {
                return;
            }
            let colors = NSArray::from_retained_slice(&colors);
            let Some(fill) = NSGradient::initWithColors(NSGradient::alloc(), &colors) else { return };
            let bounds = self.bounds();
            fill.drawInRect_angle(bounds, self.ivars().angle.get());
            if !self.ivars().glows.get() {
                return;
            }
            let glow = |color: &NSColor, at: NSPoint, radius: f64| {
                let start = color.colorWithAlphaComponent(0.35);
                let end = color.colorWithAlphaComponent(0.0);
                if let Some(halo) = gradient(&start, &end) {
                    halo.drawFromCenter_radius_toCenter_radius_options(
                        at,
                        0.0,
                        at,
                        radius,
                        NSGradientDrawingOptions::empty(),
                    );
                }
            };
            glow(&palette::glow_pink(), point(bounds.max_x() * 0.85, bounds.max_y() * 0.15), bounds.width() * 0.45);
            glow(&palette::glow_blue(), point(bounds.max_x() * 0.25, bounds.max_y() * 0.95), bounds.width() * 0.40);
        }
    }
);

impl GradientView {
    pub fn new(mtm: MainThreadMarker, colors: Vec<Retained<NSColor>>, angle: f64, glows: bool) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(GradientIvars {
            colors: RefCell::new(colors),
            angle: Cell::new(angle),
            glows: Cell::new(glows),
        });
        // SAFETY: `initWithFrame:` is the designated initialiser of NSView.
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }

    /// The window background of Dokey's own windows.
    pub fn background(mtm: MainThreadMarker) -> Retained<Self> {
        let colors = vec![palette::background_top(), palette::background_middle(), palette::background_bottom()];
        Self::new(mtm, colors, -60.0, true)
    }
}

define_class!(
    /// A frosted glass panel. Children that stick out (the glossy badge) are clipped.
    // SAFETY: NSView may be subclassed, and the class does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyGlassCard"]
    pub struct GlassCard;

    impl GlassCard {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            // A faint sheen along the top edge, like light on glass.
            let bounds = self.bounds();
            if let Some(sheen) = gradient(&white(1.0, 0.07), &white(1.0, 0.0)) {
                let top = rect(0.0, bounds.height() * 0.55, bounds.width(), bounds.height() * 0.45);
                sheen.drawInRect_angle(top, -90.0);
            }
        }
    }
);

impl GlassCard {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: `initWithFrame:` is the designated initialiser of NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setWantsLayer(true);
        if let Some(layer) = this.layer() {
            layer.setBackgroundColor(Some(&palette::card().CGColor()));
            layer.setBorderColor(Some(&palette::card_border().CGColor()));
            layer.setBorderWidth(1.0);
            layer.setCornerRadius(16.0);
            layer.setMasksToBounds(true);
        }
        this
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeShape {
    Circle,
    Hexagon,
    Shield,
    Squircle,
}

#[derive(Clone)]
pub enum BadgeSymbol {
    Text(String),
    Image(Retained<NSImage>),
    Check,
    Bolt,
    Keycap,
    Grid,
}

pub struct BadgeIvars {
    shape: BadgeShape,
    top: RefCell<Retained<NSColor>>,
    bottom: RefCell<Retained<NSColor>>,
    symbol: RefCell<BadgeSymbol>,
}

define_class!(
    /// A glossy, glowing 3D-looking emblem drawn with gradients (the big icons on cards).
    // SAFETY: NSView may be subclassed, and the class does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyGlossyBadge"]
    #[ivars = BadgeIvars]
    pub struct GlossyBadge;

    impl GlossyBadge {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            self.draw();
        }
    }
);

impl GlossyBadge {
    pub fn new(
        mtm: MainThreadMarker,
        shape: BadgeShape,
        top: Retained<NSColor>,
        bottom: Retained<NSColor>,
        symbol: BadgeSymbol,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(BadgeIvars {
            shape,
            top: RefCell::new(top),
            bottom: RefCell::new(bottom),
            symbol: RefCell::new(symbol),
        });
        // SAFETY: `initWithFrame:` is the designated initialiser of NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setWantsLayer(true);
        this
    }

    pub fn set_top(&self, color: Retained<NSColor>) {
        self.ivars().top.replace(color);
        redraw(self);
    }

    pub fn set_bottom(&self, color: Retained<NSColor>) {
        self.ivars().bottom.replace(color);
        redraw(self);
    }

    pub fn set_symbol(&self, symbol: BadgeSymbol) {
        self.ivars().symbol.replace(symbol);
        redraw(self);
    }

    fn body_path(&self, r: NSRect) -> Retained<NSBezierPath> {
        match self.ivars().shape {
            BadgeShape::Circle => NSBezierPath::bezierPathWithOvalInRect(r),
            BadgeShape::Squircle => rounded(r, r.width() * 0.28),
            BadgeShape::Hexagon => {
                rounded_polygon(point(r.mid_x(), r.mid_y()), r.width() / 2.0, 6, r.width() * 0.12, PI / 6.0)
            }
            BadgeShape::Shield => {
                let p = NSBezierPath::bezierPath();
                let (w, h) = (r.width(), r.height());
                p.moveToPoint(point(r.mid_x(), r.min_y()));
                p.curveToPoint_controlPoint1_controlPoint2(
                    point(r.max_x(), r.min_y() + h * 0.62),
                    point(r.mid_x() + w * 0.30, r.min_y() + h * 0.10),
                    point(r.max_x(), r.min_y() + h * 0.35),
                );
                p.lineToPoint(point(r.max_x(), r.max_y() - h * 0.12));
                p.curveToPoint_controlPoint1_controlPoint2(
                    point(r.mid_x(), r.max_y()),
                    point(r.max_x() - w * 0.15, r.max_y() - h * 0.04),
                    point(r.mid_x() + w * 0.20, r.max_y()),
                );
                p.curveToPoint_controlPoint1_controlPoint2(
                    point(r.min_x(), r.max_y() - h * 0.12),
                    point(r.mid_x() - w * 0.20, r.max_y()),
                    point(r.min_x() + w * 0.15, r.max_y() - h * 0.04),
                );
                p.lineToPoint(point(r.min_x(), r.min_y() + h * 0.62));
                p.curveToPoint_controlPoint1_controlPoint2(
                    point(r.mid_x(), r.min_y()),
                    point(r.min_x(), r.min_y() + h * 0.35),
                    point(r.mid_x() - w * 0.30, r.min_y() + h * 0.10),
                );
                p.closePath();
                p
            }
        }
    }

    fn draw(&self) {
        let bounds = self.bounds();
        let side = bounds.width().min(bounds.height());
        let r = rect((bounds.width() - side) / 2.0, (bounds.height() - side) / 2.0, side, side)
            .inset(side * 0.12, side * 0.12);
        let body = self.body_path(r);
        let top = self.ivars().top.borrow().clone();
        let bottom = self.ivars().bottom.borrow().clone();

        // Coloured glow behind the emblem.
        save_graphics_state();
        shadow(&bottom.colorWithAlphaComponent(0.45), side * 0.08, -side * 0.03).set();
        bottom.setFill();
        body.fill();
        restore_graphics_state();

        // Body: vertical gradient, then a darker edge for depth.
        if let Some(fill) = gradient(&top, &bottom) {
            fill.drawInBezierPath_angle(&body, -90.0);
        }
        save_graphics_state();
        body.addClip();
        let edge_colors = NSArray::from_retained_slice(&[white(0.0, 0.0), white(0.0, 0.28)]);
        let locations = [0.55, 1.0];
        // SAFETY: `locations` has one entry per colour, as the method requires.
        let edge = unsafe {
            NSGradient::initWithColors_atLocations_colorSpace(
                NSGradient::alloc(),
                &edge_colors,
                locations.as_ptr(),
                &NSColorSpace::deviceRGBColorSpace(),
            )
        };
        if let Some(edge) = edge {
            edge.drawFromCenter_radius_toCenter_radius_options(
                point(r.mid_x(), r.mid_y() + r.height() * 0.1),
                0.0,
                point(r.mid_x(), r.mid_y()),
                r.width() * 0.75,
                NSGradientDrawingOptions::empty(),
            );
        }
        // Specular highlight across the top.
        let shine = NSBezierPath::bezierPathWithOvalInRect(rect(
            r.min_x() + r.width() * 0.12,
            r.mid_y() + r.height() * 0.08,
            r.width() * 0.76,
            r.height() * 0.46,
        ));
        if let Some(highlight) = gradient(&white(1.0, 0.26), &white(1.0, 0.0)) {
            highlight.drawInBezierPath_angle(&shine, -90.0);
        }
        restore_graphics_state();

        // Glass rim.
        body.setLineWidth((side * 0.012).max(1.0));
        white(1.0, 0.28).setStroke();
        body.stroke();

        self.draw_symbol(r.inset(r.width() * 0.24, r.height() * 0.24));
    }

    fn draw_symbol(&self, r: NSRect) {
        save_graphics_state();
        shadow(&white(0.0, 0.25), r.width() * 0.06, -r.width() * 0.03).set();
        let ink = white(1.0, 0.92);
        ink.setFill();
        ink.setStroke();
        let center = point(r.mid_x(), r.mid_y());
        // A copy, so that nothing is borrowed while AppKit draws.
        let symbol = self.ivars().symbol.borrow().clone();
        match &symbol {
            BadgeSymbol::Text(text) => {
                let scale = if text.chars().count() > 1 { 0.62 } else { 0.95 };
                let font = system_font(r.height() * scale, Weight::Heavy);
                draw_centered(&styled(text, &font, &ink), center);
            }
            BadgeSymbol::Image(image) => image.drawInRect(r.inset(-r.width() * 0.08, -r.height() * 0.08)),
            BadgeSymbol::Check => {
                let p = NSBezierPath::bezierPath();
                p.moveToPoint(point(r.min_x() + r.width() * 0.12, r.mid_y()));
                p.lineToPoint(point(r.min_x() + r.width() * 0.42, r.min_y() + r.height() * 0.20));
                p.lineToPoint(point(r.max_x() - r.width() * 0.08, r.max_y() - r.height() * 0.15));
                p.setLineWidth(r.width() * 0.15);
                p.setLineCapStyle(NSLineCapStyle::Round);
                p.setLineJoinStyle(NSLineJoinStyle::Round);
                p.stroke();
            }
            BadgeSymbol::Bolt => {
                let p = NSBezierPath::bezierPath();
                p.moveToPoint(point(r.min_x() + r.width() * 0.60, r.max_y()));
                p.lineToPoint(point(r.min_x() + r.width() * 0.18, r.mid_y() - r.height() * 0.02));
                p.lineToPoint(point(r.mid_x(), r.mid_y() - r.height() * 0.02));
                p.lineToPoint(point(r.min_x() + r.width() * 0.40, r.min_y()));
                p.lineToPoint(point(r.max_x() - r.width() * 0.18, r.mid_y() + r.height() * 0.10));
                p.lineToPoint(point(r.mid_x() + r.width() * 0.02, r.mid_y() + r.height() * 0.10));
                p.closePath();
                p.fill();
            }
            BadgeSymbol::Keycap => {
                let key = rounded(r.inset(r.width() * 0.04, r.height() * 0.12), r.width() * 0.16);
                key.setLineWidth(r.width() * 0.09);
                key.stroke();
                let font = system_font(r.height() * 0.40, Weight::Heavy);
                draw_centered(&styled("Aa", &font, &ink), center);
            }
            BadgeSymbol::Grid => {
                let cell = r.width() / 2.0;
                for i in 0..2 {
                    for j in 0..2 {
                        let tile = rect(r.min_x() + f64::from(i) * cell, r.min_y() + f64::from(j) * cell, cell, cell)
                            .inset(cell * 0.12, cell * 0.12);
                        rounded(tile, cell * 0.22).fill();
                    }
                }
            }
        }
        restore_graphics_state();
    }

    /// Gently bob up and down, like the emblems in modern Mac utilities.
    pub fn start_floating(&self) {
        let (distance, duration) = (5.0, 3.0);
        let Some(layer) = self.layer() else { return };
        let animation = CABasicAnimation::animationWithKeyPath(Some(&ns("transform.translation.y")));
        // SAFETY: the key path animates a number, and both values are numbers.
        unsafe {
            animation.setFromValue(Some(&NSNumber::new_f64(-distance)));
            animation.setToValue(Some(&NSNumber::new_f64(distance)));
        }
        animation.setDuration(duration);
        animation.setAutoreverses(true);
        animation.setRepeatCount(f32::INFINITY);
        // SAFETY: a constant of QuartzCore that never changes after the library is loaded.
        let ease = unsafe { kCAMediaTimingFunctionEaseInEaseOut };
        animation.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(ease)));
        layer.addAnimation_forKey(&animation, Some(&ns("float")));
    }
}

pub fn rounded_polygon(center: NSPoint, radius: f64, sides: u32, corner: f64, rotation: f64) -> Retained<NSBezierPath> {
    let points: Vec<NSPoint> = (0..sides)
        .map(|i| {
            let a = rotation + f64::from(i) * 2.0 * PI / f64::from(sides);
            point(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect();
    let toward = |p: NSPoint, q: NSPoint, d: f64| {
        let length = (q.x - p.x).hypot(q.y - p.y);
        point(p.x + (q.x - p.x) * d / length, p.y + (q.y - p.y) * d / length)
    };
    let path = NSBezierPath::bezierPath();
    let count = points.len();
    for (i, current) in points.iter().copied().enumerate() {
        let (Some(previous), Some(next)) = (points.get((i + count - 1) % count), points.get((i + 1) % count)) else {
            continue;
        };
        let (a, b) = (toward(current, *previous, corner), toward(current, *next, corner));
        if i == 0 {
            path.moveToPoint(a);
        } else {
            path.lineToPoint(a);
        }
        path.curveToPoint_controlPoint1_controlPoint2(b, current, current);
    }
    path.closePath();
    path
}

/// Tells the target of a control that the user clicked it.
fn send_action(control: &NSControl) {
    // SAFETY: the action and target are the ones the owner of the control
    // set; it keeps the target alive for as long as the control is in a window.
    unsafe { control.sendAction_to(control.action(), control.target().as_deref()) };
}

define_class!(
    /// An on/off switch with the accent gradient.
    // SAFETY: NSControl may be subclassed, and the class does not implement Drop.
    #[unsafe(super(NSControl))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyToggleSwitch"]
    #[ivars = Cell<bool>]
    pub struct ToggleSwitch;

    impl ToggleSwitch {
        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            size(42.0, 24.0)
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            false
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            let on = self.is_on();
            let track = rect(0.0, (self.bounds().height() - 24.0) / 2.0, 42.0, 24.0);
            let track_path = rounded(track, 12.0);
            if on {
                if let Some(fill) = gradient(&palette::accent_start(), &palette::accent_end()) {
                    fill.drawInBezierPath_angle(&track_path, 0.0);
                }
            } else {
                palette::off().setFill();
                track_path.fill();
            }
            let x = if on { track.max_x() - 22.0 } else { track.min_x() + 2.0 };
            let knob = rect(x, track.min_y() + 2.0, 20.0, 20.0);
            save_graphics_state();
            shadow(&NSColor::blackColor().colorWithAlphaComponent(0.3), 2.0, -1.0).set();
            NSColor::whiteColor().setFill();
            NSBezierPath::bezierPathWithOvalInRect(knob).fill();
            restore_graphics_state();
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            self.set_on(!self.is_on());
            send_action(self);
        }
    }
);

impl ToggleSwitch {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::new(false));
        // SAFETY: `initWithFrame:` is the designated initialiser of NSControl.
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }

    pub fn is_on(&self) -> bool {
        self.ivars().get()
    }

    pub fn set_on(&self, on: bool) {
        self.ivars().set(on);
        redraw(self);
    }
}

pub struct OrbIvars {
    title: RefCell<String>,
    lit: Cell<bool>,
    halo: Retained<CAShapeLayer>,
}

define_class!(
    /// The glowing round button at the bottom of the window (CleanMyMac's "Scan" button).
    // SAFETY: NSControl may be subclassed, and the class does not implement Drop.
    #[unsafe(super(NSControl))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyOrbButton"]
    #[ivars = OrbIvars]
    pub struct OrbButton;

    impl OrbButton {
        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            size(96.0, 96.0)
        }

        #[unsafe(method(layout))]
        fn layout(&self) {
            // SAFETY: calls the method this one overrides, with its signature.
            let _: () = unsafe { msg_send![super(self), layout] };
            let circle = self.orb_rect().inset(-1.0, -1.0);
            let halo = &self.ivars().halo;
            halo.setFrame(self.bounds());
            // SAFETY: a null transform means "no transform".
            let path = unsafe { CGPath::with_ellipse_in_rect(circle, std::ptr::null()) };
            halo.setPath(Some(&path));
            self.update_pulse();
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            let lit = self.ivars().lit.get();
            let circle = self.orb_rect();
            save_graphics_state();
            let glow_color = if lit { palette::accent_start() } else { white(1.0, 0.3) };
            let glow = NSShadow::new();
            glow.setShadowColor(Some(&glow_color.colorWithAlphaComponent(0.9)));
            glow.setShadowBlurRadius(18.0);
            glow.set();
            let body = NSBezierPath::bezierPathWithOvalInRect(circle);
            (if lit { palette::accent_end() } else { white(0.35, 1.0) }).setFill();
            body.fill();
            restore_graphics_state();
            let fill = if lit {
                gradient(&palette::accent_start(), &palette::accent_end())
            } else {
                gradient(&white(0.55, 1.0), &white(0.30, 1.0))
            };
            if let Some(fill) = fill {
                fill.drawInBezierPath_angle(&body, -60.0);
            }
            let shine = NSBezierPath::bezierPathWithOvalInRect(rect(
                circle.min_x() + circle.width() * 0.18,
                circle.mid_y() + circle.height() * 0.05,
                circle.width() * 0.64,
                circle.height() * 0.40,
            ));
            if let Some(highlight) = gradient(&white(1.0, 0.30), &white(1.0, 0.0)) {
                highlight.drawInBezierPath_angle(&shine, -90.0);
            }
            body.setLineWidth(2.0);
            white(1.0, 0.55).setStroke();
            body.stroke();
            let title = self.ivars().title.borrow().clone();
            let text = styled(&title, &system_font(15.0, Weight::Semibold), &NSColor::whiteColor());
            draw_centered(&text, point(circle.mid_x(), circle.mid_y()));
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            send_action(self);
        }
    }
);

impl OrbButton {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let halo = CAShapeLayer::new();
        let this = Self::alloc(mtm).set_ivars(OrbIvars {
            title: RefCell::new(String::new()),
            lit: Cell::new(true),
            halo: halo.clone(),
        });
        // SAFETY: `initWithFrame:` is the designated initialiser of NSControl.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setWantsLayer(true);
        halo.setFillColor(Some(&NSColor::clearColor().CGColor()));
        halo.setStrokeColor(Some(&palette::accent_start().colorWithAlphaComponent(0.8).CGColor()));
        halo.setLineWidth(2.0);
        if let Some(layer) = this.layer() {
            layer.setMasksToBounds(false);
            layer.addSublayer(&halo);
        }
        this
    }

    pub fn set_title(&self, title: &str) {
        self.ivars().title.replace(title.to_string());
        redraw(self);
    }

    pub fn set_lit(&self, lit: bool) {
        self.ivars().lit.set(lit);
        redraw(self);
        self.update_pulse();
    }

    fn orb_rect(&self) -> NSRect {
        let bounds = self.bounds();
        let side = bounds.width().min(bounds.height()) - 24.0;
        rect((bounds.width() - side) / 2.0, (bounds.height() - side) / 2.0, side, side)
    }

    fn update_pulse(&self) {
        let halo = &self.ivars().halo;
        let lit = self.ivars().lit.get();
        halo.removeAllAnimations();
        halo.setHidden(!lit);
        if !lit {
            return;
        }
        let scale = CABasicAnimation::animationWithKeyPath(Some(&ns("transform.scale")));
        let fade = CABasicAnimation::animationWithKeyPath(Some(&ns("opacity")));
        // SAFETY: both key paths animate numbers, and all four values are numbers.
        unsafe {
            scale.setFromValue(Some(&NSNumber::new_f64(1.0)));
            scale.setToValue(Some(&NSNumber::new_f64(1.22)));
            fade.setFromValue(Some(&NSNumber::new_f64(0.9)));
            fade.setToValue(Some(&NSNumber::new_f64(0.0)));
        }
        let group = CAAnimationGroup::new();
        let animations: [&CAAnimation; 2] = [&scale, &fade];
        group.setAnimations(Some(&NSArray::from_slice(&animations)));
        group.setDuration(1.8);
        group.setRepeatCount(f32::INFINITY);
        // SAFETY: a constant of QuartzCore that never changes after the library is loaded.
        let ease = unsafe { kCAMediaTimingFunctionEaseOut };
        group.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(ease)));
        let bounds = self.bounds();
        halo.setAnchorPoint(point(0.5, 0.5));
        halo.setPosition(point(bounds.mid_x(), bounds.mid_y()));
        halo.setBounds(bounds);
        halo.addAnimation_forKey(&group, Some(&ns("pulse")));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarIcon {
    Dashboard,
    Keyboard,
    Bolt,
    Apps,
    Info,
}

pub struct SidebarIvars {
    icon: SidebarIcon,
    selected: Cell<bool>,
}

define_class!(
    /// An icon-only sidebar entry (the narrow CleanMyMac-style sidebar).
    // SAFETY: NSControl may be subclassed, and the class does not implement Drop.
    #[unsafe(super(NSControl))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeySidebarButton"]
    #[ivars = SidebarIvars]
    pub struct SidebarButton;

    impl SidebarButton {
        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            size(40.0, 40.0)
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            self.draw();
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            send_action(self);
        }
    }
);

impl SidebarButton {
    pub fn new(mtm: MainThreadMarker, icon: SidebarIcon, tooltip: &str) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(SidebarIvars { icon, selected: Cell::new(false) });
        // SAFETY: `initWithFrame:` is the designated initialiser of NSControl.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setToolTip(Some(&ns(tooltip)));
        this
    }

    pub fn set_selected(&self, selected: bool) {
        self.ivars().selected.set(selected);
        redraw(self);
    }

    fn draw(&self) {
        let bounds = self.bounds();
        let selected = self.ivars().selected.get();
        let icon = self.ivars().icon;
        if selected {
            white(1.0, 0.14).setFill();
            rounded(bounds.inset(2.0, 2.0), 10.0).fill();
        }
        let r = rect(bounds.mid_x() - 9.0, bounds.mid_y() - 9.0, 18.0, 18.0);
        let color = if selected { palette::accent_start() } else { white(1.0, 0.6) };
        match icon {
            SidebarIcon::Info => {
                let path = NSBezierPath::bezierPathWithOvalInRect(r);
                path.setLineWidth(1.6);
                color.setStroke();
                path.stroke();
                let i = styled("i", &system_font(12.0, Weight::Bold), &color);
                draw_centered(&i, point(r.mid_x(), r.mid_y()));
            }
            SidebarIcon::Keyboard => {
                color.setStroke();
                color.setFill();
                let outline = rounded(r.inset(0.0, 3.0), 3.0);
                outline.setLineWidth(1.6);
                outline.stroke();
                NSBezierPath::bezierPathWithRect(rect(r.min_x() + 4.0, r.min_y() + 5.5, r.width() - 8.0, 1.6)).fill();
                for i in 0..4 {
                    let key = rect(r.min_x() + 3.2 + f64::from(i) * 3.4, r.mid_y() + 0.5, 1.8, 1.8);
                    NSBezierPath::bezierPathWithRect(key).fill();
                }
            }
            SidebarIcon::Dashboard => {
                let path = NSBezierPath::bezierPath();
                for (x, y, w, h) in
                    [(0.0, 0.45, 0.42, 0.55), (0.55, 0.62, 0.45, 0.38), (0.0, 0.0, 0.42, 0.35), (0.55, 0.0, 0.45, 0.52)]
                {
                    let tile =
                        rect(r.min_x() + r.width() * x, r.min_y() + r.height() * y, r.width() * w, r.height() * h);
                    path.appendBezierPath(&rounded(tile, 2.5));
                }
                color.setFill();
                path.fill();
            }
            SidebarIcon::Apps => {
                let path = NSBezierPath::bezierPath();
                for i in 0..3 {
                    for j in 0..3 {
                        let dot = rect(r.min_x() + f64::from(i) * 6.6, r.min_y() + f64::from(j) * 6.6, 4.8, 4.8);
                        path.appendBezierPathWithOvalInRect(dot);
                    }
                }
                color.setFill();
                path.fill();
            }
            SidebarIcon::Bolt => {
                let path = NSBezierPath::bezierPath();
                path.moveToPoint(point(r.min_x() + r.width() * 0.62, r.max_y()));
                path.lineToPoint(point(r.min_x() + r.width() * 0.16, r.mid_y() - 1.0));
                path.lineToPoint(point(r.mid_x(), r.mid_y() - 1.0));
                path.lineToPoint(point(r.min_x() + r.width() * 0.38, r.min_y()));
                path.lineToPoint(point(r.max_x() - r.width() * 0.16, r.mid_y() + 2.0));
                path.lineToPoint(point(r.mid_x() + 1.0, r.mid_y() + 2.0));
                path.closePath();
                color.setFill();
                path.fill();
            }
        }
    }
}

pub struct PillIvars {
    options: Vec<String>,
    selected: Cell<usize>,
}

define_class!(
    /// A pill-shaped choice between a few options (Telex | VNI).
    // SAFETY: NSControl may be subclassed, and the class does not implement Drop.
    #[unsafe(super(NSControl))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyPillPicker"]
    #[ivars = PillIvars]
    pub struct PillPicker;

    impl PillPicker {
        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            size(self.ivars().options.len() as f64 * 82.0, 28.0)
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            let bounds = self.bounds();
            let selected_index = self.selected_index();
            white(1.0, 0.10).setFill();
            rounded(bounds, bounds.height() / 2.0).fill();
            let selected = self.segment(selected_index).inset(2.0, 2.0);
            let pill = rounded(selected, selected.height() / 2.0);
            if let Some(fill) = gradient(&palette::accent_start(), &palette::accent_end()) {
                fill.drawInBezierPath_angle(&pill, 0.0);
            }
            let font = system_font(12.0, Weight::Semibold);
            for (i, option) in self.ivars().options.iter().enumerate() {
                let color = if i == selected_index { NSColor::whiteColor() } else { palette::secondary_text() };
                let r = self.segment(i);
                draw_centered(&styled(option, &font, &color), point(r.mid_x(), r.mid_y()));
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let p = self.convertPoint_fromView(event.locationInWindow(), None);
            for i in 0..self.ivars().options.len() {
                if self.segment(i).contains(p) && i != self.selected_index() {
                    self.set_selected_index(i);
                    send_action(self);
                    break;
                }
            }
        }
    }
);

impl PillPicker {
    pub fn new(mtm: MainThreadMarker, options: &[&str]) -> Retained<Self> {
        let options = options.iter().map(|option| option.to_string()).collect();
        let this = Self::alloc(mtm).set_ivars(PillIvars { options, selected: Cell::new(0) });
        // SAFETY: `initWithFrame:` is the designated initialiser of NSControl.
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }

    pub fn selected_index(&self) -> usize {
        self.ivars().selected.get()
    }

    pub fn set_selected_index(&self, index: usize) {
        self.ivars().selected.set(index);
        redraw(self);
    }

    fn segment(&self, index: usize) -> NSRect {
        let bounds = self.bounds();
        let width = bounds.width() / self.ivars().options.len().max(1) as f64;
        rect(index as f64 * width, 0.0, width, bounds.height())
    }
}

define_class!(
    /// A rounded button with the accent gradient.
    // SAFETY: NSControl may be subclassed, and the class does not implement Drop.
    #[unsafe(super(NSControl))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyAccentButton"]
    #[ivars = RefCell<String>]
    pub struct AccentButton;

    impl AccentButton {
        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            size(self.attributed().size().width + 32.0, 30.0)
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            let bounds = self.bounds();
            let path = rounded(bounds, bounds.height() / 2.0);
            if let Some(fill) = gradient(&palette::accent_start(), &palette::accent_end()) {
                fill.drawInBezierPath_angle(&path, 0.0);
            }
            draw_centered(&self.attributed(), point(bounds.width() / 2.0, bounds.height() / 2.0));
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            send_action(self);
        }
    }
);

impl AccentButton {
    pub fn new(mtm: MainThreadMarker, title: &str) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RefCell::new(title.to_string()));
        // SAFETY: `initWithFrame:` is the designated initialiser of NSControl.
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }

    pub fn set_title(&self, title: &str) {
        if *self.ivars().borrow() == title {
            return; // nothing to lay out or draw again
        }
        self.ivars().replace(title.to_string());
        self.invalidateIntrinsicContentSize();
        redraw(self);
    }

    fn attributed(&self) -> Retained<objc2_foundation::NSAttributedString> {
        styled(&self.ivars().borrow(), &system_font(13.0, Weight::Semibold), &NSColor::whiteColor())
    }
}
