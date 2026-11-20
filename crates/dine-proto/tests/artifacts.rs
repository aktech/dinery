//! How a document names one of its own files: the same rules in the
//! sandbox (what is bundled), dined (HTML) and the app (Markdown), from one
//! list of cases.

use dine_proto::artifacts::{Ref, local_ref};

#[test]
fn a_reference_names_a_file_in_the_documents_folder_or_nothing() {
    let all: serde_json::Value =
        serde_json::from_str(include_str!("../../../web/src/artifact-ref-cases.json")).unwrap();
    for case in all["cases"].as_array().unwrap() {
        let raw = case[0].as_str().unwrap();
        let want = match &case[1] {
            serde_json::Value::Null => Ref::NotLocal,
            serde_json::Value::String(s) if s == "escapes" => Ref::Escapes,
            serde_json::Value::String(s) => Ref::File(s.clone()),
            other => panic!("{other}"),
        };
        assert_eq!(local_ref(raw), want, "{raw:?}");
    }
}
