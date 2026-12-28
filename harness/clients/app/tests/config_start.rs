//! Decision 0200: whatever `config-ade.toml` holds, the app starts. On its own (one process, one `ORRERY_HOME`), over a
//! home in a temp folder; no node is reached.

use std::time::{Duration, Instant};

const GOOD: &str = "[keys]\nleader = \"ctrl+b\"\n[[folders]]\nname = \"shop\"\n[[sessions]]\nname = \"api\"\nfolder = \"shop\"\n";

#[test]
fn the_app_starts_with_any_config_file() {
    let dir = tempfile::tempdir().unwrap();
    let (home, workspace) = (dir.path().join("home"), dir.path().join("ws"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();
    let file = home.join("config-ade.toml");
    let start = |text: &str| {
        std::fs::write(&file, text).unwrap();
        let started = orrery_app::start(&orrery_app::Start {
            home: Some(home.clone()),
            workspace: Some(workspace.clone()),
            node_later: true,
            ..Default::default()
        })
        .unwrap_or_else(|why| panic!("{text:?}: {why}"));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            text,
            "the file is left alone"
        );
        let config = started.config.clone();
        started.runtime.shutdown_background();
        config
    };

    assert_eq!(start(GOOD).leader, "ctrl+b");
    let copy = home.join("config-ade.last-good.toml");
    let until = Instant::now() + Duration::from_secs(5);
    while !std::fs::read_to_string(&copy).is_ok_and(|t| t == GOOD) {
        assert!(Instant::now() < until, "a good start keeps a copy");
        std::thread::sleep(Duration::from_millis(20));
    }

    // Bad TOML, a wrong value, and a file something emptied: the setup before.
    for bad in ["[layout\n", "[notifications]\nvolume = 150\n", ""] {
        let c = start(bad);
        assert_eq!(c.leader, "ctrl+b", "{bad:?}");
        assert_eq!(c.file.sessions.len(), 1, "{bad:?}");
    }
    // An unknown key and a height that does not hold: ignored, and the rest applies.
    let c = start("[keys]\nleader = \"alt+a\"\nnew = 1\n[layout.height]\n\"a:b\" = \"tall\"\n");
    assert_eq!(c.leader, "alt+a");
    assert!(c.file.layout.height.is_empty());
}
