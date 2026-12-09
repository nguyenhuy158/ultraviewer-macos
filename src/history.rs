use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const DIRECTORY: &str = "Library/Application Support/UltraViewer Rust";
const FILENAME: &str = "connection-attempts.txt";
const HOME_VARIABLE: &str = "HOME";
const PRIVATE_FILE: u32 = 0o600;
const SERVICE: &str = "UltraViewer Rust connection attempts";
const COLUMN: &str = "    ";
const KEY_SEPARATOR: char = '\t';
const KEY_BYTES: usize = 16;
const DATE_COMMAND: &str = "/bin/date";
const DATE_FORMAT: &str = "+%Y-%m-%d %H:%M:%S %z";

fn path() -> io::Result<PathBuf> {
    let home = std::env::var_os(HOME_VARIABLE)
        .ok_or_else(|| io::Error::other("Missing home directory"))?;
    Ok(PathBuf::from(home).join(DIRECTORY).join(FILENAME))
}

fn append(path: &Path, id: &str, timestamp: &str) -> io::Result<()> {
    let row = format!("{timestamp}{COLUMN}{id}\n");
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(PRIVATE_FILE)
        .open(path)?
        .write_all(row.as_bytes())
}

pub fn record(id: &str, password: &str) -> io::Result<()> {
    let path = path()?;
    fs::create_dir_all(path.parent().expect("history directory"))?;
    let date = std::process::Command::new(DATE_COMMAND)
        .arg(DATE_FORMAT)
        .output()?;
    if !date.status.success() {
        return Err(io::Error::other("Cannot read the local time"));
    }
    save_attempt(
        &path,
        id,
        password,
        String::from_utf8_lossy(&date.stdout).trim_end(),
    )
}

fn save_attempt(path: &Path, id: &str, password: &str, timestamp: &str) -> io::Result<()> {
    let key = linuxviewer::wire::hex(&linuxviewer::wire::random_bytes(KEY_BYTES));
    let account = format!("{id}/{key}");
    set_generic_password(SERVICE, &account, password.as_bytes()).map_err(io::Error::other)?;
    let result = append(path, &format!("{id}{KEY_SEPARATOR}{key}"), timestamp);
    if result.is_err() {
        delete_generic_password(SERVICE, &account).map_err(io::Error::other)?;
    }
    result
}

pub struct Attempt<'a> {
    pub timestamp: &'a str,
    pub id: &'a str,
    key: Option<&'a str>,
}

impl<'a> Attempt<'a> {
    pub fn parse(row: &'a str) -> Option<Self> {
        let (timestamp, fields) = row.split_once(COLUMN)?;
        let (id, key) = match fields.split_once(KEY_SEPARATOR) {
            Some((id, key))
                if key.len() == KEY_BYTES * 2 && key.bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                (id, Some(key))
            }
            Some(_) => return None,
            None => (fields, None),
        };
        crate::partner_id(id)?;
        Some(Self { timestamp, id, key })
    }

    pub fn password(&self) -> io::Result<String> {
        let Some(key) = self.key else {
            return Ok(String::new());
        };
        let bytes = get_generic_password(SERVICE, &format!("{}/{key}", self.id))
            .map_err(io::Error::other)?;
        String::from_utf8(bytes).map_err(io::Error::other)
    }
}

pub fn read() -> io::Result<String> {
    match path().and_then(fs::read_to_string) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    #[ignore = "uses the local macOS Keychain"]
    fn recalls_distinct_passwords_for_repeated_attempts() {
        let path = std::env::temp_dir().join(linuxviewer::wire::hex(
            &linuxviewer::wire::random_bytes(KEY_BYTES),
        ));
        let fixtures = ["first-fixture", "second-fixture"];
        for fixture in fixtures {
            save_attempt(&path, "000123", fixture, "10:02").unwrap();
        }
        let content = fs::read_to_string(&path).unwrap();
        let rows: Vec<_> = content
            .lines()
            .map(|row| Attempt::parse(row).unwrap())
            .collect();
        assert_ne!(rows[0].key, rows[1].key);
        for (row, expected) in rows.iter().zip(fixtures) {
            let recalled = row.password();
            delete_generic_password(SERVICE, &format!("{}/{}", row.id, row.key.unwrap())).unwrap();
            assert!(recalled.is_ok_and(|password| password == expected));
            assert!(!content.contains(expected));
        }
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn reads_saved_and_legacy_attempts() {
        let legacy = Attempt::parse("10:02    000123").unwrap();
        assert!(legacy.password().unwrap().is_empty());
        let saved = Attempt::parse("10:03    000123\t0123456789abcdef0123456789abcdef").unwrap();
        assert_eq!(saved.id, legacy.id);
        assert!(saved.key.is_some());
        assert!(Attempt::parse("10:03    000123\tbroken").is_none());
    }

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
