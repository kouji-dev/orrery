//! Files a person attached, put into the turn's context (decision 0050).
//!
//! A client sends AG-UI content parts ([`ContentPart`]); the model is shown
//! [`ContentBlock`]s. This is the one place the first become the second:
//!
//! - a `text` part, or a `document` whose bytes are UTF-8 text, goes inline as
//!   text headed by its file name;
//! - an `image` goes as an image block, when the provider reads images;
//! - anything else is refused by name, with what to do instead.
//!
//! Only inline data is read: a `url` or `file` source is refused, never
//! fetched, so attaching exercises no capability on a client's behalf.

use base64::Engine as _;
use orrery_proto::{ContentBlock, ContentPart, PartSource, UserInput};

/// The most one file may be, decoded.
pub const MAX_FILE_BYTES: usize = 5 * 1024 * 1024;
/// The most one message's files may be together, decoded.
pub const MAX_MESSAGE_BYTES: usize = 10 * 1024 * 1024;

/// The image types every image-reading provider takes.
const IMAGE_TYPES: &[&str] = &["image/png", "image/jpeg", "image/gif", "image/webp"];

/// Why an attachment cannot go to the model. The message names the file and
/// says what to do.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct AttachError(pub String);

impl AttachError {
    /// The stable code a refused attachment is reported under.
    pub const CODE: &'static str = "input.attachment";

    /// [`Self::CODE`].
    #[must_use]
    pub fn code(&self) -> &'static str {
        Self::CODE
    }
}

/// What the model can be shown.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    /// The provider reads images.
    pub images: bool,
}

/// `input` with its [`parts`](UserInput::parts) resolved into
/// [`attachments`](UserInput::attachments), and `parts` emptied.
///
/// # Errors
///
/// [`AttachError`] naming the first part that cannot be shown, or the limit
/// a message went over.
pub fn resolve_input(mut input: UserInput, reads: Reads) -> Result<UserInput, AttachError> {
    if input.parts.is_empty() {
        return Ok(input);
    }
    let parts = std::mem::take(&mut input.parts);
    input.attachments.extend(resolve(&parts, reads)?);
    Ok(input)
}

/// The blocks a model is shown for these parts.
///
/// # Errors
///
/// As [`resolve_input`].
pub fn resolve(parts: &[ContentPart], reads: Reads) -> Result<Vec<ContentBlock>, AttachError> {
    let mut total = 0usize;
    let mut out = Vec::with_capacity(parts.len());
    for (i, part) in parts.iter().enumerate() {
        let name = part
            .filename()
            .map_or_else(|| format!("attachment {}", i + 1), str::to_owned);
        let block = match part {
            ContentPart::Text { text, .. } => {
                total += text.len();
                check_total(total)?;
                ContentBlock::Text { text: text.clone() }
            }
            ContentPart::Image { source, .. } => {
                let (bytes, mime, raw) = inline(&name, source)?;
                total += bytes.len();
                check_total(total)?;
                if !reads.images {
                    return Err(AttachError(format!(
                        "{name} is an image, and this model does not read images: remove it, or \
                         pick a model that does with /model"
                    )));
                }
                if !IMAGE_TYPES.contains(&mime.as_str()) {
                    return Err(AttachError(format!(
                        "{name} is {mime}: attach a PNG, JPEG, GIF or WebP image instead"
                    )));
                }
                ContentBlock::Image {
                    media_type: mime,
                    data: raw.to_owned(),
                }
            }
            ContentPart::Document { source, .. } => {
                let (bytes, mime, _) = inline(&name, source)?;
                total += bytes.len();
                check_total(total)?;
                let Some(text) = as_text(&bytes) else {
                    return Err(AttachError(format!(
                        "{name} is a binary file ({mime}): only text files and images can be \
                         attached; paste the part you need as text"
                    )));
                };
                ContentBlock::Text {
                    text: format!("<file name=\"{name}\" type=\"{mime}\">\n{text}\n</file>"),
                }
            }
            ContentPart::Audio { .. } | ContentPart::Video { .. } => {
                return Err(AttachError(format!(
                    "{name} is audio or video, which cannot be attached yet: only text files and \
                     images"
                )));
            }
            other => {
                return Err(AttachError(format!(
                    "{name} is a kind of part this build does not read ({other:?})"
                )));
            }
        };
        out.push(block);
    }
    Ok(out)
}

/// The decoded bytes, the media type and the base64 as sent.
fn inline<'a>(
    name: &str,
    source: &'a PartSource,
) -> Result<(Vec<u8>, String, &'a str), AttachError> {
    match source {
        PartSource::Data { value, mime_type } => {
            // Refuse an oversized file before decoding it.
            if value.len() / 4 * 3 > MAX_FILE_BYTES + 3 {
                return Err(too_big(name, value.len() / 4 * 3));
            }
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(value.trim())
                .map_err(|e| {
                    AttachError(format!(
                        "{name} did not arrive whole (its base64 is bad: {e}); attach it again"
                    ))
                })?;
            if bytes.len() > MAX_FILE_BYTES {
                return Err(too_big(name, bytes.len()));
            }
            let mime = mime_type.trim().to_ascii_lowercase();
            Ok((bytes, mime, value.trim()))
        }
        PartSource::Url { .. } => Err(AttachError(format!(
            "{name} is a link: attach the file itself; links are never fetched"
        ))),
        PartSource::File { .. } => Err(AttachError(format!(
            "{name} is a provider file handle, which this build does not read: attach the file \
             itself"
        ))),
        _ => Err(AttachError(format!(
            "{name} has a source this build does not read: attach the file itself"
        ))),
    }
}

