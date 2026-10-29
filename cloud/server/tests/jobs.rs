//! Labelled, leased jobs and the reconcile loop (plan 13, decision 0015 §6),
//! against the fake Hetzner through the real Hetzner client: a provision cut
//! off after the provider made the server resumes on the next run and
//! adopts it (no second server), and resources no instance owns are deleted.
//!
//! On SQLite (a file the two "processes" share); with
//! `CLOUD_TEST_DATABASE_URL=postgres://…` the same on a Postgres schema.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use orrery_cloud::fake_hetzner::{FakeConfig, FakeHetzner};
use orrery_cloud::jobs::{self, LEASE, PROVISION};
use orrery_cloud::provider::{
    CLOUD_LABEL, CloudProvider, CreateFirewall, CreateServer, Hetzner, INSTANCE_LABEL, Labelled,
    ServerInfo, ServerStatus,
};
use orrery_cloud::testing::TestApp;
use serde_json::Value;

/// The provider of a process that dies right after Hetzner made the server,
/// before the row says so.
struct DiesAfterCreate(Hetzner);

#[async_trait]
impl CloudProvider for DiesAfterCreate {
    fn name(&self) -> &'static str {
        self.0.name()
    }
    async fn create_server(&self, req: CreateServer) -> Result<ServerInfo, String> {
        let _made = self.0.create_server(req).await;
        panic!("the process died after the server was made");
    }
    async fn server_status(&self, id: &str) -> Result<ServerStatus, String> {
        self.0.server_status(id).await
    }
    async fn power_off(&self, id: &str) -> Result<(), String> {
        self.0.power_off(id).await
    }
    async fn power_on(&self, id: &str) -> Result<(), String> {
        self.0.power_on(id).await
    }
    async fn reboot(&self, id: &str) -> Result<(), String> {
        self.0.reboot(id).await
    }
    async fn destroy(&self, id: &str) -> Result<(), String> {
        self.0.destroy(id).await
    }
    async fn create_firewall(&self, req: CreateFirewall) -> Result<String, String> {
        self.0.create_firewall(req).await
    }
    async fn delete_firewall(&self, id: &str) -> Result<(), String> {
        self.0.delete_firewall(id).await
    }
    async fn set_firewall_ssh(&self, id: &str, allow_ssh: bool) -> Result<(), String> {
        self.0.set_firewall_ssh(id, allow_ssh).await
    }
    async fn list_labelled(&self, cloud: &str) -> Result<Vec<Labelled>, String> {
        self.0.list_labelled(cloud).await
    }
}

fn http() -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::new()
}

