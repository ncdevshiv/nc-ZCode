use std::time::Instant;
fn main() {
    let env = nc_code_services_terminal::inherited_environment();
    let shell = nc_code_services_terminal::resolve_terminal_shell(&env, nc_code_services_terminal::Platform::Windows).unwrap();
    let cwd = std::env::current_dir().unwrap();
    let term_env = nc_code_services_terminal::resolve_terminal_environment(&env, nc_code_services_terminal::Platform::Windows, &cwd);
    let t0 = Instant::now();
    let mut terminal = nc_code_services_terminal::PtyTerminal::spawn(
        nc_code_services_terminal::SpawnRequest { id: "p", cols: 80, rows: 24, shell: &shell, cwd: &cwd, env: &term_env, term_name: "xterm-256color" },
        |_| {},
    ).expect("spawn");
    println!("[{}] spawned", t0.elapsed().as_millis());
    let mut data = terminal.subscribe_data();
    // immediate write, like channel_registry_e2e does
    terminal.write("\u{1b}[1;1R").expect("write cursor report");
    println!("[{}] cursor report written", t0.elapsed().as_millis());
    terminal.write("exit\r").expect("write exit");
    println!("[{}] exit written", t0.elapsed().as_millis());
    let mut buf = String::new();
    let deadline = t0 + std::time::Duration::from_secs(60);
    while Instant::now() < deadline {
        if let Ok(msg) = data.try_recv() {
            if let nc_code_rpc::WireValue::String(t) = msg {
                buf.push_str(&t);
                if t.contains('x') || t.contains('X') { break; }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    println!("[{}] done; last 80 bytes: {:?}", t0.elapsed().as_millis(), buf.chars().rev().take(80).collect::<String>());
    terminal.kill();
}
