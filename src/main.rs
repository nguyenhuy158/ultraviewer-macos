mod history;
mod history_tab;

use linuxviewer::{profile::Profile, ui, wire::Result};
use objc2::{sel, AnyThread, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSApplicationActivationPolicy, NSImage,
    NSMenu, NSMenuItem, NSSecureTextField, NSTabView, NSTabViewItem, NSTextField, NSView,
};
use objc2_foundation::{ns_string, MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

const FORM_ARGUMENT: &str = "--connection-form";
const VIEWER_ARGUMENT: &str = "--viewer-session";
const RETRY_ARGUMENT: &str = "--retry";
const FIELD_SEPARATOR: char = '\n';
const APP_ICON: &[u8] = include_bytes!("../resources/AppIcon.icns");
const MAX_PARTNER_ID: usize = 64;
const FIELD_WIDTH: f64 = 280.0;
const TAB_INSET: f64 = 32.0;
const FIELD_HEIGHT: f64 = 24.0;
const LABEL_HEIGHT: f64 = 18.0;
const LABEL_GAP: f64 = 3.0;
const ROW_GAP: f64 = 12.0;
const ROW_HEIGHT: f64 = FIELD_HEIGHT + LABEL_GAP + LABEL_HEIGHT;
const TOP_ROW: f64 = ROW_HEIGHT + ROW_GAP;

fn row(y: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(0.0, y), NSSize::new(FIELD_WIDTH, height))
}

fn partner_id(input: &str) -> Option<String> {
    let digits = input.replace(' ', "");
    (!digits.is_empty()
        && digits.len() <= MAX_PARTNER_ID
        && digits.bytes().all(|b| b.is_ascii_digit()))
    .then_some(digits)
}

const SESSION_FAILURES: &[(&str, &str)] = &[
    (
        "partner password",
        "The Windows computer rejected the password. Enter its current password.",
    ),
    (
        "not online",
        "The Windows computer is offline or its partner ID is incorrect.",
    ),
    (
        "verifi",
        "Verification did not finish. Reconnect and complete the UltraViewer security check.",
    ),
    (
        "certificate",
        "The relay certificate could not be verified.",
    ),
    (
        "did not answer",
        "The UltraViewer service timed out. Try again.",
    ),
    (
        "network connection closed",
        "UltraViewer closed the network connection.",
    ),
    ("disconnected", "The remote computer disconnected."),
    ("relay", "The connection to the UltraViewer relay failed."),
];
const FAILURE_BASE: i32 = 40;
const UNKNOWN_FAILURE: &str =
    "The viewer ended before it could complete the session. Check the network and partner details.";

fn failure_code(reason: &str) -> i32 {
    let reason = reason.to_ascii_lowercase();
    FAILURE_BASE
        + SESSION_FAILURES
            .iter()
            .position(|(pattern, _)| reason.contains(pattern))
            .unwrap_or(SESSION_FAILURES.len()) as i32
}

fn failure_message(code: i32) -> &'static str {
    code.checked_sub(FAILURE_BASE)
        .and_then(|n| usize::try_from(n).ok())
        .and_then(|n| SESSION_FAILURES.get(n))
        .map_or(UNKNOWN_FAILURE, |(_, text)| text)
}

fn main() -> Result<()> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};

    let mut args = std::env::args().skip(1);
    let mode = args.next();
    if mode.as_deref() == Some(VIEWER_ARGUMENT) {
        let mut response = String::new();
        std::io::stdin().read_to_string(&mut response)?;
        let (id, password) = response
            .split_once(FIELD_SEPARATOR)
            .ok_or("Incomplete connection details.")?;
        if let Err(error) = ui::run(Profile::load_or_create()?, id, password) {
            std::process::exit(failure_code(&error.to_string()));
        }
        return Ok(());
    }
    if mode.as_deref() == Some(FORM_ARGUMENT) {
        if let Some((id, password)) =
            connection_form(args.next().filter(|s| s == RETRY_ARGUMENT).map(|_| {
                failure_message(args.next().and_then(|s| s.parse().ok()).unwrap_or_default())
            }))?
        {
            let mut output = std::io::stdout().lock();
            if std::io::IsTerminal::is_terminal(&output) {
                return Err("The form must be opened from the viewer.".into());
            }
            write!(output, "{id}{FIELD_SEPARATOR}{password}")?;
        }
        return Ok(());
    }
    let exe = std::env::current_exe()?;
    let mut form = Command::new(&exe);
    form.arg(FORM_ARGUMENT);
    loop {
        let response = form.output()?;
        if !response.status.success() {
            return Err("The connection form could not open.".into());
        }
        if response.stdout.is_empty() {
            return Ok(());
        }
        let mut viewer = Command::new(&exe)
            .arg(VIEWER_ARGUMENT)
            .stdin(Stdio::piped())
            .spawn()?;
        let sent = viewer
            .stdin
            .take()
            .expect("piped viewer input")
            .write_all(&response.stdout);
        drop(response);
        let status = viewer.wait()?;
        if sent.is_ok() && status.success() {
            return Ok(());
        }
        form = Command::new(&exe);
        form.args([FORM_ARGUMENT, RETRY_ARGUMENT])
            .arg(status.code().unwrap_or_default().to_string());
    }
}

