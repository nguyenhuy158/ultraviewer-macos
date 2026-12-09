use objc2_app_kit::{NSAlert, NSAlertSecondButtonReturn};
use objc2_foundation::{ns_string, MainThreadMarker, NSString};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const DIRECTORY: &str = "Library/Application Support/UltraViewer Rust";
const FILENAME: &str = "connection-attempts.txt";
const HOME_VARIABLE: &str = "HOME";
const PRIVATE_FILE: u32 = 0o600;
const PAGE_SIZE: usize = 8;
const DATE_COMMAND: &str = "/bin/date";
const DATE_FORMAT: &str = "+%Y-%m-%d %H:%M:%S %z";

fn path() -> io::Result<PathBuf> {
    let home = std::env::var_os(HOME_VARIABLE)
        .ok_or_else(|| io::Error::other("Missing home directory"))?;
    Ok(PathBuf::from(home).join(DIRECTORY).join(FILENAME))
}

fn append(path: &Path, id: &str, timestamp: &str) -> io::Result<()> {
    let row = format!("{timestamp}    {id}\n");
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(PRIVATE_FILE)
        .open(path)?
        .write_all(row.as_bytes())
}

pub fn record(id: &str) -> io::Result<()> {
    let path = path()?;
    fs::create_dir_all(path.parent().expect("history directory"))?;
    let date = std::process::Command::new(DATE_COMMAND)
        .arg(DATE_FORMAT)
        .output()?;
    if !date.status.success() {
        return Err(io::Error::other("Cannot read the local time"));
    }
    append(&path, id, String::from_utf8_lossy(&date.stdout).trim_end())
}

pub fn show(mtm: MainThreadMarker) {
    let content = match path().and_then(fs::read_to_string) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(_) => String::from("Could not read local history."),
    };
    let mut rows = content.lines().rev().peekable();
    loop {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(ns_string!("Connection attempts"));
        let page = rows.by_ref().take(PAGE_SIZE).collect::<Vec<_>>().join("\n");
        alert.setInformativeText(&NSString::from_str(if page.is_empty() {
            "No connection attempts yet."
        } else {
            &page
        }));
        alert.addButtonWithTitle(ns_string!("Done"));
        if rows.peek().is_some() {
            alert.addButtonWithTitle(ns_string!("Older"));
        }
        if alert.runModal() != NSAlertSecondButtonReturn {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn repeated_submissions_are_distinct_private_rows() {
        let path = std::env::temp_dir().join(format!("uv-history-test-{}", std::process::id()));
        append(&path, "000123", "10:02").unwrap();
        append(&path, "000123", "10:03").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "10:02    000123\n10:03    000123\n"
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            PRIVATE_FILE
        );
        fs::remove_file(path).unwrap();
    }
}
