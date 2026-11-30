//! Remote workspace identity — faithful port of the reference
//! `packages/shared/src/remote-workspace-identity.ts`.
//!
//! Construction and parsing MUST go through this module; business code must not hand-splice or
//! hand-split the authority. Format contract:
//!   remote:ssh:<host>:<port>:<username>:<posixPath>
//!   remote:wsl:<distro>[:<user>]:<posixPath>
//!   remote:docker:<container>:<posixPath>
//!   remote:server:<sourceServerId>:<posixPath>
//! The path segment is normalized (separators → "/", trailing slashes trimmed, empty → "/"), so
//! it always starts with "/". Authority segments contain no "/" (host lowercased, port numeric,
//! docker container / wsl distro charsets exclude ":" and "/").

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RemoteWorkspaceIdentityKind {
    Ssh,
    Wsl,
    Docker,
    Server,
}

impl RemoteWorkspaceIdentityKind {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "ssh" => Some(Self::Ssh),
            "wsl" => Some(Self::Wsl),
            "docker" => Some(Self::Docker),
            "server" => Some(Self::Server),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ssh => "ssh",
            Self::Wsl => "wsl",
            Self::Docker => "docker",
            Self::Server => "server",
        }
    }

    /// Number of authority segments (excluding the kind) for each kind.
    fn authority_segments(self) -> usize {
        match self {
            Self::Ssh => 3,
            Self::Wsl | Self::Docker | Self::Server => 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedRemoteWorkspaceIdentity {
    pub kind: RemoteWorkspaceIdentityKind,
    /// The stable Source Server id when kind == server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_server_id: Option<String>,
    /// The remote real path (posix-normalized form).
    pub workspace_path: String,
}

const REMOTE_IDENTITY_PREFIX: &str = "remote:";

/// Normalize a workspace path for identity: backslashes → "/", collapse repeats, trim leading and
/// trailing slashes, then re-prefix a single "/". Always starts with "/".
pub fn normalize_workspace_path_for_identity(workspace_path: &str) -> String {
    let mut normalized = workspace_path.replace('\\', "/");
    // Collapse repeated slashes.
    while normalized.contains("//") {
        normalized = normalized.replace("//", "/");
    }
    let trimmed = normalized.trim_matches('/');
    format!("/{trimmed}")
}

/// Normalize a server id to identity-safe characters (lowercase, `[a-z0-9._-]`).
pub fn normalize_server_id_for_identity(server_id: &str) -> Result<String, String> {
    let trimmed = server_id.trim().to_ascii_lowercase();
    let mut normalized = String::with_capacity(trimmed.len());
    let mut prev_dash = false;
    for ch in trimmed.chars() {
        let mapped = if ch.is_ascii_lowercase()
            || ch.is_ascii_digit()
            || ch == '.'
            || ch == '_'
            || ch == '-'
        {
            ch
        } else {
            '-'
        };
        // Collapse runs of non-safe chars into a single '-' (mirrors `+` → "-" then dedupe runs
        // produced by the replacement, but keep pre-existing legitimate single dashes).
        if mapped == '-' && prev_dash {
            continue;
        }
        prev_dash = mapped == '-';
        normalized.push(mapped);
    }
    let normalized = normalized.trim_matches('-').to_string();
    if normalized.is_empty() {
        return Err("serverId must contain at least one identity-safe character".to_string());
    }
    Ok(normalized)
}

/// Build the stable, route-independent control-plane identity for a Source Server workspace:
/// `remote:server:<serverId>:<posixPath>`.
pub fn build_server_remote_workspace_identity(
    server_id: &str,
    workspace_path: &str,
) -> Result<String, String> {
    let server_id = normalize_server_id_for_identity(server_id)?;
    let workspace_path = normalize_workspace_path_for_identity(workspace_path);
    Ok(format!("{REMOTE_IDENTITY_PREFIX}server:{server_id}:{workspace_path}"))
}

/// A remote target descriptor sufficient to build an identity (mirror of the `RemoteTarget`
/// variants the reference consumes). Only the identity-relevant fields are carried.
#[derive(Clone, Debug)]
pub enum RemoteTarget {
    Ssh {
        host: String,
        port: Option<u16>,
        username: String,
    },
    Wsl {
        distro: Option<String>,
        user: Option<String>,
    },
    Docker {
        container: String,
    },
    Server {
        server_id: Option<String>,
        name: Option<String>,
        url: Option<String>,
    },
}

/// Build a remote workspace identity for any target kind. `workspace_path` is normalized here and
/// only the normalized form enters the identity key; actual IO still uses the caller's raw path.
pub fn build_remote_workspace_identity(
    workspace_path: &str,
    target: &RemoteTarget,
) -> Result<String, String> {
    let normalized_path = normalize_workspace_path_for_identity(workspace_path);
    match target {
        RemoteTarget::Ssh {
            host,
            port,
            username,
        } => Ok(format!(
            "remote:ssh:{}:{}:{}:{normalized_path}",
            host.trim().to_ascii_lowercase(),
            port.unwrap_or(22),
            username.trim()
        )),
        RemoteTarget::Wsl { distro, user } => {
            let distro = distro
                .as_deref()
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .unwrap_or("default");
            match user.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
                Some(user) => Ok(format!("remote:wsl:{distro}:{user}:{normalized_path}")),
                None => Ok(format!("remote:wsl:{distro}:{normalized_path}")),
            }
        }
        RemoteTarget::Docker { container } => {
            Ok(format!("remote:docker:{}:{normalized_path}", container.trim()))
        }
        RemoteTarget::Server {
            server_id,
            name,
            url,
        } => {
            let explicit = server_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| name.as_deref().map(str::trim).filter(|s| !s.is_empty()));
            let resolved = match explicit {
                Some(value) => value.to_string(),
                None => {
                    let url = url
                        .as_deref()
                        .map(str::trim)
                        .filter(|u| !u.is_empty())
                        .ok_or_else(|| "server target needs serverId, name, or url".to_string())?;
                    // Extract the host from a URL; fall back to the raw url when it does not parse.
                    extract_url_host(url).unwrap_or_else(|| url.to_string())
                }
            };
            build_server_remote_workspace_identity(&resolved, &normalized_path)
        }
    }
}

