//! What asks this process to end.

/// Resolves when something asks this process to end. Each signal is listened
/// for on its own: one this process cannot have is no reason to miss the others.
pub async fn quit(ctrl_c: bool) {
    macro_rules! on {
        ($listener:expr) => {
            async {
                match $listener {
                    Ok(mut l) => {
                        l.recv().await;
                    }
                    Err(_) => std::future::pending::<()>().await,
                }
            }
        };
    }
    let interrupt = async {
        if !ctrl_c || tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(windows)]
    {
        use tokio::signal::windows;
        tokio::select! {
            () = on!(windows::ctrl_close()) => {}
            () = on!(windows::ctrl_shutdown()) => {}
            () = on!(windows::ctrl_logoff()) => {}
            () = on!(windows::ctrl_break()) => {}
            () = interrupt => {}
        }
    }
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        tokio::select! {
            () = on!(signal(SignalKind::hangup())) => {}
            () = on!(signal(SignalKind::terminate())) => {}
            () = interrupt => {}
        }
    }
}
