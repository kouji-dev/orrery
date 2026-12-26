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
    assert_eq!(
        ids(&w, "servers").len(),
        2,
        "ours and the other Cloud's stay: {w}"
    );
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

// ---------------------------------------------------------------- unpaid instances

const DAY: i64 = 86400;

/// `i-on` runs and `i-off` was powered off by its owner; both billed, the
/// account past due (or paid, for a test that ends a subscription).
async fn unpaid_app(
    status: &'static str,
    cfg: impl FnOnce(&mut orrery_cloud::config::Config),
) -> TestApp {
    let app = TestApp::with(cfg, |_| {});
    {
        let mut servers = app.provider.servers.lock().unwrap();
        servers.insert("1000".into(), ServerStatus::Running);
        servers.insert("1001".into(), ServerStatus::Off);
    }
    app.state
        .db
        .call(move |c| {
            c.execute("INSERT INTO accounts (id, email, created_at) VALUES ('a-1', 'a@example.com', 0)", [])?;
            c.execute(
                "INSERT INTO billing_customers (account_id, customer_id, status) VALUES ('a-1', 'cus_1', ?1)",
                [status],
            )?;
            for (id, state, server) in [("i-on", "ready", "1000"), ("i-off", "off", "1001")] {
                c.execute(
                    "INSERT INTO instances (id, account_id, name, size, region, provider, provider_server_id, state, provider_cents, fee_cents, currency, created_at)
                     VALUES (?1, 'a-1', ?1, 'cx23', 'fsn1', 'mock', ?3, ?2, 599, 400, 'EUR', 0)",
                    [id, state, server],
                )?;
                c.execute(
                    "INSERT INTO billing_items (id, account_id, instance_id, description, amount_cents, currency, started_at)
                     VALUES (?1, 'a-1', ?1, 'box', 999, 'EUR', 0)",
                    [id],
                )?;
            }
            Ok(())
        })
        .await
        .unwrap();
    app
}

async fn sweep_after(app: &TestApp, secs: i64) {
    app.state.clock.advance(secs);
    orrery_cloud::unpaid::sweep(&app.state).await.unwrap();
}

async fn state_of(app: &TestApp, id: &str) -> String {
    row(app, id).await.0
}

fn mails(app: &TestApp) -> Vec<String> {
    app.mailer
        .sent
        .lock()
        .unwrap()
        .iter()
        .map(|(to, _, body)| format!("{to}\n{body}"))
        .collect()
}

