use crate::wire::Result;
use std::fmt;
use std::io::{Read, Write};
use std::process::{Command, Stdio};

const HELPER: &str = "ultraviewer-verification";
const MAX_ANSWER: u64 = 4096;
const SEPARATOR: u8 = b':';

pub(super) struct VerificationChallenge {
    pub(super) address: String,
    pub(super) payload: Vec<u8>,
}

impl fmt::Debug for VerificationChallenge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("VerificationChallenge")
    }
}

impl fmt::Display for VerificationChallenge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UltraViewer requires manual verification before connecting.")
    }
}

impl std::error::Error for VerificationChallenge {}

impl VerificationChallenge {
    pub(super) fn prompt(&self) -> Result<String> {
        let installed = std::env::current_exe()?.with_file_name(HELPER);
        let mut command = if installed.is_file() {
            Command::new(installed)
        } else {
            let mut swift = Command::new("/usr/bin/swift");
            swift.arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../resources/Verification.swift"
            ));
            swift
        };
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child
            .stdin
            .take()
            .expect("piped verification input")
            .write_all(&self.payload);
        let mut answer = Vec::new();
        child
            .stdout
            .take()
            .expect("piped verification output")
            .take(MAX_ANSWER + 1)
            .read_to_end(&mut answer)?;
        let status = child.wait()?;
        input?;
        if !status.success() || !valid_answer(&answer) {
            return Err("UltraViewer verification was canceled or could not finish.".into());
        }
        Ok(String::from_utf8(answer)?)
    }
}

fn valid_answer(answer: &[u8]) -> bool {
    !answer.is_empty()
        && answer.len() as u64 <= MAX_ANSWER
        && answer
            .iter()
            .all(|b| (*b == b' ' || b.is_ascii_graphic()) && *b != SEPARATOR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_answer_before_registration() {
        assert!(valid_answer(b"issued answer"));
        for invalid in [
            b"".as_slice(),
            b"a:b",
            b"a\nb",
            &[0xff],
            &vec![b'a'; MAX_ANSWER as usize + 1],
        ] {
            assert!(!valid_answer(invalid));
        }
    }
}
