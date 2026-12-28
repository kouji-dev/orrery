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

use crate::lines::Lines;
use crate::path::normalise;
use crate::{bad_input, json_len, string_arg, text_outcome, whole_arg};

/// What `{"text":""}` takes of a result.
const ENVELOPE: u64 = 11;

/// Room for the line that says which lines these are, with its longest numbers.
const NOTE: u64 = 160;

/// Read a file: whole when it fits a result, else a page of whole lines and a
/// last line naming the next call. `reserved` is what the caller adds in front.
pub(crate) async fn read(input: Value, ctx: &CallCtx, reserved: u64) -> Result<Outcome, Outcome> {
    let path = normalise(string_arg(&input, "path")?);
    let from = whole_arg(&input, "offset", 0)?.unwrap_or(1).max(1);
    let last = whole_arg(&input, "limit", 1)?.map_or(u64::MAX, |n| from.saturating_add(n - 1));
    // An older host says no size, and cuts what is too long itself.
    let room = ctx
        .budget
        .result_bytes
        .map_or(u64::MAX, |bytes| bytes.saturating_sub(ENVELOPE + reserved));
    let page = room.saturating_sub(NOTE);

    let mut lines = Lines::open(ctx, &path).await?;
    lines.skip_to(from).await?;
    let mut text = String::new();
    let mut used = 0;
    // How much of `text` leaves room for the note, and the line it ends with.
    let (mut end, mut to) = (0, from - 1);
    let mut full = false;
    while !full && lines.number < last {
        let Some(line) = lines.next().await? else {
            break;
        };
        let shown = String::from_utf8_lossy(&line.bytes);
        used += json_len(&shown);
        text.push_str(&shown);
        full = line.cut || used > room;
        if !full && used <= page {
            (end, to) = (text.len(), line.number);
        }
    }

    let total = lines.total();
    if total == Some(0) {
        return Ok(text_outcome(ctx, "[the file is empty]".to_owned()));
    }
    if lines.number < from {
        return Err(bad_input(match total {
            Some(1) => "the file has 1 line".to_owned(),
            Some(n) => format!("the file has {n} lines"),
            None => format!(
                "line {from} was not reached: {}",
                lines.cut_short().unwrap_or_default()
            ),
        }));
    }
    if !full && from == 1 && total == Some(lines.number) {
        return Ok(text_outcome(ctx, text));
    }

    let long = to < from;
    if long {
        to = from;
        let mut used = 0;
        end = text
            .char_indices()
            .find(|(_, c)| {
                used += json_len(c.encode_utf8(&mut [0; 4]));
                used > page
            })
            .map_or(text.len(), |(at, _)| at);
        if end == 0 {
            return Err(bad_input(format!(
                "a result may take {} bytes here, which leaves no room for a line: raise `tools.outputMaxTokens`",
                room + ENVELOPE + reserved
            )));
        }
    }
    text.truncate(end);
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    if !long
        && to == lines.number
        && let Some(why) = lines.cut_short()
    {
        text.push_str(&format!("[{why}]"));
        return Ok(text_outcome(ctx, text));
    }
    let more = if total.is_none_or(|n| to < n) {
        format!(". For more: offset {}", to.saturating_add(1))
    } else {
        String::new()
    };
    text.push_str(&if long {
        format!("[line {from} is too long for one result: only its start is shown{more}]")
    } else {
        let of = total.map_or_else(String::new, |n| format!(" of {n}"));
        format!("[lines {from} to {to}{of}{more}]")
    });
    Ok(text_outcome(ctx, text))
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
