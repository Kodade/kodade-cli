use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use anyhow::{bail, Context, Result};
use sha2::Digest;
use tokio::{net::UnixStream, process::Command};

use crate::cli;
use crate::update;

const INSTALL_HINT: &str =
    "curl -fsSL https://raw.githubusercontent.com/Kodade/kodade-cli/main/install.sh | sh";

const TUNNEL_TIMEOUT: Duration = Duration::from_secs(10);
const REMOTE_INSTALL: &str = "\"$HOME/.local/bin/kodade-cli\"";

pub struct Tunnel {
    child: tokio::process::Child,
    _endpoint: ForwardPath,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

pub async fn resolve_socket(cli: &cli::Cli) -> Result<(PathBuf, Option<Tunnel>)> {
    match cli.remote.as_deref() {
        None => Ok((
            cli.socket
                .clone()
                .unwrap_or_else(|| kodade_cli_daemon::socket_path(&cli.session)),
            None,
        )),
        Some(host) => {
            let (socket, tunnel) = connect_endpoint(host, &cli.session).await?;
            Ok((socket, Some(tunnel)))
        }
    }
}

const SUN_PATH_MIN_BYTES: usize = 104;
const SSH_CONTROL_HASH_BYTES: usize = 40;
const SSH_CONTROL_NAME_AND_TEMP_SUFFIX_BYTES: usize = 29;
const MAX_RUNTIME_DIR_BYTES: usize =
    SUN_PATH_MIN_BYTES - SSH_CONTROL_HASH_BYTES - SSH_CONTROL_NAME_AND_TEMP_SUFFIX_BYTES;

fn runtime_dir() -> PathBuf {
    let normal = kodade_cli_daemon::socket_path("default")
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("ssh");
    runtime_dir_for(normal)
}

fn runtime_dir_for(normal: PathBuf) -> PathBuf {
    if normal.as_os_str().len() <= MAX_RUNTIME_DIR_BYTES {
        normal
    } else {
        let uid = unsafe { libc::geteuid() };
        PathBuf::from(format!("/tmp/kodade-ssh-{uid}"))
    }
}

fn ensure_runtime_dir() -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let path = runtime_dir();
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&path)?;
    let metadata = std::fs::symlink_metadata(&path)?;
    if !metadata.is_dir()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.permissions().mode() & 0o077 != 0
    {
        bail!(
            "SSH runtime directory {} must be owned by you with mode 700",
            path.display()
        );
    }
    Ok(())
}

static FORWARD_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct ForwardPath(PathBuf);

impl ForwardPath {
    fn allocate(host: &str, session: &str) -> Result<Self> {
        ensure_runtime_dir()?;
        for _ in 0..100 {
            let path = local_socket_path(host, session);
            let directory = path.parent().expect("socket directory");
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(directory) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error).context("reserve SSH forwarding directory"),
            }
        }
        bail!("could not reserve an SSH forwarding socket")
    }
}

impl Drop for ForwardPath {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        if let Some(parent) = self.0.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }
}

fn local_socket_path(_host: &str, _session: &str) -> PathBuf {
    let sequence = FORWARD_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    runtime_dir()
        .join(format!("remote-{}-{sequence}", std::process::id()))
        .join("s.sock")
}

