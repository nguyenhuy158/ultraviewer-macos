use crate::history::Attempt;
use objc2::rc::Retained;
use objc2::{define_class, msg_send, sel, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSButton, NSScrollView, NSTabViewItem, NSTextField, NSView};
use objc2_foundation::{ns_string, MainThreadMarker, NSObject, NSPoint, NSRect, NSSize, NSString};

pub const TAB_HEIGHT: f64 = 206.0;
const ROW_HEIGHT: f64 = 32.0;
const ROW_RESPONSE: isize = 2000;
const SCROLLER_SPACE: f64 = 18.0;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    pub struct RowTarget;
    impl RowTarget {
        #[unsafe(method(reconnect:))]
        fn reconnect(&self, sender: &NSButton) {
            NSApplication::sharedApplication(self.mtm()).stopModalWithCode(sender.tag());
        }
    }
);

impl RowTarget {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

pub fn selected<'a>(response: isize, rows: &'a [Attempt<'a>]) -> Option<&'a Attempt<'a>> {
    rows.get(usize::try_from(response.checked_sub(ROW_RESPONSE)?).ok()?)
}

pub fn make(
    mtm: MainThreadMarker,
    rows: &[Attempt<'_>],
    target: &RowTarget,
    failed: bool,
    size: NSSize,
) -> Retained<NSTabViewItem> {
    let tab = NSTabViewItem::new();
    tab.setLabel(ns_string!("History"));
    let scroll = NSScrollView::new(mtm);
    scroll.setFrame(NSRect::new(NSPoint::ZERO, size));
    scroll.setHasVerticalScroller(true);
    let list = NSView::new(mtm);
    let width = size.width - SCROLLER_SPACE;
    let height = size.height.max(rows.len() as f64 * ROW_HEIGHT);
    list.setFrame(NSRect::new(NSPoint::ZERO, NSSize::new(width, height)));
    if rows.is_empty() {
        let label = NSTextField::labelWithString(
            if failed {
                ns_string!("Could not read history.")
            } else {
                ns_string!("No connection attempts yet.")
            },
            mtm,
        );
        label.setFrame(NSRect::new(
            NSPoint::new(0.0, height - ROW_HEIGHT),
            NSSize::new(width, ROW_HEIGHT),
        ));
        list.addSubview(&label);
    }
    for (index, attempt) in rows.iter().enumerate() {
        let title = NSString::from_str(&format!("{}  ·  {}", attempt.id, attempt.timestamp));
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &title,
                Some(target),
                Some(sel!(reconnect:)),
                mtm,
            )
        };
        button.setTag(ROW_RESPONSE + index as isize);
        button.setFrame(NSRect::new(
            NSPoint::new(0.0, height - (index + 1) as f64 * ROW_HEIGHT),
            NSSize::new(width, ROW_HEIGHT),
        ));
        list.addSubview(&button);
    }
    scroll.setDocumentView(Some(&list));
    list.scrollPoint(NSPoint::new(0.0, height - size.height));
    tab.setView(Some(&scroll));
    tab
}
