use nc_code_services_remote_transport::{
    known_hosts_verifier, RemoteTransport, SshConnectConfig, SshTransport,
};

#[tokio::main]
async fn main() {
    let config = SshConnectConfig {
        host: "127.0.0.1".into(),
        port: 2222,
        username: "shiv".into(),
        private_key_path: Some("G:\\ZCode-main\\native\\e2e-ssh-fixture\\client_ed25519".into()),
        ssh_config_alias: None,
    };
    let transport = SshTransport::new();
    let verifier = known_hosts_verifier(config.host.clone(), config.port);

    for cmd in [
        "echo HELLO_$(whoami)_HOME=$HOME",
        "mkdir -p \"$HOME/.zcode/config/agents\"; echo mkdir_exit=$?",
        "tmp=$(mktemp); printf '%s' 'UmV2aWV3ZXI=' | base64 -d > \"$tmp\"; echo tmp=$tmp; mv \"$tmp\" \"$HOME/.zcode/config/agents\"'Reviewer.md'; echo mv_exit=$?",
        "ls -la \"$HOME/.zcode/config/agents\"",
        "cat \"$HOME/.zcode/config/agents\"/'Reviewer.md'; echo cat_exit=$?",
    ] {
        match transport.exec(&config, cmd, known_hosts_verifier(config.host.clone(), config.port)).await {
            Ok(out) => println!(
                "CMD: {cmd}\n  exit={:?}\n  stdout={:?}\n  stderr={:?}\n",
                out.exit_status, out.stdout, out.stderr
            ),
            Err(e) => println!("CMD: {cmd}\n  ERR: {e}\n"),
        }
    }
    let _ = verifier;
}
