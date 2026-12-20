// SPDX-License-Identifier: AGPL-3.0-only

/// Keeps a child process from opening a console window of its own, so the app
/// shows one window and no terminals.
pub fn hide(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = command;
    }
}

/// A command that starts hidden, for every tool the app runs on its own.
pub fn command<P: AsRef<std::ffi::OsStr>>(program: P) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    hide(&mut command);
    command
}
