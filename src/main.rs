mod history;

use linuxviewer::{profile::Profile, ui, wire::Result};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertThirdButtonReturn, NSApplication,
    NSApplicationActivationPolicy, NSImage, NSSecureTextField, NSTextField, NSView,
};
use objc2_foundation::{ns_string, MainThreadMarker, NSPoint, NSRect, NSSize};

const FORM_ARGUMENT: &str = "--connection-form";
const FIELD_SEPARATOR: char = '\n';
const REMOTE_DESKTOP_SYMBOL: &str = "desktopcomputer";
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
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(FORM_ARGUMENT)) {
        if let Some((id, password)) = connection_form()? {
            use std::io::Write;
            let mut output = std::io::stdout().lock();
            if std::io::IsTerminal::is_terminal(&output) {
                return Err("The form must be opened from the viewer.".into());
            }
            write!(output, "{id}{FIELD_SEPARATOR}{password}")?;
        }
        return Ok(());
    }
    let response = std::process::Command::new(std::env::current_exe()?)
        .arg(FORM_ARGUMENT)
        .output()?;
    if !response.status.success() {
        return Err("The connection form could not open.".into());
    }
    if response.stdout.is_empty() {
        return Ok(());
    }
    let response = String::from_utf8(response.stdout)?;
    let (id, password) = response
        .split_once(FIELD_SEPARATOR)
        .ok_or("Incomplete connection details.")?;
    ui::run(Profile::load_or_create()?, id, password)
}

fn connection_form() -> Result<Option<(String, String)>> {
    let mtm = MainThreadMarker::new().ok_or("Start the viewer on the macOS main thread.")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.finishLaunching();
    app.activate();
    let alert = NSAlert::new(mtm);
    let icon = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &objc2_foundation::NSString::from_str(REMOTE_DESKTOP_SYMBOL),
        None,
    );
    if let Some(icon) = &icon {
        unsafe {
            alert.setIcon(Some(icon));
        }
    }
    alert.setMessageText(ns_string!("Connect to UltraViewer"));
    alert.setInformativeText(ns_string!("Use the details shown on the Windows computer."));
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
                history::show(mtm);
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
        if history::record(&id).is_err() {
            alert.setInformativeText(ns_string!(
                "Could not save this attempt. Check your local storage and try again."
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
