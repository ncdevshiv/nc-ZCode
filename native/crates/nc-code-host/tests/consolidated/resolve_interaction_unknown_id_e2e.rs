//! resolveInteraction(unknown id) e2e：给客户端自愈逻辑锁住 host 侧契约。
//!
//! 现场幽灵确认框的根因在客户端投影（见 V4InteractionDialogs 的 probe），但客户端能自愈
//! 的前提是：**host 对未知/迟到 id 的 resolve 也必须回 `accepted` 并投影权威
//! pendingInteractions**（见 host_interactions.rs 的 resolve_interaction_command —— 无论
//! resolve 是否命中都 project_interactions_update）。本测试锁死这条契约：
//!   1. 对不存在的 interactionId 调 resolveInteraction，host 仍回 `accepted`（幂等 admission）。
//!   2. 随后投影出的权威 pendingInteractions **不含**该幽灵 id（否则客户端 reconcile 后仍残留）。
//!   3. 真实 userInput 交互在无关的未知 id resolve 后**保持 pending**（不能被误清）。
use crate::common::{command_envelope, deltas_from_frame, text_sse, tool_use_sse, Client, HostProcess, ScriptedResponder};
use serde_json::{json, Value};

fn temp_base(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "zcode-host-resolve-unknown-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn write_provider_config(port: u16, path: &std::path::Path) {
    std::fs::write(
        path,
        json!({
            "kind": "anthropic",
            "baseUrl": format!("http://127.0.0.1:{port}"),
            "apiKey": "test-key-not-a-real-credential",
            "model": "test-model",
            "maxTokens": 1024,
        })
        .to_string(),
    )
    .expect("provider config");
}

fn ask_input() -> Value {
    json!({"questions": [
        {"question": "Which cache library should we use?", "header": "Library",
         "multiSelect": false,
         "options": [
            {"label": "swr", "description": "hooks-first"},
            {"label": "react-query", "description": "cache-first"}
         ]}
    ]})
}

fn open_session(client: &mut Client, subscribe: bool) -> String {
    let id = client.send(
        "v4/command",
        command_envelope("createSession", "cmd-create", None, json!({})),
    );
    let session_id = client.response(id)["result"]["result"]["sessionId"]
        .as_str()
        .expect("session id")
        .to_string();
    if subscribe {
        let id = client.send(
            "v4/conversation/subscribe",
            json!({
                "sessionId": session_id,
                "connectionId": "conn-1",
                "clientMode": "desktop-continuous"
            }),
        );
        client.response(id);
    }
    session_id
}

/// 从帧流里取下一个 pendingInteractions 投影的完整 items 数组。
fn await_pending_interactions(client: &mut Client, session_id: &str) -> Vec<Value> {
    let sid = format!("conn-1:conversation/{session_id}");
    for _ in 0..400 {
        let line = client.next_line();
        if line["params"]["frame"]["subscriptionId"].as_str() != Some(sid.as_str()) {
            continue;
        }
        for delta in deltas_from_frame(&line) {
            if let Some(items) = delta["patch"]["pendingInteractions"].as_array() {
                return items.clone();
            }
        }
    }
    panic!("no pendingInteractions projection ever arrived");
}

/// 取真实 userInput 交互的 interactionId（驱动一次会挂起的 AskUserQuestion）。
fn await_real_user_input_id(client: &mut Client, session_id: &str) -> String {
    let items = await_pending_interactions(client, session_id);
    items
        .iter()
        .find(|item| item["kind"].as_str() == Some("userInput"))
        .and_then(|item| item["interactionId"].as_str())
        .map(|id| id.to_string())
        .unwrap_or_else(|| panic!("no userInput interaction in projection: {items:?}"))
}

fn submit(client: &mut Client, session_id: &str, command_id: &str, text: &str) {
    let id = client.send(
        "v4/command",
        command_envelope(
            "sendText",
            command_id,
            Some(session_id),
            json!({"text": text}),
        ),
    );
    let response = client.response(id);
    assert_eq!(
        response["result"]["status"],
        json!("accepted"),
        "{command_id} must be admitted: {response}"
    );
}

#[test]
fn resolve_interaction_unknown_id_is_accepted_and_projects_authoritative_list() {
    let (provider, port) = ScriptedResponder::spawn(vec![
        tool_use_sse("AskUserQuestion", &ask_input()),
        text_sse("shipping swr"),
    ]);
    let base_dir = temp_base("unknown-id");
    let workspace = base_dir.join("workspace");
    let data_dir = base_dir.join("data");
    std::fs::create_dir_all(&workspace).expect("workspace");
    std::fs::create_dir_all(&data_dir).expect("data dir");
    let config_path = base_dir.join("provider.json");
    write_provider_config(port, &config_path);

    let mut process = HostProcess::spawn(&workspace, &data_dir, &config_path, false);
    let mut client = Client {
        id_counter: 0,
        stdin: process.stdin(),
        stdout: process.stdout(),
        pending: std::collections::VecDeque::new(),
    };
    let session_id = open_session(&mut client, true);

    submit(&mut client, &session_id, "cmd-ask", "pick the stack for me");
    let real_id = await_real_user_input_id(&mut client, &session_id);

    // 幽灵场景：客户端对 host registry 里根本不存在的 id 发起 resolve（迟到/重复点击/陈旧 id）。
    let bogus_id = "interaction-does-not-exist";
    let id = client.send(
        "v4/command",
        command_envelope(
            "resolveInteraction",
            "cmd-resolve-bogus",
            Some(&session_id),
            json!({
                "interactionId": bogus_id,
                "answer": {"action": "accept"}
            }),
        ),
    );
    let response = client.response(id);
    assert_eq!(
        response["result"]["status"],
        json!("accepted"),
        "unknown-id resolve must still be admitted so the client reconciles: {response}"
    );

    // host 必须投影权威 pendingInteractions：不含幽灵 id，且真实交互保持 pending。
    let items = await_pending_interactions(&mut client, &session_id);
    assert!(
        !items
            .iter()
            .any(|item| item["interactionId"].as_str() == Some(bogus_id)),
        "a resolved unknown id must never be projected (ghost dialog would persist): {items:?}"
    );
    assert!(
        items
            .iter()
            .any(|item| item["interactionId"].as_str() == Some(real_id.as_str())),
        "an unrelated unknown-id resolve must not clear the real pending interaction: {items:?}"
    );

    // 收尾：真正 resolve 真实交互后，权威列表应清掉它（happy path 自愈闭环）。
    let id = client.send(
        "v4/command",
        command_envelope(
            "resolveInteraction",
            "cmd-resolve-real",
            Some(&session_id),
            json!({
                "interactionId": real_id,
                "answer": {"content": {"answers": {"Which cache library should we use?": "swr"}}}
            }),
        ),
    );
    assert_eq!(
        client.response(id)["result"]["status"],
        json!("accepted"),
        "real interaction resolve must be admitted"
    );
    let _ = provider; // ScriptedResponder 保持存活到测试结束
}
