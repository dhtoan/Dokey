// Dokey for macOS - editor for text shortcuts (gõ tắt).
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::cell::RefCell;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSColor, NSFont, NSScrollView, NSTextView, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::NSRect;

use super::controls::{label, palette, AccentButton, GradientView, LabelStyle};
use super::util::{activate, add_subviews, connect, make_dark, new_window, ns, push_button, size, white, Weight};
use crate::l10n::tr;

/// Receives the shortcut text when the user saves it.
type SaveHandler = Rc<dyn Fn(String)>;

pub struct MacroEditorIvars {
    window: Retained<NSWindow>,
    text_view: Retained<NSTextView>,
    on_save: RefCell<Option<SaveHandler>>,
}

define_class!(
    /// A sheet with one shortcut per line: "vn = Việt Nam".
    // SAFETY: NSObject has no subclassing requirements, and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyMacroEditorController"]
    #[ivars = MacroEditorIvars]
    pub struct MacroEditor;

    unsafe impl NSObjectProtocol for MacroEditor {}

    impl MacroEditor {
        #[unsafe(method(saveClicked:))]
        fn save_clicked(&self, _sender: Option<&AnyObject>) {
            // Cloned out first: saving refreshes the control panel.
            let on_save = self.ivars().on_save.borrow().clone();
            if let Some(on_save) = on_save {
                on_save(self.ivars().text_view.string().to_string());
            }
            self.dismiss();
        }

        #[unsafe(method(cancelClicked:))]
        fn cancel_clicked(&self, _sender: Option<&AnyObject>) {
            self.dismiss();
        }
    }
);

impl MacroEditor {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable;
        let window = new_window(mtm, 520.0, 420.0, style);
        window.setTitle(&ns(tr("Gõ tắt", "단축어")));
        make_dark(&window);
        let text_view = NSTextView::initWithFrame(NSTextView::alloc(mtm), NSRect::ZERO);
        let this = Self::alloc(mtm).set_ivars(MacroEditorIvars { window, text_view, on_save: RefCell::new(None) });
        // SAFETY: `init` is the designated initialiser of NSObject.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this.build(mtm);
        this
    }

    pub fn set_on_save(&self, on_save: impl Fn(String) + 'static) {
        self.ivars().on_save.replace(Some(Rc::new(on_save)));
    }

    fn build(&self, mtm: MainThreadMarker) {
        let window = &self.ivars().window;
        let text_view = &self.ivars().text_view;
        let background =
            GradientView::new(mtm, vec![palette::background_top(), palette::background_middle()], -60.0, false);
        window.setContentView(Some(&background));

        let title = label(mtm, tr("Gõ tắt", "단축어"), 20.0, LabelStyle::weight(Weight::Bold));
        let help = label(
            mtm,
            tr(
                "Mỗi dòng một từ tắt: từ tắt = nội dung. Dòng bắt đầu bằng # là ghi chú.",
                "한 줄에 하나씩: 단축어 = 내용. #으로 시작하는 줄은 메모입니다.",
            ),
            12.0,
            LabelStyle::note(),
        );

        text_view.setRichText(false);
        let font = NSFont::fontWithName_size(&ns("Menlo"), 13.0).unwrap_or_else(|| NSFont::systemFontOfSize(13.0));
        text_view.setFont(Some(&font));
        text_view.setTextColor(Some(&NSColor::whiteColor()));
        text_view.setBackgroundColor(&white(0.0, 0.22));
        text_view.setInsertionPointColor(Some(&NSColor::whiteColor()));
        text_view.setAutomaticQuoteSubstitutionEnabled(false);
        text_view.setAutomaticDashSubstitutionEnabled(false);
        text_view.setAutomaticTextReplacementEnabled(false);
        text_view.setTextContainerInset(size(8.0, 8.0));
        text_view.setVerticallyResizable(true);
        text_view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), NSRect::ZERO);
        scroll.setDocumentView(Some(text_view));
        scroll.setHasVerticalScroller(true);
        scroll.setDrawsBackground(false);
        scroll.setWantsLayer(true);
        if let Some(layer) = scroll.layer() {
            layer.setCornerRadius(10.0);
        }

        let save = AccentButton::new(mtm, tr("Lưu", "저장"));
        connect(&save, self.as_ref(), sel!(saveClicked:));
        let cancel = push_button(mtm, tr("Huỷ", "취소"), self.as_ref(), sel!(cancelClicked:));

        let views: [&NSView; 5] = [&title, &help, &scroll, &save, &cancel];
        add_subviews(&background, &views);
        activate(&[
            title.topAnchor().constraintEqualToAnchor_constant(&background.topAnchor(), 18.0),
            title.leadingAnchor().constraintEqualToAnchor_constant(&background.leadingAnchor(), 20.0),
            help.topAnchor().constraintEqualToAnchor_constant(&title.bottomAnchor(), 4.0),
            help.leadingAnchor().constraintEqualToAnchor(&title.leadingAnchor()),
            help.trailingAnchor().constraintEqualToAnchor_constant(&background.trailingAnchor(), -20.0),
            scroll.topAnchor().constraintEqualToAnchor_constant(&help.bottomAnchor(), 12.0),
            scroll.leadingAnchor().constraintEqualToAnchor(&title.leadingAnchor()),
            scroll.trailingAnchor().constraintEqualToAnchor(&help.trailingAnchor()),
            scroll.bottomAnchor().constraintEqualToAnchor_constant(&save.topAnchor(), -14.0),
            save.trailingAnchor().constraintEqualToAnchor(&help.trailingAnchor()),
            save.bottomAnchor().constraintEqualToAnchor_constant(&background.bottomAnchor(), -16.0),
            cancel.trailingAnchor().constraintEqualToAnchor_constant(&save.leadingAnchor(), -10.0),
            cancel.centerYAnchor().constraintEqualToAnchor(&save.centerYAnchor()),
        ]);
    }

    pub fn present(&self, text: &str, parent: Option<&NSWindow>) {
        let window = &self.ivars().window;
        self.ivars().text_view.setString(&ns(text));
        match parent {
            Some(parent) => parent.beginSheet_completionHandler(window, None),
            None => {
                window.center();
                window.makeKeyAndOrderFront(None);
            }
        }
    }

    fn dismiss(&self) {
        let window = &self.ivars().window;
        match window.sheetParent() {
            Some(parent) => parent.endSheet(window),
            None => window.close(),
        }
    }
}
