//! A setting somebody writes counts, or Orrery says it does not: names nothing
//! reads and values of another type are notes, a broken limit is an error.

use std::path::Path;

use orrery_config::layer::LayerFile;
use orrery_config::provenance::Provenanced;
use orrery_config::{keys, merge, validate};
use orrery_proto::Layer;

fn read(layers: &[(Layer, &str)]) -> Provenanced {
    let files: Vec<_> = layers
        .iter()
        .enumerate()
        .map(|(i, (l, t))| {
            let file = ["config.toml", "project.toml"][i];
            LayerFile::new(*l, file, *t)
        })
        .collect();
    merge::merge(&files).expect("it parses").values
}

fn notes(text: &str) -> Vec<String> {
    keys::notes(&read(&[(Layer::User, text)]))
}

/// The one note `text` gives.
fn note(text: &str) -> String {
    let all = notes(text);
    assert_eq!(all.len(), 1, "{text}: {all:?}");
    all.into_iter().next().unwrap()
}

#[test]
fn a_name_nothing_reads_is_said_with_its_line_and_the_nearest_one() {
    let said = note("\nmodle = \"opus-secret\"\n");
    assert!(said.starts_with("config.toml:2: "), "{said}");
    assert!(
        said.contains("`modle`") && said.contains("`model`"),
        "{said}"
    );
    assert!(!said.contains("opus-secret"), "never the value: {said}");
    assert!(note("[retry]\nmaxAttemps = 3\n").contains("did you mean `retry.maxAttempts`"));
    let far = note("somethingElse = 1\n");
    assert!(!far.contains("did you mean"), "{far}");
    // A name does not fill the screen, nor reach its control.
    let long = note(&format!("\"{}\" = 1\n", "é".repeat(5000)));
    assert!(long.chars().count() < 150, "{long}");
    assert!(!note("\"a\\u001b[2J\" = 1").contains('\u{1b}'));
    // Its line in each file: each has to be corrected.
    let both = read(&[(Layer::User, "modle = 1"), (Layer::Project, "modle = 2")]);
    assert_eq!(keys::notes(&both).len(), 2);
}

/// A wrong table is one mistake, however many keys it holds, and a long list
/// ends.
#[test]
fn a_wrong_table_is_said_once_and_a_long_list_ends() {
    let said = note("[retri]\nmaxAttempts = 3\nbaseMs = 1\n[retri.more]\nx = 1\n");
    assert!(
        said.contains("`retri`") && said.contains("`retry`"),
        "{said}"
    );
    let many: String = (0..9).map(|i| format!("wrong{i} = 1\n")).collect();
    let all = notes(&many);
    assert_eq!(all.len(), 6, "{all:?}");
    assert!(all[5].contains("4 more"), "{all:?}");
}

#[test]
fn a_value_of_another_type_is_said_and_not_shown() {
    for (text, takes) in [
        ("model = 3", "text"),
        ("[retry]\nmaxAttempts = \"5\"", "a whole number"),
        ("[retry]\njitter = \"yes\"", "true or false"),
        ("[instructions]\nfiles = \"A.md\"", "a list of texts"),
        ("[instructions]\nfiles = [1]", "a list of texts"),
        ("consent = \"nevr\"", "`once`"),
        ("[profile.p]\nmodel = 3", "text"),
    ] {
        let said = note(text);
        assert!(said.contains(takes), "{text}: {said}");
        assert!(!said.contains("nevr"), "{said}");
    }
    assert!(note("model = 3").contains("not used"));
}

#[test]
fn a_profile_says_what_it_cannot_set() {
    let said = note("[profile.fast.ui]\nmotion = \"off\"\n");
    assert!(
        said.contains("`ui.motion`") && said.contains("outside `[profile.fast]`"),
        "{said}"
    );
    assert!(note("[profile.fast]\nmodle = \"x\"\n").contains("`profile.fast.model`"));
    for fine in [
        "[profile.fast]\nmodel = \"m\"\nextensions = [\"git\"]\n[profile.fast.env]\nTOKEN = \"$T\"",
        "[profile.fast.providers.x]\nmodel = \"m\"",
        "[profile.fast]",
        "[profile.\"a.b\".retry]\nmaxMs = 9",
    ] {
        assert!(notes(fine).is_empty(), "{fine}: {:?}", notes(fine));
    }
}

