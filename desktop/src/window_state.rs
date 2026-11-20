//! The window opens at the size it was closed at, and on a Mac where it was.

use serde::{Deserialize, Serialize};

/// Logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
    /// The top left corner, saved by the Mac app only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

/// A screen's usable area, logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Small enough for half a laptop screen, and the app's phone layout.
pub const MIN: (f64, f64) = (380.0, 560.0);
/// How much of the window's top must be on a screen to reopen there: a
/// strip wide and tall enough to grab with the mouse.
const GRAB: (f64, f64) = (80.0, 40.0);
/// Larger than any screen; a corrupt size would otherwise open off-screen.
pub const MAX: f64 = 16384.0;

impl Default for WindowState {
    fn default() -> Self {
        WindowState {
            width: 1180.0,
            height: 800.0,
            maximized: false,
            x: None,
            y: None,
        }
    }
}

impl WindowState {
    /// The saved state, or the default when there is none or it is unusable.
    pub fn load(saved: Option<&[u8]>) -> WindowState {
        let s: WindowState = saved
            .and_then(|b| serde_json::from_slice(b).ok())
            .unwrap_or_default();
        WindowState {
            width: s.width.clamp(MIN.0, MAX),
            height: s.height.clamp(MIN.1, MAX),
            ..s
        }
    }

    /// Where to open: the saved corner, unless no screen shows enough of the
    /// window's top to grab it (a display since unplugged); then None, and
    /// the window opens centred.
    pub fn place(&self, screens: &[Screen]) -> Option<(f64, f64)> {
        let (x, y) = (self.x?, self.y?);
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let overlap =
            |a: f64, a_len: f64, b: f64, b_len: f64| (a + a_len).min(b + b_len) - a.max(b);
        screens
            .iter()
            .any(|s| {
                overlap(x, self.width, s.x, s.width) >= GRAB.0
                    && overlap(y, GRAB.1, s.y, s.height) >= GRAB.1 / 2.0
            })
            .then_some((x, y))
    }

    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("serializes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_size_comes_back() {
        let s = WindowState {
            width: 900.0,
            height: 700.0,
            maximized: true,
            x: Some(40.0),
            y: Some(60.0),
        };
        assert_eq!(WindowState::load(Some(&s.to_json())), s);
    }

    #[test]
    fn a_missing_or_damaged_file_gives_the_default() {
        for saved in [None, Some(&b""[..]), Some(b"{\"width\": 900"), Some(b"[]")] {
            assert_eq!(WindowState::load(saved), WindowState::default());
        }
    }

    #[test]
    fn a_window_is_never_restored_unusably_small_or_absurdly_large() {
        let tiny = br#"{"width": 10, "height": -5, "maximized": false}"#;
        let s = WindowState::load(Some(tiny));
        assert_eq!((s.width, s.height), MIN);
        let huge = br#"{"width": 1e9, "height": 1e9, "maximized": false}"#;
        let s = WindowState::load(Some(huge));
        assert_eq!((s.width, s.height), (MAX, MAX));
    }

    const LAPTOP: Screen = Screen {
        x: 0.0,
        y: 0.0,
        width: 1512.0,
        height: 945.0,
    };
    const LEFT_DISPLAY: Screen = Screen {
        x: -2560.0,
        y: 0.0,
        width: 2560.0,
        height: 1440.0,
    };

    fn at(x: f64, y: f64) -> WindowState {
        WindowState {
            x: Some(x),
            y: Some(y),
            ..WindowState::default()
        }
    }

    #[test]
    fn a_file_from_before_positions_were_saved_still_loads_its_size() {
        let s = WindowState::load(Some(
            br#"{"width": 900, "height": 700, "maximized": false}"#,
        ));
        assert_eq!((s.width, s.height, s.x, s.y), (900.0, 700.0, None, None));
        assert_eq!(s.place(&[LAPTOP]), None);
    }

    #[test]
    fn a_window_reopens_where_it_was_on_any_screen() {
        assert_eq!(at(100.0, 80.0).place(&[LAPTOP]), Some((100.0, 80.0)));
        assert_eq!(
            at(-2000.0, 200.0).place(&[LAPTOP, LEFT_DISPLAY]),
            Some((-2000.0, 200.0))
        );
        // Mostly off the right edge, but its title strip can still be grabbed.
        assert_eq!(at(1300.0, 100.0).place(&[LAPTOP]), Some((1300.0, 100.0)));
    }

    #[test]
    fn a_window_left_on_an_unplugged_display_or_off_screen_opens_centred() {
        assert_eq!(at(-2000.0, 200.0).place(&[LAPTOP]), None);
        assert_eq!(at(1480.0, 100.0).place(&[LAPTOP]), None);
        assert_eq!(at(100.0, 940.0).place(&[LAPTOP]), None);
        assert_eq!(at(100.0, -500.0).place(&[LAPTOP]), None);
        assert_eq!(at(100.0, 80.0).place(&[]), None);
    }
}
