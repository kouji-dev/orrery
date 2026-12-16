//! The corpus recorder: runs a session of `sessions.json` in a pseudo-terminal (ConPTY on Windows) and writes
//! what the program printed to `fixtures/<name>.bin`, with `fixtures/<name>.json` beside it.
//!
//! `cargo run -p orrery-node --example corpus_record -- [name ...]` (no name: every session whose program exists).
//! Each session runs in a fresh temp folder named `demo`, with a fresh `APPDATA` and `HOME` there, so a shell's
//! history, profile and prompt are never the person's own. The user and machine names are scrubbed from the bytes
//! (same length, so every cursor move still lands) and the recording refuses to keep anything over the size cap.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, PtySize};
use serde_json::{Value, json};

/// A fixture over this is refused: the corpus lives in git.
const CAP: usize = 200 * 1024;

fn corpus_dir() -> PathBuf {
    // `ORRERY_CORPUS_DIR`: record from a copy of this file built outside the crate (while the crate does not build).
    std::env::var_os("ORRERY_CORPUS_DIR").map_or_else(
        || {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join("corpus")
        },
        PathBuf::from,
    )
}

pub fn main() {
    let only: Vec<String> = std::env::args().skip(1).collect();
    let sessions: Value = serde_json::from_str(
        &std::fs::read_to_string(corpus_dir().join("sessions.json"))
            .expect("tests/corpus/sessions.json"),
    )
    .expect("sessions.json is JSON");
    let mut failed = false;
    for s in sessions
        .as_array()
        .expect("sessions.json: an array of sessions")
    {
        let name = s["name"].as_str().expect("a session's `name`");
        if !only.is_empty() && !only.iter().any(|o| o == name) {
            continue;
        }
        match record(s) {
            Ok(n) => println!("{name}: {n} bytes"),
            Err(e) => {
                failed = true;
                eprintln!("{name}: not recorded: {e}");
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}

/// `{demo}` and `{hist}` in a session's text, as the paths of this run.
fn fill(text: &str, demo: &Path, hist: &Path) -> String {
    text.replace("{demo}", &demo.to_string_lossy())
        .replace("{hist}", &hist.to_string_lossy())
}

fn record(s: &Value) -> Result<usize, String> {
    let name = s["name"].as_str().unwrap_or_default();
    let program = s["program"].as_str().ok_or("no `program`")?;
    let (cols, rows) = (
        s["cols"].as_u64().unwrap_or(100) as u16,
        s["rows"].as_u64().unwrap_or(30) as u16,
    );

    // A neutral folder: <temp>/orrery-corpus-<name>/demo, emptied first.
    let root = std::env::temp_dir().join(format!("orrery-corpus-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    let demo = root.join("demo");
    std::fs::create_dir_all(root.join("appdata")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&demo).map_err(|e| e.to_string())?;
    let hist = root.join("history.txt");
    // The only history the shell sees: the session's own seed, never the person's.
    std::fs::write(
        &hist,
        s["history"]
            .as_str()
            .map(|h| format!("{h}\n"))
            .unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;
    if let Some(files) = s["files"].as_object() {
        for (file, body) in files {
            std::fs::write(demo.join(file), body.as_str().unwrap_or_default())
                .map_err(|e| e.to_string())?;
        }
    }

    let pair = portable_pty::native_pty_system()
        .openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("no pseudo-terminal: {e}"))?;
    let mut cmd = CommandBuilder::new(program);
    for a in s["args"].as_array().into_iter().flatten() {
        cmd.arg(fill(a.as_str().unwrap_or_default(), &demo, &hist));
    }
    cmd.cwd(&demo);
    cmd.env("TERM", "xterm-256color");
    cmd.env("APPDATA", root.join("appdata"));
    cmd.env("HOME", &demo);
    cmd.env("HISTFILE", &hist);
    cmd.env("LESSHISTFILE", "-");
    cmd.env("PROMPT", "demo$G ");
    cmd.env("PS1", "demo$ ");
    for (k, v) in s["env"].as_object().into_iter().flatten() {
        cmd.env(k, fill(v.as_str().unwrap_or_default(), &demo, &hist));
    }
    let mut child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| format!("could not start `{program}`: {e}"))?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let mut writer = pair.master.take_writer().map_err(|e| e.to_string())?;
    let out = Arc::new(Mutex::new(Vec::<u8>::new()));
    let sink = Arc::clone(&out);
    let reading = std::thread::spawn(move || {
        let mut buf = [0u8; 16 * 1024];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            sink.lock().unwrap().extend_from_slice(&buf[..n]);
        }
    });

    let mut resizes = Vec::new();
    let started = Instant::now();
    for step in s["steps"].as_array().into_iter().flatten() {
        if let Some(ms) = step["wait"].as_u64() {
            std::thread::sleep(Duration::from_millis(ms));
        }
        if let Some(text) = step["send"].as_str() {
            writer
                .write_all(text.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        if let Some(text) = step["type"].as_str() {
            // Key by key, as a person types: the shell redraws its line after each.
            for c in text.chars() {
                writer
                    .write_all(c.to_string().as_bytes())
                    .map_err(|e| e.to_string())?;
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        if let Some([c, r]) = step["resize"].as_array().map(Vec::as_slice) {
            let (c, r) = (
                c.as_u64().unwrap_or(80) as u16,
                r.as_u64().unwrap_or(24) as u16,
            );
            // The offset is what was read before the resize: where the node would apply it too.
            let at = out.lock().unwrap().len();
            pair.master
                .resize(PtySize {
                    rows: r,
                    cols: c,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(|e| e.to_string())?;
            resizes.push(json!({ "at": at, "cols": c, "rows": r }));
        }
    }
    std::thread::sleep(Duration::from_millis(s["settle"].as_u64().unwrap_or(800)));
    // Our own child only, by its handle.
    let _ = child.kill();
    let _ = child.wait();
    drop(writer);
    drop(pair.master);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !reading.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut bytes = out.lock().unwrap().clone();
    scrub(&mut bytes);
    // Resizes past the kept bytes cannot happen (the offset is a length read earlier), but stay inside it.
    if bytes.len() > CAP {
        return Err(format!(
            "{} bytes, over the {CAP}-byte cap: shorten the session",
            bytes.len()
        ));
    }
    let dir = corpus_dir().join("fixtures");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{name}.bin")), &bytes).map_err(|e| e.to_string())?;
    let sidecar = json!({
        "program": program,
        "args": s["args"],
        "cols": cols,
        "rows": rows,
        "resizes": resizes,
        "versions": versions(s),
        "recorded": date(),
        "seconds": started.elapsed().as_secs(),
        "note": s["note"],
    });
    std::fs::write(
        dir.join(format!("{name}.json")),
        serde_json::to_string_pretty(&sidecar).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&root);
    Ok(bytes.len())
}

/// The user's names (the account, the home folder's) and the machine's: what a recording must not carry.
pub fn personal_names() -> Vec<String> {
    let home = |v: &str| {
        std::env::var_os(v)
            .and_then(|p| Some(Path::new(&p).file_name()?.to_string_lossy().into_owned()))
    };
    ["USERNAME", "USER", "COMPUTERNAME", "USERDOMAIN"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .chain(home("USERPROFILE"))
        .chain(home("HOME"))
        .filter(|n| n.len() >= 3)
        .collect()
}

/// The personal names, ASCII case ignored, become `x`s of the same length.
fn scrub(bytes: &mut [u8]) {
    for name in personal_names() {
        let name = name.as_bytes();
        let mut i = 0;
        while i + name.len() <= bytes.len() {
            if bytes[i..i + name.len()].eq_ignore_ascii_case(name) {
                bytes[i..i + name.len()].fill(b'x');
                i += name.len();
            } else {
                i += 1;
            }
        }
    }
}

/// Each `version` command's first line of output, and Windows' own.
fn versions(s: &Value) -> Value {
    let mut all = serde_json::Map::new();
    let mut cmds: Vec<Vec<String>> =
        vec![vec!["cmd".into(), "/d".into(), "/c".into(), "ver".into()]];
    for v in s["versions"].as_array().into_iter().flatten() {
        cmds.push(
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a.as_str().map(str::to_owned))
                .collect(),
        );
    }
    for c in cmds {
        let Some((prog, args)) = c.split_first() else {
            continue;
        };
        let line = std::process::Command::new(prog)
            .args(args)
            .output()
            .ok()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("")
                    .to_owned()
            })
            .unwrap_or_else(|| "not found".into());
        all.insert(c.join(" "), Value::String(line));
    }
    Value::Object(all)
}

/// Today as `YYYY-MM-DD` (UTC), without a date crate.
fn date() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}
