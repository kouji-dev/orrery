//! `ORRERY_RUNNER_DOCKER=1` un-ignores the Docker tests (`cfg(runner_docker)`).

fn main() {
    println!("cargo::rustc-check-cfg=cfg(runner_docker)");
    println!("cargo::rerun-if-env-changed=ORRERY_RUNNER_DOCKER");
    if std::env::var("ORRERY_RUNNER_DOCKER").as_deref() == Ok("1") {
        println!("cargo::rustc-cfg=runner_docker");
    }
}
