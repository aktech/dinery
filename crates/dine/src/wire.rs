//! Async reads and writes of `dine_proto::frame` frames. Reads take exactly
//! one frame so a stream can switch to raw bytes right after it.

use dine_proto::frame::{FrameError, MAX_FRAME};
use serde::{Serialize, de::DeserializeOwned};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Reads one frame of at most `max` bytes, giving up after `timeout`. Used
/// for the first frame of every stream, before the peer has proven anything.
pub async fn read_frame_limited<T: DeserializeOwned>(
    r: &mut (impl AsyncRead + Unpin),
    max: usize,
    timeout: std::time::Duration,
) -> anyhow::Result<T> {
    let read = async {
        let mut len = [0u8; 4];
        r.read_exact(&mut len).await?;
        let len = u32::from_be_bytes(len) as usize;
        if len > max.min(MAX_FRAME) {
            return Err(FrameError::TooLarge(len).into());
        }
        let mut body = vec![0u8; len];
        r.read_exact(&mut body).await?;
        Ok(serde_json::from_slice(&body)?)
    };
    tokio::time::timeout(timeout, read)
        .await
        .map_err(|_| anyhow::anyhow!("timed out waiting for a request"))?
}

pub async fn read_frame<T: DeserializeOwned>(
    r: &mut (impl AsyncRead + Unpin),
) -> anyhow::Result<T> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len).await?;
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(FrameError::TooLarge(len).into());
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body).await?;
    Ok(serde_json::from_slice(&body)?)
}

pub async fn write_frame<T: Serialize>(
    w: &mut (impl AsyncWrite + Unpin),
    msg: &T,
) -> anyhow::Result<()> {
    w.write_all(&dine_proto::frame::encode(msg)).await?;
    w.flush().await?;
    Ok(())
}
