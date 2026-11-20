//! An AppImage is one file the system knows nothing about. On start it adds
//! itself to the desktop's application menu (what the .deb does at install),
//! with a launcher entry pointing at wherever the file is now.

/// The launcher entry for an AppImage at `path`.
pub fn desktop_entry(path: &str) -> String {
    let mut quoted = String::new();
    for c in path.chars() {
        match c {
            // Escaped for the quoted argument, then that backslash for the file.
            '"' | '`' | '$' => quoted.push_str("\\\\"),
            '\\' => quoted.push_str("\\\\\\"),
            '%' => quoted.push('%'),
            _ => {}
        }
        quoted.push(c);
    }
    let exec = format!("Exec=\"{quoted}\"");
    include_str!("../dine-desktop.desktop")
        .lines()
        .map(|l| {
            if l.starts_with("Exec=") {
                exec.as_str()
            } else {
                l
            }
        })
        .map(|l| format!("{l}\n"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exec_line(entry: &str) -> &str {
        entry
            .lines()
            .find(|l| l.starts_with("Exec="))
            .expect("an Exec line")
    }

    #[test]
    fn the_entry_starts_this_appimage() {
        let e = desktop_entry("/home/alice/Apps/dine.AppImage");
        assert_eq!(exec_line(&e), r#"Exec="/home/alice/Apps/dine.AppImage""#);
        assert!(e.contains("\nStartupWMClass=dine-desktop\n"));
        assert!(e.starts_with("[Desktop Entry]\n"));
    }

    #[test]
    fn spaces_quotes_and_dollars_in_the_path_are_escaped() {
        // The desktop entry spec: inside quotes, escape " ` $ and \ with a
        // backslash, and the file format then escapes each backslash again.
        let e = desktop_entry(r#"/home/alice/My Apps/a"b$c`d\e.AppImage"#);
        assert_eq!(
            exec_line(&e),
            r#"Exec="/home/alice/My Apps/a\\"b\\$c\\`d\\\\e.AppImage""#
        );
    }

    #[test]
    fn a_percent_in_the_path_is_not_a_field_code() {
        let e = desktop_entry("/opt/100%/dine.AppImage");
        assert_eq!(exec_line(&e), r#"Exec="/opt/100%%/dine.AppImage""#);
    }
}
