//! Decision 0112: a key goes to an endpoint its manifest does not name only once
//! a person has said so. What the person sees, what each answer does, and what is
//! kept. One test, in a test binary of its own: it points `ORRERY_HOME` at a
//! temporary folder, which is the whole process's.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use orrery_ext_api::BrokerFacade;
use orrery_harness::{Harness, PolicyBroker, ResolvedConfig};
use orrery_policy::{Asked, ConsentMode, Prompter};
use orrery_proto::{ConsentAnswerKind, ConsentPrompt, Subject};

#[derive(Debug, Default)]
struct Script {
    answers: Mutex<Vec<Asked>>,
    seen: Mutex<Vec<ConsentPrompt>>,
}

#[async_trait]
impl Prompter for Script {
    async fn ask(&self, prompt: &ConsentPrompt, _deadline_ms: u64) -> Asked {
        self.seen.lock().unwrap().push(prompt.clone());
        self.answers.lock().unwrap().remove(0)
    }
}

fn broker(harness: &Harness, dir: &std::path::Path) -> Arc<PolicyBroker> {
    let engine = harness.engine().clone();
    PolicyBroker::new(
        engine.clone(),
        Arc::new(orrery_broker::LocalBroker::new(engine.ledger().clone())),
        dir,
        Subject::Agent,
        harness.scope().clone(),
        orrery_harness::default_tool_budget(),
    )
}

fn harness(dir: &std::path::Path, mode: ConsentMode) -> Harness {
    // No turn runs here, but the fixture provider will not build with no stream.
    let stream = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../clients/conformance/streams/text-turn.jsonl");
    let mut config = ResolvedConfig::fixture(dir, vec![stream]);
    config.consent = mode;
    Harness::build(config).expect("a harness")
}

#[test]
fn each_answer_does_what_it_says_and_only_always_is_kept() {
    let home = tempfile::tempdir().expect("a home");
    // SAFETY: this test binary has one test, and nothing else reads the variable.
    unsafe { std::env::set_var("ORRERY_HOME", home.path()) };
    let work = tempfile::tempdir().expect("a workspace");
    let stored = |origin: &str| {
        orrery_config::TrustStore::open_outside_project(home.path())
            .expect("the store")
            .endpoint(origin)
    };
    // A harness owns a runtime: it is built and dropped outside this one.
    let ask = harness(work.path(), ConsentMode::Ask);
    let again = harness(work.path(), ConsentMode::Ask);
    let always = harness(work.path(), ConsentMode::Always);
    let never = harness(work.path(), ConsentMode::Never);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");

    runtime.block_on(async {
        let script = Arc::new(Script::default());
        ask.engine().set_prompter(Some(script.clone()));
        let broker_ask = broker(&ask, work.path());
        let approve = |origin: &'static str, ask: bool| {
            let b = broker_ask.clone();
            async move { b.approve_endpoint(origin, "anthropic", ask).await }
        };

        // A request that cannot wait for an answer refuses, and asks nobody.
        let err = approve("https://list.example", false)
            .await
            .expect_err("refused")
            .to_string();
        assert!(
            err.contains("orrery trust endpoint https://list.example"),
            "{err}"
        );
        assert!(script.seen.lock().unwrap().is_empty());

        // Allow once: for this session, asked once, not kept.
        script
            .answers
            .lock()
            .unwrap()
            .push(Asked::Answered(ConsentAnswerKind::AllowOnce));
        approve("https://once.example", true)
            .await
            .expect("allowed");
        approve("https://once.example", true)
            .await
            .expect("allowed, not asked again");
        assert_eq!(script.seen.lock().unwrap().len(), 1);
        assert_eq!(stored("https://once.example"), None);

        // What the bar reads: `<title>: <line>`, naming the key and the origin.
        let reason = script.seen.lock().unwrap()[0].reason.clone();
        assert!(
            reason.starts_with("anthropic: send your key to https://once.example"),
            "{reason}"
        );

        // Allow always: kept in the trust store, so the next session is not asked.
        script
            .answers
            .lock()
            .unwrap()
            .push(Asked::Answered(ConsentAnswerKind::AllowAlways));
        approve("https://always.example", true)
            .await
            .expect("allowed");
        assert_eq!(stored("https://always.example"), Some(true));

        // Deny: refused for the session, with the way back, not kept.
        script
            .answers
            .lock()
            .unwrap()
            .push(Asked::Answered(ConsentAnswerKind::Deny));
        let err = approve("https://no.example", true)
            .await
            .expect_err("refused")
            .to_string();
        assert!(
            err.contains("orrery trust endpoint https://no.example"),
            "{err}"
        );
        assert_eq!(stored("https://no.example"), None);

        // Deny always: kept, so it refuses without asking from now on.
        script
            .answers
            .lock()
            .unwrap()
            .push(Asked::Answered(ConsentAnswerKind::DenyAlways));
        approve("https://never.example", true)
            .await
            .expect_err("refused");
        assert_eq!(stored("https://never.example"), Some(false));
        let asked = script.seen.lock().unwrap().len();

        // A new session: what was kept holds, unasked; what was not is asked again.
        let script2 = Arc::new(Script::default());
        again.engine().set_prompter(Some(script2.clone()));
        let next = broker(&again, work.path());
        next.approve_endpoint("https://always.example", "anthropic", false)
            .await
            .expect("kept");
        next.approve_endpoint("https://never.example", "anthropic", true)
            .await
            .expect_err("kept");
        assert!(script2.seen.lock().unwrap().is_empty());
        assert_eq!(script.seen.lock().unwrap().len(), asked);

        // No answer in time: refused, not allowed, and not remembered.
        script2.answers.lock().unwrap().push(Asked::TimedOut);
        next.approve_endpoint("https://slow.example", "anthropic", true)
            .await
            .expect_err("refused");
        assert_eq!(stored("https://slow.example"), None);

        // `--consent always`: the operator decided, for this run alone.
        broker(&always, work.path())
            .approve_endpoint("https://operator.example", "anthropic", true)
            .await
            .expect("allowed");
        assert_eq!(stored("https://operator.example"), None);

        // `--consent never` (a run): refused, with the command.
        let err = broker(&never, work.path())
            .approve_endpoint("https://ci.example", "anthropic", true)
            .await
            .expect_err("refused")
            .to_string();
        assert!(
            err.contains("orrery trust endpoint https://ci.example"),
            "{err}"
        );
    });
}
