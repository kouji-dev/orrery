//! Detection fixtures: one repository shape per test, built in a temp dir.

use std::path::Path;

use orrery_runner::{EnvironmentManifest, Install, Toolchain, detect};

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, body) in files {
        let p = dir.path().join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    dir
}

fn tc(tool: &str, version: &str, dir: &str) -> Toolchain {
    Toolchain {
        tool: tool.into(),
        version: version.into(),
        dir: dir.into(),
    }
}

fn inst(dir: &str, cmd: &str) -> Install {
    Install {
        dir: dir.into(),
        cmd: cmd.into(),
    }
}

fn run(root: &Path) -> EnvironmentManifest {
    detect(root)
}

#[test]
fn detect_node_pnpm() {
    let r = repo(&[
        (
            "package.json",
            r#"{"name":"web","packageManager":"pnpm@9.12.0","scripts":{"test":"vitest run"}}"#,
        ),
        ("pnpm-lock.yaml", "lockfileVersion: '9.0'\n"),
        ("pnpm-workspace.yaml", "packages:\n  - packages/*\n"),
        (".nvmrc", "v20.11.1\n"),
        (
            "packages/ui/package.json",
            r#"{"name":"ui","scripts":{"test":"vitest"}}"#,
        ),
    ]);
    let m = run(r.path());
    assert_eq!(
        m.toolchains,
        vec![tc("node", "20.11.1", "."), tc("pnpm", "9.12.0", ".")]
    );
    assert_eq!(
        m.installs,
        vec![inst(".", "pnpm install --frozen-lockfile")],
        "one install for the workspace"
    );
    assert_eq!(m.test.as_deref(), Some("pnpm test"));
    assert_eq!(m.registries, vec!["registry.npmjs.org"]);
    assert!(m.services.is_empty());
}

#[test]
fn detect_rust_workspace() {
    let r = repo(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
        ("Cargo.lock", "version = 4\n"),
        ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.86\"\n"),
        ("crates/a/Cargo.toml", "[package]\nname = \"a\"\n"),
    ]);
    let m = run(r.path());
    assert_eq!(m.toolchains, vec![tc("rust", "1.86", ".")]);
    assert_eq!(m.installs, vec![inst(".", "cargo fetch")]);
    assert_eq!(m.test.as_deref(), Some("cargo test"));
    assert_eq!(m.registries, vec!["index.crates.io", "static.crates.io"]);
}

#[test]
fn detect_java_maven() {
    let r = repo(&[
        (
            "pom.xml",
            "<project><properties><maven.compiler.release>17</maven.compiler.release></properties><modules><module>core</module></modules></project>",
        ),
        ("mvnw", "#!/bin/sh\n"),
        (
            "core/pom.xml",
            "<project><properties><java.version>11</java.version></properties></project>",
        ),
    ]);
    let m = run(r.path());
    assert_eq!(
        m.toolchains,
        vec![tc("java", "temurin-17", ".")],
        "modules are not roots; mvnw means no maven toolchain"
    );
    assert_eq!(
        m.installs,
        vec![inst(".", "./mvnw -B -q dependency:go-offline")]
    );
    assert_eq!(m.test.as_deref(), Some("./mvnw -B test"));
    assert_eq!(m.registries, vec!["repo.maven.apache.org"]);
}

#[test]
fn detect_python_uv() {
    let r = repo(&[
        (
            "pyproject.toml",
            "[project]\nname = \"svc\"\nrequires-python = \">=3.12\"\n[dependency-groups]\ndev = [\"pytest>=8\"]\n",
        ),
        ("uv.lock", "version = 1\n"),
        ("packages/lib/pyproject.toml", "[project]\nname = \"lib\"\n"),
    ]);
    let m = run(r.path());
    assert_eq!(m.toolchains, vec![tc("python", "3.12", ".")]);
    assert_eq!(
        m.installs,
        vec![inst(".", "uv sync --frozen")],
        "a uv workspace member is not a root"
    );
    assert_eq!(m.test.as_deref(), Some("uv run pytest"));
    assert_eq!(m.registries, vec!["files.pythonhosted.org", "pypi.org"]);
}

