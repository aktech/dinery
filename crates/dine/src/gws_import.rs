//! Reads the credentials the gws CLI (googleworkspace/cli) saved, on the
//! host, for `dine cred import-gws`. gws 0.22 keeps an `authorized_user`
//! JSON (client id, client secret, refresh token) in `credentials.enc`:
//! a 12-byte nonce, then AES-256-GCM ciphertext, under the base64 key in
//! `.encryption_key` (`credential_store.rs` in gws). An older or manual
//! setup has plain `credentials.json`. Nothing here prints a value.

use std::path::Path;

pub struct AuthorizedUser {
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
}

impl std::fmt::Debug for AuthorizedUser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthorizedUser")
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

pub fn read_gws(dir: &Path) -> anyhow::Result<AuthorizedUser> {
    let enc = dir.join("credentials.enc");
    let plain = dir.join("credentials.json");
    let json = if enc.exists() {
        decrypt(dir, &std::fs::read(&enc)?)?
    } else if plain.exists() {
        std::fs::read(&plain)?
    } else {
        anyhow::bail!(
            "no credentials.enc or credentials.json in {}; sign gws in there first (gws auth login with the scopes the agent needs, for example only gmail.readonly)",
            dir.display()
        );
    };
    parse(&json)
}

fn decrypt(dir: &Path, data: &[u8]) -> anyhow::Result<Vec<u8>> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Nonce};
    let key_file = dir.join(".encryption_key");
    let key = std::fs::read_to_string(&key_file).map_err(|_| {
        anyhow::anyhow!(
            "{} has no .encryption_key: gws kept its key in the OS keyring. Sign gws in again with GOOGLE_WORKSPACE_CLI_KEYRING_BACKEND=file, which keeps the key in that file",
            dir.display()
        )
    })?;
    let key = data_encoding::BASE64
        .decode(key.trim().as_bytes())
        .ok()
        .filter(|k| k.len() == 32)
        .ok_or_else(|| anyhow::anyhow!("{} is not a 32-byte base64 key", key_file.display()))?;
    if data.len() < 12 {
        anyhow::bail!("credentials.enc is too short to be gws's");
    }
    Aes256Gcm::new_from_slice(&key)
        .map_err(|_| anyhow::anyhow!("bad key"))?
        .decrypt(Nonce::from_slice(&data[..12]), &data[12..])
        .map_err(|_| {
            anyhow::anyhow!(
                "could not decrypt credentials.enc with {}: they were not saved with this key",
                key_file.display()
            )
        })
}

fn parse(json: &[u8]) -> anyhow::Result<AuthorizedUser> {
    #[derive(serde::Deserialize)]
    struct File {
        #[serde(rename = "type", default)]
        kind: Option<String>,
        client_id: Option<String>,
        client_secret: Option<String>,
        refresh_token: Option<String>,
    }
    // serde's errors quote the input, which holds secrets: say only what.
    let f: File = serde_json::from_slice(json)
        .map_err(|_| anyhow::anyhow!("gws's credentials are not the JSON it writes"))?;
    if f.kind.as_deref().is_some_and(|k| k != "authorized_user") {
        anyhow::bail!(
            "gws is signed in with a {} credential; dine imports a user sign-in (authorized_user) only",
            f.kind.unwrap_or_default()
        );
    }
    match (f.client_id, f.client_secret, f.refresh_token) {
        (Some(client_id), Some(client_secret), Some(refresh_token))
            if !client_id.is_empty() && !client_secret.is_empty() && !refresh_token.is_empty() =>
        {
            Ok(AuthorizedUser {
                client_id,
                client_secret,
                refresh_token,
            })
        }
        _ => anyhow::bail!(
            "gws's credentials lack a client id, client secret or refresh token; sign gws in again"
        ),
    }
}
