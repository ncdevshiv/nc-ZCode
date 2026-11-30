//! Real pseudoterminal end-to-end tests for the `terminal` channel.
//!
//! These spawn an actual shell through the OS PTY (ConPTY on Windows, `forkpty` on
//! macOS/Linux) — the same shell the TypeScript service picks — and pin the facts the
//! frontend depends on: output really arrives as a string event, `write` reaches the child,
//! `resize` reaches the terminal size, the exit event fires exactly once with the real
//! status, and `dispose` kills and reaps the child.
//!
//! Shell startup is the dominant cost of this binary (spec §11), so behaviour-only
//! tests share one warmed `TerminalService` (`common::shared_service`); tests that
//! assert process-global state (`open_count`, id numbering) keep a
//! `common::fresh_service()` so their invariants hold.

mod common;

use std::time::Duration;

use nc_code_rpc::WireValue;
use serde_json::json;
use tokio::time::{timeout, Instant};

use common::{
    answer_cursor_position, call, collect, create, fresh_service, listen, preview, shared_service,
    wait_for, EVENT_WAIT, WARM_UP,
};

#[tokio::test]
async fn create_streams_real_output_and_reports_the_shell_shape() {
    // fresh service: this test asserts `id == "0"`, i.e. counter starts at 0.
    let service = fresh_service();
    let result = create(&service, 100, 30, None)
        .await
        .expect("create must succeed with a real shell");

    let id = result["id"].as_str().expect("id").to_string();
    assert_eq!(id, "0", "ids start at 0 like the TypeScript counter");
    let shell = result["shell"].as_str().expect("shell");
    assert!(!shell.trim().is_empty(), "a real shell must be resolved");

    let family = result["fontFamily"].as_str().expect("fontFamily");
    assert!(!family.is_empty());
    let source = result["fontFamilySource"].as_str().expect("source");
    assert!(
        ["custom", "system", "fallback"].contains(&source),
        "unexpected fontFamilySource {source:?}"
    );

    #[cfg(windows)]
    {
        let windows_pty = &result["windowsPty"];
        assert_eq!(windows_pty["backend"], json!("conpty"));
        let build = windows_pty["buildNumber"]
            .as_u64()
            .unwrap_or_else(|| panic!("a real Windows build number, got {windows_pty}"));
        assert!(build > 10000, "implausible build number {build}");
        let lowered = shell.to_ascii_lowercase();
        assert!(
            lowered.ends_with("pwsh.exe")
                || lowered.ends_with("powershell.exe")
                || lowered.ends_with("cmd.exe"),
            "unexpected Windows shell {shell}"
        );
    }
    #[cfg(not(windows))]
    assert!(
        result.get("windowsPty").is_none(),
        "windowsPty is undefined off Windows, so the key must be absent"
    );

    // Real output: an interactive shell prints a prompt without any input from us.
    let mut data = listen(&service, "onDynamicData", &id).await;
    let output = wait_for(&mut data, EVENT_WAIT, |text| !text.is_empty()).await;
    assert!(!output.is_empty(), "the shell produced no output at all");

    call(&service, "dispose", json!({ "id": id }))
        .await
        .expect("dispose");
}

