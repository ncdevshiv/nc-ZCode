use std::time::Instant;
fn main() {
    let env = nc_code_services_terminal::inherited_environment();
    let shell = nc_code_services_terminal::resolve_terminal_shell(&env, nc_code_services_terminal::Platform::Windows).unwrap();
    let cwd = std::env::current_dir().unwrap();
    let term_env = nc_code_services_terminal::resolve_terminal_environment(&env, nc_code_services_terminal::Platform::Windows, &cwd);
    let start = Instant::now();
    let mut terminal = nc_code_services_terminal::PtyTerminal::spawn(
        nc_code_services_terminal::SpawnRequest {
            id: "probe",
            cols: 80,
            rows: 24,
            shell: &shell,
            cwd: &cwd,
            env: &term_env,
            term_name: "xterm-256color",
        },
        |_| {},
    ).expect("spawn");
    println!("spawned in {:?}", start.elapsed());
    let mut data = terminal.subscribe_data();
    let mut buf = String::new();
    let deadline = start + std::time::Duration::from_secs(90);
    while Instant::now() < deadline {
        if let Ok(msg) = data.try_recv() {
            if let nc_code_rpc::WireValue::String(t) = msg { buf.push_str(&t); }
            if buf.contains('>') { println!("first prompt at {:?}", start.elapsed()); break; }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    println!("accumulated {} bytes", buf.len());
    terminal.kill();
}