/// UTF-8 with no NUL: text a model can read.
fn as_text(bytes: &[u8]) -> Option<&str> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).ok()?;
    (!text.contains('\0')).then_some(text)
}

fn check_total(total: usize) -> Result<(), AttachError> {
    if total > MAX_MESSAGE_BYTES {
        return Err(AttachError(format!(
            "these files are {} together: one message takes up to {}; send them in two",
            size(total),
            size(MAX_MESSAGE_BYTES)
        )));
    }
    Ok(())
}

fn too_big(name: &str, bytes: usize) -> AttachError {
    AttachError(format!(
        "{name} is {}: files up to {} can be attached",
        size(bytes),
        size(MAX_FILE_BYTES)
    ))
}

/// `6.2 MB`, `12 KB`, `40 B`.
#[must_use]
pub fn size(bytes: usize) -> String {
    #[allow(clippy::cast_precision_loss)]
    let b = bytes as f64;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", b / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b64(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    const IMAGES: Reads = Reads { images: true };
    const TEXT_ONLY: Reads = Reads { images: false };

    #[test]
    fn a_text_file_goes_inline_under_its_name() {
        let part = ContentPart::file("notes.md", "text/markdown", b64(b"# hi\nthere"));
        let out = resolve(&[part], TEXT_ONLY).unwrap();
        assert_eq!(
            out,
            [ContentBlock::Text {
                text: "<file name=\"notes.md\" type=\"text/markdown\">\n# hi\nthere\n</file>"
                    .into()
            }]
        );
    }

    #[test]
    fn a_document_of_text_with_an_unknown_type_still_goes_inline() {
        let part = ContentPart::file("Makefile", "application/octet-stream", b64(b"all:\n\ttrue"));
        let out = resolve(&[part], TEXT_ONLY).unwrap();
        assert!(matches!(&out[0], ContentBlock::Text { text } if text.contains("\ttrue")));
    }

    #[test]
    fn a_binary_document_is_refused_by_name() {
        let part = ContentPart::file(
            "a.pdf",
            "application/pdf",
            b64(&[0x25, 0x50, 0, 0xff, 0xfe]),
        );
        let err = resolve(&[part], IMAGES).unwrap_err().to_string();
        assert!(
            err.contains("a.pdf") && err.contains("only text files and images"),
            "{err}"
        );
    }

    #[test]
    fn an_image_is_an_image_block_where_the_model_reads_images() {
        let data = b64(&[0x89, b'P', b'N', b'G']);
        let part = ContentPart::file("shot.png", "image/png", data.clone());
        assert_eq!(
            resolve(std::slice::from_ref(&part), IMAGES).unwrap(),
            [ContentBlock::Image {
                media_type: "image/png".into(),
                data
            }]
        );
        let err = resolve(&[part], TEXT_ONLY).unwrap_err().to_string();
        assert!(err.contains("shot.png") && err.contains("/model"), "{err}");
    }

    #[test]
    fn over_the_limit_says_the_size_and_the_limit() {
        let big = vec![b'a'; MAX_FILE_BYTES + 1];
        let err = resolve(
            &[ContentPart::file("big.txt", "text/plain", b64(&big))],
            IMAGES,
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("big.txt is 5.0 MB") && err.contains("up to 5.0 MB"),
            "{err}"
        );

        let half = vec![b'a'; MAX_FILE_BYTES - 10];
        let parts: Vec<_> = (0..3)
            .map(|i| ContentPart::file(&format!("{i}.txt"), "text/plain", b64(&half)))
            .collect();
        let err = resolve(&parts, IMAGES).unwrap_err().to_string();
        assert!(err.contains("one message takes up to 10.0 MB"), "{err}");
    }

    #[test]
    fn a_link_is_refused_and_never_fetched() {
        let part = ContentPart::Image {
            source: PartSource::Url {
                value: "https://example.com/x.png".into(),
                mime_type: None,
            },
            id: None,
            metadata: None,
        };
        let err = resolve(&[part], IMAGES).unwrap_err().to_string();
        assert!(err.contains("is a link"), "{err}");
    }

    #[test]
    fn resolving_moves_the_parts_into_the_attachments() {
        let mut input = UserInput::text("look");
        input.parts = vec![ContentPart::file("a.txt", "text/plain", b64(b"x"))];
        let out = resolve_input(input, IMAGES).unwrap();
        assert!(out.parts.is_empty());
        assert_eq!(out.attachments.len(), 1);
        assert_eq!(out.text, "look");
    }

    #[test]
    fn the_wire_shape_is_agui_content_parts() {
        let part = ContentPart::file("a.png", "image/png", "AAAA".into());
        assert_eq!(
            serde_json::to_value(&part).unwrap(),
            serde_json::json!({
                "type": "image",
                "source": { "type": "data", "value": "AAAA", "mimeType": "image/png" },
                "metadata": { "filename": "a.png" }
            })
        );
    }
}
