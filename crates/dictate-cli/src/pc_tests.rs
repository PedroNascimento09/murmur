// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

#[test]
fn paths_resolve_aliases_the_home_folder_and_absolute_paths() {
    let home = home_dir().unwrap();
    assert_eq!(resolve_path("~").unwrap(), home);
    assert_eq!(resolve_path("~/notes.txt").unwrap(), home.join("notes.txt"));
    assert!(resolve_path("Desktop\\notes.txt")
        .unwrap()
        .ends_with(Path::new("Desktop").join("notes.txt")));
    let absolute = std::env::temp_dir().join("dictate-absolute.txt");
    assert_eq!(
        resolve_path(&absolute.display().to_string()).unwrap(),
        absolute
    );
    assert!(resolve_path("  ").is_err());
    assert!(resolve_path(&"a".repeat(PATH_LIMIT + 1)).is_err());
    assert!(resolve_path("bad\npath").is_err());
}

#[test]
fn dangerous_commands_always_wait_for_the_person() {
    for command in [
        "Remove-Item C:\\temp\\x.txt",
        "del notes.txt",
        "echo hello > notes.txt",
        "shutdown /s /t 0",
        "reg delete HKCU\\Software\\Test",
        "Stop-Process -Name notepad",
        "move old.txt new.txt",
        "powershell -Command dir",
        "d^e^l notes.txt",
        "r`e`m`o`v`e-item notes.txt",
        "cmd.exe /c rd /s /q C:\\temp",
        "& $env:comspec /c echo done",
        "& ${env:COMSPEC} /c dir",
        "curl https://example.com/file.exe -o file.exe",
        "Invoke-WebRequest https://example.com",
        "certutil -urlcache -split -f https://example.com/file.exe file.exe",
        "setx PATH C:\\temp",
        "rundll32 user32.dll,LockWorkStation",
        "rem\"+\"ove-item notes.txt",
        "d%x%el notes.txt",
        "d!x!el notes.txt",
        "C:\\Windows\\System32\\cmd.exe /c dir",
        "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe -enc SQBFAFgA",
        "powershell -enc SQBFAFgA",
        "& ('Remove'+'-Item') notes.txt",
        "START-PROCESS notepad",
        "Set-MpPreference -DisableRealtimeMonitoring $true",
        "Add-MpPreference -ExclusionPath C:\\temp",
        "Stop-Service wuauserv",
        "Suspend-Service wuauserv",
        "Set-Service wuauserv -StartupType Disabled",
    ] {
        let prepared = prepare_command(command, 15).unwrap();
        assert!(
            !approved(&prepared, &format!("run {command}")),
            "{command} must wait"
        );
    }
    let safe = prepare_command("ipconfig", 15).unwrap();
    assert!(approved(&safe, "run ipconfig now"));
    assert!(!approved(&safe, "fix the network"));
    assert!(!approved(&safe, "do not run ipconfig now"));
    assert!(!approved(&safe, "nao executa ipconfig agora"));
    let git = prepare_command("git status", 15).unwrap();
    assert!(approved(&git, "show git status"));
}

#[test]
fn commands_are_validated_before_anything_runs() {
    assert!(prepare_command("  ", 15).is_err());
    assert!(prepare_command("whoami\nwhoami", 15).is_err());
    assert!(prepare_command(&"a".repeat(COMMAND_LIMIT + 1), 15).is_err());
    assert!(matches!(
        prepare_command("ipconfig", 999).unwrap().action,
        Action::Run { timeout: 20, .. }
    ));
}

