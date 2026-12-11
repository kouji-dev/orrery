//! A view's `run("fs.mkdir" | "fs.rename" | "fs.remove" | "reveal", args)`, from the shell as
//! `orrery.fs { ext, name, args }`. The first three go to the node of the machine the focused agent
//! runs on, as `view.mkdir` / `view.rename` / `view.remove`, which checks the extension's
//! `[requires] write` and keeps the paths inside the agent's folder. `reveal` opens this computer's
//! file manager at a path inside the agent's folder, and is refused for an agent on another machine; `open` is
//! the same with the app this computer gives the file's kind.
//! `orrery.files` lists a folder for the shell's Go to, on the machine the agent is on.

use std::path::Path;

use serde_json::{Value, json};

use crate::host::{Core, Reply};

/// Serves `orrery.fs`.
pub fn serve(core: &Core) {
    let c = core.clone();
    core.shell.handle("orrery.fs", move |call| {
        let d = call.data();
        let ext = d["ext"].as_str().unwrap_or_default().to_owned();
        let name = d["name"].as_str().unwrap_or_default().to_owned();
        let args: Vec<String> = d["args"]
            .as_array()
            .map(|a| a.iter().map(|v| v.as_str().unwrap_or_default().to_owned()).collect())
            .unwrap_or_default();
        let core = c.clone();
        // The extensions are read from disk: not on the UI thread.
        std::thread::spawn(move || run(&core, &ext, &name, &args, Box::new(move |r| call.reply(r))));
    });
    // New agent's branches and new worktree (`orrery.git { folder, machine, args }` -> `{ code, out, err }`): the
    // dialog is the person's own act; the commands are the `git_allowed` shapes (the rail's changed lines too).
    // This computer only.
    core.shell.handle("orrery.git", move |call| {
        let d = call.data();
        let folder = d["folder"].as_str().unwrap_or_default().to_owned();
        let machine = d["machine"].as_str().unwrap_or(crate::machines::LOCAL).to_owned();
        let args: Vec<String> = d["args"]
            .as_array()
            .map(|a| a.iter().map(|v| v.as_str().unwrap_or_default().to_owned()).collect())
            .unwrap_or_default();
        if machine != crate::machines::LOCAL {
            return call.reply(Err(refused(
                format!("branches and worktrees are read on this computer only, not on {machine}"),
                "start the agent in the folder as it is, and switch branch in its terminal",
            )));
        }
        // git may take seconds on a large repository: not on the UI thread.
        std::thread::spawn(move || call.reply(git(&folder, &args)));
    });
    // Go to's files (`orrery.files { folder, machine }` -> `{ paths, capped }`): the shell's own call, so no
    // consent, but only the workspace or an open agent's folder, listed on the machine it is on.
    let c = core.clone();
    core.shell.handle("orrery.files", move |call| {
        let d = call.data();
        let folder = d["folder"].as_str().unwrap_or_default().to_owned();
        let machine = d["machine"].as_str().unwrap_or(crate::machines::LOCAL).to_owned();
        let tabs = c.shared.lock().expect("shared").tabs.clone();
        let (core, reply): (Core, Reply) = (c.clone(), Box::new(move |r| call.reply(r)));
        if let Err(why) = files_allowed(&folder, &machine, &core.workspace, &tabs) {
            return reply(Err(why));
        }
        if machine == crate::machines::LOCAL {
            core.rt.spawn(async move {
                reply(orrery_transport::view::files(Path::new(&folder)).await.map_err(error));
            });
            return;
        }
        let Some(node) = crate::machines::node(&machine) else {
            return reply(Err(error(format!(
                "not connected to {machine}: reconnect it in Machines (ctrl+space m), then try again"
            ))));
        };
        core.rt.spawn(async move {
            let request = json!({ "t": orrery_transport::view::VIEW_FILES, "folder": folder });
            reply(node.request(request).await.map_err(|r| r.to_string()));
        });
    });
}

