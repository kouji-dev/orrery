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

use std::ops::Range;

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

/// Said under what `read` shows of a file that is not text, and its room.
const NOT_TEXT: &str = "[not UTF-8 text, or it holds zero bytes: a \u{fffd} or a zero byte stands for what cannot be shown. Change it with `bash`]";
const NOT_TEXT_ROOM: u64 = 150;

/// Where `bytes` stop being text: a byte that is not UTF-8, or a zero byte, which UTF-16 is full
/// of. A character cut by their end is no fault when `more` of the file follows.
fn not_text(bytes: &[u8], more: bool) -> Option<usize> {
    let wrong = match std::str::from_utf8(bytes) {
        Err(e) if e.error_len().is_some() || !more => Some(e.valid_up_to()),
        _ => None,
    };
    let zero = bytes.iter().position(|b| *b == 0);
    wrong.into_iter().chain(zero).min()
}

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

    let mut lines = Lines::open(ctx, &path).await?;
    lines.skip_to(from).await?;
    let mut text = String::new();
    let mut used = 0;
    // How much of `text` leaves room for the note, and the line it ends with.
    let (mut end, mut to) = (0, from - 1);
    let mut full = false;
    // Where the first thing that is not text stands, and the room to say so.
    let mut lost = None;
    let mut spare = 0;
    while !full && lines.number < last {
        let Some(line) = lines.next().await? else {
            break;
        };
        if lost.is_none()
            && let Some(at) = not_text(&line.bytes, line.cut || lines.cut_short().is_some())
        {
            lost = Some(text.len() + at);
            spare = NOT_TEXT_ROOM;
        }
        let shown = String::from_utf8_lossy(&line.bytes);
        used += json_len(&shown);
        text.push_str(&shown);
        full = line.cut || used + spare > room;
        if !full && used + spare + NOTE <= room {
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
    // Only when what is shown reaches it.
    let mark = |text: &mut String| {
        if lost.is_some_and(|at| at < text.len()) {
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(NOT_TEXT);
        }
    };
    if !full && from == 1 && total == Some(lines.number) {
        mark(&mut text);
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
                used + spare + NOTE > room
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
    mark(&mut text);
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
/// `Err(())` when that is unknown (unreadable, past the ceiling) and no diff
/// can be shown. One that is not text is refused: `read` could not show it, so
/// what replaces it was written without knowing what is lost.
async fn before_write(
    path: &std::path::Path,
    ctx: &CallCtx,
) -> Result<Result<Option<String>, ()>, Outcome> {
    match ctx
        .broker
        .read(ReadRequest::new(path, ctx.budget.output_bytes))
        .await
    {
        Ok(chunk) if not_text(&chunk.bytes, !chunk.eof).is_some() => Err(bad_input(format!(
            "`{path}` is not UTF-8 text, or holds zero bytes, so `write` left it untouched: what it holds would be lost. \
             Change it with `bash`, in its own encoding; delete it first only if nobody needs what it holds",
            path = path.display()
        ))),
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

/// Where `old` stands in `file`, as ranges of the file's own bytes, with `\r\n` and `\n` taken for
/// the same thing. A range never splits a `\r\n`.
fn places(file: &str, old: &str) -> Vec<Range<usize>> {
    let old = old.replace("\r\n", "\n");
    // Each `\r` left out, as its place in `plain`.
    let mut out = Vec::new();
    let mut plain = String::with_capacity(file.len());
    for (n, part) in file.split("\r\n").enumerate() {
        if n > 0 {
            out.push(plain.len());
            plain.push('\n');
        }
        plain.push_str(part);
    }
    let own = |at: usize| at + out.partition_point(|r| *r < at);
    plain
        .match_indices(&old)
        .map(|(at, _)| own(at)..own(at + old.len()))
        .collect()
}

/// `file` with `new` at each of `places`, in the line endings each place has: its own, or those of
/// its line. A place that has both kinds takes `new` as it was sent, and `as_sent` makes them all.
fn replaced(file: &str, places: &[Range<usize>], new: &str, as_sent: bool) -> String {
    let kind = |at: usize| {
        if file[..at].ends_with('\r') {
            "\r\n"
        } else {
            "\n"
        }
    };
    let plain = new.replace("\r\n", "\n");
    // The line ending after the last place looked at, so that a long line is walked once.
    let mut next = (0, None);
    let mut after = String::with_capacity(file.len());
    let mut done = 0;
    for place in places {
        let old = &file[place.clone()];
        let ends = old.matches('\n').count();
        let pairs = old.matches("\r\n").count();
        if ends == 0 && next.0 < place.end {
            next = match file[place.end..].find('\n') {
                Some(n) => (place.end + n, Some(kind(place.end + n))),
                None => (usize::MAX, file[..place.start].rfind('\n').map(kind)),
            };
        }
        let ending = match (ends, pairs) {
            _ if as_sent => None,
            (0, _) => next.1,
            (_, 0) => Some("\n"),
            (ends, pairs) if ends == pairs => Some("\r\n"),
            _ => None,
        };
        after.push_str(&file[done..place.start]);
        match ending {
            Some("\n") => after.push_str(&plain),
            Some(ending) => after.push_str(&plain.replace('\n', ending)),
            None => after.push_str(new),
        }
        done = place.end;
    }
    after.push_str(&file[done..]);
    after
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
    // Lossy decoding would write U+FFFD over every byte it could not read, and text of one byte a
    // letter breaks UTF-16.
    let before = match String::from_utf8(chunk.bytes) {
        Ok(text) if not_text(text.as_bytes(), false).is_none() => text,
        _ => {
            return Err(bad_input(format!(
                "`{path}` is not UTF-8 text, or holds zero bytes, so `edit` left it untouched; \
                 use `bash` to change it, in its own encoding",
                path = path.display()
            )));
        }
    };
    if old.is_empty() && !before.is_empty() {
        return Err(bad_input(
            "`old_text` is empty: give the text to replace".to_owned(),
        ));
    }
    // An edit about line endings is done as it was sent, but never takes the `\n` of a `\r\n` alone.
    // shortcut: a place skipped for that hides one that overlaps it (`\n\n` in `\r\n\n\n`); scan by hand if it is ever met.
    let as_sent = old.ends_with('\r') || old.replace("\r\n", "\n") == new.replace("\r\n", "\n");
    let places = if as_sent {
        before
            .match_indices(&old)
            .filter(|(at, _)| !(old.starts_with('\n') && before[..*at].ends_with('\r')))
            .map(|(at, _)| at..at + old.len())
            .collect()
    } else {
        places(&before, &old)
    };
    let hits = places.len();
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
    let after = replaced(&before, &places, &new, as_sent);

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