#[test]
fn detect_monorepo_node_rust_java() {
    let r = repo(&[
        (".tool-versions", "nodejs 22.9.0\n"),
        (
            "apps/web/package.json",
            r#"{"name":"web","scripts":{"test":"vitest run"}}"#,
        ),
        ("apps/web/pnpm-lock.yaml", "lockfileVersion: '9.0'\n"),
        ("crates/engine/Cargo.toml", "[package]\nname = \"engine\"\n"),
        ("crates/engine/Cargo.lock", "version = 4\n"),
        (
            "services/api/build.gradle.kts",
            "java { toolchain { languageVersion = JavaLanguageVersion.of(21) } }\n",
        ),
        (
            "services/api/settings.gradle.kts",
            "rootProject.name = \"api\"\n",
        ),
        ("services/api/gradlew", "#!/bin/sh\n"),
        ("services/api/app/build.gradle.kts", "plugins { java }\n"),
    ]);
    let m = run(r.path());
    assert_eq!(
        m.toolchains,
        vec![
            tc("node", "22.9.0", "."),
            tc("rust", "stable", "crates/engine"),
            tc("java", "temurin-21", "services/api"),
        ],
        "node at apps/web is covered by the root pin: no second, defaulted entry"
    );
    assert_eq!(
        m.installs,
        vec![
            inst("apps/web", "pnpm install --frozen-lockfile"),
            inst("crates/engine", "cargo fetch"),
            inst("services/api", "./gradlew --no-daemon -q dependencies"),
        ],
        "one install per package root; the gradle subproject is not a root"
    );
    assert_eq!(
        m.test.as_deref(),
        Some(
            "(cd apps/web && pnpm test) && (cd crates/engine && cargo test) && (cd services/api && ./gradlew --no-daemon test)"
        )
    );
    assert!(m.registries.contains(&"registry.npmjs.org".to_owned()));
    assert!(m.registries.contains(&"index.crates.io".to_owned()));
    assert!(m.registries.contains(&"plugins.gradle.org".to_owned()));
}

#[test]
fn detect_compose_services() {
    let r = repo(&[
        ("go.mod", "module example.com/x\n\ngo 1.22\n"),
        (
            "docker-compose.yml",
            "services:\n  app:\n    build: .\n  db:\n    image: postgres:16\n    environment:\n      POSTGRES_PASSWORD: secret\n      POSTGRES_PORT: 5432\n  cache:\n    image: redis:7-alpine\n    environment:\n      - REDIS_ARGS=--save ''\n",
        ),
    ]);
    let m = run(r.path());
    let names: Vec<_> = m
        .services
        .iter()
        .map(|s| (s.name.as_str(), s.image.as_str()))
        .collect();
    assert_eq!(
        names,
        vec![("cache", "redis:7-alpine"), ("db", "postgres:16")],
        "the built app is not a sidecar"
    );
    assert_eq!(
        m.services[1]
            .env
            .get("POSTGRES_PASSWORD")
            .map(String::as_str),
        Some("secret")
    );
    assert_eq!(
        m.services[1].env.get("POSTGRES_PORT").map(String::as_str),
        Some("5432")
    );
    assert_eq!(
        m.services[0].env.get("REDIS_ARGS").map(String::as_str),
        Some("--save ''")
    );
    assert_eq!(m.toolchains, vec![tc("go", "1.22", ".")]);
    assert_eq!(m.test.as_deref(), Some("go test ./..."));
}

#[test]
fn detect_devcontainer_ruby_dotnet() {
    let r = repo(&[
        (
            ".devcontainer/devcontainer.json",
            "{\n  // features pin versions\n  \"features\": { \"ghcr.io/devcontainers/features/node:1\": { \"version\": \"20\" }, },\n  \"postCreateCommand\": \"make setup\",\n}\n",
        ),
        ("Gemfile", "source 'https://rubygems.org'\nruby \"3.3.4\"\n"),
        (
            "api/Api.csproj",
            "<Project><PropertyGroup><TargetFramework>net8.0</TargetFramework></PropertyGroup></Project>",
        ),
    ]);
    let m = run(r.path());
    assert!(m.toolchains.contains(&tc("node", "20", ".")));
    assert!(m.toolchains.contains(&tc("ruby", "3.3.4", ".")));
    assert!(m.toolchains.contains(&tc("dotnet", "8", "api")));
    assert!(
        m.installs.contains(&inst(".", "make setup")),
        "the devcontainer's command beats detection"
    );
    assert!(m.installs.contains(&inst("api", "dotnet restore")));
}

#[test]
fn detect_is_deterministic_and_skips_vendored_dirs() {
    let r = repo(&[
        ("package.json", r#"{"name":"x"}"#),
        ("package-lock.json", "{}"),
        ("node_modules/dep/package.json", r#"{"name":"dep"}"#),
        ("node_modules/dep/yarn.lock", ""),
    ]);
    let a = run(r.path());
    assert_eq!(a.installs, vec![inst(".", "npm ci")]);
    assert_eq!(a.test, None, "no test script, no test command");
    assert_eq!(a, run(r.path()));
}