/// What the shell may ask git for (`orrery.git`): New agent's branches, the repository's top and branch, and a
/// new worktree; the rail's changed lines of an agent's folder (`diff --shortstat HEAD`). Anything else is
/// refused: the shell never runs a git command this list does not name.
///
/// # Errors
///
/// The arguments are not one of the five shapes, each named in the message.
pub fn git_allowed(args: &[String]) -> Result<bool, String> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let plain = |s: &str| !s.is_empty() && !s.starts_with('-');
    match a.as_slice() {
        ["branch", "--list", "--format=%(refname:short)"]
        | ["branch", "--list", "--remotes", "--format=%(refname:short)"]
        | ["rev-parse", "--show-toplevel", "--abbrev-ref", "HEAD"]
        | ["diff", "--shortstat", "HEAD"] => Ok(true),
        ["worktree", "add", dir, branch] if plain(dir) && plain(branch) => Ok(false),
        ["worktree", "add", "-b", branch, dir] if plain(dir) && plain(branch) => Ok(false),
        _ => Err(error(
            "the shell asks git only for `branch --list` (with `--remotes` or not), `rev-parse`, `diff --shortstat HEAD` and `worktree add <folder> <branch>`: anything else is run in a terminal",
        )),
    }
}

/// Runs one allowed git command in `folder` on this computer: `{ code, out, err }`, whatever git's exit code.
fn git(folder: &str, args: &[String]) -> Result<Value, String> {
    let read_only = git_allowed(args)?;
    if !Path::new(folder).is_dir() {
        return Err(refused(
            format!("`{folder}` is not a folder on this computer"),
            "type the full path of the folder the agent starts in",
        ));
    }
    let mut command = std::process::Command::new("git");
    // A read takes no lock: an agent's own git in that folder is never made to wait.
    if read_only {
        command.arg("--no-optional-locks");
    }
    command.arg("-C").arg(folder).args(args).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let out = command.output().map_err(|e| {
        refused(
            format!("git could not run ({e})"),
            "install git and put it on PATH, then open New agent again",
        )
    })?;
    Ok(json!({
        "code": out.status.code().unwrap_or(-1),
        "out": String::from_utf8_lossy(&out.stdout),
        "err": String::from_utf8_lossy(&out.stderr),
    }))
}

/// Go to lists the workspace (this computer's) or the folder of an agent open on `machine`; nothing else.
fn files_allowed(folder: &str, machine: &str, workspace: &Path, tabs: &Value) -> Result<(), String> {
    use orrery_transport::view::same_folder;
    let local = machine == crate::machines::LOCAL;
    let open = tabs.as_array().into_iter().flatten().any(|t| {
        t["kind"] != "view"
            && t["machine"].as_str().unwrap_or(crate::machines::LOCAL) == machine
            && t["cwd"].as_str().is_some_and(|c| same_folder(Path::new(c), Path::new(folder)))
    });
    if open || (local && same_folder(workspace, Path::new(folder))) {
        return Ok(());
    }
    Err(refused(
        format!("`{folder}` is neither the workspace nor an open agent's folder"),
        "focus an agent's tab, then open Go to again",
    ))
}

fn error(why: impl Into<String>) -> String {
    json!({ "error": why.into() }).to_string()
}

fn refused(why: impl Into<String>, fix: impl Into<String>) -> String {
    json!({ "refused": { "why": why.into(), "fix": fix.into() } }).to_string()
}

fn run(core: &Core, ext: &str, name: &str, args: &[String], reply: Reply) {
    let focus = core.shared.lock().expect("shared").focus.clone();
    let cwd = focus["cwd"].as_str().filter(|c| !c.is_empty()).map(str::to_owned);
    let machine = focus["machine"].as_str().unwrap_or(crate::machines::LOCAL).to_owned();
    let Some(cwd) = cwd else {
        return reply(Err(refused(
            "no agent is focused, so there is no folder to change",
            "open an agent's tab, then try again",
        )));
    };
    if name == "reveal" || name == "open" {
        return reply(reveal(args, &cwd, &machine, name == "reveal").map(|()| Value::Null));
    }
    let mut request = match request(name, args, &cwd) {
        Ok(r) => r,
        Err(why) => return reply(Err(error(why))),
    };
    // The node checks the call against one of the extension's views: any of them, the grant is the extension's.
    let Some(surface) = crate::extensions::with_views(&core.workspace)
        .into_iter()
        .find(|i| i.id == ext)
        .and_then(|i| i.manifest.views.keys().next().cloned())
    else {
        return reply(Err(error(format!("no extension `{ext}` with a view is installed: install it, then try again"))));
    };
    request["ext"] = json!(ext);
    request["surface"] = json!(surface);
    let node = if machine == crate::machines::LOCAL {
        core.node.lock().expect("node").clone()
    } else {
        crate::machines::node(&machine)
    };
    let Some(node) = node else {
        return reply(Err(error(format!(
            "not connected to the node of {machine}: reconnect it in Machines (ctrl+space m), then try again"
        ))));
    };
    core.rt.spawn(async move {
        reply(node.request(request).await.map_err(|r| r.to_string()));
    });
}

