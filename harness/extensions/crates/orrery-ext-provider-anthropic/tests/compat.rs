//! Decision 0109: `compat` says what an endpoint accepts and `options` says what
//! the person chose, both under Anthropic's own names. What reaches the body.

use std::sync::Arc;

use orrery_ext_api::def::ProviderSettings;
use orrery_ext_provider_anthropic::request::{
    FAST_MODE_BETA, INTERLEAVED_THINKING_BETA, Options, betas, build_body_with,
};
use orrery_proto::{Message, MessageRole};
use orrery_provider::{Capabilities, ModelRequest, ToolDescriptor};
use serde_json::{Value, json};

fn caps() -> Capabilities {
    Capabilities {
        tools: true,
        images: true,
        cache: true,
        max_context: 200_000,
        max_output: 64_000,
    }
}

fn settings(pairs: &[(&str, &str)]) -> ProviderSettings {
    pairs.iter().map(|(k, v)| (*k, *v)).collect()
}

fn opts(pairs: &[(&str, &str)]) -> Options {
    Options::from_settings(&settings(pairs)).expect("valid settings")
}

fn invalid(pairs: &[(&str, &str)]) -> String {
    Options::from_settings(&settings(pairs))
        .expect_err("refused")
        .to_string()
}

/// Three turns, the breakpoint on the middle one, and one tool.
fn request(breakpoint: Option<usize>) -> ModelRequest {
    let mut req = ModelRequest::new(
        "claude-sonnet-4-5",
        Arc::from([
            Message::text(MessageRole::User, "one"),
            Message::text(MessageRole::Assistant, "two"),
            Message::text(MessageRole::User, "three"),
        ]),
        4_096,
    );
    req.cache_breakpoint = breakpoint;
    req.tools = Arc::from([ToolDescriptor {
        name: "builtin.read".to_owned(),
        description: "Read a file".to_owned(),
        input_schema: json!({ "type": "object" }),
        atomic: false,
    }]);
    req
}

fn body(options: &Options, req: &ModelRequest) -> Value {
    build_body_with(req, &caps(), options, None).expect("builds")
}

fn marked(body: &Value) -> Value {
    body["messages"][1]["content"][0]["cache_control"].clone()
}

#[test]
fn compat_cache_control_false_removes_every_mark() {
    let req = request(Some(1));
    let on = body(&opts(&[]), &req);
    assert_eq!(marked(&on), json!({ "type": "ephemeral" }));

    let off = body(&opts(&[("compat.cache_control", "false")]), &req);
    assert!(!off.to_string().contains("cache_control"), "{off}");
}

#[test]
fn compat_cache_ttl_false_never_sends_a_one_hour_lifetime() {
    let req = request(Some(1));
    let hour = opts(&[("options.\"cache_control.ttl\"", "1h")]);
    assert_eq!(
        marked(&body(&hour, &req)),
        json!({ "type": "ephemeral", "ttl": "1h" })
    );

    let refused = opts(&[
        ("options.\"cache_control.ttl\"", "1h"),
        ("compat.\"cache_control.ttl\"", "false"),
    ]);
    assert_eq!(
        marked(&body(&refused, &req)),
        json!({ "type": "ephemeral" })
    );
}

#[test]
fn compat_thinking_type_adaptive_shapes_a_budget_into_effort() {
    let req = request(None);
    let o = opts(&[
        ("thinking", "high"),
        ("compat.\"thinking.type\"", "adaptive"),
    ]);
    let b = body(&o, &req);
    assert_eq!(b["thinking"], json!({ "type": "adaptive" }), "{b}");
    assert_eq!(b["output_config"], json!({ "effort": "high" }), "{b}");
}

#[test]
fn compat_thinking_type_enabled_turns_an_effort_into_a_budget() {
    let req = request(None);
    let o = opts(&[
        ("effort", "medium"),
        ("compat.\"thinking.type\"", "enabled"),
    ]);
    let b = body(&o, &req);
    assert_eq!(
        b["thinking"],
        json!({ "type": "enabled", "budget_tokens": 8_192 }),
        "{b}"
    );
    assert!(b.get("output_config").is_none(), "{b}");
}

#[test]
fn compat_thinking_type_disabled_never_sends_thinking() {
    let req = request(None);
    let o = opts(&[
        ("reasoning", "high"),
        ("compat.\"thinking.type\"", "disabled"),
    ]);
    let b = body(&o, &req);
    assert!(b.get("thinking").is_none(), "{b}");
    assert!(b.get("output_config").is_none(), "{b}");
}

#[test]
fn compat_thinking_type_never_turns_thinking_on_by_itself() {
    let req = request(None);
    let b = body(&opts(&[("compat.\"thinking.type\"", "adaptive")]), &req);
    assert!(b.get("thinking").is_none(), "{b}");
}

#[test]
fn compat_output_config_effort_false_drops_output_config_but_keeps_thinking() {
    let req = request(None);
    let o = opts(&[
        ("effort", "high"),
        ("compat.\"output_config.effort\"", "false"),
    ]);
    let b = body(&o, &req);
    assert_eq!(b["thinking"], json!({ "type": "adaptive" }), "{b}");
    assert!(b.get("output_config").is_none(), "{b}");
}