fn connection_form(error: Option<&str>) -> Result<Option<(String, String)>> {
    let mtm = MainThreadMarker::new().ok_or("Start the viewer on the macOS main thread.")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let menu = NSMenu::new(mtm);
    let app_item = NSMenuItem::new(mtm);
    menu.addItem(&app_item);
    app_item.setSubmenu(Some(&NSMenu::new(mtm)));
    let edit_item = NSMenuItem::new(mtm);
    let edit = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Edit"));
    unsafe {
        edit.addItemWithTitle_action_keyEquivalent(
            ns_string!("Paste"),
            Some(sel!(paste:)),
            ns_string!("v"),
        );
    }
    menu.addItem(&edit_item);
    edit_item.setSubmenu(Some(&edit));
    app.setMainMenu(Some(&menu));
    app.finishLaunching();
    app.activate();
    let alert = NSAlert::new(mtm);
    if let Some(icon) = NSImage::initWithData(
        NSImage::alloc(),
        &objc2_foundation::NSData::with_bytes(APP_ICON),
    ) {
        unsafe {
            app.setApplicationIconImage(Some(&icon));
            alert.setIcon(Some(&icon));
        }
    }
    alert.setMessageText(ns_string!("Connect to UltraViewer"));
    alert.setInformativeText(&NSString::from_str(
        error.unwrap_or("Use the details shown on the Windows computer."),
    ));
    alert.addButtonWithTitle(ns_string!("Connect"));
    alert
        .addButtonWithTitle(ns_string!("Cancel"))
        .setKeyEquivalent(ns_string!("\u{1b}"));

    let form = NSView::new(mtm);
    form.setFrame(row(0.0, TOP_ROW + ROW_HEIGHT));
    let id = NSTextField::new(mtm);
    let password = NSSecureTextField::new(mtm);
    for (title, field, y) in [
        (ns_string!("Partner ID"), &*id, TOP_ROW),
        (ns_string!("Password"), &*password as &NSTextField, 0.0),
    ] {
        let label = NSTextField::labelWithString(title, mtm);
        label.setFrame(row(y + FIELD_HEIGHT + LABEL_GAP, LABEL_HEIGHT));
        field.setFrame(row(y, FIELD_HEIGHT));
        field.setPlaceholderString(Some(title));
        form.addSubview(&label);
        form.addSubview(field);
    }
    let tabs = NSTabView::new(mtm);
    tabs.setFrame(NSRect::new(
        NSPoint::ZERO,
        NSSize::new(FIELD_WIDTH + TAB_INSET, history_tab::TAB_HEIGHT),
    ));
    let connect = NSTabViewItem::new();
    connect.setLabel(ns_string!("Connect"));
    connect.setView(Some(&form));
    tabs.addTabViewItem(&connect);
    let content = history::read();
    let attempts: Vec<_> = content
        .as_deref()
        .unwrap_or_default()
        .lines()
        .rev()
        .filter_map(history::Attempt::parse)
        .collect();
    let target = history_tab::RowTarget::new(mtm);
    let history = history_tab::make(
        mtm,
        &attempts,
        &target,
        content.is_err(),
        tabs.contentRect().size,
    );
    tabs.addTabViewItem(&history);
    alert.setAccessoryView(Some(&tabs));
    alert.window().setInitialFirstResponder(Some(&id));
    loop {
        let response = alert.runModal();
        if let Some(attempt) = history_tab::selected(response, &attempts) {
            id.setStringValue(&NSString::from_str(attempt.id));
            password.setStringValue(ns_string!(""));
            tabs.selectTabViewItemAtIndex(0);
            match attempt.password() {
                Ok(saved) if !saved.is_empty() => {
                    password.setStringValue(&NSString::from_str(&saved))
                }
                _ => {
                    alert.setInformativeText(ns_string!(
                        "Enter the current password for this computer."
                    ));
                    alert.window().makeFirstResponder(Some(&password));
                    continue;
                }
            }
        } else if response != NSAlertFirstButtonReturn {
            return Ok(None);
        } else if tabs.selectedTabViewItem().as_deref() == Some(&*history) {
            alert.setInformativeText(ns_string!("Choose a computer from History to reconnect."));
            continue;
        }
        let Some(id) = partner_id(&id.stringValue().to_string()) else {
            alert.setInformativeText(ns_string!("Enter a numeric partner ID."));
            continue;
        };
        let secret = password.stringValue().to_string();
        if secret.is_empty() {
            alert.setInformativeText(ns_string!("Enter the current partner password."));
            continue;
        }
        if history::record(&id, &secret).is_err() {
            alert.setInformativeText(ns_string!(
                "Could not save this attempt. Check Keychain and local storage and try again."
            ));
            continue;
        }
        password.setStringValue(ns_string!(""));
        return Ok(Some((id, secret)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_explains_failures_without_echoing_server_data() {
        assert!(
            failure_message(failure_code("UltraViewer rejected the partner password."))
                .contains("current password")
        );
        assert!(failure_message(failure_code("The partner ID is not online.")).contains("offline"));
        assert_eq!(
            failure_message(failure_code("unrecognized fixture detail")),
            UNKNOWN_FAILURE
        );
    }

    #[test]
    fn accepts_only_bounded_numeric_ids_with_optional_spaces() {
        assert_eq!(partner_id(" 001 23 ").as_deref(), Some("00123"));
        for invalid in [" ", "12x", "１２", &"0".repeat(MAX_PARTNER_ID + 1)] {
            assert_eq!(partner_id(invalid), None);
        }
        assert_eq!(
            partner_id(&"0".repeat(MAX_PARTNER_ID)).unwrap().len(),
            MAX_PARTNER_ID
        );
    }
}
