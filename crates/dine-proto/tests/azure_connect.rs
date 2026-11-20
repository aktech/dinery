//! What an Azure account Connect Azure made must look like.

use dine_proto::cloud::{AzureAssignment, AzureConnect, CloudSpec, azure_scope};

const SUB: &str = "00000000-0000-0000-0000-000000000003";

fn account(assignment: AzureAssignment) -> CloudSpec {
    CloudSpec::Azure {
        tenant_id: "00000000-0000-0000-0000-000000000001".into(),
        client_id: "00000000-0000-0000-0000-000000000002".into(),
        subscription_id: Some(SUB.into()),
        resources: vec![],
        connect: Some(AzureConnect {
            app: "a1".into(),
            principal_id: "00000000-0000-0000-0000-000000000004".into(),
            assignments: vec![assignment],
            expires: 0,
        }),
    }
}

#[test]
fn a_scope_is_a_subscription_or_one_of_its_resource_groups() {
    assert!(azure_scope(&format!("/subscriptions/{SUB}")));
    assert!(azure_scope(&format!(
        "/subscriptions/{SUB}/resourceGroups/rg-agents_1.(x)"
    )));
    for bad in [
        String::new(),
        "/".into(),
        "/subscriptions/not-a-guid".into(),
        format!("/subscriptions/{SUB}/"),
        format!("/subscriptions/{SUB}/resourceGroups/"),
        format!("/subscriptions/{SUB}/resourceGroups/a/b"),
        format!("/subscriptions/{SUB}/resourceGroups/ends."),
        format!("/subscriptions/{SUB}/resourceGroups/a?b"),
        format!("/subscriptions/{SUB}/resourceGroups/../x"),
        format!("/providers/Microsoft.Management/managementGroups/{SUB}"),
    ] {
        assert!(!azure_scope(&bad), "{bad}");
    }
}

#[test]
fn an_assignment_must_be_one_made_at_its_own_scope() {
    let scope = format!("/subscriptions/{SUB}/resourceGroups/agents");
    let ok = AzureAssignment {
        id: format!(
            "{scope}/providers/Microsoft.Authorization/roleAssignments/00000000-0000-0000-0000-000000000009"
        ),
        scope: scope.clone(),
        role: "Reader".into(),
    };
    assert_eq!(account(ok.clone()).problem(), None);
    let elsewhere = AzureAssignment {
        scope: format!("/subscriptions/{SUB}"),
        ..ok.clone()
    };
    assert!(account(elsewhere).problem().is_some());
    let not_one = AzureAssignment {
        id: format!("{scope}/providers/Microsoft.Authorization/roleAssignments/x"),
        ..ok
    };
    assert!(account(not_one).problem().is_some());
}
