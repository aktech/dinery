//! Reading a pinned OCI image: what dined trusts and what it refuses.

use dine::oci::{ImageRef, Whiteout, layer_digests, platform_manifest, verify, whiteouts};
use sha2::{Digest, Sha256};

fn digest(b: &[u8]) -> String {
    format!(
        "sha256:{}",
        data_encoding::HEXLOWER.encode(&Sha256::digest(b))
    )
}

#[test]
fn an_image_must_be_pinned_by_digest() {
    let r: ImageRef =
        "node:22-bookworm@sha256:69c6e263db01e9946c7743bbbe9f7b1ba0df384d27ec09e08e5832d6acd3daf3"
            .parse()
            .unwrap();
    assert_eq!(r.repo, "library/node");
    assert!(r.digest.starts_with("sha256:69c6"));
    assert!("node:22-bookworm".parse::<ImageRef>().is_err());
    assert!("ghcr.io/x/y@sha256:00".parse::<ImageRef>().is_err());
}

#[test]
fn bytes_that_do_not_match_their_digest_are_refused() {
    let body = br#"{"x":1}"#;
    assert!(verify(body, &digest(body)).is_ok());
    assert!(verify(b"{\"x\":2}", &digest(body)).is_err());
}

#[test]
fn the_linux_amd64_manifest_and_its_layers_are_picked() {
    let index = br#"{"manifests":[
        {"digest":"sha256:arm","platform":{"architecture":"arm64","os":"linux"}},
        {"digest":"sha256:amd","platform":{"architecture":"amd64","os":"linux"}},
        {"digest":"sha256:att","platform":{"architecture":"unknown","os":"unknown"}}]}"#;
    assert_eq!(platform_manifest(index).unwrap(), Some("sha256:amd".into()));
    let manifest = br#"{"config":{"digest":"sha256:c"},"layers":[{"digest":"sha256:l1"},{"digest":"sha256:l2"}]}"#;
    assert_eq!(platform_manifest(manifest).unwrap(), None);
    assert_eq!(
        layer_digests(manifest).unwrap(),
        vec!["sha256:l1".to_string(), "sha256:l2".to_string()]
    );
}

#[test]
fn whiteouts_hide_lower_files_and_never_leave_the_layer() {
    let names = "./usr/\n./usr/.wh.old\n./etc/.wh..wh..opq\n/opt/a/.wh.b\nplain/file\n";
    assert_eq!(
        whiteouts(names).unwrap(),
        vec![
            Whiteout::File("usr/old".into()),
            Whiteout::Opaque("etc".into()),
            Whiteout::File("opt/a/b".into()),
        ]
    );
    assert!(whiteouts("usr/../../.wh.passwd\n").is_err());
    assert!(whiteouts(".wh...\n").is_err());
}
