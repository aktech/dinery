use std::path::PathBuf;

/// Where dined keeps its state and listens.
#[derive(Debug, Clone)]
pub struct Paths {
    pub data: PathBuf,
    pub socket: PathBuf,
}

impl Paths {
    /// `$DINE_HOME` holds everything when set (tests, second instances).
    /// Otherwise state goes to `$XDG_DATA_HOME/dine` and the socket to
    /// `$XDG_RUNTIME_DIR/dine/dined.sock`.
    pub fn from_env() -> Paths {
        if let Some(home) = std::env::var_os("DINE_HOME").map(PathBuf::from) {
            return Paths {
                data: home.join("data"),
                socket: home.join("dined.sock"),
            };
        }
        let user_home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| "/".into());
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| user_home.join(".local/share"))
            .join("dine");
        let socket = match std::env::var_os("XDG_RUNTIME_DIR") {
            Some(r) => PathBuf::from(r).join("dine/dined.sock"),
            None => data.join("dined.sock"),
        };
        Paths { data, socket }
    }

    pub fn workspaces(&self) -> PathBuf {
        self.data.join("workspaces")
    }
}
