mod history;

use linuxviewer::{profile::Profile, ui, wire::Result};
use objc2::{sel, AnyThread, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertThirdButtonReturn, NSApplication,
    NSApplicationActivationPolicy, NSImage, NSMenu, NSMenuItem, NSSecureTextField, NSTextField,
    NSView,
};
use objc2_foundation::{ns_string, MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

const FORM_ARGUMENT: &str = "--connection-form";
const VIEWER_ARGUMENT: &str = "--viewer-session";
const RETRY_ARGUMENT: &str = "--retry";
const FIELD_SEPARATOR: char = '\n';
const APP_ICON: &[u8] = include_bytes!("../resources/AppIcon.icns");
const MAX_PARTNER_ID: usize = 64;
const FIELD_WIDTH: f64 = 280.0;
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
        return ui::run(Profile::load_or_create()?, id, password);
    }
    if mode.as_deref() == Some(FORM_ARGUMENT) {
        if let Some((id, password)) =
            connection_form(args.next().as_deref() == Some(RETRY_ARGUMENT))?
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
        form.args([FORM_ARGUMENT, RETRY_ARGUMENT]);
    }
}

fn connection_form(retry: bool) -> Result<Option<(String, String)>> {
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
    alert.setInformativeText(if retry {
        ns_string!("The connection ended unexpectedly. Check the partner details and try again.")
    } else {
        ns_string!("Use the details shown on the Windows computer.")
    });
    alert.addButtonWithTitle(ns_string!("Connect"));
    alert
        .addButtonWithTitle(ns_string!("Cancel"))
        .setKeyEquivalent(ns_string!("\u{1b}"));

    alert.addButtonWithTitle(ns_string!("History"));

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
    alert.setAccessoryView(Some(&form));
    alert.window().setInitialFirstResponder(Some(&id));
    loop {
        match alert.runModal() {
            response if response == NSAlertThirdButtonReturn => {
                match history::show(mtm) {
                    Ok(Some((partner, saved))) => {
                        id.setStringValue(&NSString::from_str(&partner));
                        password.setStringValue(&NSString::from_str(&saved));
                    }
                    Ok(None) => {}
                    Err(_) => alert.setInformativeText(ns_string!(
                        "Could not read history or unlock the saved password."
                    )),
                }
                continue;
            }
            response if response == NSAlertFirstButtonReturn => {}
            _ => return Ok(None),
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