/// Best-effort URL host extraction (scheme://host[:port]/… → host[:port]).
fn extract_url_host(url: &str) -> Option<String> {
    let after_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let host_port = after_scheme.split('/').next()?;
    if host_port.is_empty() {
        None
    } else {
        Some(host_port.to_string())
    }
}

/// Parse a remote workspace identity. Non-remote / malformed identities yield `None` (callers fall
/// back to "treat as a local workspacePath"). Only `workspace_path` (and the server id for
/// kind=server) is extracted — authority details are meaningless to a consumer running remotely.
pub fn parse_remote_workspace_identity(
    identity: &str,
) -> Option<ParsedRemoteWorkspaceIdentity> {
    let rest = identity.strip_prefix(REMOTE_IDENTITY_PREFIX)?;
    let kind_end = rest.find(':')?;
    if kind_end == 0 {
        return None;
    }
    let kind = RemoteWorkspaceIdentityKind::parse(&rest[..kind_end])?;
    let mut cursor = kind_end + 1;
    let mut source_server_id: Option<String> = None;
    for i in 0..kind.authority_segments() {
        // SSH usernames may contain ":"; the third segment terminates at the ":/" before the
        // absolute path so the original username (and identity string) is preserved.
        let separator: &str = if kind == RemoteWorkspaceIdentityKind::Ssh && i == 2 {
            ":/"
        } else {
            ":"
        };
        let next = rest[cursor..].find(separator).map(|idx| idx + cursor)?;
        if next <= cursor {
            return None;
        }
        if kind == RemoteWorkspaceIdentityKind::Server && i == 0 {
            source_server_id = Some(rest[cursor..next].to_string());
        }
        // `next` points at the separator's leading ":"; advancing by 1 lands on the next segment —
        // for the SSH ":/" terminator that is the leading "/" of the path (kept as part of it).
        cursor = next + 1;
    }
    // WSL identities gained an optional user segment; the path must start with "/", so a
    // non-"/" at the cursor unambiguously marks a legacy no-user format vs an explicit user.
    if kind == RemoteWorkspaceIdentityKind::Wsl
        && !rest[cursor..].starts_with('/')
    {
        let user_end = rest[cursor..].find(':').map(|idx| idx + cursor)?;
        if user_end <= cursor {
            return None;
        }
        cursor = user_end + 1;
    }
    let workspace_path = &rest[cursor..];
    if !workspace_path.starts_with('/') {
        return None;
    }
    Some(ParsedRemoteWorkspaceIdentity {
        kind,
        source_server_id,
        workspace_path: workspace_path.to_string(),
    })
}

