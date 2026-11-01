//! What the model is shown about a tool.

use serde::{Deserialize, Serialize};

/// One tool, as it appears in a model request.
///
/// A wire type, and therefore this crate's: the registry produces it from
/// [`AgentScope`](crate::AgentScope), a provider serialises it into the prompt,
/// and the model is shown it. Both sides naming the same struct is what stops
/// the two halves drifting — there used to be a copy in `orrery-provider` and a
/// second in `orrery-tools`, with no conversion between them.
///
/// It is produced only by `Registry::visible`, so the list the model sees is a
/// real subset of what exists rather than a promise in a prompt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ToolDescriptor {
    /// The form the model should emit: the short name where it is unambiguous
    /// within this scope, the full `ext.name` where it is not.
    pub name: String,
    /// What it does, in the model's context window.
    pub description: String,
    /// JSON Schema for the input. Validated at the dispatch boundary, never by
    /// the provider.
    pub input_schema: serde_json::Value,
    /// Whether the tool's effect is all-or-nothing.
    pub atomic: bool,
}

/// A tool's command (decision 0020): what a person types to call it.
///
/// One or more lowercase words, `[a-z0-9-]`, separated by single spaces —
/// `theme`, `theme toggle`. A typed line calls the tool whose command is the
/// longest run of leading words; what follows becomes the tool's input
/// through [`command_input`].
pub mod command {
    use serde_json::{Map, Value};

    /// Whether `command` is a well-formed command name.
    ///
    /// # Errors
    ///
    /// What is wrong with it, in words a person can act on.
    pub fn check_name(command: &str) -> Result<(), String> {
        if command.is_empty() {
            return Err("a command cannot be empty".to_owned());
        }
        for word in command.split(' ') {
            if word.is_empty()
                || !word
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            {
                return Err(format!(
                    "`/{command}`: a command is lowercase words of a-z, 0-9 and `-`, one space apart"
                ));
            }
        }
        Ok(())
    }

    fn properties(schema: &Value) -> Map<String, Value> {
        schema
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    }

    fn is_string(prop: &Value) -> bool {
        prop.get("type").and_then(Value::as_str) == Some("string")
    }