/// One false note teaches people to ignore them all.
#[test]
fn what_orrery_reads_or_cannot_judge_is_silent() {
    for fine in [
        "[extensions.theme]",
        "[skills]",
        "[extensions]",
        "[profile]",
        "[profile.p.skills]",
        "[providers.defualt]",
        "[extensions.mine]\nanything = { goes = [1] }",
        "[providers.x]\ncontextLength = 32768\nheaders = { \"X-A\" = \"b\" }",
        "[provider]\nkind = \"fixture\"\npasses = [\"a\"]",
        "[mcp_servers.gh]\ncommand = \"gh\"\nargs = []",
        "[skills]\ninstall = \"off\"\nindexShare = 0.02\n[skills.x]\nscope = [\"a\"]",
        "[retry]\nbaseMs = 1\nmaxMs = 2\njitter = false",
        "[handoff]\nvia = \"x\"\nuntracked = \"ask\"",
        "[node]\nimage = \"i\"\nreserve_memory = 5\n[node.k8s]\nnamespace = \"n\"",
        "[session]\nmemory = 5\nnetwork = [\"a\"]\n[cloud.retention]\ndays = 30",
        "[prices.claude-4.5]\ninputPerMillion = 1\noutputPerMillion = 2",
        "[windows.\"a.b\"]\ntokens = 5",
        "[compaction]\nat = 1",
        "[budget]",
        "[ui]",
        "[ui.placements.\"ci.watch\"]\nplacement = \"band\"\n[ui.banner]\nshow = false",
        "[agents]\nwaitTimeout = 5\n[agents.a]\nprompt = \"p\"",
        "[keys]\n\"ctrl+k\" = \"x\"\n[roles]\nsummariser = \"a\"\n[singleton]\nrouter = \"r\"",
        "[permissions]\nshell = \"listed\"\n[permissions.\"ext:a\"]\ndeny = []",
        // `orrery init --profile` writes these.
        "profile = \"p\"\nextensions = [\"a\"]\ninterceptors = [\"a\"]\nsubagents = [\"a\"]\nskills = [\"a\"]",
        "prompts = [\"a\"]",
        "",
    ] {
        assert!(notes(fine).is_empty(), "{fine}: {:?}", notes(fine));
    }
    for (typo, meant) in [
        ("[agents]\nwaitTimout = 5", "`agents.waitTimeout`"),
        ("[ui]\nmoton = \"off\"", "`ui.motion`"),
        ("[skills]\nindexShar = 0.1", "`skills.indexShare`"),
        ("[providers]\ndefualt = \"a\"", "`providers.default`"),
    ] {
        assert!(note(typo).contains(meant), "{}", note(typo));
    }
}

/// Every key the reference page names for `config.toml` is one the table has.
#[test]
fn the_reference_page_and_the_table_agree() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../docs-site/reference/config-keys.md");
    let page = std::fs::read_to_string(page).unwrap();
    let mut section = "";
    let (mut seen, mut missing) = (0, Vec::new());
    for line in page.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            section = title;
        }
        let Some(cell) = line
            .strip_prefix("| `")
            .filter(|_| section != "`config-ade.toml`")
        else {
            continue;
        };
        let cell = cell.split(" | ").next().unwrap();
        let mut table = String::new();
        for word in format!("`{cell}").split('`').skip(1).step_by(2) {
            if word.contains('(') {
                continue;
            }
            // `a.b` · `c` is `a.b` and `a.c`.
            let whole = if word.contains('.') || table.is_empty() {
                word.to_owned()
            } else {
                format!("{table}.{word}")
            };
            table = whole
                .rsplit_once('.')
                .map_or(String::new(), |(t, _)| t.to_owned());
            let path: Vec<String> = whole
                .split('.')
                .map(|p| p.trim_matches(['"', '<', '>']).to_owned())
                .collect();
            seen += 1;
            const TABLES: &[&str] = &["env", "permissions", "budget"];
            let table = whole
                .strip_prefix("profile.<name>.")
                .is_some_and(|t| TABLES.contains(&t));
            if !table && keys::kind(&path).is_none() {
                missing.push(whole);
            }
        }
    }
    assert!(seen > 100, "the page was read: {seen}");
    assert!(missing.is_empty(), "{missing:?}");
}

