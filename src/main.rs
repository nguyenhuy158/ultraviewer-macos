use linuxviewer::{profile::Profile, ui, wire::Result};
use std::process::Command;

const CONNECTION_DIALOG: &str = r#"
try
    repeat
        set partnerID to text returned of (display dialog "Enter the ID displayed on the Windows computer." default answer "" with title "Connect to UltraViewer")
        set digits to ""
        repeat with c in characters of partnerID
            if "0123456789" contains (c as text) then
                set digits to digits & c
            else if (c as text) is not space then
                set digits to ""
                exit repeat
            end if
        end repeat
        if length of digits > 0 and length of digits ≤ 64 then exit repeat
        display alert "Enter a numeric partner ID."
    end repeat
    repeat
        set pw to text returned of (display dialog "Enter the current partner password." default answer "" with hidden answer with title "Connect to UltraViewer")
        if pw is not "" then exit repeat
    end repeat
    return digits & linefeed & pw
on error number -128
    return ""
end try
"#;
const APPLESCRIPT: &str = "/usr/bin/osascript";
const SCRIPT_ARGUMENT: &str = "-e";
const LINE_END: char = '\n';

fn main() -> Result<()> {
    let response = Command::new(APPLESCRIPT)
        .args([SCRIPT_ARGUMENT, CONNECTION_DIALOG])
        .output()?;
    if !response.status.success() {
        return Err("The macOS connection dialog could not open.".into());
    }
    let response = String::from_utf8(response.stdout)?;
    if let Some((id, password)) = connection_details(&response)? {
        ui::run(Profile::load_or_create()?, id, password)?;
    }
    Ok(())
}

fn connection_details(response: &str) -> Result<Option<(&str, &str)>> {
    let response = response.strip_suffix(LINE_END).unwrap_or(response);
    if response.is_empty() {
        return Ok(None);
    }
    let details = response
        .split_once(LINE_END)
        .ok_or("Incomplete connection details.")?;
    Ok(Some(details))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_cancel_and_preserves_password_whitespace() {
        assert_eq!(connection_details("\n").unwrap(), None);
        assert_eq!(
            connection_details("123\n pw \n").unwrap(),
            Some(("123", " pw "))
        );
        assert!(connection_details("123").is_err());
    }
}