/// The node's request for `fs.<op>` with `args`, the agent's folder `cwd` its `cwd`; or what is wrong with the args.
fn request(name: &str, args: &[String], cwd: &str) -> Result<Value, String> {
    let given = |n: usize| args.len() == n && args.iter().all(|a| !a.trim().is_empty());
    match name {
        "fs.mkdir" if given(1) => Ok(json!({ "t": "view.mkdir", "path": args[0], "cwd": cwd })),
        "fs.remove" if given(1) => Ok(json!({ "t": "view.remove", "path": args[0], "cwd": cwd })),
        "fs.rename" if given(2) => Ok(json!({ "t": "view.rename", "from": args[0], "to": args[1], "cwd": cwd })),
        "fs.mkdir" | "fs.remove" => Err(format!("{name} takes one path: run(\"{name}\", [path])")),
        "fs.rename" => Err("fs.rename takes the path and its new path: run(\"fs.rename\", [from, to])".to_owned()),
        other => Err(format!("`{other}` is not an fs command: fs.mkdir, fs.rename, fs.remove or reveal")),
    }
}

/// `reveal <path>`: this computer's file manager, at `path`, inside the agent's folder `cwd`.
fn reveal(args: &[String], cwd: &str, machine: &str, select: bool) -> Result<(), String> {
    let [path] = args else {
        return Err(error("reveal or open takes one path: run(\"reveal\", [path])"));
    };
    if machine != crate::machines::LOCAL {
        return Err(refused(
            format!("the agent runs on {machine}, and its files are there, not on this computer"),
            "open the folder on that machine, or use the agent's terminal",
        ));
    }
    let path = reveal_target(Path::new(cwd), Path::new(path))?;
    open_with_os(&path, select)
        .map_err(|e| error(format!("could not open it: {e}; open {} by hand", path.display())))
}

/// `path` resolved on disk, when it is the agent's folder or inside it.
fn reveal_target(cwd: &Path, path: &Path) -> Result<std::path::PathBuf, String> {
    let fix = format!("show only what is inside {}", cwd.display());
    let root = std::fs::canonicalize(cwd)
        .map_err(|e| refused(format!("the agent's folder cannot be read: {e}"), "check it still exists"))?;
    let full = std::fs::canonicalize(cwd.join(path))
        .map_err(|e| refused(format!("`{}` cannot be reached: {e}", path.display()), "check it still exists, then refresh"))?;
    if !full.starts_with(&root) {
        return Err(refused(format!("`{}` is outside the agent's folder", path.display()), fix));
    }
    Ok(full)
}

