use dine_proto::HostOs;

#[test]
fn ubuntu_os_release() {
    let text = r#"PRETTY_NAME="Ubuntu 24.04.1 LTS"
NAME="Ubuntu"
VERSION_ID="24.04"
VERSION="24.04.1 LTS (Noble Numbat)"
ID=ubuntu
ID_LIKE=debian
HOME_URL="https://www.ubuntu.com/"
"#;
    let os = HostOs::from_os_release(text, "x86_64");
    assert_eq!(
        os,
        HostOs {
            id: "ubuntu".into(),
            like: vec!["debian".into()],
            name: "Ubuntu 24.04.1 LTS".into(),
            version: Some("24.04".into()),
            arch: "x86_64".into(),
        }
    );
}

#[test]
fn quoting_comments_and_lists() {
    let text = "# a comment\n\nID='pop'\nID_LIKE=\"ubuntu debian\"\nPRETTY_NAME=\"Pop!_OS 22.04 \\\"LTS\\\"\"\n";
    let os = HostOs::from_os_release(text, "aarch64");
    assert_eq!(os.id, "pop");
    assert_eq!(os.like, vec!["ubuntu", "debian"]);
    assert_eq!(os.name, "Pop!_OS 22.04 \"LTS\"");
    assert_eq!(os.version, None);
}

#[test]
fn arch_has_no_version() {
    let os = HostOs::from_os_release(
        "NAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch Linux\"\nID=arch\nBUILD_ID=rolling\n",
        "x86_64",
    );
    assert_eq!(
        (os.id.as_str(), os.name.as_str(), os.version),
        ("arch", "Arch Linux", None)
    );
}

#[test]
fn blank_os_release_is_plain_linux() {
    let os = HostOs::from_os_release("", "x86_64");
    assert_eq!((os.id.as_str(), os.name.as_str()), ("linux", "Linux"));
    // NAME stands in when PRETTY_NAME is missing.
    assert_eq!(
        HostOs::from_os_release("NAME=Gentoo\nID=gentoo\n", "x86_64").name,
        "Gentoo"
    );
}

#[test]
fn macos_sw_vers() {
    let text = "ProductName:\t\tmacOS\nProductVersion:\t\t15.6\nBuildVersion:\t\t24G84\n";
    assert_eq!(
        HostOs::from_sw_vers(text, "aarch64"),
        HostOs {
            id: "macos".into(),
            like: vec![],
            name: "macOS 15.6".into(),
            version: Some("15.6".into()),
            arch: "aarch64".into(),
        }
    );
    assert_eq!(HostOs::from_sw_vers("", "aarch64").name, "macOS");
}

#[test]
fn older_machines_send_no_os() {
    let e: dine_proto::Event =
        serde_json::from_str(r#"{"event":"workspaces","workspaces":[]}"#).unwrap();
    let dine_proto::Event::Workspaces { os, .. } = e else {
        panic!()
    };
    assert_eq!(os, None);
}