async fn world(base: &str) -> Value {
    http()
        .get(format!("{base}/_fake/servers"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

async fn posts(base: &str, path: &str) -> usize {
    let calls: Value = http()
        .get(format!("{base}/_fake/calls"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    calls["calls"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["method"] == "POST" && c["path"] == path)
        .count()
}

async fn row(app: &TestApp, id: &str) -> (String, Option<String>, Option<String>) {
    let id = id.to_string();
    app.state
        .db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT state, provider_server_id, failure FROM instances WHERE id = ?1",
                [&id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?)
        })
        .await
        .unwrap()
}

/// An account and an instance as `POST /instances` leaves them: `creating`,
/// billed, its provision job pending.
async fn ordered(app: &TestApp, id: &str, billed: bool, at: i64) {
    let (id, now) = (id.to_string(), app.state.now());
    app.state
        .db
        .call(move |c| {
            c.execute(
                "INSERT INTO accounts (id, email, created_at) VALUES ('a-1', 'a@example.com', 0) ON CONFLICT DO NOTHING",
                [],
            )?;
            c.execute(
                "INSERT INTO instances (id, account_id, name, size, region, provider, state, provider_cents, fee_cents, currency, created_at)
                 VALUES (?1, 'a-1', ?1, 'cx23', 'fsn1', 'hetzner', 'creating', 599, 400, 'EUR', ?2)",
                rusqlite::params![id, at],
            )?;
            if billed {
                c.execute(
                    "INSERT INTO billing_items (id, account_id, instance_id, description, amount_cents, currency, started_at)
                     VALUES (?1, 'a-1', ?1, 'box', 999, 'EUR', ?2)",
                    rusqlite::params![id, at],
                )?;
                jobs::enqueue(c, PROVISION, &id, now, now)?;
            }
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn a_provision_cut_off_mid_way_resumes_after_a_restart_and_only_disowned_resources_go() {
    let fake = FakeHetzner::new(FakeConfig {
        token: "htok".into(),
        detach_after: std::time::Duration::from_millis(10),
        ..FakeConfig::default()
    });
    let base = fake.serve("127.0.0.1:0").await.unwrap();
    let hetzner = || Hetzner::with_base("htok".into(), base.clone(), http());
    let dir = tempfile::tempdir().unwrap();
    let file = format!("sqlite://{}", dir.path().join("cloud.db").display());

    // Process A takes the job, makes the firewall and the server, and dies.
    let crashing = Arc::new(DiesAfterCreate(hetzner()));
    let a = TestApp::with(
        |c| {
            if !c.database_url.starts_with("postgres") {
                c.database_url = file.clone();
            }
        },
        |s| s.provider = Some(crashing),
    );
    let url = a.state.cfg.database_url.clone();
    ordered(&a, "i-1", true, a.state.now()).await;
    let job = {
        let (owner, now) = (a.state.replica.clone(), a.state.now());
        a.state
            .db
            .call(move |c| Ok(jobs::claim(c, &owner, now, Some((PROVISION, "i-1")))?))
            .await
            .unwrap()
            .expect("A claims the provision")
    };
    let died = tokio::spawn(jobs::run(a.state.clone(), job)).await;
    assert!(died.unwrap_err().is_panic(), "A died mid-way");
    assert_eq!(posts(&base, "/servers").await, 1);
    assert_eq!(
        row(&a, "i-1").await,
        ("creating".into(), None, None),
        "nothing recorded the server"
    );

    // Process B starts on the same store: nothing to claim while A's lease runs...
    let b = TestApp::with(
        |c| c.database_url = url.clone(),
        |s| s.provider = Some(Arc::new(hetzner())),
    );
    assert!(
        jobs::tick(&b.state).await.is_empty(),
        "A's lease still holds"
    );
    // ...then it resumes the provision: it adopts the server, makes none.
    b.state.clock.advance(LEASE + 1);
    let started = jobs::tick(&b.state).await;
    assert_eq!(started.len(), 1);
    for h in started {
        h.await.unwrap();
    }
    let w = world(&base).await;
    let server = w["servers"][0]["id"].as_i64().unwrap().to_string();
    assert_eq!(
        row(&b, "i-1").await,
        ("installing".into(), Some(server), None),
        "{w}"
    );
    assert_eq!(posts(&base, "/servers").await, 1, "no second server");
    assert_eq!(
        posts(&base, "/firewalls").await,
        1,
        "the firewall adopted too"
    );
    assert_eq!(
        w["servers"][0]["labels"][INSTANCE_LABEL], "i-1",
        "every resource is labelled: {w}"
    );
    assert_eq!(w["servers"][0]["labels"][CLOUD_LABEL], "cloud.test", "{w}");
    let (state, attempts): (String, i64) = b
        .state
        .db
        .call(|c| {
            Ok(c.query_row(
                "SELECT state, attempts FROM jobs WHERE kind = 'provision' AND label = 'i-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?)
        })
        .await
        .unwrap();
    assert_eq!((state.as_str(), attempts), ("done", 2));

    // A server and a firewall labelled for an instance with no row (a
    // restored database): kept; and an order stuck in `creating` that never
    // got billed.
    let h = hetzner();
    let labels = BTreeMap::from([
        (INSTANCE_LABEL.to_string(), "gone-1".to_string()),
        (CLOUD_LABEL.to_string(), "cloud.test".to_string()),
    ]);
    let fw = h
        .create_firewall(CreateFirewall {
            name: "orrery-gone".into(),
            allow_ssh: false,
            labels: labels.clone(),
        })
        .await
        .unwrap();
    let orphan = h
        .create_server(CreateServer {
            name: "orrery-gone".into(),
            server_type: "cx23".into(),
            location: "fsn1".into(),
            image: "ubuntu-24.04".into(),
            user_data: String::new(),
            labels: labels.clone(),
            firewall_ids: vec![],
        })
        .await
        .unwrap();
    // Another Cloud's server in the same project is not ours to judge.
    let mut theirs = labels.clone();
    theirs.insert(CLOUD_LABEL.into(), "staging.example".into());
    h.create_server(CreateServer {
        name: "orrery-theirs".into(),
        server_type: "cx23".into(),
        location: "fsn1".into(),
        image: "ubuntu-24.04".into(),
        user_data: String::new(),
        labels: theirs,
        firewall_ids: vec![],
    })
    .await
    .unwrap();
    ordered(&b, "i-stuck", false, 0).await;

    let done = orrery_cloud::routes::instances::reconcile(&b.state)
        .await
        .unwrap();
    assert_eq!(done.resumed, 1, "{done:?}");
    assert_eq!(
        (done.servers_deleted, done.firewalls_deleted, done.unknown),
        (0, 0, 2),
        "{done:?}"
    );
    let ids = |w: &serde_json::Value, k: &str| -> Vec<String> {
        w[k].as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_i64().unwrap().to_string())
            .collect()
    };
    let w = world(&base).await;
    assert!(ids(&w, "servers").contains(&orphan.id), "kept: {w}");
    assert!(ids(&w, "firewalls").contains(&fw), "kept: {w}");

    // Once its row says `destroyed`, the same resources are orphans: deleted.
    b.state
        .db
        .call(|c| {
            c.execute(
                "INSERT INTO instances (id, account_id, name, size, region, provider, state, provider_cents, fee_cents, currency, created_at)
                 VALUES ('gone-1', 'a-1', 'gone-1', 'cx23', 'fsn1', 'hetzner', 'destroyed', 599, 400, 'EUR', 0)",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let done = orrery_cloud::routes::instances::reconcile(&b.state)
        .await
        .unwrap();
    assert_eq!(
        (done.servers_deleted, done.firewalls_deleted, done.unknown),
        (1, 1, 0),
        "{done:?}"
    );
    let w = world(&base).await;
    assert!(!ids(&w, "servers").contains(&orphan.id), "{w}");
    assert_eq!(ids(&w, "servers").len(), 2, "ours and the other Cloud's stay: {w}");
    assert!(!ids(&w, "firewalls").contains(&fw), "{w}");
    // The stuck order's job came back; it fails, with nothing made.
    for h in jobs::tick(&b.state).await {
        h.await.unwrap();
    }
    let (state, server, failure) = row(&b, "i-stuck").await;
    assert_eq!((state.as_str(), server), ("failed", None));
    assert!(failure.unwrap().contains("billing never started"));
    assert_eq!(
        posts(&base, "/servers").await,
        3,
        "nothing made for the stuck order"
    );
}