    /// The field typed text goes into: `arg` when the schema has one, else
    /// its one string field. `None` when it has no string field.
    fn text_field(schema: &Value) -> Result<Option<String>, String> {
        let props = properties(schema);
        if props.contains_key("arg") {
            return Ok(Some("arg".to_owned()));
        }
        let strings: Vec<&String> = props
            .iter()
            .filter(|(_, p)| is_string(p))
            .map(|(k, _)| k)
            .collect();
        match strings.as_slice() {
            [] => Ok(None),
            [one] => Ok(Some((*one).clone())),
            many => Err(format!(
                "its input has several text fields ({}): name one `arg` so typed text has one place to go",
                many.iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    /// Whether a tool with this input schema can take a command's text.
    ///
    /// # Errors
    ///
    /// Why not: several text fields and none named `arg`, or a required field
    /// that typed text cannot fill.
    pub fn check_schema(schema: &Value) -> Result<(), String> {
        let field = text_field(schema)?;
        let required: Vec<String> = schema
            .get("required")
            .and_then(Value::as_array)
            .map(|r| {
                r.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(other) = required
            .iter()
            .find(|r| field.as_deref() != Some(r.as_str()))
        {
            return Err(format!(
                "its required field `{other}` cannot be typed after a command"
            ));
        }
        Ok(())
    }

    /// The input a typed command's text becomes: `{}` for no text, else the
    /// text in the schema's text field.
    ///
    /// # Errors
    ///
    /// When there is text and nowhere to put it.
    pub fn input(schema: &Value, text: &str) -> Result<Value, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(Value::Object(Map::new()));
        }
        match text_field(schema)? {
            Some(field) => Ok(serde_json::json!({ field: text })),
            None => Err(format!("takes nothing after its name, not `{text}`")),
        }
    }

    /// Whether typed text is a whole input given at once: a JSON object, as
    /// a script types it.
    #[must_use]
    pub fn is_object(text: &str) -> bool {
        text.trim_start().starts_with('{')
    }

    /// Whether a tool says how typed text pre-fills its form (`x-seed` on
    /// a field). Only such a tool opens its form when text follows the
    /// command; any other puts the text in its one text field.
    #[must_use]
    pub fn seeds(schema: &Value) -> bool {
        properties(schema)
            .values()
            .any(|p| p.get("x-seed").is_some())
    }

    /// Typed text as a slug: lowercase words of a-z and 0-9, joined by `-`
    /// (`Personal Trainer` → `personal-trainer`).
    #[must_use]
    pub fn slug(text: &str) -> String {
        text.split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_ascii_lowercase)
            .collect::<Vec<_>>()
            .join("-")
    }

    /// What typed text fills in a tool's form, before the person sees it.
    ///
    /// A tool with several named fields asks them in one form; text typed
    /// after its command pre-fills it, by what each field says in `x-seed`:
    ///
    /// - `"slug"`: the text's head — up to the first `,` `.` `:` `;` — as a
    ///   [`slug`];
    /// - `"rest"`: what follows the head, trimmed; empty when there is none;
    /// - `"text"`: all of it, as typed.
    ///
    /// With no `x-seed` anywhere, the first field in `x-order` takes all of
    /// it. Nothing is guessed beyond that: the person sees every value and
    /// changes what is wrong.
    #[must_use]
    pub fn seed(schema: &Value, text: &str) -> Map<String, Value> {
        let text = text.trim();
        let mut out = Map::new();
        if text.is_empty() {
            return out;
        }
        let (head, rest) = match text.find([',', '.', ':', ';']) {
            Some(at) => (&text[..at], text[at + 1..].trim()),
            None => (text, ""),
        };
        let props = properties(schema);
        let mut seeded = false;
        for (name, prop) in &props {
            let value = match prop.get("x-seed").and_then(Value::as_str) {
                Some("slug") => slug(head),
                Some("rest") => rest.to_owned(),
                Some("text") => text.to_owned(),
                _ => continue,
            };
            seeded = true;
            if !value.is_empty() {
                out.insert(name.clone(), Value::String(value));
            }
        }
        if !seeded {
            let first = schema
                .get("x-order")
                .and_then(Value::as_array)
                .and_then(|o| o.iter().filter_map(Value::as_str).find(|n| *n != "arg"))
                .map(str::to_owned)
                .or_else(|| props.keys().find(|k| *k != "arg").cloned());
            if let Some(first) = first {
                out.insert(first, Value::String(text.to_owned()));
            }
        }
        out
    }

    /// Which of `commands` a typed line calls: the longest one whose words
    /// lead it, and the text after it.
    #[must_use]
    pub fn resolve<'a>(
        commands: impl IntoIterator<Item = &'a str>,
        line: &str,
    ) -> Option<(&'a str, String)> {
        let words: Vec<&str> = line.split_whitespace().collect();
        commands
            .into_iter()
            .filter(|c| {
                let cw: Vec<&str> = c.split(' ').collect();
                cw.len() <= words.len() && cw.iter().zip(&words).all(|(a, b)| a == b)
            })
            .max_by_key(|c| c.split(' ').count())
            .map(|c| {
                let n = c.split(' ').count();
                (c, words[n..].join(" "))
            })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::json;

        #[test]
        fn names_are_lowercase_words() {
            assert!(check_name("theme").is_ok());
            assert!(check_name("theme toggle").is_ok());
            assert!(check_name("Theme").is_err());
            assert!(check_name("theme  toggle").is_err());
            assert!(check_name("").is_err());
        }

        #[test]
        fn text_goes_to_arg_or_the_one_string_field() {
            let one = json!({ "type": "object", "properties": { "task": { "type": "string" } }, "required": ["task"] });
            assert!(check_schema(&one).is_ok());
            assert_eq!(
                input(&one, " review it ").unwrap(),
                json!({ "task": "review it" })
            );
            let none = json!({ "type": "object", "properties": {} });
            assert!(check_schema(&none).is_ok());
            assert_eq!(input(&none, "").unwrap(), json!({}));
            assert!(input(&none, "x").unwrap_err().contains("takes nothing"));
            let two = json!({ "type": "object", "properties": { "a": { "type": "string" }, "b": { "type": "string" } } });
            assert!(check_schema(&two).unwrap_err().contains("arg"));
            let needs = json!({ "type": "object", "properties": { "n": { "type": "integer" } }, "required": ["n"] });
            assert!(check_schema(&needs).unwrap_err().contains("`n`"));
        }

        #[test]
        fn the_longest_command_leading_the_line_wins() {
            let cmds = ["theme", "theme toggle", "agents"];
            assert_eq!(resolve(cmds, "theme"), Some(("theme", String::new())));
            assert_eq!(
                resolve(cmds, "theme toggle"),
                Some(("theme toggle", String::new()))
            );
            assert_eq!(
                resolve(cmds, "theme pink"),
                Some(("theme", "pink".to_owned()))
            );
            assert_eq!(resolve(cmds, "nope"), None);
        }

        /// The user's three lines: typed text pre-fills a named-field form
        /// by each field's `x-seed`, never leaving the name empty.
        #[test]
        fn typed_text_seeds_a_form_by_x_seed() {
            let create = json!({
                "x-order": ["name", "description", "tools"],
                "properties": {
                    "arg": { "type": "string" },
                    "name": { "type": "string", "x-seed": "slug" },
                    "description": { "type": "string", "x-seed": "rest" },
                    "tools": { "type": "string" }
                }
            });
            assert_eq!(
                seed(&create, "personal trainer, he is a coach in sport that help me pick nutriants"),
                json!({ "name": "personal-trainer", "description": "he is a coach in sport that help me pick nutriants" })
                    .as_object()
                    .cloned()
                    .unwrap()
            );
            assert_eq!(
                seed(&create, "personal-trainer"),
                json!({ "name": "personal-trainer" })
                    .as_object()
                    .cloned()
                    .unwrap()
            );
            assert_eq!(
                seed(&create, "personaltrainer"),
                json!({ "name": "personaltrainer" })
                    .as_object()
                    .cloned()
                    .unwrap()
            );
            assert!(seed(&create, "  ").is_empty());
            let plain = json!({ "x-order": ["title", "body"], "properties": { "body": { "type": "string" }, "title": { "type": "string" } } });
            assert_eq!(
                seed(&plain, "Hello, world"),
                json!({ "title": "Hello, world" })
                    .as_object()
                    .cloned()
                    .unwrap()
            );
            assert!(is_object(" {\"a\":1}") && !is_object("a {"));
            assert!(
                seeds(&create) && !seeds(&plain),
                "only a tool that says how is seeded"
            );
            assert_eq!(slug("  Personal   Trainer! "), "personal-trainer");
        }
    }
}
