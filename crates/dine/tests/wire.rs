use dine::wire::read_frame_limited;
use dine_proto::Request;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

#[tokio::test]
async fn a_frame_over_the_limit_is_refused_before_it_is_read() {
    let (mut a, mut b) = tokio::io::duplex(64);
    a.write_all(&(1_000_000u32).to_be_bytes()).await.unwrap();
    let r = read_frame_limited::<Request>(&mut b, 4096, Duration::from_secs(1)).await;
    assert!(r.unwrap_err().to_string().contains("exceeds"));
}

#[tokio::test]
async fn a_client_that_never_finishes_its_request_times_out() {
    let (mut a, mut b) = tokio::io::duplex(64);
    a.write_all(&(10u32).to_be_bytes()).await.unwrap();
    a.write_all(b"{\"op").await.unwrap();
    let r = read_frame_limited::<Request>(&mut b, 4096, Duration::from_millis(200)).await;
    assert!(r.unwrap_err().to_string().contains("timed out"));
}
