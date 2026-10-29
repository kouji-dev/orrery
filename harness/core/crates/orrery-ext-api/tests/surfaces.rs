//! A surface a tool emits and then returns carries the id it went out under,
//! so a client can tell the result is the surface it already drew.

use std::sync::Arc;

use orrery_ext_api::{SurfaceEmit, SurfaceSink};
use orrery_proto::{Surface, SurfaceId, SurfaceKind};

/// A sink that keys everything it takes under one id, as the kernel's differ
/// keys a call's surfaces.
struct Keyed(SurfaceId);

impl SurfaceEmit for Keyed {
    fn emit(&self, _surface: &Surface) {}

    fn emit_id(&self, _surface: &Surface) -> Option<SurfaceId> {
        Some(self.0)
    }
}

fn markdown() -> Surface {
    Surface::new(SurfaceKind::Markdown {
        value: "hi".into(),
        complete: true,
    })
}

#[test]
fn the_returned_surface_carries_the_id_it_went_out_under() {
    let id = SurfaceId::new();
    let sink = SurfaceSink::to(Arc::new(Keyed(id)));
    assert_eq!(sink.emit(markdown()).id, Some(id));
}

#[test]
fn an_id_the_extension_chose_is_kept() {
    let mine = SurfaceId::new();
    let sink = SurfaceSink::to(Arc::new(Keyed(SurfaceId::new())));
    let mut surface = markdown();
    surface.id = Some(mine);
    assert_eq!(sink.emit(surface).id, Some(mine));
}

#[test]
fn a_sink_that_keys_nothing_leaves_the_surface_as_it_was() {
    let log = orrery_ext_api::SurfaceLog::default();
    let sink = SurfaceSink::to(Arc::new(log.clone()));
    assert_eq!(sink.emit(markdown()).id, None);
    assert_eq!(log.len(), 1, "and it was still emitted");
}
