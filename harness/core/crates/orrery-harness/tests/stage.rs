//! Plan 40 W3.3: interceptors from processes, as the kernel's remote stage
//! (decision 0081) — rules in process, rewrites chained, gates in parallel,
//! fail modes and deadlines from `[limits]`.

use std::sync::Arc;
use std::time::Duration;

use orrery_ext_api::hooks::InterceptorHandler;
use orrery_ext_api::intercept::{InterceptFilter, InterceptMode, InterceptRule};
use orrery_ext_api::offer::{ExtCtx, ExtRegistry};
use orrery_ext_api::wire::{CallAt, VerdictWire};
use orrery_harness::stage::{ExtStage, StageLimits};
use orrery_kernel::{RemoteStage, StageAt, StagePoint, ToolInput, ToolSettled};
use orrery_proto::{BranchId, CallId, Layer, Outcome, SessionId, TurnId, Verdict};
use serde_json::{Value, json};

/// Answers one fixed verdict, or never.
struct Says(Option<VerdictWire>);

#[async_trait::async_trait]
impl InterceptorHandler for Says {
    async fn run(&self, _at: &CallAt, _payload: Value) -> VerdictWire {
        match &self.0 {
            Some(v) => v.clone(),
            None => std::future::pending().await,
        }
    }
}

/// Appends its name to the `input.trail` list.
struct Appends(&'static str);

#[async_trait::async_trait]
impl InterceptorHandler for Appends {
    async fn run(&self, _at: &CallAt, mut payload: Value) -> VerdictWire {
        let trail = payload["input"]["trail"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut trail = trail;
        trail.push(json!(self.0));
        payload["input"]["trail"] = Value::Array(trail);
        VerdictWire::Rewrite { payload }
    }
}

fn stage(reg: &Arc<ExtRegistry>, layers: &'static [(&'static str, Layer)]) -> ExtStage {
    let mut limits = StageLimits::default();
    for ms in limits.interceptor_ms.values_mut() {
        *ms = 50;
    }
    ExtStage::new(
        reg.clone(),
        Arc::new(parking_lot::RwLock::new((
            SessionId::new(),
            BranchId::new(),
        ))),
        limits,
        Arc::new(move |ext: &str| layers.iter().find(|(e, _)| *e == ext).map(|(_, l)| *l)),
        orrery_audit::null(),
    )
}

fn at() -> StageAt {
    StageAt {
        session: SessionId::new(),
        turn: TurnId::new(),
        pass: 1,
        agent: "main".into(),
        tool: Some("builtin.bash".into()),
    }
}

fn input() -> ToolInput {
    ToolInput {
        call: CallId::new(),
        r#ref: "builtin.bash".parse().unwrap(),
        input: json!({ "command": "ls" }),
    }
}

fn add(
    ctx: &ExtCtx,
    name: &str,
    point: &str,
    mode: InterceptMode,
    handler: Arc<dyn InterceptorHandler>,
) {
    ctx.interceptor(name, point, mode, InterceptFilter::default(), handler)
        .unwrap()
        .keep();
}

#[tokio::test]
async fn a_point_is_covered_from_the_moment_something_registers() {
    let reg = ExtRegistry::new();
    let s = stage(&reg, &[]);
    assert!(!s.covers(StagePoint::ToolBefore));
    let ctx = ExtCtx::new(reg.clone(), "late", json!({}));
    add(
        &ctx,
        "gate",
        "tool.before",
        InterceptMode::Gate,
        Arc::new(Says(None)),
    );
    assert!(s.covers(StagePoint::ToolBefore));
    assert!(!s.covers(StagePoint::ContextBuild));
}

#[tokio::test]
async fn rewrites_chain_closest_layer_first_and_a_deny_stops_them() {
    let reg = ExtRegistry::new();
    let user = ExtCtx::new(reg.clone(), "far", json!({}));
    let project = ExtCtx::new(reg.clone(), "near", json!({}));
    // Registered furthest first: the order is the layer's, not registration's.
    add(
        &user,
        "a",
        "tool.before",
        InterceptMode::Rewrite,
        Arc::new(Appends("far")),
    );
    add(
        &project,
        "b",
        "tool.before",
        InterceptMode::Rewrite,
        Arc::new(Appends("near")),
    );
    let s = stage(&reg, &[("far", Layer::User), ("near", Layer::Project)]);
    let Verdict::Rewrite(out) = s.tool_before(&at(), input()).await else {
        panic!("a rewrite")
    };
    assert_eq!(out.input["trail"], json!(["near", "far"]));

    add(
        &project,
        "stop",
        "tool.before",
        InterceptMode::Rewrite,
        Arc::new(Says(Some(VerdictWire::Deny {
            reason: "no".into(),
        }))),
    );
    assert!(
        matches!(s.tool_before(&at(), input()).await, Verdict::Deny { reason } if reason.contains("near"))
    );
}

#[tokio::test]
async fn a_gate_that_does_not_answer_fails_closed() {
    let reg = ExtRegistry::new();
    let ctx = ExtCtx::new(reg.clone(), "guard", json!({}));
    add(
        &ctx,
        "slow",
        "tool.before",
        InterceptMode::Gate,
        Arc::new(Says(None)),
    );
    let s = stage(&reg, &[]);
    let started = std::time::Instant::now();
    assert!(
        matches!(s.tool_before(&at(), input()).await, Verdict::Deny { reason } if reason.contains("guard"))
    );
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "bounded by `limits.interceptorMs`"
    );
}

#[tokio::test]
async fn a_rewrite_only_point_fails_open() {
    let reg = ExtRegistry::new();
    let ctx = ExtCtx::new(reg.clone(), "redact", json!({}));
    add(
        &ctx,
        "slow",
        "tool.after",
        InterceptMode::Rewrite,
        Arc::new(Says(None)),
    );
    let settled = ToolSettled {
        tool: "builtin.bash".parse().unwrap(),
        input: json!({}),
        outcome: Outcome::Failed {
            code: "c".into(),
            message: "m".into(),
        },
    };
    assert!(matches!(
        stage(&reg, &[]).tool_after(&at(), settled).await,
        Verdict::Continue
    ));
}

#[tokio::test]
async fn rules_refuse_and_fill_with_no_call() {
    let reg = ExtRegistry::new();
    let ctx = ExtCtx::new(reg.clone(), "rules", json!({}));
    ctx.intercept_rule(InterceptRule::Default {
        tool: "builtin.bash".into(),
        pointer: "/timeout".into(),
        value: json!(30),
    })
    .unwrap()
    .keep();
    let s = stage(&reg, &[]);
    assert!(s.covers(StagePoint::ToolBefore));
    let Verdict::Rewrite(out) = s.tool_before(&at(), input()).await else {
        panic!("filled")
    };
    assert_eq!(out.input["timeout"], 30);

    ctx.intercept_rule(InterceptRule::Refuse {
        tools: vec!["builtin.*".into()],
        reason: "offline".into(),
    })
    .unwrap()
    .keep();
    assert!(
        matches!(s.tool_before(&at(), input()).await, Verdict::Deny { reason } if reason.contains("offline"))
    );
}
