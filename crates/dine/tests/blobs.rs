//! The contents of the agent profile's files, kept by SHA-256 beside it.

use dine::blobs::Blobs;
use dine_proto::profile::{CHUNK, FileRef, MAX_FILE};
use std::collections::BTreeSet;
use std::time::Duration;

fn store() -> Blobs {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    Blobs::new(std::env::temp_dir().join(format!("dine-blobs-{}-{n}", std::process::id())))
}

#[test]
fn contents_come_back_by_hash_in_chunks() {
    let b = store();
    let body: Vec<u8> = (0..CHUNK + 10).map(|i| (i % 251) as u8).collect();
    let f = b.put(&body).unwrap();
    assert_eq!(f, FileRef::of(&body));
    assert!(b.has(&f.sha256));
    let (first, size) = b.chunk(&f.sha256, 0).unwrap();
    assert_eq!((first.len(), size), (CHUNK, body.len() as u64));
    let (rest, _) = b.chunk(&f.sha256, CHUNK as u64).unwrap();
    assert_eq!([first, rest].concat(), body);
    assert_eq!(b.get(&f.sha256).unwrap(), body);
}

#[test]
fn names_that_are_not_a_sha256_are_refused() {
    let b = store();
    for bad in ["../../etc/passwd", "", &"A".repeat(64)] {
        assert!(b.get(bad).is_err(), "{bad}");
        assert!(!b.has(bad));
        assert!(b.upload(bad, 1, 0, b"x").is_err(), "{bad}");
    }
}

#[test]
fn an_upload_in_pieces_is_kept_once_whole_and_checked() {
    let b = store();
    let body: Vec<u8> = (0..CHUNK * 2 + 3).map(|i| (i % 13) as u8).collect();
    let f = FileRef::of(&body);
    let size = body.len() as u64;
    assert!(!b.upload(&f.sha256, size, 0, &body[..CHUNK]).unwrap());
    // Pieces come in order: a gap is refused.
    assert!(
        b.upload(&f.sha256, size, 2 * CHUNK as u64, &body[2 * CHUNK..])
            .is_err()
    );
    assert!(!b.has(&f.sha256));
    // Starting again at 0 is allowed.
    assert!(!b.upload(&f.sha256, size, 0, &body[..CHUNK]).unwrap());
    assert!(
        !b.upload(&f.sha256, size, CHUNK as u64, &body[CHUNK..2 * CHUNK])
            .unwrap()
    );
    assert!(
        b.upload(&f.sha256, size, 2 * CHUNK as u64, &body[2 * CHUNK..])
            .unwrap()
    );
    assert_eq!(b.get(&f.sha256).unwrap(), body);

    // Contents that do not match their name are dropped.
    let other = FileRef::of(b"real");
    assert!(b.upload(&other.sha256, 6, 0, b"forged").is_err());
    assert!(!b.has(&other.sha256));
    // Too large, or a piece larger than a chunk.
    assert!(
        b.upload(&other.sha256, MAX_FILE as u64 + 1, 0, b"r")
            .is_err()
    );
    let big = vec![0u8; CHUNK + 1];
    assert!(
        b.upload(&FileRef::of(&big).sha256, big.len() as u64, 0, &big)
            .is_err()
    );
}

#[test]
fn contents_no_profile_names_are_dropped_once_old_enough() {
    let b = store();
    let keep = b.put(b"kept").unwrap();
    let gone = b.put(b"gone").unwrap();
    let keep_set = BTreeSet::from([keep.sha256.clone()]);
    // Just written: maybe for a change still on its way.
    b.prune(&keep_set, Duration::from_secs(600)).unwrap();
    assert!(b.has(&gone.sha256));
    b.prune(&keep_set, Duration::ZERO).unwrap();
    assert!(b.has(&keep.sha256));
    assert!(!b.has(&gone.sha256));
}

#[test]
fn a_store_for_dropped_files_takes_bigger_pieces_and_refuses_a_file_over_its_limit_at_once() {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("dine-files-{}-{n}", std::process::id()));
    let piece = dine_proto::files::CHUNK;
    let b = Blobs::with_limits(dir.clone(), 3 * piece as u64, piece);
    let body: Vec<u8> = (0..piece + 5).map(|i| (i % 7) as u8).collect();
    let f = FileRef::of(&body);
    let size = body.len() as u64;
    assert!(!b.upload(&f.sha256, size, 0, &body[..piece]).unwrap());
    assert!(
        b.upload(&f.sha256, size, piece as u64, &body[piece..])
            .unwrap()
    );
    assert_eq!(b.get(&f.sha256).unwrap(), body);

    // Over the limit: refused on the first piece, saying the limit, and nothing is written.
    let e = b
        .upload(&FileRef::of(b"x").sha256, 3 * piece as u64 + 1, 0, b"x")
        .unwrap_err();
    assert!(e.to_string().contains("6 MB"), "{e}");
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, [std::ffi::OsString::from(&f.sha256)]);
}
