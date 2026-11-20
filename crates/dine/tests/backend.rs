//! Which sandbox backend dined picks on a machine.

use dine::sandbox::{Host, Kind, choose_backend};

const KVM: Host = Host::Linux { kvm: true };
const NO_KVM: Host = Host::Linux { kvm: false };

#[test]
fn kvm_means_microsandbox_and_no_kvm_means_gvisor() {
    assert_eq!(choose_backend(None, KVM), Ok(Kind::Msb));
    assert_eq!(choose_backend(None, NO_KVM), Ok(Kind::Gvisor));
}

#[test]
fn dine_backend_overrides_the_choice() {
    assert_eq!(choose_backend(Some("gvisor"), KVM), Ok(Kind::Gvisor));
    assert_eq!(choose_backend(Some("msb"), NO_KVM), Ok(Kind::Msb));
    let err = choose_backend(Some("docker"), KVM).unwrap_err();
    assert!(err.contains("msb or gvisor"), "{err}");
}

#[test]
fn a_mac_runs_microsandbox_and_refuses_gvisor() {
    assert_eq!(choose_backend(None, Host::MacOs), Ok(Kind::Msb));
    assert_eq!(choose_backend(Some("msb"), Host::MacOs), Ok(Kind::Msb));
    let err = choose_backend(Some("gvisor"), Host::MacOs).unwrap_err();
    assert!(err.contains("macOS"), "{err}");
}