fn remote_word(word: &str) -> String {
    if !word.is_empty()
        && word
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || b"_./:@%+-".contains(&ch))
    {
        word.into()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

pub(crate) fn validate_host(host: &str) -> Result<()> {
    if host.is_empty()
        || host.starts_with('-')
        || host.chars().any(|ch| ch.is_whitespace() || ch.is_control())
    {
        bail!("invalid SSH target: use an SSH host alias or USER@HOST");
    }
    Ok(())
}

fn control_path() -> PathBuf {
    runtime_dir().join("cm-%C")
}

fn control_opts(control_path: &str) -> Vec<String> {
    vec![
        "-o".into(),
        "BatchMode=yes".into(),
        "-o".into(),
        "ConnectTimeout=10".into(),
        "-o".into(),
        "ControlMaster=auto".into(),
        "-o".into(),
        format!("ControlPath={control_path}"),
        "-o".into(),
        "ControlPersist=60".into(),
    ]
}

pub fn version_args(control_path: &str, host: &str) -> Vec<String> {
    let mut args = control_opts(control_path);
    args.push(host.to_string());
    args.push(remote_binary_command(&["--version"]));
    args
}

fn remote_binary_command(args: &[&str]) -> String {
    let args = args
        .iter()
        .map(|arg| remote_word(arg))
        .collect::<Vec<_>>()
        .join(" ");
    format!("if [ -x {REMOTE_INSTALL} ]; then exec {REMOTE_INSTALL} {args}; else exec kodade-cli {args}; fi")
}

pub fn socket_path_args(control_path: &str, host: &str, session: &str) -> Vec<String> {
    let mut args = control_opts(control_path);
    args.push(host.to_string());
    args.push(remote_binary_command(&["session", "path", "-s", session]));
    args
}

pub fn start_daemon_args(control_path: &str, host: &str, session: &str) -> Vec<String> {
    let mut args = control_opts(control_path);
    args.push(host.to_string());
    args.push(format!(
        "nohup sh -c {} </dev/null >/dev/null 2>&1 &",
        remote_word(&remote_binary_command(&["daemon", session])),
    ));
    args
}

pub fn tunnel_args(control_path: &str, host: &str, local: &str, remote: &str) -> Vec<String> {
    let mut args = vec![
        "-N".to_string(),
        "-L".to_string(),
        format!("{local}:{remote}"),
        "-o".into(),
        "ExitOnForwardFailure=yes".into(),
    ];
    args.extend(control_opts(control_path));
    args.push(host.to_string());
    args
}

pub fn run_args(control_path: &str, host: &str, remote_args: &[&str]) -> Vec<String> {
    let mut args = control_opts(control_path);
    args.push(host.to_string());
    args.push(remote_binary_command(remote_args));
    args
}

fn probe_args(control_path: &str, host: &str) -> Vec<String> {
    let mut args = control_opts(control_path);
    args.push(host.into());
    args.push("uname -s; uname -m; if [ -x \"$HOME/.local/bin/kodade-cli\" ]; then printf '%s\\n' \"$HOME/.local/bin/kodade-cli\"; else command -v kodade-cli || true; fi".into());
    args
}

fn upload_args(
    control_path: &str,
    host: &str,
    expected_bytes: usize,
    expected_sha256: &str,
    expected_version: &str,
) -> Vec<String> {
    let mut args = control_opts(control_path);
    args.push(host.into());
    args.push(format!(
        "set -eu; umask 077; dest=\"$HOME/.local/bin/kodade-cli\"; dir=\"${{dest%/*}}\"; mkdir -p \"$dir\"; tmp=$(mktemp \"$dir/.kodade-cli.XXXXXX\"); trap 'rm -f \"$tmp\"' EXIT HUP INT TERM; cat >\"$tmp\"; bytes=$(wc -c <\"$tmp\" | tr -d '[:space:]'); [ \"$bytes\" = \"{expected_bytes}\" ]; if command -v sha256sum >/dev/null 2>&1; then actual=$(sha256sum \"$tmp\" | awk '{{print $1}}'); else actual=$(shasum -a 256 \"$tmp\" | awk '{{print $1}}'); fi; [ \"$actual\" = \"{expected_sha256}\" ]; chmod 755 \"$tmp\"; LC_ALL=C \"$tmp\" --version | grep -Fx \"kodade-cli {expected_version}\" >/dev/null; mv -f \"$tmp\" \"$dest\"; trap - EXIT"
    ));
    args
}

pub async fn prepare_machine(host: &str, install: bool) -> Result<()> {
    prepare_machine_with_fetch(host, install, update::fetch).await
}

async fn prepare_machine_with_fetch<F>(host: &str, install: bool, fetch: F) -> Result<()>
where
    F: Fn(&str) -> Result<Vec<u8>>,
{
    validate_host(host)?;
    ensure_runtime_dir()?;
    let control = control_path().to_string_lossy().into_owned();
    let probe = ssh_output(&probe_args(&control, host)).await?;
    if !probe.status.success() {
        bail!(
            "could not probe {host}: {}",
            String::from_utf8_lossy(&probe.stderr).trim()
        );
    }
    let lines = String::from_utf8_lossy(&probe.stdout);
    let mut fields = lines.lines();
    let os = fields
        .next()
        .context("remote probe did not report an operating system")?;
    let arch = fields
        .next()
        .context("remote probe did not report an architecture")?;
    let version = ssh_output(&version_args(&control, host)).await?;
    if version.status.success() && remote_version_is_compatible(&version.stdout) {
        return Ok(());
    }
    if !install {
        bail!("{host} has no compatible kodade-cli; run `kodade-cli machine prepare {host} --install` (or add with --install)");
    }
    let (binary, release_version) = verified_release_binary(os, arch, fetch)?;
    let expected_sha256 = format!("{:x}", sha2::Sha256::digest(&binary));
    upload_binary(
        &control,
        host,
        &binary,
        &expected_sha256,
        &release_version,
        Duration::from_secs(45),
    )
    .await?;
    let installed = ssh_output(&version_args(&control, host)).await?;
    if !installed.status.success() || !remote_version_is_compatible(&installed.stdout) {
        bail!("remote install on {host} did not produce a compatible kodade-cli");
    }
    Ok(())
}

fn verified_release_binary<F>(os: &str, arch: &str, fetch: F) -> Result<(Vec<u8>, String)>
where
    F: Fn(&str) -> Result<Vec<u8>>,
{
    let metadata = String::from_utf8(fetch(update::metadata_url("stable"))?)?;
    let release = update::select_release("stable", &metadata)?;
    let version = release.tag_name.trim_start_matches('v').to_owned();
    if version != env!("CARGO_PKG_VERSION") {
        bail!(
            "published release {} does not match local kodade-cli {}",
            release.tag_name,
            env!("CARGO_PKG_VERSION")
        );
    }
    let asset = update::platform_asset_for(&version, os_to_target(os)?, arch_to_target(arch)?)?;
    let sums = String::from_utf8(fetch(update::release_asset_url(&release, "SHA256SUMS")?)?)?;
    let archive_url = update::release_asset_url(&release, &asset)
        .with_context(|| format!("published release is missing {asset}"))?;
    let archive = fetch(archive_url)?;
    Ok((
        update::verified_binary(&archive, &update::checksum(&sums, &asset)?)?,
        version,
    ))
}

async fn upload_binary(
    control: &str,
    host: &str,
    binary: &[u8],
    expected_sha256: &str,
    expected_version: &str,
    deadline: Duration,
) -> Result<()> {
    let child = Command::new("ssh")
        .args(upload_args(
            control,
            host,
            binary.len(),
            expected_sha256,
            expected_version,
        ))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("start remote install")?;
    upload_to_child(child, binary, deadline, host).await
}

async fn upload_to_child(
    mut child: tokio::process::Child,
    binary: &[u8],
    deadline: Duration,
    host: &str,
) -> Result<()> {
    use tokio::io::AsyncWriteExt;
    let mut stdin = child
        .stdin
        .take()
        .context("remote install stdin unavailable")?;
    let write = async move {
        stdin
            .write_all(binary)
            .await
            .context("upload verified remote binary")?;
        drop(stdin);
        Ok::<_, anyhow::Error>(())
    };
    let wait = async move {
        child
            .wait_with_output()
            .await
            .context("wait for remote install")
    };
    let (_, output) = tokio::time::timeout(deadline, async { tokio::try_join!(write, wait) })
        .await
        .context("remote install timed out")??;
    if !output.status.success() {
        bail!(
            "remote install failed on {host}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

fn remote_version_is_compatible(stdout: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(stdout) else {
        return false;
    };
    let Some(remote) = text.trim().strip_prefix("kodade-cli ") else {
        return false;
    };
    let Ok(remote) = semver::Version::parse(remote) else {
        return false;
    };
    let local =
        semver::Version::parse(env!("CARGO_PKG_VERSION")).expect("package version is semver");
    remote == local
}

fn os_to_target(value: &str) -> Result<&'static str> {
    match value {
        "Linux" => Ok("linux"),
        "Darwin" => Ok("macos"),
        windows if is_windows_uname(windows) => bail!(update::WINDOWS_UNSUPPORTED),
        _ => bail!("remote OS {value:?} has no standalone preparation artifact"),
    }
}
fn is_windows_uname(value: &str) -> bool {
    ["Windows", "MINGW", "MSYS", "CYGWIN"]
        .iter()
        .any(|prefix| value.starts_with(prefix))
}

fn arch_to_target(value: &str) -> Result<&'static str> {
    match value {
        "x86_64" | "amd64" => Ok("x86_64"),
        "aarch64" | "arm64" => Ok("aarch64"),
        _ => bail!("remote architecture {value:?} has no standalone preparation artifact"),
    }
}

async fn ssh_output(args: &[String]) -> Result<std::process::Output> {
    tokio::time::timeout(
        Duration::from_secs(30),
        Command::new("ssh")
            .args(args)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .context("SSH command timed out after 30s")?
    .context("run ssh")
}

fn check_daemon_start(host: &str, start: &std::process::Output) -> Result<()> {
    if start.status.success() {
        return Ok(());
    }
    bail!(
        "could not start the kodade-cli daemon on {host} ({}): {}",
        start.status,
        String::from_utf8_lossy(&start.stderr).trim()
    )
}

pub async fn connect_endpoint(host: &str, session: &str) -> Result<(PathBuf, Tunnel)> {
    validate_host(host)?;
    crate::cli::session_name(session).map_err(anyhow::Error::msg)?;
    ensure_runtime_dir()?;
    let control = control_path();
    let control = control.to_string_lossy().to_string();

    let probe = ssh_output(&version_args(&control, host)).await?;
    if !probe.status.success() {
        bail!(
            "could not run kodade-cli on {host}: {}\nIf it is missing, install it there with:\n    {INSTALL_HINT}",
            String::from_utf8_lossy(&probe.stderr).trim()
        );
    }

    let start = ssh_output(&start_daemon_args(&control, host, session)).await?;
    check_daemon_start(host, &start)?;

    let path_out = ssh_output(&socket_path_args(&control, host, session)).await?;
    if !path_out.status.success() {
        bail!("could not read the remote socket path from {host}");
    }
    let remote_socket = String::from_utf8_lossy(&path_out.stdout).trim().to_string();
    if !remote_socket.starts_with('/') || remote_socket.contains(['\n', '\r', ':']) {
        bail!("{host} returned an invalid Unix socket path");
    }

    let endpoint = ForwardPath::allocate(host, session)?;
    let local_socket = endpoint.0.clone();
    let child = Command::new("ssh")
        .args(tunnel_args(
            &control,
            host,
            &local_socket.to_string_lossy(),
            &remote_socket,
        ))
        .stdin(Stdio::null())
        .spawn()
        .context("start ssh tunnel")?;
    let mut tunnel = Tunnel {
        child,
        _endpoint: endpoint,
    };

    let deadline = Instant::now() + TUNNEL_TIMEOUT;
    loop {
        if UnixStream::connect(&local_socket).await.is_ok() {
            return Ok((local_socket, tunnel));
        }
        if let Some(status) = tunnel.child.try_wait()? {
            bail!("SSH tunnel to {host} exited with {status}");
        }
        if Instant::now() >= deadline {
            bail!(
                "timed out waiting for the SSH tunnel to {host} (socket {})",
                local_socket.display()
            );
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

pub async fn run_session(host: &str, session: &str, command: &cli::SessionCommand) -> Result<()> {
    validate_host(host)?;
    crate::cli::session_name(session).map_err(anyhow::Error::msg)?;
    ensure_runtime_dir()?;
    let control = control_path();
    let control = control.to_string_lossy().to_string();
    let (remote_args, prefix): (Vec<&str>, bool) = match command {
        cli::SessionCommand::Path => (vec!["session", "path", "-s", session], false),
        cli::SessionCommand::Ls { json } => {
            let mut args = vec!["session", "ls"];
            if *json {
                args.push("--json");
            }
            (args, !json)
        }
        cli::SessionCommand::Kill { name } => {
            let mut args = vec!["session", "kill"];
            if let Some(name) = name {
                args.push(name);
            }
            args.extend(["-s", session]);
            (args, false)
        }
        cli::SessionCommand::Rename { name } => {
            (vec!["session", "rename", name, "-s", session], false)
        }
        cli::SessionCommand::Upgrade { binary } => {
            if binary.is_some() {
                bail!("--binary is only supported for a local daemon upgrade");
            }
            (vec!["session", "upgrade", "-s", session], false)
        }
    };
    let output = ssh_output(&run_args(&control, host, &remote_args)).await?;
    if !output.status.success() {
        bail!(
            "remote `session` command on {host} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        if prefix {
            println!("{host}:{line}");
        } else {
            println!("{line}");
        }
    }
    Ok(())
}

pub async fn run_doctor(host: &str, session: &str, json: bool) -> Result<()> {
    validate_host(host)?;
    ensure_runtime_dir()?;
    let control = control_path().to_string_lossy().into_owned();
    let mut args = vec!["doctor", "-s", session];
    if json {
        args.push("--json");
    }
    let output = ssh_output(&run_args(&control, host, &args)).await?;
    use std::io::Write;
    std::io::stdout().write_all(&output.stdout)?;
    std::io::stderr().write_all(&output.stderr)?;
    if !output.status.success() {
        bail!("remote diagnostics failed on {host}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn upload_test_child(command: &str) -> tokio::process::Child {
        Command::new("sh")
            .args(["-c", command])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap()
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn remote_upload_deadline_includes_a_peer_that_never_reads() {
        let child = upload_test_child("exec sleep 30");
        let start = std::time::Instant::now();
        let error = upload_to_child(
            child,
            &vec![0; 2 * 1024 * 1024],
            Duration::from_millis(100),
            "fixture",
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("timed out"), "{error:#}");
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn remote_upload_drains_stderr_before_the_peer_reads_stdin() {
        let child =
            upload_test_child("dd if=/dev/zero bs=65536 count=8 1>&2 2>/dev/null; cat >/dev/null");
        upload_to_child(
            child,
            &vec![0; 2 * 1024 * 1024],
            Duration::from_secs(5),
            "fixture",
        )
        .await
        .unwrap();
    }

    #[test]
    fn runtime_dir_limit_leaves_room_for_the_ssh_control_path() {
        let at_limit = PathBuf::from("a".repeat(MAX_RUNTIME_DIR_BYTES));
        assert_eq!(runtime_dir_for(at_limit.clone()), at_limit);
        let over_limit = PathBuf::from("a".repeat(MAX_RUNTIME_DIR_BYTES + 1));
        assert!(runtime_dir_for(over_limit)
            .to_string_lossy()
            .starts_with("/tmp/kodade-ssh-"));
    }

    #[cfg(unix)]
    fn finished(code: i32, stderr: &str) -> std::process::Output {
        use std::os::unix::process::ExitStatusExt;
        std::process::Output {
            status: std::process::ExitStatus::from_raw(code << 8),
            stdout: Vec::new(),
            stderr: stderr.as_bytes().to_vec(),
        }
    }

    #[cfg(unix)]
    #[test]
    fn daemon_start_failure_surfaces_but_a_running_session_succeeds() {
        assert!(check_daemon_start("host", &finished(0, "")).is_ok());
        let error = check_daemon_start("host", &finished(255, "permission denied")).unwrap_err();
        let text = error.to_string();
        assert!(text.contains("host"), "{text}");
        assert!(text.contains("permission denied"), "{text}");
    }

    #[test]
    fn concurrent_tunnels_never_share_a_local_socket() {
        assert_ne!(
            local_socket_path("user@host", "work"),
            local_socket_path("user@host", "work")
        );
    }

    #[test]
    fn remote_shell_preserves_session_arguments_literally() {
        let session = "work; printf injected";
        let args = socket_path_args("/tmp/cm-%C", "host", session);
        let remote = &args[args.iter().position(|arg| arg == "host").unwrap() + 1..];
        let rendered = remote.join(" ");
        assert!(rendered.contains("'work; printf injected'"), "{rendered}");
    }

    #[test]
    fn command_builders_carry_control_options_and_targets() {
        let cp = "/run/kodade-cli/cm-%C";
        let host = "user@host";

        let version = version_args(cp, host);
        assert_eq!(
            version,
            vec![
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=10",
                "-o",
                "ControlMaster=auto",
                "-o",
                "ControlPath=/run/kodade-cli/cm-%C",
                "-o",
                "ControlPersist=60",
                "user@host",
                "if [ -x \"$HOME/.local/bin/kodade-cli\" ]; then exec \"$HOME/.local/bin/kodade-cli\" --version; else exec kodade-cli --version; fi",
            ]
        );

        assert_eq!(
            socket_path_args(cp, host, "work")
                .last()
                .map(String::as_str),
            Some("if [ -x \"$HOME/.local/bin/kodade-cli\" ]; then exec \"$HOME/.local/bin/kodade-cli\" session path -s work; else exec kodade-cli session path -s work; fi")
        );
        assert!(socket_path_args(cp, host, "work")
            .last()
            .unwrap()
            .contains("session path"));

        let start = start_daemon_args(cp, host, "work");
        assert!(start.last().unwrap().contains("nohup sh -c"));
        assert!(start.last().unwrap().ends_with("2>&1 &"));

        let tunnel = tunnel_args(cp, host, "/tmp/local.sock", "/run/remote.sock");
        assert_eq!(tunnel[0], "-N");
        assert_eq!(tunnel[1], "-L");
        assert_eq!(tunnel[2], "/tmp/local.sock:/run/remote.sock");
        assert_eq!(tunnel.last().map(String::as_str), Some("user@host"));

        let run = run_args(cp, host, &["session", "ls"]);
        assert!(run.last().unwrap().contains("kodade-cli session ls"));
    }

    #[test]
    fn remote_install_upload_is_staged_and_never_touches_system_paths() {
        let command = upload_args("/tmp/cm-%C", "buildbox", 42, &"a".repeat(64), "0.2.1")
            .last()
            .unwrap()
            .clone();
        assert!(command.contains("dest=\"$HOME/.local/bin/kodade-cli\""));
        assert!(command.contains("mktemp \"$dir/.kodade-cli.XXXXXX\""));
        assert!(command.contains("[ \"$bytes\" = \"42\" ]"));
        assert!(command.contains("[ \"$actual\" = \""));
        assert!(command.contains("chmod 755 \"$tmp\""));
        assert!(command.contains("mv -f \"$tmp\" \"$dest\""));
        assert!(command.contains("--version | grep -Fx \"kodade-cli 0.2.1\""));
        assert!(!command.contains("/usr/bin"));
    }

    #[test]
    fn remote_platform_probe_accepts_released_unix_names() {
        assert_eq!(os_to_target("Linux").unwrap(), "linux");
        assert_eq!(arch_to_target("arm64").unwrap(), "aarch64");
        assert!(os_to_target("FreeBSD").is_err());
        for windows in [
            "Windows_NT",
            "MINGW64_NT-10.0",
            "MSYS_NT-10.0",
            "CYGWIN_NT-10.0",
        ] {
            let error = os_to_target(windows).unwrap_err();
            assert_eq!(error.to_string(), update::WINDOWS_UNSUPPORTED);
        }
        assert!(arch_to_target("riscv64").is_err());
    }

    #[test]
    fn remote_version_requires_exact_local_cli_version() {
        let local = env!("CARGO_PKG_VERSION");
        assert!(remote_version_is_compatible(
            format!("kodade-cli {local}\n").as_bytes()
        ));
        assert!(!remote_version_is_compatible(b"foreign-tool 0.2.1\n"));
        assert!(!remote_version_is_compatible(
            format!("kodade-cli {local}\nextra output\n").as_bytes()
        ));
        assert!(!remote_version_is_compatible(b"kodade-cli unparseable\n"));
    }

    #[test]
    fn fixture_release_version_mismatch_stops_before_artifact_fetch() {
        use std::cell::Cell;

        let other = if env!("CARGO_PKG_VERSION") == "0.0.0" {
            "0.0.1"
        } else {
            "0.0.0"
        };
        let calls = Cell::new(0);
        let error = verified_release_binary("Linux", "x86_64", |url| {
            calls.set(calls.get() + 1);
            assert_eq!(url, update::metadata_url("stable"));
            Ok(format!(r#"{{"tag_name":"v{other}"}}"#).into_bytes())
        })
        .unwrap_err();
        assert!(error
            .to_string()
            .contains("does not match local kodade-cli"));
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn fixture_download_rejects_a_bad_checksum_before_remote_upload() {
        let version = env!("CARGO_PKG_VERSION");
        let archive = format!("kodade-cli-{version}-x86_64-unknown-linux-gnu.tar.gz");
        let metadata = format!(
            r#"{{"tag_name":"v{version}","assets":[{{"name":"SHA256SUMS","browser_download_url":"sums"}},{{"name":"{archive}","browser_download_url":"archive"}}]}}"#
        );
        let error = verified_release_binary("Linux", "x86_64", |url| match url {
            "https://api.github.com/repos/Kodade/kodade-cli/releases/latest" => {
                Ok(metadata.as_bytes().to_vec())
            }
            "sums" => Ok(format!("{}  {archive}\n", "0".repeat(64),).into_bytes()),
            "archive" => Ok(b"fixture archive".to_vec()),
            _ => bail!("unexpected fixture URL {url}"),
        })
        .unwrap_err();
        assert!(error.to_string().contains("checksum mismatch"));
    }

    #[test]
    fn local_socket_path_is_host_and_session_scoped() {
        let a = local_socket_path("user@host", "work");
        let b = local_socket_path("user@host", "other");
        let c = local_socket_path("root@box:22", "work");
        assert_ne!(a, b);
        assert_ne!(a, c);
        let name = c.file_name().unwrap().to_string_lossy().into_owned();
        assert!(!name.contains('@'));
        assert!(!name.contains(':'));
        assert_eq!(name, "s.sock");
        assert!(c
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("remote-"));
    }
}