#[tokio::test]
async fn write_reaches_the_shell_resize_reaches_the_pty_and_exit_fires_once() {
    // Shared service: this test only inspects its own terminal, never global counts.
    let service = shared_service().await;
    let result = create(&service, 90, 24, None)
        .await
        .expect("create must succeed with a real shell");
    let id = result["id"].as_str().expect("id").to_string();

    let mut data = listen(&service, "onDynamicData", &id).await;
    let mut exit = listen(&service, "onDynamicExit", &id).await;
    let warm_up = collect(&mut data, WARM_UP).await;
    if let Some(handle) = answer_cursor_position(&service, &id, &warm_up) {
        let _ = handle.await;
    }

    // `write` sends keystrokes; the PTY echoes them and the shell runs the command, so the
    // marker appears at least twice (line echo + command output).
    let marker = format!("ZCODEPTY{}", std::process::id());
    call(
        &service,
        "write",
        json!({ "id": &id, "data": format!("echo {marker}\r") }),
    )
    .await
    .expect("write");

    let mut output = wait_for(&mut data, EVENT_WAIT, |text| {
        text.matches(&marker).count() >= 2
    })
    .await;
    // A fresh console can re-query the cursor position after the first output.
    if let Some(handle) = answer_cursor_position(&service, &id, &output) {
        let _ = handle.await;
        output = wait_for(&mut data, EVENT_WAIT, |text| {
            text.matches(&marker).count() >= 2
        })
        .await;
    }
    assert!(
        output.matches(&marker).count() >= 2,
        "the shell never echoed/executed the marker; got {:?}",
        preview(&output)
    );

    // `resize` must land on the terminal itself, not just in our bookkeeping.
    call(
        &service,
        "resize",
        json!({ "id": &id, "cols": 132, "rows": 43 }),
    )
    .await
    .expect("resize");
    assert_eq!(
        service.terminal_size(&id),
        Some((132, 43)),
        "the PTY keeps the resized window"
    );

    // A real exit: `exit` ends the shell, so the exit event carries its status once.
    call(&service, "write", json!({ "id": &id, "data": "exit\r" }))
        .await
        .expect("write exit");
    let code = timeout(EVENT_WAIT, exit.next())
        .await
        .expect("the exit event must arrive")
        .expect("the exit payload");
    let WireValue::Int(code) = code else {
        panic!("onDynamicExit must deliver a number (tag 4), got {code:?}");
    };
    assert_eq!(code, 0, "`exit` ends the shell with status 0");

    // Exactly once, then both subscriptions close because the emitters are gone.
    assert_eq!(
        timeout(Duration::from_secs(3), exit.next()).await.ok(),
        Some(None),
        "onDynamicExit must fire exactly once"
    );
    // ConPTY can deliver one last control frame while the console tears down (for example a
    // window-size report); drain it, then the emitter must really be closed.
    let drain_deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let remaining = drain_deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            panic!("the output subscription must close after the child exits");
        }
        match timeout(remaining, data.next()).await {
            Ok(None) => break,
            Ok(Some(WireValue::String(_))) => continue,
            Ok(Some(other)) => panic!("onDynamicData must deliver a string, got {other:?}"),
            Err(_) => panic!("the output subscription must close after the child exits"),
        }
    }
    // The terminal left the shared map (the exited child is reaped); do NOT assert a
    // global count here — other tests may hold live terminals on the same service.

    let error = call(&service, "write", json!({ "id": &id, "data": "x" }))
        .await
        .expect_err("the terminal is gone");
    assert_eq!(
        error.payload().expect("payload").message,
        format!("Terminal not found: {id}")
    );
}

