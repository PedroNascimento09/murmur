// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub fn run(text: &str, command: &str, timeout: Duration) -> Option<String> {
    let mut parts = command.split_whitespace();
    let program = parts.next()?;
    let mut child = crate::quiet::command(program)
        .args(parts)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(text.as_bytes());
    }
    let mut output = child.stdout.take()?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut read = String::new();
        let _ = output.read_to_string(&mut read);
        let _ = sender.send(read);
    });
    let written = match receiver.recv_timeout(timeout) {
        Ok(written) => written,
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    };
    let status = child.wait().ok()?;
    if !status.success() {
        return None;
    }
    let trimmed = written.strip_suffix('\n').unwrap_or(&written);
    if trimmed.trim().is_empty() {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn with_hook(cleaned: Cleaned, hook: Option<&str>, timeout: Duration) -> Cleaned {
    let Some(command) = hook else {
        return cleaned;
    };
    let Some(text) = run(&cleaned.text, command, timeout) else {
        return cleaned;
    };
    if text == cleaned.text {
        return cleaned;
    }
    let mut changes = cleaned.changes;
    changes.push(Change::new("hook", &cleaned.text, &text));
    Cleaned { text, changes }
}
