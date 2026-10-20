//! Plan 36 task 4 (decision 0040 §3): json is the kernel's machine output.
//! It is in every build's catalog with no feature, no manifest and no install.

use orrery_client_host::{ClientCatalog, Role};

#[test]
fn json_is_registered_by_the_kernel_as_its_machine_output() {
    let mut catalog = ClientCatalog::new();
    orrery_harness::features::register_clients(&mut catalog);

    let json = catalog.get("json").expect("json is always there");
    assert_eq!(json.role, Role::Machine);
    assert!(
        json.builtin,
        "it is the kernel's own, not an installed client"
    );
    assert!(
        json.factory().is_some(),
        "linked, so nothing has to be installed"
    );
    assert_eq!(catalog.machine_output().expect("kernel output").id, "json");
    assert_eq!(
        catalog
            .resolve(None, None, false)
            .expect("a pipe resolves")
            .def
            .id,
        "json"
    );
}