#[tokio::test]
async fn dispose_kills_and_reaps_the_child_without_an_exit_event() {
    // Shared service, but the reap-count delta is measured per test run, so the
    // assertion stays valid even when other tests hold terminals concurrently.
    let service = shared_service().await;
    let result = create(&service, 80, 20, None)
        .await
        .expect("create must succeed with a real shell");
    let id = result["id"].as_str().expect("id").to_string();
    let reaped_before = service.reaped_count();

    let mut exit = listen(&service, "onDynamicExit", &id).await;
    let mut data = listen(&service, "onDynamicData", &id).await;
    collect(&mut data, WARM_UP).await;

    // Start something long-running inside the shell so `dispose` has real work to do.
    let shell = result["shell"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let command = if cfg!(windows) {
        if shell.contains("powershell") {
            "Start-Sleep -Seconds 120\r"
        } else {
            // cmd.exe has no Start-Sleep; `choice` blocks until input.
            "choice /c X /d 1 /t 120 >nul\r"
        }
    } else {
        "sleep 120\n"
    };
    call(&service, "write", json!({ "id": &id, "data": command }))
        .await
        .expect("write command");
    // Give the shell a moment to actually start the child it is waiting on.
    collect(&mut data, Duration::from_millis(300)).await;

    call(&service, "dispose", json!({ "id": &id }))
        .await
        .expect("dispose");
    assert_eq!(service.terminal_process_id(&id), None);

    // The kill happened: the child is reaped off the OS thread, not left as a zombie.
    let deadline = Instant::now() + EVENT_WAIT;
    while service.reaped_count() == reaped_before && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(
        service.reaped_count(),
        reaped_before + 1,
        "dispose must terminate AND reap the child"
    );

    // TypeScript disposes the emitters inside `cleanupTerminal`, so a killed terminal
    // reports no exit code; the subscription just closes.
    assert_eq!(
        timeout(EVENT_WAIT, exit.next()).await.ok(),
        Some(None),
        "dispose must not deliver an exit event"
    );

    // Disposing an already removed terminal is a no-op, like the TypeScript early return.
    call(&service, "dispose", json!({ "id": &id }))
        .await
        .expect("second dispose");
}

#[tokio::test]
async fn dispose_all_terminates_every_live_terminal() {
    // Global-map assertion: needs its own service so concurrent tests cannot add
    // terminals while `disposeAll` runs.
    let service = fresh_service();
    let reaped_before = service.reaped_count();
    let first = create(&service, 80, 20, None).await.expect("create first");
    let second = create(&service, 80, 20, None).await.expect("create second");
    assert_eq!(first["id"], json!("0"));
    assert_eq!(second["id"], json!("1"));
    assert_eq!(service.open_count(), 2);

    let mut first_data = listen(&service, "onDynamicData", "0").await;
    let mut second_exit = listen(&service, "onDynamicExit", "1").await;

    call(&service, "disposeAll", json!({}))
        .await
        .expect("disposeAll");
    assert_eq!(
        service.open_count(),
        0,
        "no terminal may outlive disposeAll"
    );

    let deadline = Instant::now() + EVENT_WAIT;
    while service.reaped_count() < reaped_before + 2 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        service.reaped_count() >= reaped_before + 2,
        "both children must be reaped, got {}",
        service.reaped_count()
    );
    // Broadcast buses may still hold bytes/events buffered before the kill; drain
    // them first (exit events carry an Int code), then assert the subscriptions
    // close (next() -> None).
    let _ = collect(&mut first_data, Duration::from_millis(500)).await;
    let drain_deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < drain_deadline {
        match timeout(
            drain_deadline.saturating_duration_since(Instant::now()),
            second_exit.next(),
        )
        .await
        {
            Ok(Some(_)) => continue,
            _ => break,
        }
    }
    assert_eq!(
        timeout(EVENT_WAIT, first_data.next()).await.ok(),
        Some(None),
        "output subscriptions close with the terminal"
    );
    assert_eq!(
        timeout(EVENT_WAIT, second_exit.next()).await.ok(),
        Some(None),
        "killed terminals report no exit code"
    );
}

#[tokio::test]
async fn create_falls_back_when_the_requested_directory_is_gone() {
    let service = shared_service().await;
    let stale = std::env::temp_dir().join("zcode-terminal-missing-dir-e2e");
    let result = create(&service, 80, 24, stale.to_str())
        .await
        .expect("create with stale cwd");
    let id = result["id"].as_str().expect("id").to_string();
    // The terminal must still be able to get up (return to HOME) when the directory is invalid, and the output must be truly usable.
    let mut data = listen(&service, "onDynamicData", &id).await;
    let output = wait_for(&mut data, EVENT_WAIT, |text| !text.is_empty()).await;
    assert!(
        !output.is_empty(),
        "a stale cwd must not break terminal startup"
    );
    call(&service, "dispose", json!({ "id": id }))
        .await
        .expect("dispose");
}
