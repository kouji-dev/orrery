//! `read`, `write`, `edit` — the three that touch a file.
//!
//! `write` and `edit` show what they did as one shape: a `diff` surface of the
//! file before and after (a new file is every line added from `-0,0`), the
//! surface every client draws as an edit card. The model still gets the one
//! line of text. Binary content, or a file the call could not read whole
//! first, shows the text alone.
//!
//! None of them opens one. Every byte moves through
//! [`BrokerFacade`](orrery_ext_api::BrokerFacade), which is what makes the
//! ceiling real and the write revertible.

use orrery_ext_api::{BrokerError, CallCtx, ReadRequest, SurfaceBuilders, WriteRequest};
use orrery_proto::Outcome;
use serde_json::Value;

use crate::path::normalise;
use crate::{bad_input, string_arg, text_outcome};

/// What one read is allowed to pull: the call's ceiling, or less if asked.
fn ceiling(ctx: &CallCtx, input: &Value) -> u64 {
    let asked = input.get("limit").and_then(Value::as_u64);
    match asked {
        Some(n) => n.min(ctx.budget.output_bytes),
        None => ctx.budget.output_bytes,
    }
}

/// Read a file, bounded while reading.
pub(crate) async fn read(input: Value, ctx: &CallCtx) -> Result<Outcome, Outcome> {
    let path = normalise(string_arg(&input, "path")?);
    let limit = ceiling(ctx, &input);
    let chunk = ctx
        .broker
        .read(ReadRequest::new(&path, limit))
        .await
        .map_err(orrery_ext_api::BrokerError::into_outcome)?;

    let text = String::from_utf8_lossy(&chunk.bytes).into_owned();
    if chunk.eof {
        return Ok(text_outcome(ctx, text));
    }
    // There was more. Say so as a value the model can act on — asking for the
    // next slice — rather than as an error somebody has to render.
    let bytes_emitted = chunk.bytes.len() as u64;
    Ok(Outcome::Truncated {
        surface: Some(ctx.ui.markdown(text, false)),
        bytes_emitted,
        limit,
    })
}

/// What a file held before a `write`: its text, `None` for no file, or
/// `Err(())` when that is unknown (unreadable, past the ceiling, binary) and
/// no diff can be shown.
async fn before_write(
    path: &std::path::Path,
    ctx: &CallCtx,
) -> Result<Result<Option<String>, ()>, Outcome> {
    match ctx
        .broker
        .read(ReadRequest::new(path, ctx.budget.output_bytes))
        .await
    {
        Ok(chunk) if chunk.eof => Ok(String::from_utf8(chunk.bytes).map(Some).map_err(|_| ())),
        Ok(_) => Ok(Err(())),
        // The read was stopped: so is the write.
        Err(e @ BrokerError::Cancelled { .. }) => Err(e.into_outcome()),
        // No such file (or one this call may not read): a new file as far as
        // the diff can tell. A denied read is not the write's denial; the
        // write asks for itself.
        Err(BrokerError::Io { .. }) => Ok(Ok(None)),
        Err(_) => Ok(Err(())),
    }
}

/// The outcome of a change to `path`: its diff as the surface when there is
/// one to show, the text for the model either way.
fn changed(
    ctx: &CallCtx,
    path: &std::path::Path,
    before: &str,
    after: &str,
    text: String,
) -> Outcome {
    let hunks = if before.contains(char::from(0)) || after.contains(char::from(0)) {
        Vec::new()
    } else {
        crate::diff::hunks(before, after)
    };
    if hunks.is_empty() {
        return text_outcome(ctx, text);
    }
    let surface = ctx.ui.diff(path.display().to_string(), hunks);
    Outcome::Ok {
        surface: Some(surface),
        value: Some(serde_json::json!({ "text": text })),
    }
}

/// Replace a file's contents, all-or-nothing.
pub(crate) async fn write(input: Value, ctx: &CallCtx) -> Result<Outcome, Outcome> {
    let path = normalise(string_arg(&input, "path")?);
    let content = string_arg(&input, "content")?;
    let bytes = content.len() as u64;
    let before = before_write(&path, ctx).await?;
    ctx.broker
        .write(WriteRequest::new(&path, content.clone().into_bytes()))
        .await
        .map_err(orrery_ext_api::BrokerError::into_outcome)?;
    let shown = path.display();
    Ok(match before {
        Ok(Some(old)) => changed(
            ctx,
            &path,
            &old,
            &content,
            format!("wrote {bytes} bytes to {shown}"),
        ),
        Ok(None) => changed(
            ctx,
            &path,
            "",
            &content,
            format!("wrote {bytes} bytes to {shown} (new file)"),
        ),
        Err(()) => text_outcome(ctx, format!("wrote {bytes} bytes to {shown}")),
    })
}

/// Replace one run of text in a file with another.
pub(crate) async fn edit(input: Value, ctx: &CallCtx) -> Result<Outcome, Outcome> {
    let path = normalise(string_arg(&input, "path")?);
    let old = string_arg(&input, "old_text")?;
    let new = string_arg(&input, "new_text")?;
    let all = input
        .get("replace_all")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let chunk = ctx
        .broker
        .read(ReadRequest::new(&path, ctx.budget.output_bytes))
        .await
        .map_err(orrery_ext_api::BrokerError::into_outcome)?;
    if !chunk.eof {
        // Rewriting a file we have only seen the first slice of would delete the
        // rest of it. Refuse, and say why in a way a person can act on.
        return Err(bad_input(format!(
            "`{path}` is longer than this call's ceiling of {limit} bytes; \
             editing it would drop the rest",
            path = path.display(),
            limit = ctx.budget.output_bytes
        )));
    }
    // Lossy decoding would write U+FFFD over every byte it could not read.
    let Ok(before) = String::from_utf8(chunk.bytes) else {
        return Err(bad_input(format!(
            "`{path}` is not UTF-8 text, so `edit` left it untouched; \
             use `bash` to change it, or `write` to replace it whole",
            path = path.display()
        )));
    };
    let hits = before.matches(&old).count();
    if hits == 0 {
        return Err(bad_input(format!(
            "`{path}` does not contain that text",
            path = path.display()
        )));
    }
    if hits > 1 && !all {
        return Err(bad_input(format!(
            "that text appears {hits} times in `{path}`; \
             pass `replace_all` or give a longer, unique `old_text`",
            path = path.display()
        )));
    }
    let after = if all {
        before.replace(&old, &new)
    } else {
        before.replacen(&old, &new, 1)
    };

    ctx.broker
        .write(WriteRequest::new(&path, after.clone().into_bytes()))
        .await
        .map_err(orrery_ext_api::BrokerError::into_outcome)?;
    let text = format!(
        "replaced {n} occurrence(s) in {path}",
        n = if all { hits } else { 1 },
        path = path.display()
    );
    Ok(changed(ctx, &path, &before, &after, text))
}