#[test]
fn options_are_sent_under_anthropic_names() {
    let req = request(None);
    let b = body(
        &opts(&[
            ("options.\"output_config.effort\"", "xhigh"),
            ("options.\"thinking.display\"", "summarized"),
            ("options.service_tier", "standard_only"),
            ("options.inference_geo", "us"),
        ]),
        &req,
    );
    assert_eq!(b["output_config"], json!({ "effort": "xhigh" }), "{b}");
    assert_eq!(
        b["thinking"],
        json!({ "type": "adaptive", "display": "summarized" }),
        "{b}"
    );
    assert_eq!(b["service_tier"], "standard_only", "{b}");
    assert_eq!(b["inference_geo"], "us", "{b}");
    assert!(b.get("speed").is_none(), "{b}");
}

#[test]
fn options_display_follows_a_budget_too() {
    let req = request(None);
    let b = body(
        &opts(&[
            ("thinking", "low"),
            ("options.\"thinking.display\"", "omitted"),
        ]),
        &req,
    );
    assert_eq!(
        b["thinking"],
        json!({ "type": "enabled", "budget_tokens": 1_024, "display": "omitted" }),
        "{b}"
    );
}

#[test]
fn options_cache_ttl_is_the_anthropic_name_and_the_older_key_still_works() {
    let req = request(Some(1));
    assert_eq!(
        marked(&body(
            &opts(&[("options.\"cache_control.ttl\"", "1h")]),
            &req
        )),
        json!({ "type": "ephemeral", "ttl": "1h" })
    );
    assert_eq!(
        marked(&body(&opts(&[("cache_ttl", "1h")]), &req)),
        json!({ "type": "ephemeral", "ttl": "1h" })
    );
}

#[test]
fn options_effort_wins_over_the_older_effort_key() {
    let o = opts(&[
        ("effort", "low"),
        ("options.\"output_config.effort\"", "max"),
    ]);
    assert_eq!(
        o.thinking,
        orrery_ext_provider_anthropic::request::Thinking::Adaptive("max")
    );
}

#[test]
fn speed_fast_adds_its_beta_and_the_body_field() {
    let req = request(None);
    let o = opts(&[("options.speed", "fast")]);
    assert_eq!(body(&o, &req)["speed"], "fast");
    assert_eq!(betas(&o, false, false), [FAST_MODE_BETA]);
    assert!(betas(&Options::default(), false, false).is_empty());
}

#[test]
fn tools_stream_eagerly_and_the_legacy_beta_is_gone() {
    let req = request(None);
    let thinking = opts(&[("thinking", "low")]);
    let b = body(&thinking, &req);
    assert_eq!(b["tools"][0]["eager_input_streaming"], true, "{b}");

    let plain = body(&Options::default(), &req);
    assert_eq!(plain["tools"][0]["eager_input_streaming"], true, "{plain}");

    let names = betas(&thinking, true, true);
    assert_eq!(names, ["oauth-2025-04-20", INTERLEAVED_THINKING_BETA]);
    assert!(
        !names
            .iter()
            .any(|n| n.contains("fine-grained-tool-streaming")),
        "{names:?}"
    );
}

#[test]
fn compat_betas_is_an_allow_list_and_empty_means_none() {
    let thinking_tools = (true, false);
    let allow = opts(&[
        ("thinking", "low"),
        ("compat.anthropic-beta", "interleaved-thinking-2025-05-14"),
    ]);
    assert_eq!(
        betas(&allow, thinking_tools.0, thinking_tools.1),
        [INTERLEAVED_THINKING_BETA]
    );

    let none = opts(&[("thinking", "low"), ("compat.anthropic-beta", "")]);
    assert!(betas(&none, true, true).is_empty());

    let other = opts(&[
        ("thinking", "low"),
        ("compat.anthropic-beta", "context-1m-2025-08-07"),
    ]);
    assert!(betas(&other, true, false).is_empty());
}

#[test]
fn an_invalid_option_names_its_key_and_what_it_takes() {
    let e = invalid(&[("options.\"output_config.effort\"", "extreme")]);
    assert!(
        e.contains("options.output_config.effort") && e.contains("xhigh"),
        "{e}"
    );
    let e = invalid(&[("options.\"thinking.display\"", "hidden")]);
    assert!(e.contains("summarized, omitted"), "{e}");
    let e = invalid(&[("options.service_tier", "priority")]);
    assert!(e.contains("auto, standard_only"), "{e}");
    let e = invalid(&[("options.speed", "slow")]);
    assert!(e.contains("\"fast\""), "{e}");
    let e = invalid(&[("compat.\"thinking.type\"", "huge")]);
    assert!(e.contains("adaptive, enabled or disabled"), "{e}");
    let e = invalid(&[("compat.cache_control", "maybe")]);
    assert!(e.contains("true or false"), "{e}");
}

#[test]
fn an_unknown_option_or_compat_key_is_refused_with_the_list() {
    let e = invalid(&[("options.temperature_boost", "1")]);
    assert!(
        e.contains("options.temperature_boost") && e.contains("output_config.effort"),
        "{e}"
    );
    let e = invalid(&[("compat.cache_controll", "false")]);
    assert!(
        e.contains("compat.cache_controll") && e.contains("anthropic-beta"),
        "{e}"
    );
}

#[test]
fn an_unset_option_leaves_the_body_as_anthropic_sends_it() {
    let req = request(Some(1));
    let b = body(&opts(&[]), &req);
    assert!(b.get("service_tier").is_none(), "{b}");
    assert!(b.get("inference_geo").is_none(), "{b}");
    assert!(b.get("speed").is_none(), "{b}");
    assert_eq!(marked(&b), json!({ "type": "ephemeral" }));
}