/// Whether `identity` is a parseable remote workspace identity.
pub fn is_remote_workspace_identity(identity: &str) -> bool {
    parse_remote_workspace_identity(identity).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_identity_is_route_independent_and_normalized() {
        let identity =
            build_server_remote_workspace_identity("srv-1", "/home/me/project").expect("build");
        assert_eq!(identity, "remote:server:srv-1:/home/me/project");

        // Path normalization: backslashes → "/", trailing slash trimmed, empty → "/".
        assert_eq!(
            normalize_workspace_path_for_identity("\\home\\me\\proj\\"),
            "/home/me/proj"
        );
        assert_eq!(normalize_workspace_path_for_identity(""), "/");
        assert_eq!(normalize_workspace_path_for_identity("a//b"), "/a/b");

        // Changing connection route does NOT change the server identity (route independence).
        assert_eq!(identity, build_server_remote_workspace_identity("srv-1", "/home/me/project/").unwrap());
    }

    #[test]
    fn server_id_is_normalized_to_identity_safe_characters() {
        assert_eq!(
            normalize_server_id_for_identity("My_Server..1").unwrap(),
            "my_server..1"
        );
        // Runs of unsafe chars collapse to a single dash; leading/trailing dashes trimmed.
        assert_eq!(normalize_server_id_for_identity("a b/c").unwrap(), "a-b-c");
        assert!(normalize_server_id_for_identity("!!!").is_err());
    }

    #[test]
    fn parse_round_trips_all_kinds() {
        let server = "remote:server:srv-1:/home/me/project";
        let parsed = parse_remote_workspace_identity(server).expect("parse server");
        assert_eq!(parsed.kind, RemoteWorkspaceIdentityKind::Server);
        assert_eq!(parsed.source_server_id.as_deref(), Some("srv-1"));
        assert_eq!(parsed.workspace_path, "/home/me/project");

        let ssh = "remote:ssh:host.example.com:2222:zhipu:/opt/work";
        let parsed = parse_remote_workspace_identity(ssh).expect("parse ssh");
        assert_eq!(parsed.kind, RemoteWorkspaceIdentityKind::Ssh);
        assert_eq!(parsed.workspace_path, "/opt/work");

        let docker = "remote:docker:my-container:/data";
        let parsed = parse_remote_workspace_identity(docker).expect("parse docker");
        assert_eq!(parsed.kind, RemoteWorkspaceIdentityKind::Docker);
        assert_eq!(parsed.workspace_path, "/data");
    }

    #[test]
    fn ssh_username_with_colon_is_preserved() {
        // The third SSH authority segment terminates at ":/" before the path, so a username
        // containing ":" does not break parsing.
        let ssh = "remote:ssh:host:22:user:tenant:/opt/work";
        let parsed = parse_remote_workspace_identity(ssh).expect("parse ssh colon user");
        assert_eq!(parsed.kind, RemoteWorkspaceIdentityKind::Ssh);
        assert_eq!(parsed.workspace_path, "/opt/work");
    }

    #[test]
    fn wsl_optional_user_segment_is_disambiguated_by_path_prefix() {
        let with_user = "remote:wsl:Ubuntu:me:/home/me/proj";
        let parsed = parse_remote_workspace_identity(with_user).expect("parse wsl user");
        assert_eq!(parsed.workspace_path, "/home/me/proj");

        let legacy_no_user = "remote:wsl:Ubuntu:/home/me/proj";
        let parsed = parse_remote_workspace_identity(legacy_no_user).expect("parse wsl no user");
        assert_eq!(parsed.workspace_path, "/home/me/proj");
    }

    #[test]
    fn non_remote_and_malformed_identities_are_rejected() {
        assert_eq!(parse_remote_workspace_identity("/local/path"), None);
        assert_eq!(parse_remote_workspace_identity("remote:unknown:x:/p"), None);
        assert_eq!(parse_remote_workspace_identity("remote:server:srv-1:not-a-path"), None);
        assert!(!is_remote_workspace_identity("remote:server:srv-1:not-a-path"));
        assert!(is_remote_workspace_identity("remote:server:srv-1:/p"));
    }

    #[test]
    fn build_identity_for_each_target_kind() {
        let ssh = build_remote_workspace_identity(
            "/opt/work",
            &RemoteTarget::Ssh {
                host: "Host".into(),
                port: None,
                username: "u".into(),
            },
        )
        .unwrap();
        assert_eq!(ssh, "remote:ssh:host:22:u:/opt/work");

        let wsl_no_user = build_remote_workspace_identity(
            "/p",
            &RemoteTarget::Wsl { distro: None, user: None },
        )
        .unwrap();
        assert_eq!(wsl_no_user, "remote:wsl:default:/p");

        let server_from_url = build_remote_workspace_identity(
            "/p",
            &RemoteTarget::Server {
                server_id: None,
                name: None,
                url: Some("https://my.host:9000/api".into()),
            },
        )
        .unwrap();
        // The URL host (host:port) feeds the identity-safe normalizer, which maps ":" → "-".
        assert_eq!(server_from_url, "remote:server:my.host-9000:/p");
    }
}
