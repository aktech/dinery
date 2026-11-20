//! How the Mac app finds the fleet when it has no config.json: dine itself
//! on this Mac answers `dine web-config` (docs/desktop.md).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Where to look for the `dine` command, first match wins: where install.sh
/// puts it, then PATH (an app opened from the Finder gets only the system's),
/// then Homebrew's places. Relative PATH entries are skipped: they would
/// depend on the app's working folder.
pub fn dine_candidates(home: Option<&Path>, path_var: Option<&OsStr>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = home.map(|h| h.join(".local/bin")).into_iter().collect();
    if let Some(p) = path_var {
        dirs.extend(std::env::split_paths(p).filter(|d| d.is_absolute()));
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    let mut found: Vec<PathBuf> = Vec::new();
    for d in dirs {
        let dine = d.join("dine");
        if !found.contains(&dine) {
            found.push(dine);
        }
    }
    found
}

/// The config in `dine web-config`'s output, if it names a machine.
pub fn web_config(stdout: &[u8]) -> Option<serde_json::Value> {
    let config: serde_json::Value = serde_json::from_slice(stdout).ok()?;
    let machines = config.get("machines")?.as_array()?;
    (!machines.is_empty()).then_some(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_installers_place_comes_first_then_path_then_homebrew() {
        let found = dine_candidates(
            Some(Path::new("/Users/alice")),
            Some(OsStr::new("/usr/bin:/opt/tools/bin")),
        );
        assert_eq!(
            found,
            [
                "/Users/alice/.local/bin/dine",
                "/usr/bin/dine",
                "/opt/tools/bin/dine",
                "/opt/homebrew/bin/dine",
                "/usr/local/bin/dine",
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    fn a_place_is_tried_once_and_relative_path_entries_never() {
        let found = dine_candidates(
            Some(Path::new("/Users/alice")),
            Some(OsStr::new("/Users/alice/.local/bin::.:bin:/usr/local/bin")),
        );
        assert_eq!(
            found,
            [
                "/Users/alice/.local/bin/dine",
                "/usr/local/bin/dine",
                "/opt/homebrew/bin/dine",
            ]
            .map(PathBuf::from)
        );
    }

    #[test]
    fn without_home_or_path_only_the_fixed_places() {
        assert_eq!(
            dine_candidates(None, None),
            ["/opt/homebrew/bin/dine", "/usr/local/bin/dine"].map(PathBuf::from)
        );
    }

    #[test]
    fn web_config_output_is_the_config() {
        let out = br#"{
  "machines": [{ "id": "m-1", "name": "Mac" }],
  "relay": "https://relay.example.net"
}
"#;
        let c = web_config(out).unwrap();
        assert_eq!(c["machines"][0]["name"], "Mac");
        assert_eq!(c["relay"], "https://relay.example.net");
    }

    #[test]
    fn output_without_a_machine_is_no_config() {
        for out in [
            &b""[..],
            b"dined is not running",
            b"{}",
            br#"{"machines": []}"#,
            br#"{"machines": "m-1"}"#,
            b"[]",
        ] {
            assert_eq!(web_config(out), None, "{}", String::from_utf8_lossy(out));
        }
    }
}