#[test]
fn files_are_read_listed_and_written_inside_a_temp_folder() {
    let root = std::env::temp_dir().join(format!("dictate-pc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let file = root.join("notes.txt");
    let name = file.display().to_string();
    let prepared = prepare_write(&name, "hello\nworld", false).unwrap();
    assert!(approved(&prepared, "save this to notes.txt"));
    assert!(!approved(&prepared, "save this somewhere"));
    let saved = write_at(&root, &prepared).unwrap();
    assert!(saved.contains("Saved"));
    let overwrite = prepare_write(&name, "replacement", false).unwrap();
    assert!(
        !approved(&overwrite, "save this to notes.txt"),
        "overwriting an existing file must wait"
    );
    let read = read_file(&name).unwrap();
    assert!(read.contains("hello\nworld"));
    let appended = prepare_write(&name, "\nmore", true).unwrap();
    write_at(&root, &appended).unwrap();
    assert!(read_file(&name).unwrap().contains("hello\nworld\nmore"));
    let listed = list_folder(Some(&root.display().to_string())).unwrap();
    assert!(listed.contains("notes.txt"));
    assert!(prepare_write(&root.display().to_string(), "x", false).is_err());
    assert!(prepare_write(
        &root.join("missing").join("x.txt").display().to_string(),
        "x",
        false
    )
    .is_err());
    assert!(prepare_write(&name, "   ", false).is_err());
    assert!(read_file(&root.display().to_string()).is_err());
    let _ = fs::remove_dir_all(&root);
}

fn write_at(root: &Path, prepared: &Prepared) -> Result<String, String> {
    match &prepared.action {
        Action::Write { path, text, append } => perform_write_in(root, path, text, *append),
        _ => panic!("expected a write"),
    }
}

#[test]
fn undo_restores_overwritten_and_appended_files_and_removes_new_ones() {
    let root = std::env::temp_dir().join(format!("dictate-pc-undo-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let work = root.join("work");
    fs::create_dir_all(&work).unwrap();
    let file = work.join("notes.txt");
    fs::write(&file, "original").unwrap();
    let name = file.display().to_string();
    write_at(
        &root,
        &prepare_write(&name, "first version", false).unwrap(),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "first version");
    write_at(&root, &prepare_write(&name, "\nmore", true).unwrap()).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "first version\nmore");
    assert_eq!(
        undo_in(&root).unwrap(),
        format!("Restored \"{}\".", file.display())
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "first version");
    assert_eq!(
        undo_in(&root).unwrap(),
        format!("Restored \"{}\".", file.display())
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "original");
    assert!(undo_in(&root).is_err());
    let fresh = work.join("fresh.txt");
    let fresh_name = fresh.display().to_string();
    write_at(
        &root,
        &prepare_write(&fresh_name, "new file", false).unwrap(),
    )
    .unwrap();
    assert!(undo_in(&root).unwrap().starts_with("Removed"));
    assert!(!fresh.exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn search_finds_file_names_and_text_and_skips_noise_folders() {
    let root = std::env::temp_dir().join(format!("dictate-pc-search-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::create_dir_all(root.join("node_modules")).unwrap();
    fs::write(root.join("budget-2026.txt"), "numbers").unwrap();
    fs::write(
        root.join("sub").join("letter.md"),
        "The pelican waits at noon.",
    )
    .unwrap();
    fs::write(root.join("node_modules").join("pelican.js"), "hidden").unwrap();
    let raw = Some(root.display().to_string());
    let by_name = search_files("budget", raw.as_deref()).unwrap();
    assert!(by_name.contains("budget-2026.txt"));
    assert!(!by_name.contains("letter.md"));
    let by_text = search_files("PELICAN", raw.as_deref()).unwrap();
    assert!(by_text.contains("letter.md"));
    assert!(by_text.contains("text match"));
    assert!(!by_text.contains("node_modules"));
    let none = search_files("nothing-here", raw.as_deref()).unwrap();
    assert!(none.contains("No files match"));
    assert!(search_files("   ", raw.as_deref()).is_err());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_confirmation_is_stored_and_can_be_declined() {
    let prepared = prepare_write("Desktop\\dictate-test.txt", "hello", false).unwrap();
    let message = ask(prepared);
    assert!(message.starts_with("Save to"));
    assert!(pending());
    assert_eq!(decline_pending().as_deref(), Some("Nothing was done."));
    assert!(!pending());
}

#[cfg(windows)]
#[test]
fn a_real_command_returns_its_output() {
    let prepared = prepare_command("Write-Output 'ola-do-murmur'", 15).unwrap();
    let output = perform(&prepared, &|| true).unwrap();
    assert!(output.contains("Exit code 0"));
    assert!(output.contains("ola-do-murmur"));
}