async fn stripe_event(app: &TestApp, id: &str, kind: &str, created: i64) -> Value {
    use axum::http::Request;
    use tower::ServiceExt;
    let body = serde_json::json!({ "id": id, "type": kind, "created": created,
        "data": { "object": { "customer": "cus_1" } } })
    .to_string();
    let sig = orrery_cloud::stripe::sign("whsec_test", app.state.now(), body.as_bytes());
    let req = Request::post("/api/v1/billing/stripe/webhook")
        .header("stripe-signature", sig)
        .body(axum::body::Body::from(body))
        .unwrap();
    let r = app.router().oneshot(req).await.unwrap();
    assert_eq!(r.status(), 200);
    let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn past_due_is_mailed_then_powered_off_and_paying_powers_it_on_again() {
    let app = unpaid_app("past_due", |_| {}).await;
    sweep_after(&app, 0).await;
    sweep_after(&app, 6 * DAY).await;
    let sent = mails(&app);
    assert_eq!(sent.len(), 1, "one mail for the account: {sent:?}");
    for part in [
        "a@example.com",
        "i-on: powered off on or after",
        "i-off:",
        "Settings → Billing",
    ] {
        assert!(sent[0].contains(part), "{part}: {}", sent[0]);
    }
    assert_eq!(state_of(&app, "i-on").await, "ready", "the notice runs");

    sweep_after(&app, DAY).await;
    assert_eq!(state_of(&app, "i-on").await, "off");
    assert_eq!(
        app.provider.servers.lock().unwrap()["1000"],
        ServerStatus::Off
    );
    let click =
        orrery_cloud::routes::instances::power_on_inner(&app.state, "a-1".into(), "i-on".into())
            .await
            .unwrap_err();
    assert_eq!((click.status.as_u16(), click.code), (402, "past_due"));

    // Paid: the webhook makes the job due, and only what we powered off comes on.
    let now = app.state.now();
    app.state
        .db
        .call(move |c| Ok(jobs::enqueue(c, jobs::SWEEP_UNPAID, "", now + 600, now)?))
        .await
        .unwrap();
    assert_eq!(
        stripe_event(&app, "evt_1", "invoice.paid", now).await["handled"],
        true
    );
    for h in jobs::tick(&app.state).await {
        h.await.unwrap();
    }
    assert_eq!(state_of(&app, "i-on").await, "ready");
    assert_eq!(
        state_of(&app, "i-off").await,
        "off",
        "its owner powered it off"
    );
    // A failure from before the payment, delivered late, changes nothing.
    assert_eq!(
        stripe_event(&app, "evt_0", "invoice.payment_failed", now - 60).await["handled"],
        false
    );
    sweep_after(&app, 30 * DAY).await;
    assert_eq!(state_of(&app, "i-on").await, "ready");
    assert_eq!(mails(&app).len(), 1, "nothing left to say");
    let audited: Vec<String> =
        app.state
            .db
            .call(|c| {
                Ok(c.prepare(
                    "SELECT action FROM audit_log WHERE action LIKE 'machine.%' ORDER BY id",
                )?
                .query_map([], |r| r.get(0))?
                .collect::<Result<_, _>>()?)
            })
            .await
            .unwrap();
    assert_eq!(audited, ["machine.unpaid_off", "machine.paid_on"]);
}

#[tokio::test]
async fn past_due_destroys_only_when_turned_on_and_a_week_after_its_mail() {
    // Off, the default: a year later the disk is still there, and no mail threatens it.
    let app = unpaid_app("past_due", |_| {}).await;
    for days in [0, 8, 365] {
        sweep_after(&app, days * DAY).await;
    }
    assert_eq!(state_of(&app, "i-on").await, "off");
    assert_eq!(mails(&app).len(), 1);

    let app = unpaid_app("past_due", |c| c.past_due_destroy = true).await;
    sweep_after(&app, 0).await;
    sweep_after(&app, 8 * DAY).await;
    assert_eq!(state_of(&app, "i-on").await, "off");
    // The server was down past the whole period: the mail still comes a week first.
    sweep_after(&app, 90 * DAY).await;
    assert_eq!(mails(&app).len(), 2);
    assert!(mails(&app)[1].contains("i-on: deleted with everything on it on or after"));
    sweep_after(&app, 7 * DAY - 60).await;
    assert_eq!(state_of(&app, "i-on").await, "off", "the week is not over");
    sweep_after(&app, 120).await;
    assert_eq!(state_of(&app, "i-on").await, "destroyed");
    assert_eq!(state_of(&app, "i-off").await, "destroyed");
    let mut gone = app.provider.destroyed.lock().unwrap().clone();
    gone.sort();
    assert_eq!(gone, ["1000", "1001"]);
}

async fn write(app: &TestApp, sql: &'static str) {
    app.state
        .db
        .call(move |c| Ok(c.execute(sql, [])?))
        .await
        .unwrap();
}

#[tokio::test]
async fn past_due_paid_after_a_power_off_that_was_cut_off_still_powers_on() {
    let app = unpaid_app("past_due", |_| {}).await;
    sweep_after(&app, 0).await;
    // The server went off; the process died before it wrote the state.
    write(
        &app,
        "UPDATE instances SET unpaid_off_at = 1 WHERE id = 'i-on'",
    )
    .await;
    app.provider
        .servers
        .lock()
        .unwrap()
        .insert("1000".into(), ServerStatus::Off);
    write(&app, "UPDATE billing_customers SET status = 'ok'").await;
    sweep_after(&app, 600).await;
    assert_eq!(state_of(&app, "i-on").await, "ready");
    assert_eq!(
        app.provider.servers.lock().unwrap()["1000"],
        ServerStatus::Running
    );
    assert_eq!(state_of(&app, "i-off").await, "off");
}

/// Paid, but the provider could not power it on; then unpaid again: the old
/// deletion mail does not count.
#[tokio::test]
async fn past_due_again_gets_its_whole_notice_again() {
    let app = unpaid_app("past_due", |c| c.past_due_destroy = true).await;
    for days in [0, 8, 24] {
        sweep_after(&app, days * DAY).await;
    }
    assert_eq!(mails(&app).len(), 2, "the deletion was announced");
    app.provider.servers.lock().unwrap().remove("1000");
    write(&app, "UPDATE billing_customers SET status = 'ok'").await;
    sweep_after(&app, DAY).await;
    assert_eq!(state_of(&app, "i-on").await, "off", "the provider refused");
    write(&app, "UPDATE billing_customers SET status = 'past_due'").await;
    for _ in 0..3 {
        sweep_after(&app, 9 * DAY).await;
    }
    assert_eq!(state_of(&app, "i-on").await, "off", "not destroyed");
    assert_eq!(mails(&app).len(), 3, "a new first mail");
    // Paid at last, and the provider answers: on again.
    app.provider
        .servers
        .lock()
        .unwrap()
        .insert("1000".into(), ServerStatus::Off);
    write(&app, "UPDATE billing_customers SET status = 'ok'").await;
    sweep_after(&app, 600).await;
    assert_eq!(state_of(&app, "i-on").await, "ready");
}

#[tokio::test]
async fn past_due_from_the_same_second_does_not_undo_a_payment() {
    let app = unpaid_app("ok", |_| {}).await;
    let now = app.state.now();
    for (id, kind, handled) in [
        ("evt_1", "invoice.payment_failed", true),
        ("evt_2", "invoice.paid", true),
        ("evt_3", "invoice.payment_failed", false),
    ] {
        assert_eq!(stripe_event(&app, id, kind, now).await["handled"], handled);
    }
}

#[tokio::test]
async fn past_due_does_nothing_until_the_mail_goes() {
    let app = TestApp::with(
        |c| c.past_due_destroy = true,
        |s| s.mailer = Arc::new(orrery_cloud::mail::NoMailer),
    );
    app.provider
        .servers
        .lock()
        .unwrap()
        .insert("1000".into(), ServerStatus::Running);
    app.state
        .db
        .call(|c| {
            c.execute_batch(
                "INSERT INTO accounts (id, email, created_at) VALUES ('a-1', 'a@example.com', 0);
                 INSERT INTO billing_customers (account_id, customer_id, status) VALUES ('a-1', 'cus_1', 'past_due');
                 INSERT INTO instances (id, account_id, name, size, region, provider, provider_server_id, state, provider_cents, fee_cents, currency, created_at)
                   VALUES ('i-on', 'a-1', 'box', 'cx23', 'fsn1', 'mock', '1000', 'ready', 599, 400, 'EUR', 0);",
            )?;
            Ok(())
        })
        .await
        .unwrap();
    for _ in 0..3 {
        sweep_after(&app, 60 * DAY).await;
    }
    assert_eq!(state_of(&app, "i-on").await, "ready");
}

#[tokio::test]
async fn past_due_or_not_an_ended_subscription_powers_its_instance_off() {
    let app = unpaid_app("ok", |_| {}).await;
    app.state
        .db
        .call(|c| {
            c.execute(
                "UPDATE billing_items SET ended_at = 1 WHERE instance_id = 'i-on'",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    sweep_after(&app, 0).await;
    let sent = mails(&app);
    assert_eq!(sent.len(), 1);
    assert!(
        sent[0].contains("subscription") && !sent[0].contains("i-off"),
        "{}",
        sent[0]
    );
    sweep_after(&app, 7 * DAY).await;
    assert_eq!(state_of(&app, "i-on").await, "off");
    let click =
        orrery_cloud::routes::instances::power_on_inner(&app.state, "a-1".into(), "i-on".into())
            .await
            .unwrap_err();
    assert_eq!(
        (click.status.as_u16(), click.code),
        (402, "subscription_ended")
    );
}