/// `path` shown in the file manager (`select`), or opened with the app the system gives its kind (the log file).
pub(crate) fn open_with_os(path: &Path, select: bool) -> std::io::Result<()> {
    let mut command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // `canonicalize` gives `\\?\C:\…`, which Explorer does not take.
        let shown = path.to_string_lossy();
        let shown = shown.strip_prefix(r"\\?\").unwrap_or(&shown);
        command = std::process::Command::new("explorer");
        command.raw_arg(if select { format!("/select,\"{shown}\"") } else { format!("\"{shown}\"") });
    }
    #[cfg(target_os = "macos")]
    {
        command = std::process::Command::new("open");
        if select {
            command.arg("-R");
        }
        command.arg(path);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        command = std::process::Command::new("xdg-open");
        command.arg(if !select || path.is_dir() { path } else { path.parent().unwrap_or(path) });
    }
    // Explorer answers 1 when it opened: what counts is that it started.
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn the_shell_asks_git_for_five_things_and_no_other() {
        assert_eq!(git_allowed(&s(&["branch", "--list", "--format=%(refname:short)"])), Ok(true));
        assert_eq!(git_allowed(&s(&["branch", "--list", "--remotes", "--format=%(refname:short)"])), Ok(true));
        assert_eq!(git_allowed(&s(&["diff", "--shortstat", "HEAD"])), Ok(true));
        assert_eq!(git_allowed(&s(&["rev-parse", "--show-toplevel", "--abbrev-ref", "HEAD"])), Ok(true));
        assert_eq!(git_allowed(&s(&["worktree", "add", "C:/w/fix", "fix"])), Ok(false));
        assert_eq!(git_allowed(&s(&["worktree", "add", "-b", "fix", "C:/w/fix"])), Ok(false));
        // Nothing that deletes, rewrites or reaches out; no option smuggled in as a folder or a branch.
        for bad in [
            &["push"][..],
            &["worktree", "remove", "x"],
            &["worktree", "add", "--force", "x"],
            &["worktree", "add", "-b", "-f", "x"],
            &["branch", "-D", "main"],
            &["branch", "--list"],
            &["diff", "--shortstat"],
            &["diff", "--shortstat", "HEAD", "--output=x"],
            &["diff", "--shortstat", "main"],
            &["diff", "HEAD"],
            &[],
        ] {
            assert!(git_allowed(&s(bad)).unwrap_err().contains("worktree add"), "{bad:?}");
        }
        assert!(git("Z:/no/such/folder", &s(&["branch", "--list", "--format=%(refname:short)"])).unwrap_err().contains("not a folder"));
    }

    #[test]
    fn each_command_says_what_it_takes() {
        assert_eq!(request("fs.mkdir", &s(&["C:/w/a"]), "C:/w").unwrap()["t"], "view.mkdir");
        assert_eq!(request("fs.remove", &s(&["C:/w/a"]), "C:/w").unwrap()["cwd"], "C:/w");
        let r = request("fs.rename", &s(&["C:/w/a", "C:/w/b"]), "C:/w").unwrap();
        assert_eq!((r["from"].as_str(), r["to"].as_str()), (Some("C:/w/a"), Some("C:/w/b")));
        assert!(request("fs.mkdir", &[], "C:/w").unwrap_err().contains("takes one path"));
        assert!(request("fs.remove", &s(&["a", "b"]), "C:/w").unwrap_err().contains("takes one path"));
        assert!(request("fs.remove", &s(&[" "]), "C:/w").unwrap_err().contains("takes one path"));
        assert!(request("fs.rename", &s(&["a"]), "C:/w").unwrap_err().contains("new path"));
        assert!(request("fs.copy", &s(&["a"]), "C:/w").unwrap_err().contains("not an fs command"));
        assert!(reveal(&[], "C:/w", crate::machines::LOCAL, true).unwrap_err().contains("takes one path"));
    }

    #[test]
    fn go_to_lists_only_the_workspace_or_an_open_agents_folder() {
        let local = crate::machines::LOCAL;
        let tabs = json!([
            { "kind": "agent", "cwd": "/w/shop", "machine": local },
            { "kind": "agent", "cwd": "/srv/api", "machine": "box" },
            { "kind": "view", "cwd": "/w/views", "machine": local },
        ]);
        let ws = Path::new("/w/home");
        assert!(files_allowed("/w/shop", local, ws, &tabs).is_ok());
        assert!(files_allowed("/w/shop/", local, ws, &tabs).is_ok());
        assert!(files_allowed("/w/home", local, ws, &tabs).is_ok());
        assert!(files_allowed("/srv/api", "box", ws, &tabs).is_ok());
        // The workspace is this computer's; a folder is the machine's it is open on.
        assert!(files_allowed("/w/home", "box", ws, &tabs).unwrap_err().contains("refused"));
        assert!(files_allowed("/srv/api", local, ws, &tabs).is_err());
        assert!(files_allowed("/w/views", local, ws, &tabs).is_err());
        assert!(files_allowed("/", local, ws, &tabs).is_err());
        assert!(files_allowed("", local, ws, &tabs).is_err());
    }

    /// Files' `view.list` / `view.read` as the node answers them (its own `Views`, policy and all), for an extension
    /// with `[requires] read` and `write = ["workspace"]`; `ws` are the node's workspaces (its terminals' folders).
    fn node_answer(request: Value, ws: &[std::path::PathBuf]) -> Result<Value, String> {
        use orrery_transport::view::{ViewFailure, Views};
        let manifest = orrery_ext_api::ExtensionManifest::from_toml_str(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"files\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[requires]\nread = [\"workspace\"]\nwrite = [\"workspace\"]\n\n[surface.tree]\nentry = \"views/tree.tsx\"\n",
            "orrery.toml",
        )
        .unwrap();
        let views = std::sync::Arc::new(Views::new(std::sync::Arc::new(move |_: &str| Ok(manifest.clone()))));
        let mut request = request;
        request["ext"] = json!("files");
        request["surface"] = json!("tree");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(views.answer(&request, ws, None)).map_err(|e| match e {
            ViewFailure::Refused(r) => format!("refused: {r}"),
            ViewFailure::Error(e) => e,
        })
    }

    /// A session in a folder far from the workspace: its terminal's folder is one of the node's workspaces, so Files
    /// lists and reads there (with backslashes, spaces and accents); a folder no terminal runs in is refused.
    #[test]
    fn a_sessions_folder_outside_the_workspace_is_listed_while_its_terminal_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let session = tmp.path().join("other place").join("é dir");
        std::fs::create_dir_all(session.join("src")).unwrap();
        std::fs::write(session.join("src").join("a b.md"), "# hé\n").unwrap();
        let shown = session.to_string_lossy().into_owned();
        let ws = [session.clone()];
        let list = node_answer(json!({ "t": "view.list", "path": format!("{shown}{}src", std::path::MAIN_SEPARATOR) }), &ws).unwrap();
        assert_eq!(list["entries"][0]["name"], "a b.md");
        let read = node_answer(json!({ "t": "view.read", "path": session.join("src").join("a b.md").to_string_lossy() }), &ws).unwrap();
        assert_eq!(read["text"], "# hé\n");
        // Its terminal gone (a stopped session): the node no longer counts the folder.
        let refused = node_answer(json!({ "t": "view.list", "path": shown }), &[tmp.path().join("elsewhere")]).unwrap_err();
        assert!(refused.starts_with("refused:"), "{refused}");
    }

    /// A folder that is a link (a junction on Windows, `mklink /J`; a symlink elsewhere) is listed as a folder: the
    /// tree opens it. Listed as a file, a double press reads it as text and fails.
    #[test]
    fn a_linked_folder_is_listed_as_a_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("work");
        let target = root.join("real");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("x.ts"), "x").unwrap();
        let link = root.join("linked");
        #[cfg(windows)]
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .output()
            .is_ok_and(|o| o.status.success());
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&target, &link).is_ok();
        if !made {
            eprintln!("SKIPPED: no link could be made here");
            return;
        }
        let list = node_answer(json!({ "t": "view.list", "path": root.to_string_lossy() }), &[root.clone()]).unwrap();
        let linked = list["entries"].as_array().unwrap().iter().find(|e| e["name"] == "linked").cloned().unwrap();
        assert_eq!(linked["dir"], true, "{list}");
    }

    /// A Markdown file saved in a Windows code page (an `é` as one byte) opens: shown as text, not refused.
    #[test]
    fn a_file_that_is_not_utf8_still_opens() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notes.md");
        std::fs::write(&path, b"# Caf\xe9\n").unwrap();
        let read = node_answer(json!({ "t": "view.read", "path": path.to_string_lossy() }), &[tmp.path().to_path_buf()]);
        let read = read.unwrap();
        assert_eq!(read["text"], "# Caf\u{FFFD}\n");
        assert_eq!(read["lossy"], true);
    }

    /// Saving it is refused: text from a view is UTF-8 and would re-encode the file.
    #[test]
    fn a_file_that_is_not_utf8_is_never_saved_over() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notes.md");
        std::fs::write(&path, b"# Caf\xe9\n").unwrap();
        let ws = [tmp.path().to_path_buf()];
        let why = node_answer(json!({ "t": "view.write", "path": path.to_string_lossy(), "text": "# Cafe\n" }), &ws).unwrap_err();
        assert!(why.starts_with("Not UTF-8: "), "{why}");
        assert!(why.contains("read-only so saving does not damage it"), "{why}");
        assert_eq!(std::fs::read(&path).unwrap(), b"# Caf\xe9\n");
        // A UTF-8 file still saves.
        let ok = tmp.path().join("ok.md");
        std::fs::write(&ok, "a").unwrap();
        node_answer(json!({ "t": "view.write", "path": ok.to_string_lossy(), "text": "b" }), &ws).unwrap();
        assert_eq!(std::fs::read_to_string(&ok).unwrap(), "b");
    }

    #[test]
    fn reveal_is_this_computers_and_inside_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("work");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(tmp.path().join("other")).unwrap();
        let cwd = root.to_string_lossy().into_owned();
        assert!(reveal(&s(&["src"]), &cwd, "box", false).unwrap_err().contains("runs on box"));
        assert!(reveal_target(&root, Path::new("src")).is_ok());
        assert!(reveal_target(&root, &root).is_ok());
        assert!(reveal_target(&root, Path::new("../other")).unwrap_err().contains("outside"));
        assert!(reveal_target(&root, &tmp.path().join("other")).unwrap_err().contains("outside"));
        assert!(reveal_target(&root, Path::new("gone")).unwrap_err().contains("cannot be reached"));
    }
}