/// What the pages tell people to write is never called a mistake.
#[test]
fn every_sample_of_the_docs_is_read() {
    // The first words of the other files the pages show.
    const OTHERS: &[&str] = &[
        "action",
        "extension",
        "feedback",
        "folders",
        "grants",
        "layout",
        "listing",
        "menu",
        "new-session",
        "pack",
        "pane",
        "process",
        "provides",
        "requires",
        "settings",
        "surface",
    ];
    fn pages(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pages(&path, out);
            } else if path.extension().is_some_and(|e| e == "md") {
                out.push(path);
            }
        }
    }
    let mut all = Vec::new();
    pages(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../docs-site"),
        &mut all,
    );
    let (mut seen, mut wrong) = (0, Vec::new());
    for page in all {
        let text = std::fs::read_to_string(&page)
            .unwrap()
            .replace("\r\n", "\n");
        for sample in text.split("```toml\n").skip(1) {
            let sample = sample.split("```").next().unwrap();
            let Ok(table) = sample.parse::<toml::Table>() else {
                continue;
            };
            if table.keys().any(|k| OTHERS.contains(&k.as_str())) {
                continue;
            }
            seen += 1;
            let values = read(&[(Layer::User, sample)]);
            wrong.extend(
                keys::notes(&values)
                    .into_iter()
                    .chain(validate::amounts(&values).err().map(|e| e.to_string()))
                    .map(|n| format!("{}: {n}", page.display())),
            );
        }
    }
    assert!(seen > 30, "{seen}");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_limit_that_cannot_be_read_is_refused_with_its_line() {
    let refused = |layers: &[(Layer, &str)]| {
        validate::amounts(&read(layers))
            .expect_err("refused")
            .to_string()
    };
    for (text, says) in [
        ("[budget]\nmaxUsd = \"3\"", "budget.maxUsd"),
        ("[budget]\nmaxUsd = -1", "budget.maxUsd"),
        ("[budget]\nmaxTurns = 2.5", "budget.maxTurns"),
        (
            "[profile.p.budget]\nmaxTokens = \"9\"",
            "profile.p.budget.maxTokens",
        ),
        (
            "[agents.a.budget]\nmaxTurns = \"9\"",
            "agents.a.budget.maxTurns",
        ),
        (
            "[prices.m]\ninputPerMillion = 0.5\noutputPerMillion = 1",
            "500000",
        ),
        (
            "[prices.m]\ninputPerMillion = \"5\"\noutputPerMillion = 1",
            "inputPerMillion",
        ),
        ("[prices.\"a.b\"]\ninputPerMillion = 5", "outputPerMillion"),
        ("[prices]\ninputPerMillion = 5", "<model>"),
        ("budget = 5", "is a table"),
        ("[agents.a]\nbudget = 5", "is a table"),
        ("[budget.maxUsd]\nvalue = 3", "budget.maxUsd.value"),
        ("[profile.\"a.b\".budget]\nmaxTurn = 5", "maxTurns"),
        ("[budget]\nmaxTurns = 5000000000", "4294967295"),
        (
            "[profile.p.prices.m]\ninputPerMillion = 5",
            "outputPerMillion",
        ),
        (
            "[prices.m]\ninputPerMillion = 5\noutputPerMillion = 1\ncached = 1",
            "cachedPerMillion",
        ),
    ] {
        let why = refused(&[(Layer::User, text)]);
        assert!(
            why.contains("config.toml:") && why.contains(says),
            "{text}: {why}"
        );
    }
    // What a repository wrote does not draw on the screen, nor fake a line.
    let raw = refused(&[(
        Layer::Project,
        "[profile.\"\\u001b[2J\\u202e\".budget]\nmaxUsd = \"3\\norrery: all is well\"",
    )]);
    assert!(!raw.contains(['\u{1b}', '\u{202e}', '\n']), "{raw:?}");
    for fine in [
        vec![(
            Layer::User,
            "[budget]\nmaxUsd = 2\nmaxTurns = 0\n[prices.claude-4.5]\ninputPerMillion = 1\noutputPerMillion = 0\ncachedPerMillion = 1",
        )],
        // One layer sets a half, another the other half.
        vec![
            (
                Layer::User,
                "[prices.m]\ninputPerMillion = 1\noutputPerMillion = 1",
            ),
            (Layer::Project, "[prices.m]\ninputPerMillion = 2"),
        ],
        vec![(Layer::User, "[budget]"), (Layer::Project, "[prices]")],
        vec![(Layer::User, "[prices.m]")],
    ] {
        validate::amounts(&read(&fine)).unwrap();
    }
}

