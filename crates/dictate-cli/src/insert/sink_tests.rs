// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

#[test]
fn native_field_refuses_windows_that_are_not_in_front() {
    let field = Native;
    for window in [0, 1, usize::MAX] {
        assert!(field.write(window, "text").is_err());
        assert!(field.write(window, "").is_err());
    }
}

#[test]
fn a_replacement_never_erases_or_writes_without_verification() {
    struct Recording(std::sync::Mutex<Vec<String>>);
    impl Field for Recording {
        fn write(&self, _window: usize, text: &str) -> Result<(), String> {
            self.0.lock().unwrap().push(text.to_string());
            Ok(())
        }
    }
    let field = Recording(std::sync::Mutex::new(Vec::new()));
    replace_span(&field, 1, "", "Bom dia.").unwrap();
    assert!(replace_span(&field, 1, "Bom dia.", "Bom dia!").is_err());
    assert!(replace_span(&field, 1, "Bom dia.", "Bom dia.").is_err());
    assert!(replace_span(&field, 1, "Bom dia.", "").is_err());
    assert_eq!(*field.0.lock().unwrap(), vec!["Bom dia."]);
}
