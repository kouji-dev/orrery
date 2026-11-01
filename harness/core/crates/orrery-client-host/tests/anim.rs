//! The animation definition is sent once, at attach, to a client that draws
//! (decision 0043 §2): over `orrery-client/1` and over the in-process link,
//! which carries the same messages. Never to a client that was not given it.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_agui::{AguiEvent, Frame};
use orrery_client_host::wire::{self, ServeOpts};
use orrery_client_host::{Frames, NoControl, anim};
use orrery_ext_api::ClientGrant;
use orrery_ext_api::client::AttachParams;
use orrery_jsonrpc::Framing;

struct Queue(std::collections::VecDeque<Frame>);

#[async_trait]
impl Frames for Queue {
    async fn next_frame(&mut self) -> Option<Frame> {
        self.0.pop_front()
    }
    async fn next_batch(&mut self) -> Vec<Frame> {
        self.0.drain(..).collect()
    }
}

fn frames(from: u64, n: u64) -> Queue {
    Queue(
        (from..from + n)
            .map(|seq| {
                Frame::new(
                    seq,
                    AguiEvent::RunStarted {
                        thread_id: "t".into(),
                        run_id: format!("r{seq}"),
                    },
                )
            })
            .collect(),
    )
}

async fn drain(got: &mut impl Frames) -> Vec<Frame> {
    let mut all = Vec::new();
    while let Some(f) = got.next_frame().await {
        all.push(f);
    }
    all
}

fn is_anim(f: &Frame) -> bool {
    matches!(&f.event, AguiEvent::Custom { name, .. } if name == orrery_agui::ANIM)
}

#[test]
fn the_host_embeds_the_orrery_definition() {
    let defs = anim::builtin();
    assert_eq!(defs.len(), 1);
    assert_eq!(defs[0].id, "orrery");
    defs[0].validate().expect("complete");
}

#[tokio::test(flavor = "multi_thread")]
async fn over_orrery_client_1_the_definition_comes_first_then_the_frames() {
    let (a, b) = tokio::io::duplex(1 << 22);
    let ((hr, hw), (cr, cw)) = (tokio::io::split(a), tokio::io::split(b));
    let _served = wire::serve(
        hr,
        hw,
        Framing::ContentLength,
        Box::new(frames(1, 3)),
        Arc::new(NoControl),
        ServeOpts::new("acme", vec![ClientGrant::Draw]).with_anims(anim::builtin().to_vec()),
    );
    let (mut got, _c) = wire::connect(cr, cw, Framing::ContentLength, AttachParams::new())
        .await
        .expect("attach");
    let all = drain(&mut got).await;
    let seqs: Vec<u64> = all.iter().map(|f| f.seq).collect();
    assert_eq!(
        seqs,
        vec![0, 1, 2, 3],
        "the definition sits outside the order"
    );
    assert!(is_anim(&all[0]));
    assert_eq!(all.iter().filter(|f| is_anim(f)).count(), 1, "once");
    let AguiEvent::Custom { value, .. } = &all[0].event else {
        unreachable!()
    };
    let def: orrery_proto::AnimDef = serde_json::from_value(value.clone()).expect("a definition");
    assert_eq!(def.id, "orrery");
    def.validate().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_in_process_link_sends_it_too() {
    let opts = ServeOpts::linked().with_anims(anim::builtin().to_vec());
    let (mut got, _c) = wire::link_as(
        Box::new(frames(7, 2)),
        Arc::new(NoControl),
        opts,
        AttachParams::new(),
    )
    .await
    .expect("attach");
    let seqs: Vec<u64> = drain(&mut got).await.iter().map(|f| f.seq).collect();
    assert_eq!(seqs, vec![0, 7, 8]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_not_given_definitions_gets_none() {
    let (mut got, _c) = wire::link(Box::new(frames(1, 2)), Arc::new(NoControl)).await;
    let all = drain(&mut got).await;
    assert!(all.iter().all(|f| !is_anim(f)), "{all:?}");
    assert_eq!(all.len(), 2);
}

/// The design is the source: regenerate the definition from it and compare.
#[test]
fn the_checked_in_definition_matches_the_design() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let script = root.join("harness/clients/conformance/anim/generate.mjs");
    let out = match std::process::Command::new("node")
        .arg(&script)
        .arg("--check")
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            eprintln!("skipped: no node on PATH ({e})");
            return;
        }
    };
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