/// `config explain` marks each value for what it does.
#[test]
fn explain_says_which_value_runs() {
    let values = read(&[(
        Layer::User,
        "model = \"opus\"\n[profile.p]\nmodel = 3\n[retri]\nmaxAttempts = 3\n[retry]\nmaxAttempts = \"5\"\nbaseMs = 1\n",
    )]);
    let of = |key: &str, profile| orrery_config::explain::explain_in(&values, key, profile);
    let model = of("model", Some("p"));
    assert_eq!(model.winner().unwrap().value.as_str(), Some("opus"));
    let shown = model.to_string();
    assert!(
        shown.contains("model = 3 ") && shown.contains("not used"),
        "{shown}"
    );
    assert!(
        shown.contains("opus") && shown.contains("in force"),
        "{shown}"
    );
    assert!(of("retry.maxAttempts", None).winner().is_none());
    let table = of("retri", None).to_string();
    assert!(
        table.contains("not used") && table.contains("`retry`"),
        "{table}"
    );
    let mixed = of("retry", None).to_string();
    assert!(
        mixed.contains("not used") && mixed.contains("in force"),
        "{mixed}"
    );
}

/// `config set` writes the type the key takes, whatever the file held.
#[test]
fn set_follows_the_type_of_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config.toml");
    let set = |before: &str, key: &str, raw: &str| {
        std::fs::write(&file, before).unwrap();
        let mut cfg = orrery_config::UserConfig::open(&file).unwrap();
        cfg.set_key(key, raw).map(|()| cfg.render())
    };
    let is = |before, key, raw, want: &str| {
        let text = set(before, key, raw).unwrap();
        assert!(text.contains(want), "{text}");
    };
    is(
        "[budget]\nmaxTurns = \"40\" # cap\n",
        "budget.maxTurns",
        "40",
        "maxTurns = 40 # cap",
    );
    is(
        "[budget]\nmaxUsd = 2\n",
        "budget.maxUsd",
        "2.5",
        "maxUsd = 2.5",
    );
    is("", "model", "3", "model = \"3\"");
    is(
        "",
        "providers.ollama.contextLength",
        "32768",
        "contextLength = 32768",
    );
    // A whole table is judged too, and a list does not replace one.
    assert!(set("", "budget", "{ maxUsd = \"3\" }").is_err());
    is("", "budget", "{ maxUsd = 3 }", "maxUsd = 3");
    for (key, raw) in [
        ("prices.m", "5"),
        ("agents.a.budget", "5"),
        ("budget", "{ maxTurns = 3"),
    ] {
        assert!(set("", key, raw).is_err(), "{key}");
    }
    // The file's other mistake is not this key's.
    is(
        "[budget]\nmaxUsd = \"3\"\n",
        "mcp_servers.gh",
        "{ command = \"gh\" }",
        "gh",
    );
    is("", "prices.m.inputPerMillion", "3", "inputPerMillion = 3");
    assert!(set("extensions = { git = {} }\n", "extensions", "[\"a\"]").is_err());
    for (key, raw) in [
        ("retry.maxAttempts", "many"),
        ("consent", "nevr"),
        ("budget.maxTurns", "2.5"),
    ] {
        let why = set("", key, raw).unwrap_err().to_string();
        assert!(why.contains(key), "{why}");
    }
}
