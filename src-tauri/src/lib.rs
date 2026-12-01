mod inspect;
mod inspect_setup;
mod k8s_manage;
mod k8s_secret;
use serde::{Deserialize, Serialize};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::sync::Mutex;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager};

const KEYRING_SERVICE: &str = "manager-account";
/// Repo GitHub chứa các bản phát hành (Releases) của app
const UPDATE_REPO: &str = "namntdev03/manager-account";

// ───────────────────────── Kiểu dữ liệu ─────────────────────────

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Profile {
    id: String,
    name: String,
    host: String,
    user_name: String,
    user_email: String,
    /// "ssh" hoặc "token"
    auth: String,
    /// username đăng nhập (chế độ token)
    #[serde(default)]
    login: String,
    #[serde(default)]
    ssh_key_path: String,
    /// token đã được lưu trong keychain của hệ điều hành
    #[serde(default)]
    has_token: bool,
    /// SSH: passphrase của private key đã được lưu trong keychain
    #[serde(default)]
    has_passphrase: bool,
    /// "git" (mặc định) hoặc "npm"
    #[serde(default = "default_kind")]
    kind: String,
    /// npm: URL registry, ví dụ https://registry.npmjs.org/
    #[serde(default)]
    registry: String,
    /// npm: scope tuỳ chọn, ví dụ @congty (trống = registry mặc định)
    #[serde(default)]
    scope: String,
    /// Kubernetes: môi trường "prod" / "staging" / "dev" (trống = không đánh dấu)
    #[serde(default)]
    env: String,
    /// Kubernetes: tên context hiện tại trong kubeconfig
    #[serde(default)]
    context: String,
    /// ArgoCD / Harbor: bỏ qua xác thực chứng chỉ TLS (cluster dùng chứng chỉ tự ký)
    #[serde(default)]
    insecure: bool,
}

fn default_kind() -> String {
    "git".to_string()
}

#[derive(Deserialize)]
struct ProfileInput {
    id: Option<String>,
    name: String,
    host: String,
    user_name: String,
    user_email: String,
    auth: String,
    login: Option<String>,
    ssh_key_path: Option<String>,
    ssh_private_key: Option<String>,
    token: Option<String>,
    kind: Option<String>,
    registry: Option<String>,
    scope: Option<String>,
    /// Kubernetes: nội dung kubeconfig (trống = giữ nguyên) và môi trường
    kubeconfig: Option<String>,
    env: Option<String>,
    insecure: Option<bool>,
    /// SSH: passphrase của key (trống = giữ nguyên)
    passphrase: Option<String>,
    /// SSH: xoá passphrase đã lưu
    clear_passphrase: Option<bool>,
}

#[derive(Serialize)]
struct Current {
    git_version: String,
    name: String,
    email: String,
    ssh_command: String,
    credential_users: Vec<String>,
    remotes: Vec<String>,
    /// các tài khoản đang hoạt động (mỗi nền tảng có thể có một)
    active_ids: Vec<String>,
    /// chế độ repo nhưng repo chưa có user.name/email riêng (đang kế thừa cấu hình toàn máy)
    inherited: bool,
}

#[derive(Serialize)]
struct TestResult {
    ok: bool,
    message: String,
}

#[derive(Serialize)]
struct UpdateInfo {
    current: String,
    latest: String,
    has_update: bool,
    none_published: bool,
    url: String,
    notes: String,
}

struct Out {
    ok: bool,
    stdout: String,
    stderr: String,
}

// ───────────────────────── Chạy lệnh ─────────────────────────

fn new_cmd(program: &str) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(unix)]
    {
        // App mở từ Finder/menu thường có PATH rất ngắn
        let p = std::env::var("PATH").unwrap_or_default();
        c.env("PATH", format!("/opt/homebrew/bin:/usr/local/bin:{p}"));
    }
    c.env("GIT_TERMINAL_PROMPT", "0");
    c
}

fn run_cmd(mut c: Command, stdin: Option<&str>) -> Result<Out, String> {
    let prog = c.get_program().to_string_lossy().to_string();
    c.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("Không tìm thấy lệnh `{prog}`. Hãy cài đặt rồi thử lại.")
        } else {
            format!("Không chạy được `{prog}`: {e}")
        }
    })?;
    if let Some(s) = stdin {
        if let Some(mut si) = child.stdin.take() {
            let _ = si.write_all(s.as_bytes());
        }
    }
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    Ok(Out {
        ok: o.status.success(),
        stdout: String::from_utf8_lossy(&o.stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&o.stderr).trim().to_string(),
    })
}

fn git(repo: Option<&str>, args: &[&str], stdin: Option<&str>) -> Result<Out, String> {
    let mut c = new_cmd("git");
    if let Some(r) = repo {
        c.arg("-C").arg(r);
    }
    c.args(args);
    run_cmd(c, stdin)
}

fn git_ok(repo: Option<&str>, args: &[&str], stdin: Option<&str>) -> Result<Out, String> {
    let o = git(repo, args, stdin)?;
    if o.ok {
        Ok(o)
    } else if o.stderr.is_empty() {
        Err(o.stdout)
    } else {
        Err(o.stderr)
    }
}

// ───────────────────────── Tiện ích ─────────────────────────

fn home() -> String {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default()
}

fn expand(p: &str) -> String {
    let p = p.trim();
    if p == "~" {
        home()
    } else if let Some(r) = p.strip_prefix("~/") {
        format!("{}/{}", home(), r)
    } else {
        p.to_string()
    }
}

fn new_id() -> String {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("p{:x}", n)
}

fn norm_host(h: &str) -> String {
    let mut s = h.trim().to_lowercase();
    for p in ["https://", "http://", "ssh://", "git@"] {
        let t = s.strip_prefix(p).map(|r| r.to_string());
        if let Some(t) = t {
            s = t;
        }
    }
    s.trim_end_matches('/').to_string()
}

/// Ẩn mật khẩu/token nếu nằm trong URL (https://user:token@host/...)
fn mask(s: &str) -> String {
    if let Some(i) = s.find("://") {
        let rest = &s[i + 3..];
        if let Some(at) = rest.find('@') {
            let slash = rest.find('/').unwrap_or(rest.len());
            if at < slash {
                return format!("{}://***@{}", &s[..i], &rest[at + 1..]);
            }
        }
    }
    s.to_string()
}

fn ssh_command(key_path: &str) -> String {
    let p = expand(key_path).replace('\\', "/");
    format!("ssh -i '{}' -o IdentitiesOnly=yes", p.replace('\'', "'\\''"))
}

fn entry(id: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, id).map_err(|e| format!("Lỗi keychain: {e}"))
}

// ───────────────────────── npm registry (.npmrc) ─────────────────────────

/// "registry.company.com/npm" -> "https://registry.company.com/npm/"
fn norm_registry(r: &str) -> String {
    let mut s = r.trim().to_string();
    if !s.contains("://") {
        s = format!("https://{s}");
    }
    format!("{}/", s.trim_end_matches('/'))
}

/// "https://npm.pkg.github.com/" -> "npm.pkg.github.com"
fn registry_host(reg: &str) -> String {
    let s = reg.split("://").nth(1).unwrap_or(reg);
    s.split('/').next().unwrap_or("").to_lowercase()
}

/// khoá xác thực trong .npmrc: //npm.pkg.github.com/:_authToken
fn npm_auth_key(reg: &str) -> String {
    let s = reg.split("://").nth(1).unwrap_or(reg);
    format!("//{}:_authToken", s.trim_end_matches('/').to_string() + "/")
}

fn npmrc_path(repo: Option<&str>) -> PathBuf {
    match repo {
        Some(r) => PathBuf::from(r).join(".npmrc"),
        None => PathBuf::from(expand("~/.npmrc")),
    }
}

fn npmrc_get(path: &PathBuf, key: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                return Some(v.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}

/// Đặt một khoá trong .npmrc, giữ nguyên các dòng khác. Quyền 600 trên macOS/Linux.
fn npmrc_set(path: &PathBuf, key: &str, val: &str) -> Result<(), String> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut out: Vec<String> = vec![];
    let mut done = false;
    for line in text.lines() {
        let is_key = line.split_once('=').map(|(k, _)| k.trim() == key).unwrap_or(false);
        if is_key {
            if !done {
                out.push(format!("{key}={val}"));
                done = true;
            }
        } else {
            out.push(line.to_string());
        }
    }
    if !done {
        out.push(format!("{key}={val}"));
    }
    let mut body = out.join("\n");
    body.push('\n');
    fs::write(path, body).map_err(|e| format!("Không ghi được {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

// ───────────────────────── Tài khoản SSH & SSH host ─────────────────────────

/// Chỉ cho phép ký tự an toàn (chữ, số, . _ - :) và không bắt đầu bằng '-', để không bị
/// hiểu nhầm thành tuỳ chọn của ssh hay chèn lệnh vào shell.
/// Tên mục keychain riêng cho passphrase của key SSH.
fn pp_key(id: &str) -> String {
    format!("{id}#passphrase")
}

fn valid_ident(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-:".contains(c))
}

fn save_ssh_profile(app: &tauri::AppHandle, input: ProfileInput) -> Result<Profile, String> {
    let mut list = load_profiles(app)?;
    let name = input.name.trim().to_string();
    let user = input.login.as_deref().map(str::trim).unwrap_or("").to_string();
    if name.is_empty() {
        return Err("Cần nhập tên hiển thị".into());
    }
    if !valid_ident(&user) {
        return Err("Username SSH không hợp lệ (chỉ gồm chữ, số, . _ -)".into());
    }
    let id = input.id.clone().filter(|s| !s.is_empty()).unwrap_or_else(new_id);
    let existing = list.iter().find(|p| p.id == id).cloned();

    let mut key_path = String::new();
    let pasted = input.ssh_private_key.as_deref().map(str::trim).unwrap_or("");
    if !pasted.is_empty() {
        key_path = write_key(app, &id, pasted)?;
    } else {
        let given = input.ssh_key_path.as_deref().map(str::trim).unwrap_or("");
        if !given.is_empty() {
            key_path = given.to_string();
        } else if let Some(e) = &existing {
            key_path = e.ssh_key_path.clone();
        }
    }
    if !key_path.is_empty() && !PathBuf::from(expand(&key_path)).exists() {
        return Err(format!("Không thấy file key: {}", expand(&key_path)));
    }

    // mật khẩu (tuỳ chọn): lưu trong keychain, để trống = giữ nguyên
    let pw = input.token.as_deref().map(str::trim).unwrap_or("");
    let mut has_pw = existing.as_ref().map(|e| e.has_token).unwrap_or(false);
    if !pw.is_empty() {
        entry(&id)?
            .set_password(pw)
            .map_err(|e| format!("Không lưu được mật khẩu vào keychain: {e}"))?;
        has_pw = true;
    }

    // passphrase của key (tuỳ chọn): lưu riêng trong keychain
    let pp = input.passphrase.as_deref().map(str::trim).unwrap_or("");
    let mut has_pp = existing.as_ref().map(|e| e.has_passphrase).unwrap_or(false);
    if input.clear_passphrase.unwrap_or(false) {
        if let Ok(e) = entry(&pp_key(&id)) {
            let _ = e.delete_credential();
        }
        has_pp = false;
    }
    if !pp.is_empty() {
        entry(&pp_key(&id))?
            .set_password(pp)
            .map_err(|e| format!("Không lưu được passphrase vào keychain: {e}"))?;
        has_pp = true;
    }

    let p = Profile {
        id: id.clone(),
        name,
        host: "ssh".to_string(),
        user_name: String::new(),
        user_email: String::new(),
        auth: "ssh".to_string(),
        login: user,
        ssh_key_path: key_path,
        has_token: has_pw,
        has_passphrase: has_pp,
        kind: "ssh".to_string(),
        registry: String::new(),
        scope: String::new(),
        env: String::new(),
        context: String::new(),
        insecure: false,
    };
    if let Some(i) = list.iter().position(|x| x.id == id) {
        list[i] = p.clone();
    } else {
        list.push(p.clone());
    }
    save_profiles(app, &list)?;
    Ok(p)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Host {
    id: String,
    name: String,
    address: String,
    #[serde(default = "default_port")]
    port: u16,
    #[serde(default)]
    note: String,
}

fn default_port() -> u16 {
    22
}

#[derive(Deserialize)]
struct HostInput {
    id: Option<String>,
    name: String,
    address: String,
    port: Option<u16>,
    note: Option<String>,
}

fn load_hosts(app: &tauri::AppHandle) -> Result<Vec<Host>, String> {
    let f = data_dir(app)?.join("hosts.json");
    if !f.exists() {
        return Ok(vec![]);
    }
    let s = fs::read_to_string(&f).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| format!("File hosts.json bị lỗi: {e}"))
}

fn save_hosts(app: &tauri::AppHandle, list: &[Host]) -> Result<(), String> {
    let f = data_dir(app)?.join("hosts.json");
    let s = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    fs::write(f, s).map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_hosts(app: tauri::AppHandle) -> Result<Vec<Host>, String> {
    load_hosts(&app)
}

#[tauri::command]
async fn save_host(app: tauri::AppHandle, input: HostInput) -> Result<Host, String> {
    let mut list = load_hosts(&app)?;
    let name = input.name.trim().to_string();
    let address = input.address.trim().to_string();
    if name.is_empty() || address.is_empty() {
        return Err("Cần nhập đủ: tên hiển thị và địa chỉ (IP hoặc domain)".into());
    }
    if !valid_ident(&address) {
        return Err("Địa chỉ không hợp lệ (chỉ gồm chữ, số, . - : _)".into());
    }
    let port = input.port.unwrap_or(22);
    if port == 0 {
        return Err("Port không hợp lệ".into());
    }
    let id = input.id.clone().filter(|s| !s.is_empty()).unwrap_or_else(new_id);
    let h = Host {
        id: id.clone(),
        name,
        address,
        port,
        note: input.note.as_deref().map(str::trim).unwrap_or("").to_string(),
    };
    if let Some(i) = list.iter().position(|x| x.id == id) {
        list[i] = h.clone();
    } else {
        list.push(h.clone());
    }
    save_hosts(&app, &list)?;
    Ok(h)
}

#[tauri::command]
async fn delete_host(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let mut list = load_hosts(&app)?;
    list.retain(|x| x.id != id);
    save_hosts(&app, &list)
}

/// Biến môi trường để ssh tự điền mật khẩu: chính app này đóng vai trò SSH_ASKPASS
/// (xem `askpass_mode`), mật khẩu đọc từ keychain lúc cần, không ghi ra file.
type SshEnv = Vec<(String, String)>;

fn ssh_args(h: &Host, acct: Option<&Profile>) -> Result<(Vec<String>, SshEnv), String> {
    let mut a: Vec<String> = vec![];
    let mut envs: SshEnv = vec![];
    let mut has_key = false;
    if let Some(p) = acct {
        if !p.ssh_key_path.trim().is_empty() {
            let k = expand(&p.ssh_key_path);
            if !PathBuf::from(&k).exists() {
                return Err(format!("Không thấy file key: {k}"));
            }
            a.extend(["-i".to_string(), k, "-o".to_string(), "IdentitiesOnly=yes".to_string()]);
            has_key = true;
        }
        if p.has_token || p.has_passphrase {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            envs.push(("SSH_ASKPASS".to_string(), exe.to_string_lossy().to_string()));
            envs.push(("SSH_ASKPASS_REQUIRE".to_string(), "force".to_string()));
            envs.push(("MA_ASKPASS_ID".to_string(), p.id.clone()));
            if p.has_token && !has_key {
                // chỉ dùng mật khẩu: bỏ qua các key trong ssh-agent để khỏi bị server từ chối vì thử quá nhiều key
                a.extend([
                    "-o".to_string(),
                    "PubkeyAuthentication=no".to_string(),
                    "-o".to_string(),
                    "PreferredAuthentications=password,keyboard-interactive".to_string(),
                ]);
            }
        }
    }
    a.extend(["-o".to_string(), "StrictHostKeyChecking=accept-new".to_string()]);
    if h.port != 22 {
        a.extend(["-p".to_string(), h.port.to_string()]);
    }
    let target = match acct {
        Some(p) if !p.login.is_empty() => format!("{}@{}", p.login, h.address),
        _ => h.address.clone(),
    };
    a.push(target);
    Ok((a, envs))
}

/// Khi ssh gọi lại app này như chương trình SSH_ASKPASS (có biến MA_ASKPASS_ID),
/// in mật khẩu lấy từ keychain ra stdout rồi thoát, không mở giao diện.
fn askpass_mode(id: &str) {
    let prompt = std::env::args().nth(1).unwrap_or_default().to_lowercase();
    // "Enter passphrase for key ..." -> passphrase của key; "user@host's password:" -> mật khẩu
    let key = if prompt.contains("passphrase") {
        pp_key(id)
    } else if prompt.contains("password") {
        id.to_string()
    } else {
        std::process::exit(1);
    };
    if let Ok(pw) = entry(&key).and_then(|e| e.get_password().map_err(|e| e.to_string())) {
        println!("{pw}");
        return;
    }
    std::process::exit(1);
}

// ───────────────────────── SFTP / quản lý file qua ssh ─────────────────────────

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Chạy một lệnh trên server qua `ssh` (dùng lại tài khoản/askpass như terminal).
/// stdin/stdout có thể nối thẳng với file cục bộ để upload/download.
fn remote_run(
    app: &tauri::AppHandle,
    host_id: &str,
    account_id: &str,
    cmd: &str,
    stdin: Option<std::process::Stdio>,
    stdout_path: Option<&str>,
) -> Result<Vec<u8>, String> {
    let hosts = load_hosts(app)?;
    let h = hosts
        .iter()
        .find(|x| x.id == host_id)
        .ok_or("Không tìm thấy SSH host này")?;
    let acct = if account_id.is_empty() { None } else { Some(find_profile(app, account_id)?) };
    let (mut args, envs) = ssh_args(h, acct.as_ref())?;
    if !acct.as_ref().map(|p| p.has_token || p.has_passphrase).unwrap_or(false) {
        // không có mật khẩu lưu: không có terminal để hỏi, nên không chờ nhập
        args.splice(0..0, ["-o".to_string(), "BatchMode=yes".to_string()]);
    }
    args.push(cmd.to_string());
    // new_cmd: trên Windows không bật cửa sổ console đen mỗi lần gọi ssh; trên macOS/Linux thêm PATH Homebrew
    let mut c = new_cmd("ssh");
    c.args(&args);
    for (k, v) in &envs {
        c.env(k, v);
    }
    c.stdin(stdin.unwrap_or_else(std::process::Stdio::null));
    c.stdout(match stdout_path {
        Some(f) => std::process::Stdio::from(
            std::fs::File::create(f).map_err(|e| format!("Không tạo được file {f}: {e}"))?,
        ),
        None => std::process::Stdio::piped(),
    });
    c.stderr(std::process::Stdio::piped());
    let out = c
        .output()
        .map_err(|e| format!("Không chạy được `ssh`: {e}. Hãy cài OpenSSH rồi thử lại."))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { "Lệnh trên server thất bại".to_string() } else { err });
    }
    Ok(out.stdout)
}

#[derive(Serialize)]
struct FtpEntry {
    name: String,
    dir: bool,
    size: u64,
    mtime: String,
}

#[derive(Serialize)]
struct FtpListing {
    path: String,
    entries: Vec<FtpEntry>,
}

fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-'
}

/// Tách một dòng `ls -l` (GNU long-iso hoặc BSD) thành (tên, kích thước, thời gian).
fn parse_ls(line: &str) -> Option<(String, u64, String)> {
    let mut idx = 0usize;
    let mut parts: Vec<&str> = vec![];
    let bytes = line.as_bytes();
    let mut need = 8usize;
    while idx < line.len() {
        while idx < line.len() && bytes[idx] == b' ' {
            idx += 1;
        }
        if idx >= line.len() {
            break;
        }
        if parts.len() >= need {
            parts.push(&line[idx..]);
            break;
        }
        let st = idx;
        while idx < line.len() && bytes[idx] != b' ' {
            idx += 1;
        }
        parts.push(&line[st..idx]);
        if parts.len() == 6 {
            need = if is_iso_date(parts[5]) { 7 } else { 8 };
        }
    }
    if parts.len() <= need {
        return None;
    }
    let size = parts[4].parse::<u64>().unwrap_or(0);
    let mtime = if need == 7 { format!("{} {}", parts[5], parts[6]) } else { format!("{} {} {}", parts[5], parts[6], parts[7]) };
    let name = parts[need].to_string();
    let name = name.split(" -> ").next().unwrap_or(&name).to_string();
    Some((name, size, mtime))
}

fn split_remote(path: &str) -> (String, String) {
    let t = path.trim_end_matches('/');
    match t.rsplit_once('/') {
        Some(("", n)) => ("/".to_string(), n.to_string()),
        Some((d, n)) => (d.to_string(), n.to_string()),
        None => (".".to_string(), t.to_string()),
    }
}

#[tauri::command]
async fn sftp_list(
    app: tauri::AppHandle,
    host_id: String,
    account_id: String,
    path: String,
) -> Result<FtpListing, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cd = if path.trim().is_empty() { "cd".to_string() } else { format!("cd -- {}", sh_quote(&path)) };
        let cmd = format!(
            "{cd} && pwd && {{ LC_ALL=C ls -lAp --time-style=long-iso 2>/dev/null || LC_ALL=C ls -lAp; }}"
        );
        let out = remote_run(&app, &host_id, &account_id, &cmd, None, None)?;
        let text = String::from_utf8_lossy(&out).to_string();
        let mut lines = text.lines();
        let cwd = lines.next().unwrap_or("/").to_string();
        let mut entries: Vec<FtpEntry> = vec![];
        for l in lines {
            if l.is_empty() || l.starts_with("total ") {
                continue;
            }
            if let Some((name, size, mtime)) = parse_ls(l) {
                let (name, dir) = match name.strip_suffix('/') {
                    Some(n) => (n.to_string(), true),
                    None => (name, false),
                };
                if name.is_empty() {
                    continue;
                }
                entries.push(FtpEntry { name, dir, size, mtime });
            }
        }
        entries.sort_by(|a, b| b.dir.cmp(&a.dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        Ok(FtpListing { path: cwd, entries })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn sftp_download(
    app: tauri::AppHandle,
    host_id: String,
    account_id: String,
    remote: String,
    local: String,
    dir: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cmd = if dir {
            // thư mục: nén tar.gz ngay trên server rồi lưu thành một file
            let (parent, name) = split_remote(&remote);
            format!("tar -czf - -C {} -- {}", sh_quote(&parent), sh_quote(&name))
        } else {
            format!("cat -- {}", sh_quote(&remote))
        };
        let r = remote_run(&app, &host_id, &account_id, &cmd, None, Some(&local));
        if r.is_err() {
            let _ = std::fs::remove_file(&local);
        }
        r.map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn sftp_upload(
    app: tauri::AppHandle,
    host_id: String,
    account_id: String,
    local: String,
    remote_dir: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let lp = PathBuf::from(&local);
        let name = lp
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .ok_or("Đường dẫn file không hợp lệ")?;
        if lp.is_dir() {
            // thư mục: tar cục bộ, giải nén trên server
            let parent = lp.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
            let mut tar = std::process::Command::new("tar")
                .arg("-czf")
                .arg("-")
                .arg("-C")
                .arg(&parent)
                .arg(&name)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| format!("Không chạy được `tar`: {e}"))?;
            let pipe = tar.stdout.take().ok_or("Không đọc được dữ liệu từ tar")?;
            let cmd = format!("tar -xzf - -C {}", sh_quote(&remote_dir));
            let r = remote_run(&app, &host_id, &account_id, &cmd, Some(std::process::Stdio::from(pipe)), None);
            let _ = tar.wait();
            r.map(|_| ())
        } else {
            let f = std::fs::File::open(&lp).map_err(|e| format!("Không mở được file {local}: {e}"))?;
            let dest = format!("{}/{}", remote_dir.trim_end_matches('/'), name);
            remote_run(&app, &host_id, &account_id, &format!("cat > {}", sh_quote(&dest)), Some(std::process::Stdio::from(f)), None)
                .map(|_| ())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn sftp_mkdir(app: tauri::AppHandle, host_id: String, account_id: String, path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        remote_run(&app, &host_id, &account_id, &format!("mkdir -- {}", sh_quote(&path)), None, None).map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn sftp_rename(
    app: tauri::AppHandle,
    host_id: String,
    account_id: String,
    from: String,
    to: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let c = format!("mv -n -- {} {}", sh_quote(&from), sh_quote(&to));
        remote_run(&app, &host_id, &account_id, &c, None, None).map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn sftp_remove(
    app: tauri::AppHandle,
    host_id: String,
    account_id: String,
    path: String,
    dir: bool,
    recursive: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let c = if dir && recursive {
            format!("rm -rf -- {}", sh_quote(&path))
        } else if dir {
            format!("rmdir -- {}", sh_quote(&path))
        } else {
            format!("rm -f -- {}", sh_quote(&path))
        };
        remote_run(&app, &host_id, &account_id, &c, None, None).map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())?
}

// ───────────────────────── Tạo / đọc SSH key ─────────────────────────

#[derive(Serialize)]
struct KeyPair {
    private: String,
    public: String,
}

fn tmp_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let d = data_dir(app)?.join(format!("tmp-{}", new_id()));
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&d, fs::Permissions::from_mode(0o700));
    }
    Ok(d)
}

/// Tạo cặp key ed25519 không passphrase trong thư mục tạm, đọc nội dung rồi xoá ngay.
#[tauri::command]
async fn ssh_keygen(app: tauri::AppHandle, comment: String) -> Result<KeyPair, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = tmp_dir(&app)?;
        let file = dir.join("key");
        let comment: String = comment.chars().filter(|c| !c.is_control()).collect();
        let mut c = new_cmd("ssh-keygen");
        c.args(["-q", "-t", "ed25519", "-N", "", "-C", comment.as_str(), "-f"]).arg(&file);
        let r = run_cmd(c, None);
        let res = match r {
            Ok(o) if o.ok => {
                let private = fs::read_to_string(&file).map_err(|e| e.to_string());
                let public = fs::read_to_string(dir.join("key.pub")).map_err(|e| e.to_string());
                match (private, public) {
                    (Ok(a), Ok(b)) => Ok(KeyPair { private: a, public: b.trim().to_string() }),
                    (Err(e), _) | (_, Err(e)) => Err(e),
                }
            }
            Ok(o) => Err(if o.stderr.is_empty() { "ssh-keygen thất bại".to_string() } else { o.stderr }),
            Err(e) => Err(e),
        };
        let _ = fs::remove_dir_all(&dir);
        res
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lấy public key từ private key (file đã chọn hoặc nội dung đang dán). Key có passphrase thì báo lỗi.
#[tauri::command]
async fn ssh_public_key(app: tauri::AppHandle, path: String, text: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (file, tmp) = if !text.trim().is_empty() {
            let dir = tmp_dir(&app)?;
            let f = dir.join("key");
            let mut k = text.replace("\r\n", "\n").trim().to_string();
            k.push('\n');
            fs::write(&f, k).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&f, fs::Permissions::from_mode(0o600));
            }
            (f, Some(dir))
        } else if !path.trim().is_empty() {
            (PathBuf::from(expand(&path)), None)
        } else {
            return Err("Chưa có key nào để lấy public key".into());
        };
        let mut c = new_cmd("ssh-keygen");
        c.args(["-y", "-P", "", "-f"]).arg(&file);
        let r = run_cmd(c, None);
        if let Some(d) = tmp {
            let _ = fs::remove_dir_all(d);
        }
        let o = r?;
        if o.ok {
            Ok(o.stdout)
        } else {
            Err(format!(
                "Không đọc được public key (key có passphrase hoặc sai định dạng): {}",
                o.stderr
            ))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Mở một địa chỉ https bằng trình duyệt mặc định (dùng cho trang thêm SSH key).
#[tauri::command]
async fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Địa chỉ không hợp lệ.".into());
    }
    let c = if cfg!(target_os = "macos") {
        let mut c = new_cmd("open");
        c.arg(&url);
        c
    } else if cfg!(target_os = "windows") {
        let mut c = new_cmd("rundll32");
        c.arg("url.dll,FileProtocolHandler").arg(&url);
        c
    } else {
        let mut c = new_cmd("xdg-open");
        c.arg(&url);
        c
    };
    run_cmd(c, None).map(|_| ())
}

// ───────────────────────── Quy tắc theo thư mục (git includeIf) ─────────────────────────

#[derive(Serialize, Deserialize, Clone)]
struct Rule {
    id: String,
    folder: String,
    account_id: String,
}

#[derive(Serialize)]
struct RuleView {
    id: String,
    folder: String,
    account_id: String,
    /// đã có dòng includeIf tương ứng trong ~/.gitconfig
    ok: bool,
}

fn load_rules(app: &tauri::AppHandle) -> Result<Vec<Rule>, String> {
    let f = data_dir(app)?.join("rules.json");
    if !f.exists() {
        return Ok(vec![]);
    }
    let s = fs::read_to_string(&f).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| format!("File rules.json bị lỗi: {e}"))
}

fn save_rules(app: &tauri::AppHandle, list: &[Rule]) -> Result<(), String> {
    let f = data_dir(app)?.join("rules.json");
    let s = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    fs::write(f, s).map_err(|e| e.to_string())
}

/// Thư mục dạng `/a/b/` (dấu / cuối bắt buộc để git khớp mọi repo bên trong).
fn rule_dir(folder: &str) -> String {
    let mut p = expand(folder).replace('\\', "/");
    while p.len() > 1 && p.ends_with('/') {
        p.pop();
    }
    p.push('/');
    p
}

/// (tên section, khoá đầy đủ) của dòng includeIf cho thư mục này.
fn rule_section(folder: &str) -> (String, String) {
    // macOS/Windows không phân biệt hoa thường -> gitdir/i
    let kind = if cfg!(any(target_os = "macos", target_os = "windows")) { "gitdir/i" } else { "gitdir" };
    let sec = format!("includeIf.{kind}:{}", rule_dir(folder));
    let key = format!("{sec}.path");
    (sec, key)
}

fn rule_file(app: &tauri::AppHandle, id: &str) -> Result<PathBuf, String> {
    let d = data_dir(app)?.join("rules");
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d.join(format!("{id}.gitconfig")))
}

fn gq(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Ghi file cấu hình nhỏ của quy tắc (user, cách đăng nhập) và trả về đường dẫn.
fn write_rule_file(app: &tauri::AppHandle, rule: &Rule, p: &Profile) -> Result<PathBuf, String> {
    if p.kind != "git" {
        return Err("Quy tắc theo thư mục chỉ dùng cho tài khoản Git (GitHub, GitLab, Bitbucket…)".into());
    }
    let mut out = String::from("# Do Manager Account tạo, sẽ bị ghi đè. Sửa trong app.\n");
    out.push_str(&format!("[user]\n\tname = {}\n\temail = {}\n", gq(&p.user_name), gq(&p.user_email)));
    if p.auth == "ssh" {
        if p.ssh_key_path.trim().is_empty() {
            return Err("Tài khoản này chưa có SSH key".into());
        }
        out.push_str(&format!("[core]\n\tsshCommand = {}\n", gq(&ssh_command(&p.ssh_key_path))));
    } else {
        let token = entry(&p.id)?
            .get_password()
            .map_err(|e| format!("Không đọc được token từ keychain: {e}"))?;
        let mut sink: Vec<String> = vec![];
        ensure_credential_helper(&mut sink)?;
        store_credential(&p.host, &p.login, &token)?;
        out.push_str(&format!("[credential \"https://{}\"]\n\tusername = {}\n", p.host, gq(&p.login)));
    }
    let f = rule_file(app, &rule.id)?;
    fs::write(&f, out).map_err(|e| e.to_string())?;
    Ok(f)
}

fn link_rule(folder: &str, file: &std::path::Path) -> Result<(), String> {
    let (sec, key) = rule_section(folder);
    let _ = git(None, &["config", "--global", "--remove-section", sec.as_str()], None);
    let path = file.to_string_lossy().replace('\\', "/");
    git_ok(None, &["config", "--global", key.as_str(), path.as_str()], None).map(|_| ())
}

fn unlink_rule(folder: &str) {
    let (sec, _) = rule_section(folder);
    let _ = git(None, &["config", "--global", "--remove-section", sec.as_str()], None);
}

#[tauri::command]
async fn rules_list(app: tauri::AppHandle) -> Result<Vec<RuleView>, String> {
    let rules = load_rules(&app)?;
    Ok(rules
        .into_iter()
        .map(|r| {
            let (_, key) = rule_section(&r.folder);
            let ok = git(None, &["config", "--global", "--get", key.as_str()], None)
                .map(|o| o.ok && !o.stdout.is_empty())
                .unwrap_or(false);
            RuleView { id: r.id, folder: r.folder, account_id: r.account_id, ok }
        })
        .collect())
}

#[tauri::command]
async fn rules_save(app: tauri::AppHandle, folder: String, account_id: String) -> Result<(), String> {
    let folder = folder.trim().to_string();
    if folder.is_empty() {
        return Err("Chưa chọn thư mục".into());
    }
    if !PathBuf::from(expand(&folder)).is_dir() {
        return Err(format!("Không thấy thư mục: {folder}"));
    }
    let p = find_profile(&app, &account_id)?;
    let mut rules = load_rules(&app)?;
    let key = rule_dir(&folder);
    // một thư mục chỉ có một quy tắc: ghi đè nếu đã có
    let rule = match rules.iter().position(|r| rule_dir(&r.folder) == key) {
        Some(i) => {
            rules[i].account_id = account_id.clone();
            rules[i].folder = folder.clone();
            rules[i].clone()
        }
        None => {
            let r = Rule { id: new_id(), folder: folder.clone(), account_id: account_id.clone() };
            rules.push(r.clone());
            r
        }
    };
    let f = write_rule_file(&app, &rule, &p)?;
    link_rule(&folder, &f)?;
    save_rules(&app, &rules)
}

#[tauri::command]
async fn rules_delete(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let mut rules = load_rules(&app)?;
    if let Some(r) = rules.iter().find(|r| r.id == id).cloned() {
        unlink_rule(&r.folder);
        if let Ok(f) = rule_file(&app, &r.id) {
            let _ = fs::remove_file(f);
        }
    }
    rules.retain(|r| r.id != id);
    save_rules(&app, &rules)
}

/// Gọi sau khi sửa/xoá tài khoản: ghi lại file của từng quy tắc, bỏ quy tắc có tài khoản đã bị xoá.
#[tauri::command]
async fn rules_sync(app: tauri::AppHandle) -> Result<(), String> {
    rules_sync_inner(&app)
}

fn rules_sync_inner(app: &tauri::AppHandle) -> Result<(), String> {
    let app = app.clone();
    let rules = load_rules(&app)?;
    let profiles = load_profiles(&app)?;
    let mut keep: Vec<Rule> = vec![];
    for r in rules {
        match profiles.iter().find(|p| p.id == r.account_id) {
            Some(p) => {
                if let Ok(f) = write_rule_file(&app, &r, p) {
                    let _ = link_rule(&r.folder, &f);
                }
                keep.push(r);
            }
            None => {
                unlink_rule(&r.folder);
                if let Ok(f) = rule_file(&app, &r.id) {
                    let _ = fs::remove_file(f);
                }
            }
        }
    }
    save_rules(&app, &keep)
}

// ───────────────────────── Xác thực hệ điều hành trước khi xem bí mật ─────────────────────────

enum Auth {
    Ok,
    Denied,
    Unavailable(String),
}

/// Sau khi xác thực thành công, không hỏi lại trong khoảng này (để bấm Hiện nhiều lần không bị hỏi liên tục).
const AUTH_GRACE_SECS: u64 = 120;

#[derive(Default)]
struct AuthState(Mutex<Option<std::time::Instant>>);

#[derive(Serialize, Deserialize)]
struct Security {
    #[serde(default = "yes")]
    require_auth: bool,
}

fn yes() -> bool {
    true
}

fn load_security(app: &tauri::AppHandle) -> Security {
    data_dir(app)
        .ok()
        .and_then(|d| fs::read_to_string(d.join("security.json")).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Security { require_auth: true })
}

#[cfg(target_os = "macos")]
fn os_auth() -> Auth {
    // Touch ID hoặc mật khẩu máy (LAPolicyDeviceOwnerAuthentication = 2), gọi qua JXA của osascript
    let script = r#"
ObjC.import("LocalAuthentication");
ObjC.import("Foundation");
var out = "FAIL";
var ctx = $.LAContext.alloc.init;
var err = Ref();
if (!ctx.canEvaluatePolicyError(2, err)) {
  out = "NA";
} else {
  var done = false, ok = false;
  ctx.evaluatePolicyLocalizedReasonReply(2, "Manager Account cần xác thực để xem hoặc sao lưu thông tin bí mật.", function (s, e) { ok = s; done = true; });
  var until = $.NSDate.dateWithTimeIntervalSinceNow(120);
  while (!done && $.NSDate.date.compare(until) < 0) {
    $.NSRunLoop.currentRunLoop.runModeBeforeDate($.NSDefaultRunLoopMode, $.NSDate.dateWithTimeIntervalSinceNow(0.1));
  }
  out = ok ? "OK" : "FAIL";
}
out;
"#;
    let mut c = new_cmd("osascript");
    c.args(["-l", "JavaScript", "-e", script]);
    match run_cmd(c, None) {
        Ok(o) if o.ok => match o.stdout.trim() {
            "OK" => Auth::Ok,
            "NA" => Auth::Unavailable("máy chưa đặt mật khẩu đăng nhập".to_string()),
            _ => Auth::Denied,
        },
        Ok(o) => Auth::Unavailable(o.stderr),
        Err(e) => Auth::Unavailable(e),
    }
}

#[cfg(target_os = "windows")]
fn os_auth() -> Auth {
    // Windows Hello / PIN qua UserConsentVerifier (WinRT), chạy bằng PowerShell
    let script = r#"
$ErrorActionPreference = 'Stop'
try {
  Add-Type -AssemblyName System.Runtime.WindowsRuntime
  $null = [Windows.Security.Credentials.UI.UserConsentVerifier, Windows.Security.Credentials.UI, ContentType=WindowsRuntime]
  $asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
  function Await($op, $type) { $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(-1) | Out-Null; $t.Result }
  $a = Await ([Windows.Security.Credentials.UI.UserConsentVerifier]::CheckAvailabilityAsync()) ([Windows.Security.Credentials.UI.UserConsentVerifierAvailability])
  if ("$a" -ne 'Available') { "NA:$a"; exit }
  $r = Await ([Windows.Security.Credentials.UI.UserConsentVerifier]::RequestVerificationAsync('Manager Account can xac thuc de xem hoac sao luu thong tin bi mat.')) ([Windows.Security.Credentials.UI.UserConsentVerificationResult])
  "R:$r"
} catch { "ERR:" + $_.Exception.Message }
"#;
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut c = new_cmd("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-EncodedCommand", B64.encode(utf16).as_str()]);
    match run_cmd(c, None) {
        Ok(o) => {
            let out = o.stdout.trim().to_string();
            if out == "R:Verified" {
                Auth::Ok
            } else if let Some(r) = out.strip_prefix("R:") {
                match r {
                    "DeviceNotPresent" | "NotConfiguredForUser" | "DisabledByPolicy" => Auth::Unavailable(r.to_string()),
                    _ => Auth::Denied,
                }
            } else if let Some(m) = out.strip_prefix("NA:").or_else(|| out.strip_prefix("ERR:")) {
                Auth::Unavailable(m.to_string())
            } else {
                Auth::Unavailable(format!("{out} {}", o.stderr))
            }
        }
        Err(e) => Auth::Unavailable(e),
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn os_auth() -> Auth {
    // Linux: hộp thoại nhập mật khẩu của polkit (cần polkit agent của môi trường desktop)
    let mut c = new_cmd("pkexec");
    c.arg("/bin/true");
    match run_cmd(c, None) {
        Ok(o) if o.ok => Auth::Ok,
        Ok(o) if o.stderr.contains("No authentication agent") => Auth::Unavailable("không có polkit agent".to_string()),
        Ok(_) => Auth::Denied,
        Err(e) => Auth::Unavailable(e),
    }
}

async fn auth_check(app: &tauri::AppHandle) -> Auth {
    {
        let st = app.state::<AuthState>();
        let last = *st.0.lock().unwrap();
        if let Some(t) = last {
            if t.elapsed().as_secs() < AUTH_GRACE_SECS {
                return Auth::Ok;
            }
        }
    }
    let r = tauri::async_runtime::spawn_blocking(os_auth)
        .await
        .unwrap_or(Auth::Denied);
    if matches!(r, Auth::Ok) {
        *app.state::<AuthState>().0.lock().unwrap() = Some(std::time::Instant::now());
    }
    r
}

/// Gọi ở đầu các lệnh trả về bí mật: nếu đang bật yêu cầu xác thực thì hỏi Touch ID / mật khẩu máy.
async fn require_auth(app: &tauri::AppHandle) -> Result<(), String> {
    if !load_security(app).require_auth {
        return Ok(());
    }
    match auth_check(app).await {
        Auth::Ok => Ok(()),
        Auth::Denied => Err("Xác thực không thành công hoặc đã bị huỷ".to_string()),
        Auth::Unavailable(m) => Err(format!(
            "Không dùng được xác thực của hệ điều hành ({m}). Bạn có thể tắt yêu cầu này trong Cài đặt."
        )),
    }
}

#[tauri::command]
async fn get_security(app: tauri::AppHandle) -> Result<Security, String> {
    Ok(load_security(&app))
}

#[tauri::command]
async fn set_security(app: tauri::AppHandle, require_auth: bool) -> Result<(), String> {
    if !require_auth && load_security(&app).require_auth {
        // tắt khoá thì cũng phải xác thực (trừ khi hệ điều hành không hỗ trợ xác thực)
        if let Auth::Denied = auth_check(&app).await {
            return Err("Xác thực không thành công hoặc đã bị huỷ".to_string());
        }
    }
    let f = data_dir(&app)?.join("security.json");
    let s = serde_json::to_string_pretty(&Security { require_auth }).map_err(|e| e.to_string())?;
    fs::write(f, s).map_err(|e| e.to_string())
}

// ───────────────────────── Kho lưu trữ (sao lưu / khôi phục) ─────────────────────────

#[derive(Serialize, Deserialize)]
struct Envelope {
    app: String,
    version: u32,
    kdf: String,
    salt: String,
    nonce: String,
    data: String,
}

#[derive(Serialize, Deserialize)]
struct ProfileBackup {
    profile: Profile,
    /// token / mật khẩu lấy từ keychain
    #[serde(default)]
    secret: Option<String>,
    /// nội dung private key (nếu tài khoản có key)
    #[serde(default)]
    key: Option<String>,
    /// passphrase của key SSH
    #[serde(default)]
    passphrase: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct BackupData {
    profiles: Vec<ProfileBackup>,
    hosts: Vec<Host>,
    rules: Vec<Rule>,
}

#[derive(Serialize)]
struct BackupSummary {
    profiles: usize,
    hosts: usize,
    rules: usize,
    skipped: usize,
}

fn derive_key(pass: &str, salt: &[u8]) -> Result<[u8; 32], String> {
    let mut k = [0u8; 32];
    argon2::Argon2::default()
        .hash_password_into(pass.as_bytes(), salt, &mut k)
        .map_err(|e| format!("Không tạo được khoá mã hoá: {e}"))?;
    Ok(k)
}

fn tilde(path: &str) -> String {
    let p = expand(path).replace('\\', "/");
    let h = home().replace('\\', "/");
    if !h.is_empty() && (p == h || p.starts_with(&format!("{h}/"))) {
        format!("~{}", &p[h.len()..])
    } else {
        path.to_string()
    }
}

#[tauri::command]
async fn backup_export(app: tauri::AppHandle, passphrase: String, path: String) -> Result<BackupSummary, String> {
    require_auth(&app).await?;
    tauri::async_runtime::spawn_blocking(move || {
        use chacha20poly1305::aead::{Aead, KeyInit};
        if passphrase.chars().count() < 8 {
            return Err("Mật khẩu sao lưu cần ít nhất 8 ký tự".to_string());
        }
        let profiles = load_profiles(&app)?;
        let mut items: Vec<ProfileBackup> = vec![];
        for p in profiles {
            let secret = if p.kind == "k8s" {
                kube_load(&app, &p.id).ok()
            } else if p.has_token {
                entry(&p.id).ok().and_then(|e| e.get_password().ok())
            } else {
                None
            };
            let key = if p.ssh_key_path.trim().is_empty() {
                None
            } else {
                fs::read_to_string(expand(&p.ssh_key_path)).ok()
            };
            let passphrase = if p.has_passphrase {
                entry(&pp_key(&p.id)).ok().and_then(|e| e.get_password().ok())
            } else {
                None
            };
            items.push(ProfileBackup { profile: p, secret, key, passphrase });
        }
        let hosts = load_hosts(&app)?;
        let mut rules = load_rules(&app)?;
        for r in rules.iter_mut() {
            r.folder = tilde(&r.folder);
        }
        let sum = BackupSummary { profiles: items.len(), hosts: hosts.len(), rules: rules.len(), skipped: 0 };
        let plain = serde_json::to_vec(&BackupData { profiles: items, hosts, rules }).map_err(|e| e.to_string())?;

        let mut salt = [0u8; 16];
        let mut nonce = [0u8; 12];
        getrandom::getrandom(&mut salt).map_err(|e| e.to_string())?;
        getrandom::getrandom(&mut nonce).map_err(|e| e.to_string())?;
        let key = derive_key(&passphrase, &salt)?;
        let cipher = chacha20poly1305::ChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(&key));
        let ct = cipher
            .encrypt(chacha20poly1305::Nonce::from_slice(&nonce), plain.as_ref())
            .map_err(|_| "Không mã hoá được dữ liệu".to_string())?;
        let env = Envelope {
            app: "manager-account".into(),
            version: 1,
            kdf: "argon2id".into(),
            salt: B64.encode(salt),
            nonce: B64.encode(nonce),
            data: B64.encode(ct),
        };
        let out = serde_json::to_string_pretty(&env).map_err(|e| e.to_string())?;
        fs::write(&path, out).map_err(|e| format!("Không ghi được file sao lưu: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
        Ok(sum)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn decrypt_backup(path: &str, passphrase: &str) -> Result<BackupData, String> {
    use chacha20poly1305::aead::{Aead, KeyInit};
    let text = fs::read_to_string(path).map_err(|e| format!("Không đọc được file sao lưu: {e}"))?;
    let env: Envelope =
        serde_json::from_str(&text).map_err(|_| "File này không phải file sao lưu của Manager Account".to_string())?;
    if env.app != "manager-account" || env.version != 1 || env.kdf != "argon2id" {
        return Err("File sao lưu không tương thích với phiên bản app này".to_string());
    }
    let dec = |s: &str| B64.decode(s).map_err(|_| "File sao lưu bị hỏng".to_string());
    let (salt, nonce, ct) = (dec(&env.salt)?, dec(&env.nonce)?, dec(&env.data)?);
    if nonce.len() != 12 {
        return Err("File sao lưu bị hỏng".to_string());
    }
    let key = derive_key(passphrase, &salt)?;
    let cipher = chacha20poly1305::ChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(&key));
    let plain = cipher
        .decrypt(chacha20poly1305::Nonce::from_slice(&nonce), ct.as_ref())
        .map_err(|_| "Sai mật khẩu sao lưu hoặc file bị hỏng".to_string())?;
    serde_json::from_slice(&plain).map_err(|_| "Nội dung sao lưu không đọc được".to_string())
}

#[derive(Serialize)]
struct Conflict {
    /// "account" | "host" | "rule"
    kind: String,
    name: String,
}

#[derive(Serialize)]
struct Inspect {
    profiles: usize,
    hosts: usize,
    rules: usize,
    conflicts: Vec<Conflict>,
}

/// Mở file sao lưu (kiểm tra mật khẩu) và cho biết mục nào trùng với dữ liệu đang có.
#[tauri::command]
async fn backup_inspect(app: tauri::AppHandle, passphrase: String, path: String) -> Result<Inspect, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let data = decrypt_backup(&path, &passphrase)?;
        let profiles = load_profiles(&app)?;
        let hosts = load_hosts(&app)?;
        let rules = load_rules(&app)?;
        let mut conflicts: Vec<Conflict> = vec![];
        for b in &data.profiles {
            if profiles.iter().any(|x| x.id == b.profile.id) {
                conflicts.push(Conflict { kind: "account".into(), name: b.profile.name.clone() });
            }
        }
        for h in &data.hosts {
            if hosts.iter().any(|x| x.id == h.id) {
                conflicts.push(Conflict { kind: "host".into(), name: h.name.clone() });
            }
        }
        for r in &data.rules {
            if rules.iter().any(|x| x.id == r.id || rule_dir(&x.folder) == rule_dir(&r.folder)) {
                conflicts.push(Conflict { kind: "rule".into(), name: r.folder.clone() });
            }
        }
        Ok(Inspect { profiles: data.profiles.len(), hosts: data.hosts.len(), rules: data.rules.len(), conflicts })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// overwrite = true: mục trùng mã bị ghi đè. false: mục trùng được thêm thành bản mới (tài khoản, host);
/// quy tắc theo thư mục trùng thì giữ bản đang có (mỗi thư mục chỉ có một quy tắc).
#[tauri::command]
async fn backup_import(
    app: tauri::AppHandle,
    passphrase: String,
    path: String,
    overwrite: bool,
) -> Result<BackupSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let data = decrypt_backup(&path, &passphrase)?;
        let mut sum = BackupSummary { profiles: 0, hosts: 0, rules: 0, skipped: 0 };
        let mut idmap: HashMap<String, String> = HashMap::new();

        let mut profiles = load_profiles(&app)?;
        for mut b in data.profiles {
            let old = b.profile.id.clone();
            if !overwrite && profiles.iter().any(|x| x.id == old) {
                let nid = new_id();
                idmap.insert(old, nid.clone());
                b.profile.id = nid;
                b.profile.name = format!("{} (khôi phục)", b.profile.name);
            }
            if let Some(k) = b.key.as_deref() {
                b.profile.ssh_key_path = write_key(&app, &b.profile.id, k)?;
            }
            if let Some(s) = b.secret.as_deref() {
                if b.profile.kind == "k8s" {
                    kube_store(&app, &b.profile.id, s)?;
                } else {
                    entry(&b.profile.id)?
                        .set_password(s)
                        .map_err(|e| format!("Không lưu được vào keychain: {e}"))?;
                }
                b.profile.has_token = true;
            }
            if let Some(s) = b.passphrase.as_deref() {
                entry(&pp_key(&b.profile.id))?
                    .set_password(s)
                    .map_err(|e| format!("Không lưu được vào keychain: {e}"))?;
                b.profile.has_passphrase = true;
            }
            match profiles.iter().position(|x| x.id == b.profile.id) {
                Some(i) => profiles[i] = b.profile,
                None => profiles.push(b.profile),
            }
            sum.profiles += 1;
        }
        save_profiles(&app, &profiles)?;

        let mut hosts = load_hosts(&app)?;
        for mut h in data.hosts {
            if !overwrite && hosts.iter().any(|x| x.id == h.id) {
                h.id = new_id();
                h.name = format!("{} (khôi phục)", h.name);
            }
            match hosts.iter().position(|x| x.id == h.id) {
                Some(i) => hosts[i] = h,
                None => hosts.push(h),
            }
            sum.hosts += 1;
        }
        save_hosts(&app, &hosts)?;

        let mut rules = load_rules(&app)?;
        for mut r in data.rules {
            if let Some(n) = idmap.get(&r.account_id) {
                r.account_id = n.clone();
            }
            let clash = |x: &Rule| x.id == r.id || rule_dir(&x.folder) == rule_dir(&r.folder);
            if rules.iter().any(|x| clash(x)) {
                if !overwrite {
                    sum.skipped += 1;
                    continue;
                }
                for old in rules.iter().filter(|x| clash(x)) {
                    if let Ok(f) = rule_file(&app, &old.id) {
                        let _ = fs::remove_file(f);
                    }
                }
                rules.retain(|x| !clash(x));
            }
            rules.push(r);
            sum.rules += 1;
        }
        save_rules(&app, &rules)?;
        // ghi lại file cấu hình và dòng includeIf cho các quy tắc theo thư mục
        let _ = rules_sync_inner(&app);
        Ok(sum)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ───────────────────────── Đo thông số của chính app ─────────────────────────

struct StatsState {
    sys: Mutex<sysinfo::System>,
    started: std::time::Instant,
}

#[derive(Serialize)]
struct ChildStat {
    pid: u32,
    name: String,
    mem: u64,
}

#[derive(Serialize)]
struct Stats {
    pid: u32,
    version: String,
    os: String,
    arch: String,
    cores: usize,
    total_mem: u64,
    app_mem: u64,
    app_cpu: f32,
    child_mem: u64,
    child_cpu: f32,
    children: Vec<ChildStat>,
    sessions: usize,
    uptime: u64,
    data_bytes: u64,
}

fn dir_size(p: &std::path::Path) -> u64 {
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => n += dir_size(&e.path()),
                Ok(m) => n += m.len(),
                _ => {}
            }
        }
    }
    n
}

#[tauri::command]
async fn get_stats(
    app: tauri::AppHandle,
    st: tauri::State<'_, StatsState>,
    ses: tauri::State<'_, Sessions>,
) -> Result<Stats, String> {
    let me = sysinfo::Pid::from_u32(std::process::id());
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let (total_mem, app_mem, app_cpu, children) = {
        let mut sys = st.sys.lock().map_err(|e| e.to_string())?;
        sys.refresh_processes();
        sys.refresh_memory();
        // gom app + mọi tiến trình con (ssh, webview helper trên Windows/Linux…)
        let mut ids = vec![me];
        loop {
            let mut grew = false;
            for (pid, p) in sys.processes() {
                if let Some(par) = p.parent() {
                    if ids.contains(&par) && !ids.contains(pid) {
                        ids.push(*pid);
                        grew = true;
                    }
                }
            }
            if !grew {
                break;
            }
        }
        let (mut am, mut ac) = (0u64, 0f32);
        let mut kids: Vec<(ChildStat, f32)> = vec![];
        for id in &ids {
            if let Some(p) = sys.process(*id) {
                if *id == me {
                    am = p.memory();
                    ac = p.cpu_usage();
                } else {
                    kids.push((
                        ChildStat { pid: id.as_u32(), name: p.name().to_string(), mem: p.memory() },
                        p.cpu_usage(),
                    ));
                }
            }
        }
        let cc: f32 = kids.iter().map(|k| k.1).sum();
        let list: Vec<ChildStat> = kids.into_iter().map(|k| k.0).collect();
        (sys.total_memory(), am, ac, (list, cc))
    };
    let child_mem = children.0.iter().map(|c| c.mem).sum();
    let data_bytes = app.path().app_data_dir().map(|d| dir_size(&d)).unwrap_or(0);
    let sessions = ses.0.lock().map(|m| m.len()).unwrap_or(0);
    Ok(Stats {
        pid: me.as_u32(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        cores,
        total_mem,
        app_mem,
        app_cpu: app_cpu / cores as f32,
        child_mem,
        child_cpu: children.1 / cores as f32,
        children: children.0,
        sessions,
        uptime: st.started.elapsed().as_secs(),
        data_bytes,
    })
}

// ───────────────────────── Terminal SSH ngay trong app (PTY) ─────────────────────────

struct Session {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
}

#[derive(Default)]
struct Sessions(Mutex<HashMap<String, Session>>);

#[derive(Serialize, Clone)]
struct TermData {
    id: String,
    /// dữ liệu thô từ ssh, mã hoá base64 để không bị cắt giữa ký tự UTF-8
    data: String,
}

#[derive(Serialize, Clone)]
struct TermExit {
    id: String,
}

fn pty_size(cols: u16, rows: u16) -> PtySize {
    PtySize { rows: rows.max(2), cols: cols.max(2), pixel_width: 0, pixel_height: 0 }
}

/// Mở một phiên `ssh` trong PTY và đẩy dữ liệu về giao diện qua sự kiện `term-data`.
#[tauri::command]
async fn term_open(
    app: tauri::AppHandle,
    _state: tauri::State<'_, Sessions>,
    host_id: String,
    account_id: Option<String>,
    cols: u16,
    rows: u16,
) -> Result<String, String> {
    let hosts = load_hosts(&app)?;
    let h = hosts
        .iter()
        .find(|x| x.id == host_id)
        .ok_or("Không tìm thấy SSH host này")?;
    let acct = match account_id.filter(|s| !s.is_empty()) {
        Some(id) => Some(find_profile(&app, &id)?),
        None => None,
    };
    let (args, envs) = ssh_args(h, acct.as_ref())?;

    let mut cmd = CommandBuilder::new("ssh");
    cmd.args(&args);
    for (k, v) in &envs {
        cmd.env(k, v);
    }
    spawn_pty(&app, cmd, cols, rows)
}

/// Mở một lệnh trong PTY và truyền dữ liệu về giao diện qua sự kiện term-data / term-exit.
fn spawn_pty(app: &tauri::AppHandle, mut cmd: CommandBuilder, cols: u16, rows: u16) -> Result<String, String> {
    cmd.env("TERM", "xterm-256color");
    #[cfg(unix)]
    {
        let p = std::env::var("PATH").unwrap_or_default();
        cmd.env("PATH", format!("/opt/homebrew/bin:/usr/local/bin:{p}"));
    }
    let pair = native_pty_system()
        .openpty(pty_size(cols, rows))
        .map_err(|e| format!("Không tạo được terminal: {e}"))?;
    let prog = cmd.get_argv().first().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| format!("Không chạy được `{}`: {e}", prog))?;
    drop(pair.slave);
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| format!("Không đọc được terminal: {e}"))?;
    let writer = pair
        .master
        .take_writer()
        .map_err(|e| format!("Không ghi được vào terminal: {e}"))?;

    let id = new_id();
    app.state::<Sessions>()
        .0
        .lock()
        .map_err(|_| "Lỗi nội bộ (khoá phiên)".to_string())?
        .insert(id.clone(), Session { master: pair.master, writer, child });

    let app2 = app.clone();
    let id2 = id.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let _ = app2.emit(
                        "term-data",
                        TermData { id: id2.clone(), data: B64.encode(&buf[..n]) },
                    );
                }
            }
        }
        if let Ok(mut m) = app2.state::<Sessions>().0.lock() {
            m.remove(&id2);
        }
        let _ = app2.emit("term-exit", TermExit { id: id2 });
    });
    Ok(id)
}

/// Mã hoá script cho `powershell -EncodedCommand` (UTF-16LE rồi base64).
#[cfg(windows)]
fn ps_encode(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    B64.encode(bytes)
}

/// Kiểm tra ứng dụng đã cài trên Windows (PowerShell). Cùng định dạng `tên=chuỗi phiên bản` như DETECT_SCRIPT.
#[allow(dead_code)]
const DETECT_PS: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
function V($exe, $a) { if (Get-Command $exe) { (& $exe @a 2>&1 | Select-Object -First 1) } }
"pm=win"
"docker=" + (V 'docker' @('--version'))
$pg = Get-ChildItem 'C:\Program Files\PostgreSQL\*\bin\psql.exe' | Sort-Object { [int]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if ($pg) { "postgres=" + (& $pg.FullName --version 2>&1 | Select-Object -First 1) } else { "postgres=" + (V 'psql' @('--version')) }
$ng = Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Programs\nginx-*\nginx.exe') | Sort-Object FullName -Descending | Select-Object -First 1
if ($ng) { "nginx=" + (& $ng.FullName -v 2>&1 | Select-Object -First 1) } else { "nginx=" + (V 'nginx' @('-v')) }
"redis="
"k8s="
if (Get-Command kubectl) {
  "calico=" + (kubectl --request-timeout=5s -n kube-system get ds calico-node -o jsonpath='{.spec.template.spec.containers[0].image}' 2>$null | Select-Object -First 1)
  "argocd=" + (kubectl --request-timeout=5s -n argocd get deploy argocd-server -o jsonpath='{.spec.template.spec.containers[0].image}' 2>$null | Select-Object -First 1)
}
"harbor="
$jk = @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*') | ForEach-Object { Get-ItemProperty $_ } | Where-Object { $_.DisplayName -like 'Jenkins*' } | Select-Object -First 1
"jenkins=" + $(if ($jk) { $jk.DisplayVersion } else { '' })
"#;

const DETECT_SCRIPT: &str = r#"export PATH="$PATH:/usr/local/bin:/opt/homebrew/bin:/opt/local/bin:/usr/sbin:/snap/bin:/Applications/Postgres.app/Contents/Versions/latest/bin"
for d in /usr/pgsql-*/bin /usr/lib/postgresql/*/bin /opt/homebrew/opt/postgresql@*/bin /opt/local/lib/postgresql*/bin; do [ -d "$d" ] && PATH="$PATH:$d"; done
v() { if command -v "$1" >/dev/null 2>&1; then "$@" 2>&1 | head -1; fi; }
via() {
  p="$(command -v "$1" 2>/dev/null || true)"
  [ -n "$p" ] || return 0
  r="$(readlink "$p" 2>/dev/null || true)"
  case "$p $r" in
    *Cellar*|*/opt/homebrew/*|*linuxbrew*) echo brew ;;
    */opt/local/*) echo macports ;;
    *"/.local/redis/"*) echo source ;;
    *Docker.app*|*"/.docker/bin/"*) echo docker-desktop ;;
    *Postgres.app*) echo postgres-app ;;
    *)
      if command -v dpkg >/dev/null 2>&1 && dpkg -S "$p" >/dev/null 2>&1; then echo apt
      elif command -v rpm >/dev/null 2>&1 && rpm -qf "$p" >/dev/null 2>&1; then echo rpm
      else echo other; fi ;;
  esac
}
if [ "$(uname -s)" = Darwin ]; then
  if command -v brew >/dev/null 2>&1; then echo "pm=brew"; else echo "pm=mac"; fi
elif command -v apt-get >/dev/null 2>&1; then echo "pm=apt"
elif command -v dnf >/dev/null 2>&1; then echo "pm=dnf"
elif command -v yum >/dev/null 2>&1; then echo "pm=yum"; fi
echo "docker=$(v docker --version)"
echo "postgres=$(v psql --version)"
echo "redis=$(v redis-server --version)"
echo "nginx=$(v nginx -v)"
echo "k8s=$(v kubeadm version -o short)"
if command -v kubectl >/dev/null 2>&1; then
  echo "calico=$(kubectl --request-timeout=5s -n kube-system get ds calico-node -o jsonpath='{.spec.template.spec.containers[0].image}' 2>/dev/null | head -1)"
  echo "argocd=$(kubectl --request-timeout=5s -n argocd get deploy argocd-server -o jsonpath='{.spec.template.spec.containers[0].image}' 2>/dev/null | head -1)"
fi
if command -v docker >/dev/null 2>&1; then
  echo "harbor=$(docker ps --format '{{.Image}}' 2>/dev/null | grep 'harbor-core' | head -1)"
fi
echo "via_docker=$(via docker)"
echo "via_postgres=$(via psql)"
echo "via_redis=$(via redis-server)"
echo "via_nginx=$(via nginx)"
jk=""
if command -v dpkg >/dev/null 2>&1; then jk="$(dpkg -s jenkins 2>/dev/null | awk '/^Status:.*installed/{ok=1} /^Version:/{x=$2} END{if(ok)print x}')"; [ -n "$jk" ] && echo "via_jenkins=apt"; fi
if [ -z "$jk" ] && command -v rpm >/dev/null 2>&1; then jk="$(rpm -q --qf '%{VERSION}' jenkins 2>/dev/null | grep -v 'not installed' | head -1)"; [ -n "$jk" ] && echo "via_jenkins=rpm"; fi
if [ -z "$jk" ] && command -v brew >/dev/null 2>&1; then jk="$(brew list --versions jenkins-lts 2>/dev/null | awk '{print $2}' | head -1)"; [ -n "$jk" ] && echo "via_jenkins=brew"; fi
echo "jenkins=$jk"
if command -v systemctl >/dev/null 2>&1; then
  if [ -f /opt/monitoring/docker-compose.yml ]; then
    if curl -fsS -m 2 -o /dev/null http://127.0.0.1:3000/api/health 2>/dev/null; then echo "st_monitor=running"; else echo "st_monitor=stopped"; fi
  fi
  if [ -x /usr/local/sbin/manager-backup ]; then
    if systemctl is-active --quiet manager-backup.timer 2>/dev/null; then echo "st_backup=running"; else echo "st_backup=stopped"; fi
  fi
  if [ -f /etc/ssh/sshd_config.d/00-hardening.conf ]; then echo "st_harden=locked"
  elif [ -f /etc/fail2ban/jail.d/90-manager-account.conf ]; then echo "st_harden=partial"; fi
fi
echo "st_https=$(grep -l 'managed-by: Manager Account (https-proxy)' /etc/nginx/conf.d/*.conf 2>/dev/null | wc -l | tr -d ' ')"
echo "st_pipeline=$(ls -1 "$HOME"/cicd-template/*/.managed-by-manager-account 2>/dev/null | wc -l | tr -d ' ')"
if [ -d /Applications/Docker.app ] && [ -z "$(via docker)" ]; then echo "via_docker=docker-desktop"; fi
"#;

/// Kiểm tra các ứng dụng đã được cài trên máy đích chưa (và phiên bản nào). Trả về các dòng `tên=chuỗi phiên bản`.
#[tauri::command]
async fn deploy_detect(
    app: tauri::AppHandle,
    host_id: Option<String>,
    account_id: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || match host_id.filter(|s| !s.is_empty()) {
        Some(hid) => {
            let cmd = format!("sh -c {}", sh_quote(DETECT_SCRIPT));
            let out = remote_run(&app, &hid, account_id.as_deref().unwrap_or(""), &cmd, None, None)?;
            Ok(String::from_utf8_lossy(&out).to_string())
        }
        None => {
            #[cfg(windows)]
            {
                let _ = &app;
                let enc = ps_encode(DETECT_PS);
                let mut c = new_cmd("powershell.exe");
                c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-EncodedCommand", enc.as_str()]);
                let o = run_cmd(c, None)?;
                return Ok(o.stdout);
            }
            #[cfg(not(windows))]
            {
                let mut c = new_cmd("sh");
                c.args(["-c", DETECT_SCRIPT]);
                let o = run_cmd(c, None)?;
                return Ok(o.stdout);
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

// Đọc cấu hình thật của một ứng dụng trên máy đích (chỉ đọc, không in bí mật).
#[tauri::command]
async fn deploy_inspect(
    app: tauri::AppHandle,
    host_id: Option<String>,
    account_id: Option<String>,
    app_id: String,
) -> Result<String, String> {
    let script = inspect::script(&app_id).ok_or_else(|| "Chưa hỗ trợ đọc cấu hình mục này".to_string())?;
    tauri::async_runtime::spawn_blocking(move || match host_id.filter(|s| !s.is_empty()) {
        Some(hid) => {
            let cmd = format!("sh -c {}", sh_quote(&script));
            let out = remote_run(&app, &hid, account_id.as_deref().unwrap_or(""), &cmd, None, None)?;
            Ok(String::from_utf8_lossy(&out).to_string())
        }
        None => {
            #[cfg(windows)]
            {
                let _ = (&app, &script);
                return Err("Chưa hỗ trợ đọc cấu hình trên Windows".to_string());
            }
            #[cfg(not(windows))]
            {
                let mut c = new_cmd("sh");
                c.args(["-c", script.as_str()]);
                let o = run_cmd(c, None)?;
                return Ok(o.stdout);
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

// ───────────────────────── Phiên bản có sẵn của các ứng dụng (lấy từ nguồn chính thức) ─────────────────────────

fn http_get(url: &str) -> Result<String, String> {
    let mut c = new_cmd("curl");
    c.args(["-fsSL", "-m", "15", "-A", "manager-account", "-H", "Accept: application/json, text/html", url]);
    let o = run_cmd(c, None)?;
    if !o.ok {
        return Err(format!("curl lỗi: {}", o.stderr));
    }
    Ok(o.stdout)
}

/// Mọi chuỗi dạng `<prefix>X.Y.Z<suffix>` trong văn bản, theo thứ tự xuất hiện, không trùng.
fn scan_versions(text: &str, prefix: &str, suffix: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut rest = text;
    while let Some(i) = rest.find(prefix) {
        let after = &rest[i + prefix.len()..];
        let ver: String = after.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        let tail = &after[ver.len()..];
        let parts: Vec<&str> = ver.split('.').collect();
        if parts.len() == 3 && parts.iter().all(|p| !p.is_empty()) && tail.starts_with(suffix) && !out.contains(&ver) {
            out.push(ver);
        }
        rest = after;
    }
    out
}

fn vkey(v: &str) -> (u32, u32, u32) {
    let mut p = v.split('.').map(|x| x.parse::<u32>().unwrap_or(0));
    (p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0))
}

fn ver_item(v: &str, label: &str) -> serde_json::Value {
    serde_json::json!({ "v": v, "label": label })
}

fn ver_docker() -> Result<Vec<serde_json::Value>, String> {
    let html = http_get("https://download.docker.com/linux/static/stable/x86_64/")?;
    let mut vs = scan_versions(&html, "docker-", ".tgz");
    vs.sort_by(|a, b| vkey(b).cmp(&vkey(a)));
    let mut out = vec![ver_item("", "Mới nhất (stable)")];
    let mut majors: Vec<u32> = vec![];
    for v in vs {
        let m = vkey(&v).0;
        if majors.contains(&m) {
            continue;
        }
        majors.push(m);
        out.push(ver_item(&v, &v));
        if majors.len() >= 4 {
            break;
        }
    }
    if out.len() < 2 {
        return Err("Không đọc được danh sách phiên bản Docker".into());
    }
    Ok(out)
}

fn ver_postgres() -> Result<Vec<serde_json::Value>, String> {
    let body = http_get("https://www.postgresql.org/versions.json")?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| "Định dạng versions.json không đúng".to_string())?;
    let arr = v.as_array().ok_or("Định dạng versions.json không đúng")?;
    let mut items: Vec<(u32, String)> = vec![];
    for e in arr {
        let s = |k: &str| {
            e[k].as_str().map(str::to_string).or_else(|| e[k].as_u64().map(|n| n.to_string())).unwrap_or_default()
        };
        if e["supported"].as_bool() == Some(false) {
            continue;
        }
        let (major, minor) = (s("major"), s("latestMinor"));
        if let Ok(m) = major.parse::<u32>() {
            if m >= 10 {
                let full = if minor.is_empty() { major.clone() } else { format!("{major}.{minor}") };
                items.push((m, full));
            }
        }
    }
    items.sort_by(|a, b| b.0.cmp(&a.0));
    items.truncate(5);
    if items.is_empty() {
        return Err("Không đọc được danh sách phiên bản PostgreSQL".into());
    }
    Ok(items.iter().map(|(m, full)| ver_item(&m.to_string(), &format!("{m} · {full}"))).collect())
}

fn ver_redis() -> Result<Vec<serde_json::Value>, String> {
    let body = http_get("https://api.github.com/repos/redis/redis/releases?per_page=100")?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| "Phản hồi GitHub không đúng định dạng".to_string())?;
    let arr = v.as_array().ok_or("GitHub từ chối hoặc giới hạn tần suất truy vấn")?;
    let mut vs: Vec<String> = arr
        .iter()
        .filter(|e| e["prerelease"].as_bool() != Some(true))
        .filter_map(|e| e["tag_name"].as_str())
        .filter(|s| {
            let p: Vec<&str> = s.split('.').collect();
            p.len() == 3 && p.iter().all(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit()))
        })
        .map(str::to_string)
        .collect();
    vs.sort_by(|a, b| vkey(b).cmp(&vkey(a)));
    let mut out = vec![ver_item("", "Mới nhất")];
    let mut lines: Vec<(u32, u32)> = vec![];
    for v in vs {
        let k = vkey(&v);
        if lines.contains(&(k.0, k.1)) {
            continue;
        }
        lines.push((k.0, k.1));
        out.push(ver_item(&v, &v));
        if lines.len() >= 4 {
            break;
        }
    }
    if out.len() < 2 {
        return Err("Không đọc được danh sách phiên bản Redis".into());
    }
    Ok(out)
}

/// Jenkins LTS: các thư mục `2.x.y/` ở get.jenkins.io/war-stable, lấy bản vá mới nhất của mỗi nhánh LTS.
fn ver_jenkins() -> Result<Vec<serde_json::Value>, String> {
    let html = http_get("https://get.jenkins.io/war-stable/")?;
    let mut vs = scan_versions(&html, "href=\"", "/\"");
    vs.retain(|v| vkey(v).0 == 2);
    vs.sort_by(|a, b| vkey(b).cmp(&vkey(a)));
    let mut out = vec![ver_item("", "Mới nhất (LTS)")];
    let mut lines: Vec<u32> = vec![];
    for v in vs {
        let k = vkey(&v).1;
        if lines.contains(&k) {
            continue;
        }
        lines.push(k);
        out.push(ver_item(&v, &v));
        if lines.len() >= 4 {
            break;
        }
    }
    if out.len() < 2 {
        return Err("Không đọc được danh sách phiên bản Jenkins".into());
    }
    Ok(out)
}

fn ver_nginx() -> Result<Vec<serde_json::Value>, String> {
    let html = http_get("https://nginx.org/en/download.html")?;
    let vs = scan_versions(&html, "nginx-", ".tar.gz");
    // quy ước của nginx: số phụ lẻ = mainline, số phụ chẵn = stable
    let mainline = vs.iter().find(|v| vkey(v).1 % 2 == 1);
    let stable = vs.iter().find(|v| vkey(v).1 % 2 == 0);
    match (stable, mainline) {
        (Some(s), Some(m)) => Ok(vec![
            ver_item("stable", &format!("stable · {s}")),
            ver_item("mainline", &format!("mainline · {m}")),
        ]),
        _ => Err("Không đọc được danh sách phiên bản Nginx".into()),
    }
}

/// Phiên bản phát hành (không phải bản thử) của một repo GitHub. `minor_only`: trả về nhánh `X.Y` (dùng cho repo gói Kubernetes).
fn ver_github(repo: &str, minor_only: bool, top: usize) -> Result<Vec<serde_json::Value>, String> {
    let body = http_get(&format!("https://api.github.com/repos/{repo}/releases?per_page=100"))?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| "Phản hồi GitHub không đúng định dạng".to_string())?;
    let arr = v.as_array().ok_or("GitHub từ chối hoặc giới hạn tần suất truy vấn")?;
    let mut vs: Vec<String> = arr
        .iter()
        .filter(|e| e["prerelease"].as_bool() != Some(true) && e["draft"].as_bool() != Some(true))
        .filter_map(|e| e["tag_name"].as_str())
        .map(|s| s.strip_prefix('v').unwrap_or(s))
        .filter(|s| {
            let p: Vec<&str> = s.split('.').collect();
            p.len() == 3 && p.iter().all(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit()))
        })
        .map(str::to_string)
        .collect();
    vs.sort_by(|a, b| vkey(b).cmp(&vkey(a)));
    let mut out = vec![];
    let mut lines: Vec<(u32, u32)> = vec![];
    for v in vs {
        let k = vkey(&v);
        if lines.contains(&(k.0, k.1)) {
            continue;
        }
        lines.push((k.0, k.1));
        if minor_only {
            out.push(ver_item(&format!("{}.{}", k.0, k.1), &format!("{}.{} · {}", k.0, k.1, v)));
        } else {
            out.push(ver_item(&v, &v));
        }
        if lines.len() >= top {
            break;
        }
    }
    if out.is_empty() {
        return Err(format!("Không đọc được danh sách phiên bản của {repo}"));
    }
    Ok(out)
}

/// Lấy danh sách phiên bản đang phát hành của từng ứng dụng trực tiếp từ nguồn chính thức.
/// Ứng dụng nào lỗi thì có mặt trong `errors`, giao diện sẽ dùng danh sách dự phòng cho ứng dụng đó.
#[tauri::command]
async fn deploy_versions() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let jobs: Vec<(&str, std::thread::JoinHandle<Result<Vec<serde_json::Value>, String>>)> = vec![
            ("docker", std::thread::spawn(ver_docker)),
            ("postgres", std::thread::spawn(ver_postgres)),
            ("redis", std::thread::spawn(ver_redis)),
            ("nginx", std::thread::spawn(ver_nginx)),
            ("jenkins", std::thread::spawn(ver_jenkins)),
            ("k8s", std::thread::spawn(|| ver_github("kubernetes/kubernetes", true, 4))),
            ("calico", std::thread::spawn(|| ver_github("projectcalico/calico", false, 4))),
            ("argocd", std::thread::spawn(|| ver_github("argoproj/argo-cd", false, 4))),
            ("harbor", std::thread::spawn(|| ver_github("goharbor/harbor", false, 4))),
        ];
        let mut versions = serde_json::Map::new();
        let mut errors = serde_json::Map::new();
        for (name, h) in jobs {
            match h.join() {
                Ok(Ok(list)) => {
                    versions.insert(name.to_string(), serde_json::Value::Array(list));
                }
                Ok(Err(e)) => {
                    errors.insert(name.to_string(), serde_json::Value::String(e));
                }
                Err(_) => {
                    errors.insert(name.to_string(), serde_json::Value::String("Lỗi nội bộ".into()));
                }
            }
        }
        Ok(serde_json::json!({ "versions": versions, "errors": errors }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Chạy một script cài đặt trong terminal: trên máy này (macOS/Linux) hoặc trên SSH host.
/// Script được truyền nguyên văn; giao diện luôn hiển thị nó cho người dùng xem và xác nhận trước.
#[tauri::command]
async fn deploy_run(
    app: tauri::AppHandle,
    host_id: Option<String>,
    account_id: Option<String>,
    script: String,
    cols: u16,
    rows: u16,
) -> Result<String, String> {
    if script.trim().is_empty() || script.len() > 200_000 {
        return Err("Script không hợp lệ".into());
    }
    match host_id.filter(|s| !s.is_empty()) {
        None => {
            #[cfg(windows)]
            {
                let enc = ps_encode(&script);
                if enc.len() > 30_000 {
                    return Err("Script quá dài để chạy trên Windows".into());
                }
                let mut cmd = CommandBuilder::new("powershell.exe");
                cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-EncodedCommand", enc.as_str()]);
                return spawn_pty(&app, cmd, cols, rows);
            }
            #[cfg(not(windows))]
            {
                let mut cmd = CommandBuilder::new("bash");
                cmd.args(["-c", script.as_str()]);
                return spawn_pty(&app, cmd, cols, rows);
            }
        }
        Some(hid) => {
            let hosts = load_hosts(&app)?;
            let h = hosts.iter().find(|x| x.id == hid).ok_or("Không tìm thấy SSH host này")?;
            let acct = match account_id.filter(|s| !s.is_empty()) {
                Some(id) => Some(find_profile(&app, &id)?),
                None => None,
            };
            let (args, envs) = ssh_args(h, acct.as_ref())?;
            let b64 = B64.encode(script.as_bytes());
            let remote = format!(
                "f=$(mktemp) && echo '{b64}' | base64 -d > \"$f\" && bash \"$f\"; rc=$?; rm -f \"$f\"; exit $rc"
            );
            let mut cmd = CommandBuilder::new("ssh");
            cmd.arg("-t");
            cmd.args(&args);
            cmd.arg(remote);
            for (k, v) in &envs {
                cmd.env(k, v);
            }
            spawn_pty(&app, cmd, cols, rows)
        }
    }
}

#[tauri::command]
async fn term_write(state: tauri::State<'_, Sessions>, id: String, data: String) -> Result<(), String> {
    let mut m = state.0.lock().map_err(|_| "Lỗi nội bộ (khoá phiên)".to_string())?;
    if let Some(s) = m.get_mut(&id) {
        s.writer.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        let _ = s.writer.flush();
    }
    Ok(())
}

#[tauri::command]
async fn term_resize(state: tauri::State<'_, Sessions>, id: String, cols: u16, rows: u16) -> Result<(), String> {
    let m = state.0.lock().map_err(|_| "Lỗi nội bộ (khoá phiên)".to_string())?;
    if let Some(s) = m.get(&id) {
        s.master.resize(pty_size(cols, rows)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn term_close(state: tauri::State<'_, Sessions>, id: String) -> Result<(), String> {
    let mut m = state.0.lock().map_err(|_| "Lỗi nội bộ (khoá phiên)".to_string())?;
    if let Some(mut s) = m.remove(&id) {
        let _ = s.child.kill();
    }
    Ok(())
}

// ───────────────────────── Lưu trữ profile ─────────────────────────

fn data_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let d = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

fn load_profiles(app: &tauri::AppHandle) -> Result<Vec<Profile>, String> {
    let f = data_dir(app)?.join("profiles.json");
    if !f.exists() {
        return Ok(vec![]);
    }
    let s = fs::read_to_string(&f).map_err(|e| e.to_string())?;
    serde_json::from_str(&s).map_err(|e| format!("File profiles.json bị lỗi: {e}"))
}

fn save_profiles(app: &tauri::AppHandle, list: &[Profile]) -> Result<(), String> {
    let f = data_dir(app)?.join("profiles.json");
    let s = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    fs::write(f, s).map_err(|e| e.to_string())
}

fn find_profile(app: &tauri::AppHandle, id: &str) -> Result<Profile, String> {
    load_profiles(app)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| "Không tìm thấy tài khoản này".to_string())
}

/// Lưu private key do user dán vào, quyền 600 (chỉ chủ sở hữu đọc được)
fn write_key(app: &tauri::AppHandle, id: &str, key: &str) -> Result<String, String> {
    let dir = data_dir(app)?.join("keys");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{id}.key"));
    let mut k = key.replace("\r\n", "\n").trim().to_string();
    k.push('\n');
    fs::write(&path, k).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    }
    Ok(path.to_string_lossy().to_string())
}

// ───────────────────────── Phạm vi cấu hình git ─────────────────────────

struct Target {
    repo: Option<String>,
    flag: &'static str,
}

fn target(scope: &str, repo_path: Option<String>) -> Result<Target, String> {
    match scope {
        "global" => Ok(Target { repo: None, flag: "--global" }),
        "repo" => {
            let p = repo_path
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or("Chưa chọn thư mục repo")?;
            let o = git(Some(p.as_str()), &["rev-parse", "--is-inside-work-tree"], None)?;
            if !o.ok || o.stdout != "true" {
                return Err(format!("Thư mục này không phải git repo: {p}"));
            }
            Ok(Target { repo: Some(p), flag: "--local" })
        }
        _ => Err("Phạm vi không hợp lệ".into()),
    }
}

impl Target {
    fn set(&self, key: &str, val: &str) -> Result<(), String> {
        git_ok(self.repo.as_deref(), &["config", self.flag, key, val], None).map(|_| ())
    }
    fn unset(&self, key: &str) {
        // exit code 5 khi chưa có key -> bỏ qua
        let _ = git(self.repo.as_deref(), &["config", self.flag, "--unset-all", key], None);
    }
}

fn cfg_get(repo: Option<&str>, global: bool, args: &[&str]) -> String {
    let mut a: Vec<&str> = vec!["config"];
    if global {
        a.push("--global");
    }
    a.extend_from_slice(args);
    match git(repo, &a, None) {
        Ok(o) if o.ok => o.stdout,
        _ => String::new(),
    }
}

// ───────────────────────── Credential (chế độ token) ─────────────────────────

fn default_helper() -> String {
    if cfg!(target_os = "macos") {
        "osxkeychain".into()
    } else if cfg!(target_os = "windows") {
        "manager".into()
    } else {
        for p in [
            "/usr/lib/git-core/git-credential-libsecret",
            "/usr/libexec/git-core/git-credential-libsecret",
            "/usr/share/doc/git/contrib/credential/libsecret/git-credential-libsecret",
        ] {
            if PathBuf::from(p).exists() {
                return p.to_string();
            }
        }
        "store".into()
    }
}

fn ensure_credential_helper(log: &mut Vec<String>) -> Result<(), String> {
    let o = git(None, &["config", "--get-all", "credential.helper"], None)?;
    if o.stdout.trim().is_empty() {
        let h = default_helper();
        git_ok(None, &["config", "--global", "credential.helper", h.as_str()], None)?;
        log.push(format!("Máy chưa có credential.helper -> đặt global = {h}"));
        if h == "store" {
            log.push("Cảnh báo: helper `store` lưu token dạng chữ thường trong ~/.git-credentials. Nên cài libsecret (gói git-credential-libsecret hoặc libsecret-1-dev rồi build helper) để token nằm trong keyring.".into());
        }
    }
    Ok(())
}

fn store_credential(host: &str, login: &str, token: &str) -> Result<(), String> {
    let input = format!("protocol=https\nhost={host}\nusername={login}\npassword={token}\n\n");
    git_ok(None, &["credential", "approve"], Some(input.as_str())).map(|_| ())
}

// ───────────────────────── Đổi remote SSH <-> HTTPS ─────────────────────────

fn convert_url(url: &str, host: &str, to_ssh: bool) -> Option<String> {
    let u = url.trim();
    let path: String = if let Some(r) = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://")) {
        let r = match r.split_once('@') {
            Some((ui, rest)) if !ui.contains('/') => rest,
            _ => r,
        };
        r.strip_prefix(&format!("{host}/"))?.to_string()
    } else if let Some(r) = u.strip_prefix(&format!("git@{host}:")) {
        r.to_string()
    } else if let Some(r) = u.strip_prefix(&format!("ssh://git@{host}/")) {
        r.to_string()
    } else {
        return None;
    };
    let new = if to_ssh {
        format!("git@{host}:{path}")
    } else {
        format!("https://{host}/{path}")
    };
    if new == u {
        None
    } else {
        Some(new)
    }
}

// ───────────────────────── Commands ─────────────────────────

#[tauri::command]
async fn user_home() -> String {
    home()
}

#[tauri::command]
async fn list_profiles(app: tauri::AppHandle) -> Result<Vec<Profile>, String> {
    load_profiles(&app)
}

// ───────────────────────── Kubernetes (kubeconfig) ─────────────────────────
// Kubeconfig dài và chứa chứng chỉ/token, vượt giới hạn của Credential Manager (Windows),
// nên được mã hoá (ChaCha20-Poly1305) thành file; khoá 32 byte nằm trong keychain của hệ điều hành.

const KUBE_MARK: &str = "# managed-by: Manager Account\n";

fn kube_path(app: &tauri::AppHandle, id: &str) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("kube").join(format!("{id}.enc")))
}

fn kube_store(app: &tauri::AppHandle, id: &str, text: &str) -> Result<(), String> {
    use chacha20poly1305::aead::{Aead, KeyInit};
    let ent = entry(id)?;
    let existing = ent.get_password().ok().and_then(|s| B64.decode(s).ok()).filter(|k| k.len() == 32);
    let key: Vec<u8> = match existing {
        Some(k) => k,
        None => {
            let mut k = [0u8; 32];
            getrandom::getrandom(&mut k).map_err(|e| e.to_string())?;
            ent.set_password(&B64.encode(k))
                .map_err(|e| format!("Không lưu được khoá mã hoá vào keychain: {e}"))?;
            k.to_vec()
        }
    };
    let mut nonce = [0u8; 12];
    getrandom::getrandom(&mut nonce).map_err(|e| e.to_string())?;
    let cipher = chacha20poly1305::ChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(&key));
    let ct = cipher
        .encrypt(chacha20poly1305::Nonce::from_slice(&nonce), text.as_bytes())
        .map_err(|_| "Không mã hoá được kubeconfig".to_string())?;
    let mut out = nonce.to_vec();
    out.extend(ct);
    let path = kube_path(app, id)?;
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    fs::write(&path, out).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn kube_load(app: &tauri::AppHandle, id: &str) -> Result<String, String> {
    use chacha20poly1305::aead::{Aead, KeyInit};
    let key = entry(id)?
        .get_password()
        .ok()
        .and_then(|s| B64.decode(s).ok())
        .filter(|k| k.len() == 32)
        .ok_or("Không đọc được khoá mã hoá kubeconfig từ keychain")?;
    let raw = fs::read(kube_path(app, id)?).map_err(|_| "Chưa có kubeconfig nào được lưu cho cluster này".to_string())?;
    if raw.len() < 13 {
        return Err("File kubeconfig đã lưu bị hỏng".into());
    }
    let (nonce, ct) = raw.split_at(12);
    let cipher = chacha20poly1305::ChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(&key));
    let plain = cipher
        .decrypt(chacha20poly1305::Nonce::from_slice(nonce), ct)
        .map_err(|_| "Không giải mã được kubeconfig (sai khoá hoặc file bị hỏng)".to_string())?;
    String::from_utf8(plain).map_err(|_| "kubeconfig đã lưu không đọc được".to_string())
}

fn kube_remove(app: &tauri::AppHandle, id: &str) {
    if let Ok(p) = kube_path(app, id) {
        let _ = fs::remove_file(p);
    }
}

/// Giá trị của một khoá YAML đơn giản (dòng `key: value`), đủ cho current-context / server.
fn kube_field(text: &str, key: &str) -> Option<String> {
    for l in text.lines() {
        let t = l.trim();
        if let Some(rest) = t.strip_prefix(key) {
            if let Some(v) = rest.strip_prefix(':') {
                let v = v.trim().trim_matches('"').trim_matches('\'');
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

fn kube_validate(text: &str) -> Result<(), String> {
    if !text.contains("clusters:") || kube_field(text, "server").is_none() {
        return Err("Nội dung này không giống kubeconfig (thiếu clusters / server)".into());
    }
    for key in ["certificate-authority", "client-certificate", "client-key", "tokenFile"] {
        if kube_field(text, key).is_some() {
            return Err(format!(
                "kubeconfig đang tham chiếu file ngoài (`{key}`), nên sao lưu sang máy khác sẽ thiếu. \
                 Hãy xuất bản nhúng sẵn: kubectl config view --flatten --minify --raw"
            ));
        }
    }
    Ok(())
}

fn kube_server_host(text: &str) -> String {
    let s = kube_field(text, "server").unwrap_or_default();
    let s = s.split("://").last().unwrap_or("").to_string();
    s.split('/').next().unwrap_or("").to_string()
}

fn kube_config_path() -> PathBuf {
    PathBuf::from(home()).join(".kube").join("config")
}

/// Ghi kubeconfig thành ~/.kube/config. File đang có (không do app quản lý) được sao lưu trước.
fn kube_apply(text: &str) -> Result<Option<PathBuf>, String> {
    let path = kube_config_path();
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let mut backup = None;
    if let Ok(old) = fs::read_to_string(&path) {
        if !old.trim().is_empty() && !old.starts_with(KUBE_MARK) {
            let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let b = path.with_file_name(format!("config.backup-{ts}"));
            fs::copy(&path, &b).map_err(|e| format!("Không sao lưu được ~/.kube/config: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&b, fs::Permissions::from_mode(0o600));
            }
            backup = Some(b);
        }
    }
    let mut body = String::from(KUBE_MARK);
    body.push_str(text.replace("\r\n", "\n").trim_end());
    body.push('\n');
    fs::write(&path, body).map_err(|e| format!("Không ghi được ~/.kube/config: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(backup)
}

/// Cluster đang dùng = ~/.kube/config trỏ cùng server và context (kubectl có thể ghi lại file nên không so từng chữ).
fn kube_is_active(app: &tauri::AppHandle, p: &Profile) -> bool {
    let Ok(cur) = fs::read_to_string(kube_config_path()) else { return false };
    let Ok(mine) = kube_load(app, &p.id) else { return false };
    let s1 = kube_field(&cur, "server");
    s1.is_some()
        && s1 == kube_field(&mine, "server")
        && kube_field(&cur, "current-context") == kube_field(&mine, "current-context")
}

fn save_k8s_profile(app: &tauri::AppHandle, input: ProfileInput) -> Result<Profile, String> {
    let mut list = load_profiles(app)?;
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err("Cần nhập tên hiển thị".into());
    }
    let id = input.id.clone().filter(|s| !s.is_empty()).unwrap_or_else(new_id);
    let existing = list.iter().find(|p| p.id == id).cloned();
    let given = input.kubeconfig.as_deref().map(str::trim).unwrap_or("");
    let text = if !given.is_empty() {
        kube_validate(given)?;
        kube_store(app, &id, given)?;
        given.to_string()
    } else if existing.as_ref().map(|e| e.has_token).unwrap_or(false) {
        kube_load(app, &id)?
    } else {
        return Err("Hãy dán nội dung kubeconfig".into());
    };
    let env = match input.env.as_deref().map(str::trim).unwrap_or("") {
        e @ ("prod" | "staging" | "dev") => e.to_string(),
        _ => String::new(),
    };
    let p = Profile {
        id: id.clone(),
        name,
        host: kube_server_host(&text),
        user_name: String::new(),
        user_email: String::new(),
        auth: "token".to_string(),
        login: String::new(),
        ssh_key_path: String::new(),
        has_token: true,
        has_passphrase: false,
        kind: "k8s".to_string(),
        registry: String::new(),
        scope: String::new(),
        env,
        context: kube_field(&text, "current-context").unwrap_or_default(),
        insecure: false,
    };
    if let Some(i) = list.iter().position(|x| x.id == id) {
        list[i] = p.clone();
    } else {
        list.push(p.clone());
    }
    save_profiles(app, &list)?;
    Ok(p)
}

// ───────────────────────── ArgoCD / Harbor ─────────────────────────

fn cq(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn is_svc(kind: &str) -> bool {
    matches!(kind, "argocd" | "harbor" | "docker")
}

fn svc_norm_url(input: &str) -> String {
    let s = input.trim().trim_end_matches('/');
    if s.is_empty() {
        return String::new();
    }
    if s.starts_with("http://") || s.starts_with("https://") {
        s.to_string()
    } else {
        format!("https://{s}")
    }
}

fn svc_host(url: &str) -> String {
    url.split("://").last().unwrap_or("").split('/').next().unwrap_or("").to_string()
}

fn active_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("active.json"))
}

fn load_active(app: &tauri::AppHandle) -> HashMap<String, String> {
    active_file(app)
        .ok()
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_active(app: &tauri::AppHandle, m: &HashMap<String, String>) {
    if let (Ok(f), Ok(s)) = (active_file(app), serde_json::to_string(m)) {
        let _ = fs::write(f, s);
    }
}

fn svc_key(kind: &str, host: &str) -> String {
    format!("{kind}:{host}")
}

fn svc_is_active(app: &tauri::AppHandle, p: &Profile) -> bool {
    load_active(app).get(&svc_key(&p.kind, &p.host)).map(|s| s == &p.id).unwrap_or(false)
}

fn save_svc_profile(app: &tauri::AppHandle, input: ProfileInput, kind: &str) -> Result<Profile, String> {
    let mut list = load_profiles(app)?;
    let name = input.name.trim().to_string();
    let url = svc_norm_url(input.registry.as_deref().unwrap_or(""));
    if name.is_empty() || url.is_empty() {
        return Err("Cần nhập tên hiển thị và địa chỉ (URL)".into());
    }
    let login = input.login.as_deref().map(str::trim).unwrap_or("").to_string();
    if kind != "argocd" && login.is_empty() {
        return Err("Cần nhập username (hoặc robot account) của registry".into());
    }
    let id = input.id.clone().filter(|s| !s.is_empty()).unwrap_or_else(new_id);
    let existing = list.iter().find(|p| p.id == id).cloned();
    let tok = input.token.as_deref().map(str::trim).unwrap_or("");
    let mut has_token = existing.as_ref().map(|e| e.has_token).unwrap_or(false);
    if !tok.is_empty() {
        entry(&id)?
            .set_password(tok)
            .map_err(|e| format!("Không lưu được vào keychain: {e}"))?;
        has_token = true;
    }
    if !has_token {
        return Err(if kind != "argocd" {
            "Cần nhập mật khẩu hoặc robot secret".into()
        } else {
            "Cần nhập auth token của ArgoCD".into()
        });
    }
    let env = match input.env.as_deref().map(str::trim).unwrap_or("") {
        e @ ("prod" | "staging" | "dev") => e.to_string(),
        _ => String::new(),
    };
    let p = Profile {
        id: id.clone(),
        name,
        host: svc_host(&url),
        user_name: String::new(),
        user_email: String::new(),
        auth: "token".to_string(),
        login,
        ssh_key_path: String::new(),
        has_token,
        has_passphrase: false,
        kind: kind.to_string(),
        registry: url,
        scope: String::new(),
        env,
        context: String::new(),
        insecure: input.insecure.unwrap_or(false),
    };
    if let Some(i) = list.iter().position(|x| x.id == id) {
        list[i] = p.clone();
    } else {
        list.push(p.clone());
    }
    save_profiles(app, &list)?;
    Ok(p)
}

/// Gọi một API qua curl; cấu hình (kể cả thông tin đăng nhập) đi qua stdin để không lộ trong danh sách tiến trình.
fn svc_get(url: &str, auth_line: &str, insecure: bool) -> Result<(String, String), String> {
    let cfg = format!(
        "url = \"{}\"\n{auth_line}header = \"User-Agent: manager-account\"\nheader = \"Accept: application/json\"\n",
        cq(url)
    );
    let mut args = vec!["-sS", "-m", "15", "-K", "-", "-w", "\n%{http_code}"];
    if insecure {
        args.push("-k");
    }
    let mut c = new_cmd("curl");
    c.args(args);
    let o = run_cmd(c, Some(cfg.as_str()))?;
    if !o.ok {
        return Err(format!("curl lỗi: {}", o.stderr));
    }
    Ok(match o.stdout.rsplit_once('\n') {
        Some((b, c)) => (b.to_string(), c.trim().to_string()),
        None => (String::new(), o.stdout.trim().to_string()),
    })
}

fn svc_test(app: &tauri::AppHandle, p: &Profile) -> Result<TestResult, String> {
    let secret = entry(&p.id)?
        .get_password()
        .map_err(|e| format!("Không đọc được bí mật từ keychain: {e}"))?;
    let bad = |m: String| Ok(TestResult { ok: false, message: m });
    let _ = app;
    if p.kind == "docker" {
        let auth = format!("user = \"{}:{}\"\n", cq(&p.login), cq(&secret));
        let hub = p.host == "docker.io" || p.host.ends_with(".docker.io");
        let url = if hub {
            "https://auth.docker.io/token?service=registry.docker.io".to_string()
        } else {
            format!("{}/v2/", p.registry)
        };
        let (_, code) = svc_get(&url, &auth, p.insecure)?;
        return match code.as_str() {
            "200" => Ok(TestResult { ok: true, message: format!("Đăng nhập được registry với {}", p.login) }),
            "401" => bad("Registry từ chối thông tin đăng nhập (HTTP 401).".into()),
            "403" => bad("Tài khoản không có quyền (HTTP 403).".into()),
            c => bad(format!("Phản hồi bất thường (HTTP {c}).")),
        };
    }
    if p.kind == "harbor" {
        let auth = format!("user = \"{}:{}\"\n", cq(&p.login), cq(&secret));
        let (_, code) = svc_get(&format!("{}/api/v2.0/projects?page_size=1", p.registry), &auth, p.insecure)?;
        return match code.as_str() {
            "200" => Ok(TestResult { ok: true, message: format!("Đăng nhập được Harbor với {}", p.login) }),
            "401" => bad("Sai username hoặc mật khẩu / robot secret (HTTP 401).".into()),
            "403" => bad("Tài khoản không có quyền (HTTP 403).".into()),
            c => bad(format!("Phản hồi bất thường (HTTP {c}).")),
        };
    }
    let auth = format!("header = \"Authorization: Bearer {}\"\n", cq(&secret));
    let (body, code) = svc_get(&format!("{}/api/v1/session/userinfo", p.registry), &auth, p.insecure)?;
    match code.as_str() {
        "200" => {
            let v: serde_json::Value = serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
            if v["loggedIn"].as_bool().unwrap_or(false) {
                let who = v["username"].as_str().unwrap_or("?");
                Ok(TestResult { ok: true, message: format!("Token hợp lệ - đăng nhập là {who}") })
            } else {
                bad("Token không hợp lệ hoặc đã hết hạn.".into())
            }
        }
        "401" | "403" => bad("Token sai hoặc đã hết hạn.".into()),
        c => bad(format!("Phản hồi bất thường (HTTP {c}). Kiểm tra lại địa chỉ ArgoCD.")),
    }
}

fn argocd_config_path() -> PathBuf {
    PathBuf::from(home()).join(".config").join("argocd").join("config")
}

fn yq(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

/// Ghi ~/.config/argocd/config gồm mọi tài khoản ArgoCD (mỗi tài khoản là một context) và đặt context hiện tại.
fn argocd_apply(app: &tauri::AppHandle, current: &Profile) -> Result<Option<PathBuf>, String> {
    let list: Vec<Profile> = load_profiles(app)?.into_iter().filter(|p| p.kind == "argocd").collect();
    let ctx_name = |p: &Profile| {
        if list.iter().filter(|x| x.name == p.name).count() > 1 {
            format!("{}-{}", p.name, p.id.chars().take(4).collect::<String>())
        } else {
            p.name.clone()
        }
    };
    let mut contexts = String::from("contexts:\n");
    let mut servers = String::from("servers:\n");
    let mut users = String::from("users:\n");
    let mut seen: Vec<String> = vec![];
    for p in &list {
        let Some(tok) = entry(&p.id).ok().and_then(|e| e.get_password().ok()) else { continue };
        let uname = format!("u-{}", p.id);
        contexts.push_str(&format!("- name: {}\n  server: {}\n  user: {}\n", yq(&ctx_name(p)), yq(&p.host), yq(&uname)));
        if !seen.contains(&p.host) {
            seen.push(p.host.clone());
            servers.push_str(&format!("- server: {}\n", yq(&p.host)));
            if list.iter().any(|x| x.host == p.host && x.insecure) {
                servers.push_str("  insecure: true\n");
            }
            if p.registry.starts_with("http://") {
                servers.push_str("  plain-text: true\n");
            }
        }
        users.push_str(&format!("- name: {}\n  auth-token: {}\n", yq(&uname), yq(&tok)));
    }
    let body = format!("{contexts}current-context: {}\n{servers}{users}", yq(&ctx_name(current)));
    write_managed(&argocd_config_path(), &body)
}

/// Ghi file cấu hình do app quản lý (có dòng đánh dấu). File đang có mà không do app ghi được sao lưu trước.
fn write_managed(path: &std::path::Path, body: &str) -> Result<Option<PathBuf>, String> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let mut backup = None;
    if let Ok(old) = fs::read_to_string(path) {
        if !old.trim().is_empty() && !old.starts_with(KUBE_MARK) {
            let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let b = path.with_file_name(format!("{name}.backup-{ts}"));
            fs::copy(path, &b).map_err(|e| format!("Không sao lưu được file cấu hình cũ: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&b, fs::Permissions::from_mode(0o600));
            }
            backup = Some(b);
        }
    }
    fs::write(path, format!("{KUBE_MARK}{body}")).map_err(|e| format!("Không ghi được {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(backup)
}

fn svc_apply(app: &tauri::AppHandle, p: &Profile) -> Result<Vec<String>, String> {
    let mut log: Vec<String> = vec![];
    if p.kind != "argocd" {
        let secret = entry(&p.id)?
            .get_password()
            .map_err(|e| format!("Không đọc được bí mật từ keychain: {e}"))?;
        let mut c = new_cmd("docker");
        c.args(["login", p.host.as_str(), "-u", p.login.as_str(), "--password-stdin"]);
        let o = run_cmd(c, Some(secret.as_str()))?;
        if !o.ok {
            let e = if o.stderr.is_empty() { o.stdout } else { o.stderr };
            return Err(format!("docker login lỗi: {e}"));
        }
        log.push(format!("docker login {} (user {})", p.host, p.login));
    } else {
        let backup = argocd_apply(app, p)?;
        log.push(format!("~/.config/argocd/config -> context {}", p.name));
        if let Some(b) = backup {
            log.push(format!("Đã sao lưu file cũ: {}", b.display()));
        }
    }
    let mut m = load_active(app);
    m.insert(svc_key(&p.kind, &p.host), p.id.clone());
    save_active(app, &m);
    Ok(log)
}

fn save_npm_profile(app: &tauri::AppHandle, input: ProfileInput) -> Result<Profile, String> {
    let mut list = load_profiles(app)?;
    let name = input.name.trim().to_string();
    let registry_in = input.registry.as_deref().map(str::trim).unwrap_or("");
    if name.is_empty() || registry_in.is_empty() {
        return Err("Cần nhập đủ: tên hiển thị và registry".into());
    }
    let registry = norm_registry(registry_in);
    let mut scope = input.scope.as_deref().map(str::trim).unwrap_or("").to_string();
    scope = scope.trim_end_matches(':').to_string();
    if !scope.is_empty() && !scope.starts_with('@') {
        scope = format!("@{scope}");
    }
    let id = input.id.clone().filter(|s| !s.is_empty()).unwrap_or_else(new_id);
    let existing = list.iter().find(|p| p.id == id).cloned();

    let mut p = Profile {
        id: id.clone(),
        name,
        host: registry_host(&registry),
        user_name: String::new(),
        user_email: String::new(),
        auth: "token".to_string(),
        login: String::new(),
        ssh_key_path: String::new(),
        has_token: false,
        has_passphrase: false,
        kind: "npm".to_string(),
        registry,
        scope,
        env: String::new(),
        context: String::new(),
        insecure: false,
    };
    let tok = input.token.as_deref().map(str::trim).unwrap_or("");
    if !tok.is_empty() {
        entry(&id)?
            .set_password(tok)
            .map_err(|e| format!("Không lưu được token vào keychain: {e}"))?;
        p.has_token = true;
    } else if let Some(e) = &existing {
        p.has_token = e.has_token;
    }
    if !p.has_token {
        return Err("Cần nhập token (npm access token)".into());
    }
    if let Some(i) = list.iter().position(|x| x.id == id) {
        list[i] = p.clone();
    } else {
        list.push(p.clone());
    }
    save_profiles(app, &list)?;
    Ok(p)
}

#[tauri::command]
async fn save_profile(app: tauri::AppHandle, input: ProfileInput) -> Result<Profile, String> {
    if input.kind.as_deref() == Some("npm") {
        return save_npm_profile(&app, input);
    }
    if input.kind.as_deref() == Some("ssh") {
        return save_ssh_profile(&app, input);
    }
    if input.kind.as_deref() == Some("k8s") {
        return save_k8s_profile(&app, input);
    }
    if input.kind.as_deref() == Some("argocd") {
        return save_svc_profile(&app, input, "argocd");
    }
    if input.kind.as_deref() == Some("harbor") {
        return save_svc_profile(&app, input, "harbor");
    }
    if input.kind.as_deref() == Some("docker") {
        return save_svc_profile(&app, input, "docker");
    }
    let mut list = load_profiles(&app)?;
    let name = input.name.trim().to_string();
    let host = norm_host(&input.host);
    let user_name = input.user_name.trim().to_string();
    let user_email = input.user_email.trim().to_string();
    if name.is_empty() || host.is_empty() || user_name.is_empty() || user_email.is_empty() {
        return Err("Cần nhập đủ: tên hiển thị, host, user.name, user.email".into());
    }
    let id = input
        .id
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(new_id);
    let existing = list.iter().find(|p| p.id == id).cloned();

    let mut p = Profile {
        id: id.clone(),
        name,
        host,
        user_name,
        user_email,
        auth: input.auth.clone(),
        login: String::new(),
        ssh_key_path: String::new(),
        has_token: false,
        has_passphrase: false,
        kind: "git".to_string(),
        registry: String::new(),
        scope: String::new(),
        env: String::new(),
        context: String::new(),
        insecure: false,
    };

    match input.auth.as_str() {
        "ssh" => {
            let pasted = input.ssh_private_key.as_deref().map(str::trim).unwrap_or("");
            if !pasted.is_empty() {
                p.ssh_key_path = write_key(&app, &id, pasted)?;
            } else {
                let given = input.ssh_key_path.as_deref().map(str::trim).unwrap_or("");
                if !given.is_empty() {
                    p.ssh_key_path = given.to_string();
                } else if let Some(e) = &existing {
                    p.ssh_key_path = e.ssh_key_path.clone();
                }
            }
            if p.ssh_key_path.is_empty() {
                return Err("Hãy chọn file SSH key hoặc dán private key".into());
            }
            let full = expand(&p.ssh_key_path);
            if !PathBuf::from(&full).exists() {
                return Err(format!("Không thấy file key: {full}"));
            }
        }
        "token" => {
            let login = input.login.as_deref().map(str::trim).unwrap_or("");
            if login.is_empty() {
                return Err("Cần nhập username đăng nhập (chế độ token)".into());
            }
            p.login = login.to_string();
            let tok = input.token.as_deref().map(str::trim).unwrap_or("");
            if !tok.is_empty() {
                entry(&id)?
                    .set_password(tok)
                    .map_err(|e| format!("Không lưu được token vào keychain: {e}"))?;
                p.has_token = true;
            } else if let Some(e) = &existing {
                p.has_token = e.has_token;
            }
            if !p.has_token {
                return Err("Cần nhập Personal Access Token".into());
            }
        }
        _ => return Err("Kiểu đăng nhập không hợp lệ".into()),
    }

    if let Some(i) = list.iter().position(|x| x.id == id) {
        list[i] = p.clone();
    } else {
        list.push(p.clone());
    }
    save_profiles(&app, &list)?;
    Ok(p)
}

/// Trả về token (trong keychain) hoặc nội dung private key của một tài khoản,
/// để người dùng xem lại ngay trong form sửa. Chỉ chạy cục bộ, không gửi đi đâu.
#[tauri::command]
async fn reveal_secret(app: tauri::AppHandle, id: String) -> Result<String, String> {
    require_auth(&app).await?;
    let list = load_profiles(&app)?;
    let p = list.iter().find(|x| x.id == id).ok_or("Không tìm thấy tài khoản")?;
    if p.kind == "k8s" {
        return kube_load(&app, &p.id);
    }
    if p.auth == "token" {
        return entry(&p.id)?
            .get_password()
            .map_err(|_| "Chưa có token nào được lưu cho tài khoản này".to_string());
    }
    let path = expand(&p.ssh_key_path);
    fs::read_to_string(&path).map_err(|e| format!("Không đọc được file key ({path}): {e}"))
}

/// Mật khẩu SSH đã lưu của một tài khoản (để xem lại trong form sửa).
#[tauri::command]
async fn reveal_password(app: tauri::AppHandle, id: String) -> Result<String, String> {
    require_auth(&app).await?;
    let p = find_profile(&app, &id)?;
    entry(&p.id)?
        .get_password()
        .map_err(|_| "Chưa có mật khẩu nào được lưu cho tài khoản này".to_string())
}

/// Passphrase của key SSH đã lưu (để xem lại trong form sửa).
#[tauri::command]
async fn reveal_passphrase(app: tauri::AppHandle, id: String) -> Result<String, String> {
    require_auth(&app).await?;
    let p = find_profile(&app, &id)?;
    entry(&pp_key(&p.id))?
        .get_password()
        .map_err(|_| "Chưa có passphrase nào được lưu cho tài khoản này".to_string())
}

#[tauri::command]
async fn delete_profile(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let mut list = load_profiles(&app)?;
    let Some(p) = list.iter().find(|p| p.id == id).cloned() else {
        return Ok(());
    };
    list.retain(|x| x.id != id);
    save_profiles(&app, &list)?;

    if let Ok(e) = entry(&id) {
        let _ = e.delete_credential();
    }
    if let Ok(e) = entry(&pp_key(&id)) {
        let _ = e.delete_credential();
    }
    if p.kind == "k8s" {
        kube_remove(&app, &id);
    }
    if is_svc(&p.kind) {
        let mut m = load_active(&app);
        m.retain(|_, v| v != &id);
        save_active(&app, &m);
    }
    if p.kind == "git" && p.auth == "token" && !p.login.is_empty() {
        let input = format!("protocol=https\nhost={}\nusername={}\n\n", p.host, p.login);
        let _ = git(None, &["credential", "reject"], Some(input.as_str()));
    }
    if let Ok(d) = data_dir(&app) {
        let kp = d.join("keys").join(format!("{id}.key"));
        let _ = fs::remove_file(kp);
    }
    Ok(())
}

#[tauri::command]
async fn apply_profile(
    app: tauri::AppHandle,
    id: String,
    scope: String,
    repo_path: Option<String>,
    convert_remote: bool,
) -> Result<Vec<String>, String> {
    let p = find_profile(&app, &id)?;
    let mut log: Vec<String> = vec![];
    if p.kind == "k8s" {
        let text = kube_load(&app, &p.id)?;
        let backup = kube_apply(&text)?;
        log.push(format!(
            "~/.kube/config -> {} (context: {})",
            p.name,
            if p.context.is_empty() { "mặc định".to_string() } else { p.context.clone() }
        ));
        if let Some(b) = backup {
            log.push(format!("Đã sao lưu file cũ: {}", b.display()));
        }
        return Ok(log);
    }
    if is_svc(&p.kind) {
        return svc_apply(&app, &p);
    }
    let t = target(&scope, repo_path)?;
    let where_ = if t.repo.is_some() { "repo" } else { "toàn máy" };

    if p.kind == "ssh" {
        return Err("Tài khoản SSH được dùng ở menu SSH host: chọn host rồi bấm tài khoản để kết nối.".into());
    }
    if p.kind == "npm" {
        let token = entry(&p.id)?
            .get_password()
            .map_err(|e| format!("Không đọc được token từ keychain: {e}"))?;
        let path = npmrc_path(t.repo.as_deref());
        npmrc_set(&path, &npm_auth_key(&p.registry), &token)?;
        let reg_key = if p.scope.is_empty() { "registry".to_string() } else { format!("{}:registry", p.scope) };
        npmrc_set(&path, &reg_key, &p.registry)?;
        log.push(format!("[{where_}] {} -> {}", reg_key, p.registry));
        log.push(format!("[{where_}] {} = *** (token ghi vào {})", npm_auth_key(&p.registry), path.display()));
        return Ok(log);
    }

    t.set("user.name", &p.user_name)?;
    t.set("user.email", &p.user_email)?;
    log.push(format!("[{where_}] user.name = {}", p.user_name));
    log.push(format!("[{where_}] user.email = {}", p.user_email));
    // Chế độ toàn máy: cấu hình ghi đè (includeIf trong ~/.gitconfig) làm commit trong thư mục đó
    // mang tên khác tài khoản vừa chọn -> báo rõ để người dùng biết.
    if t.repo.is_none() {
        let inc = cfg_get(None, true, &["--get-regexp", r"^includeif\..*\.path$"]);
        for l in inc.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let cond = l
                .split_once(' ')
                .map(|(k, _)| k.trim_start_matches("includeif.").trim_end_matches(".path"))
                .unwrap_or(l);
            log.push(format!(
                "Cảnh báo: ~/.gitconfig có includeIf \"{cond}\" - thư mục khớp điều kiện này có thể vẫn commit bằng tên/email khác tài khoản vừa chọn."
            ));
        }
    }

    let cred_key = format!("credential.https://{}.username", p.host);
    if p.auth == "ssh" {
        if p.ssh_key_path.trim().is_empty() {
            return Err("Tài khoản này chưa có SSH key".into());
        }
        let cmd = ssh_command(&p.ssh_key_path);
        t.set("core.sshCommand", &cmd)?;
        t.unset(&cred_key);
        log.push(format!("[{where_}] core.sshCommand = {cmd}"));
    } else {
        let token = entry(&p.id)?
            .get_password()
            .map_err(|e| format!("Không đọc được token từ keychain: {e}"))?;
        t.unset("core.sshCommand");
        ensure_credential_helper(&mut log)?;
        store_credential(&p.host, &p.login, &token)?;
        t.set(&cred_key, &p.login)?;
        log.push(format!(
            "[{where_}] {cred_key} = {} (token nạp vào credential helper)",
            p.login
        ));
    }

    if convert_remote {
        if let Some(repo) = t.repo.as_deref() {
            let names = git(Some(repo), &["remote"], None)?.stdout;
            for n in names.lines().map(str::trim).filter(|s| !s.is_empty()) {
                let url = git(Some(repo), &["remote", "get-url", n], None)?.stdout;
                if let Some(new) = convert_url(&url, &p.host, p.auth == "ssh") {
                    git_ok(Some(repo), &["remote", "set-url", n, new.as_str()], None)?;
                    log.push(format!("remote {n}: {} -> {}", mask(&url), mask(&new)));
                }
            }
        }
    }
    Ok(log)
}

#[tauri::command]
async fn get_current(
    app: tauri::AppHandle,
    scope: String,
    repo_path: Option<String>,
) -> Result<Current, String> {
    let git_version = git_ok(None, &["--version"], None)?.stdout;
    let t = target(&scope, repo_path)?;
    let repo = t.repo.as_deref();
    let global = repo.is_none();

    let name = cfg_get(repo, global, &["--get", "user.name"]);
    let email = cfg_get(repo, global, &["--get", "user.email"]);
    let ssh_cmd = cfg_get(repo, global, &["--get", "core.sshCommand"]);
    let creds_raw = cfg_get(repo, global, &["--get-regexp", r"^credential\..*\.username$"]);
    // "Đang dùng" chỉ tính theo cấu hình của chính phạm vi đang xem: ở chế độ repo, giá trị kế thừa
    // từ toàn máy không được coi là tài khoản của repo.
    let (act_creds, act_ssh, inherited) = if repo.is_some() {
        (
            cfg_get(repo, false, &["--local", "--get-regexp", r"^credential\..*\.username$"]),
            cfg_get(repo, false, &["--local", "--get", "core.sshCommand"]),
            cfg_get(repo, false, &["--local", "--get", "user.email"]).is_empty(),
        )
    } else {
        (creds_raw.clone(), ssh_cmd.clone(), false)
    };
    let credential_users: Vec<String> = creds_raw
        .lines()
        .filter_map(|l| l.split_once(' ').map(|(_, v)| v.trim().to_string()))
        .collect();

    let remotes: Vec<String> = if repo.is_some() {
        let raw = git(repo, &["remote", "-v"], None)
            .map(|o| o.stdout)
            .unwrap_or_default();
        raw.lines()
            .filter(|l| l.contains("(fetch)"))
            .map(|l| mask(&l.replace('\t', " ").replace(" (fetch)", "")))
            .collect()
    } else {
        vec![]
    };

    let profiles = load_profiles(&app)?;
    // credential.https://<host>.username -> (host, username)
    let cred_pairs: Vec<(String, String)> = act_creds
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(' ')?;
            let host = k
                .strip_prefix("credential.https://")?
                .strip_suffix(".username")?;
            Some((host.to_lowercase(), v.trim().to_string()))
        })
        .collect();
    // Tài khoản đang hoạt động = cấu hình đăng nhập của nó đang được git dùng
    let active_ids: Vec<String> = profiles
        .iter()
        .filter(|p| {
            if p.kind == "ssh" {
                return false;
            }
            if p.kind == "k8s" {
                return kube_is_active(&app, p);
            }
            if is_svc(&p.kind) {
                return svc_is_active(&app, p);
            }
            if p.kind == "npm" {
                let path = npmrc_path(repo);
                let have = npmrc_get(&path, &npm_auth_key(&p.registry));
                let tok = entry(&p.id).ok().and_then(|e| e.get_password().ok());
                return match (have, tok) {
                    (Some(a), Some(b)) => a == b,
                    _ => false,
                };
            }
            if p.auth == "ssh" {
                !act_ssh.is_empty() && act_ssh.contains(&expand(&p.ssh_key_path).replace('\\', "/"))
            } else {
                cred_pairs.iter().any(|(h, u)| *h == p.host && *u == p.login)
            }
        })
        .map(|p| p.id.clone())
        .collect();

    Ok(Current {
        git_version,
        name,
        email,
        ssh_command: ssh_cmd,
        credential_users,
        remotes,
        active_ids,
        inherited,
    })
}

#[tauri::command]
async fn test_profile(app: tauri::AppHandle, id: String) -> Result<TestResult, String> {
    let p = find_profile(&app, &id)?;

    if p.kind == "ssh" {
        return Ok(TestResult {
            ok: false,
            message: "Tài khoản SSH được thử bằng cách kết nối tới một SSH host.".into(),
        });
    }
    if is_svc(&p.kind) {
        let (app2, p2) = (app.clone(), p.clone());
        return tauri::async_runtime::spawn_blocking(move || svc_test(&app2, &p2))
            .await
            .map_err(|e| e.to_string())?;
    }
    if p.kind == "k8s" {
        let text = kube_load(&app, &p.id)?;
        let tmp = data_dir(&app)?.join("kube").join(format!("{}.test.yaml", p.id));
        fs::write(&tmp, &text).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        }
        let tmp_s = tmp.to_string_lossy().to_string();
        let mut c = new_cmd("kubectl");
        c.args(["--kubeconfig", tmp_s.as_str(), "get", "--raw", "/version", "--request-timeout=10s"]);
        let res = tauri::async_runtime::spawn_blocking(move || run_cmd(c, None))
            .await
            .map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&tmp);
        let o = res?;
        if !o.ok {
            let e = if o.stderr.is_empty() { o.stdout } else { o.stderr };
            return Ok(TestResult { ok: false, message: format!("Không kết nối được cluster: {e}") });
        }
        let v: serde_json::Value = serde_json::from_str(&o.stdout).unwrap_or(serde_json::Value::Null);
        let ver = v["gitVersion"].as_str().unwrap_or("?");
        return Ok(TestResult { ok: true, message: format!("Kết nối được - Kubernetes {ver}") });
    }
    if p.kind == "npm" {
        let token = entry(&p.id)?
            .get_password()
            .map_err(|e| format!("Không đọc được token từ keychain: {e}"))?;
        // Đưa token qua stdin để không lộ trong danh sách tiến trình
        let cfg = format!(
            "url = \"{}-/whoami\"\nheader = \"Authorization: Bearer {token}\"\nheader = \"User-Agent: manager-account\"\nheader = \"Accept: application/json\"\n",
            p.registry
        );
        let mut c = new_cmd("curl");
        c.args(["-sS", "-m", "15", "-K", "-", "-w", "\n%{http_code}"]);
        let o = run_cmd(c, Some(cfg.as_str()))?;
        if !o.ok {
            return Ok(TestResult { ok: false, message: format!("curl lỗi: {}", o.stderr) });
        }
        let (body, code) = o.stdout.rsplit_once('\n').unwrap_or((o.stdout.as_str(), ""));
        return Ok(match code.trim() {
            "200" => {
                let v: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
                let who = v["username"].as_str().unwrap_or("?");
                TestResult { ok: true, message: format!("Token hợp lệ - đăng nhập là @{who}") }
            }
            "401" | "403" => TestResult {
                ok: false,
                message: "Token sai hoặc đã hết hạn (HTTP 401).".into(),
            },
            "404" => TestResult {
                ok: false,
                message: "Registry này không hỗ trợ kiểm tra token (không có /-/whoami).".into(),
            },
            c => TestResult { ok: false, message: format!("Phản hồi bất thường (HTTP {c}).") },
        });
    }

    if p.auth == "ssh" {
        let key = expand(&p.ssh_key_path);
        if !PathBuf::from(&key).exists() {
            return Ok(TestResult { ok: false, message: format!("Không thấy file key: {key}") });
        }
        let mut c = new_cmd("ssh");
        c.args([
            "-i",
            key.as_str(),
            "-o",
            "IdentitiesOnly=yes",
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-o",
            "ConnectTimeout=10",
            "-T",
        ])
        .arg(format!("git@{}", p.host));
        let o = run_cmd(c, None)?;
        let text = format!("{}\n{}", o.stderr, o.stdout).trim().to_string();
        let low = text.to_lowercase();
        let ok = low.contains("success")
            || low.contains("welcome")
            || low.contains("logged in as")
            || low.contains("authenticated");
        let message = if text.is_empty() { "(không có phản hồi)".to_string() } else { text };
        return Ok(TestResult { ok, message });
    }

    // Chế độ token: gọi API của GitHub/GitLab
    let token = entry(&p.id)?
        .get_password()
        .map_err(|e| format!("Không đọc được token từ keychain: {e}"))?;
    let (url, header) = if p.host == "github.com" {
        (
            "https://api.github.com/user".to_string(),
            format!("Authorization: Bearer {token}"),
        )
    } else if p.host.contains("gitlab") {
        (
            format!("https://{}/api/v4/user", p.host),
            format!("PRIVATE-TOKEN: {token}"),
        )
    } else {
        return Ok(TestResult {
            ok: false,
            message: "Chưa hỗ trợ test token cho host này (chỉ GitHub/GitLab).".into(),
        });
    };
    // Đưa token qua stdin để không lộ trong danh sách tiến trình
    let cfg = format!(
        "url = \"{url}\"\nheader = \"{header}\"\nheader = \"User-Agent: manager-account\"\nheader = \"Accept: application/json\"\n"
    );
    let mut c = new_cmd("curl");
    c.args(["-sS", "-m", "15", "-K", "-", "-w", "\n%{http_code}"]);
    let o = run_cmd(c, Some(cfg.as_str()))?;
    if !o.ok {
        return Ok(TestResult { ok: false, message: format!("curl lỗi: {}", o.stderr) });
    }
    let (body, code) = o.stdout.rsplit_once('\n').unwrap_or((o.stdout.as_str(), ""));
    match code.trim() {
        "200" => {
            let v: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
            let who = v["login"].as_str().or(v["username"].as_str()).unwrap_or("?");
            Ok(TestResult { ok: true, message: format!("Token hợp lệ - đăng nhập là @{who}") })
        }
        "401" => Ok(TestResult {
            ok: false,
            message: "Token sai hoặc đã hết hạn (HTTP 401).".into(),
        }),
        c => Ok(TestResult { ok: false, message: format!("Phản hồi bất thường (HTTP {c}).") }),
    }
}

// ───────────────────────── Kiểm tra bản cập nhật ─────────────────────────

fn ver_parts(s: &str) -> Vec<u64> {
    s.trim()
        .trim_start_matches(['v', 'V'])
        .split(|c: char| !c.is_ascii_digit())
        .filter(|x| !x.is_empty())
        .map(|x| x.parse().unwrap_or(0))
        .collect()
}

fn is_newer(latest: &str, current: &str) -> bool {
    let a = ver_parts(latest);
    let b = ver_parts(current);
    for i in 0..a.len().max(b.len()) {
        let x = *a.get(i).unwrap_or(&0);
        let y = *b.get(i).unwrap_or(&0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// Chỉ gửi một yêu cầu GET tới GitHub Releases. Không gửi bất kỳ dữ liệu nào của người dùng.
#[tauri::command]
async fn check_update(app: tauri::AppHandle) -> Result<UpdateInfo, String> {
    let current = app.package_info().version.to_string();
    let cfg = format!(
        "url = \"https://api.github.com/repos/{UPDATE_REPO}/releases/latest\"\nheader = \"User-Agent: manager-account\"\nheader = \"Accept: application/vnd.github+json\"\n"
    );
    let mut c = new_cmd("curl");
    c.args(["-sS", "-m", "10", "-K", "-", "-w", "\n%{http_code}"]);
    let o = run_cmd(c, Some(cfg.as_str()))?;
    if !o.ok {
        return Err(format!("Không kết nối được tới GitHub: {}", o.stderr));
    }
    let (body, code) = o.stdout.rsplit_once('\n').unwrap_or((o.stdout.as_str(), ""));
    let mut info = UpdateInfo {
        current: current.clone(),
        latest: String::new(),
        has_update: false,
        none_published: false,
        url: format!("https://github.com/{UPDATE_REPO}/releases"),
        notes: String::new(),
    };
    match code.trim() {
        "200" => {
            let v: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
            let tag = v["tag_name"].as_str().unwrap_or("").to_string();
            if tag.is_empty() {
                return Err("GitHub trả về dữ liệu không đọc được.".into());
            }
            info.has_update = is_newer(&tag, &current);
            if let Some(u) = v["html_url"].as_str() {
                info.url = u.to_string();
            }
            info.notes = v["body"].as_str().unwrap_or("").chars().take(600).collect();
            info.latest = tag;
            Ok(info)
        }
        "404" => {
            info.none_published = true;
            Ok(info)
        }
        "403" | "429" => Err("GitHub tạm giới hạn số lần kiểm tra, hãy thử lại sau ít phút.".into()),
        c => Err(format!("GitHub phản hồi bất thường (HTTP {c}).")),
    }
}

#[derive(Clone, Serialize)]
struct UpdateProgress {
    phase: String,
    downloaded: u64,
    total: u64,
}

/// Tải bản mới từ GitHub Releases, kiểm tra chữ ký số, cài đặt rồi khởi động lại app.
#[tauri::command]
async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;

    // Chưa có khoá công khai (chưa chạy `pnpm set:pubkey`) thì không thể kiểm tra chữ ký -> không cài
    let pubkey_ok = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|v| v.get("pubkey"))
        .and_then(|p| p.as_str())
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    if !pubkey_ok {
        return Err("Chưa thiết lập khoá ký cập nhật. Xem README, mục “Thiết lập cập nhật tự động”.".into());
    }

    let updater = app
        .updater()
        .map_err(|e| format!("Chưa cấu hình cập nhật tự động: {e}"))?;
    let update = updater
        .check()
        .await
        .map_err(|e| format!("Không kiểm tra được bản mới: {e}"))?
        .ok_or("Bạn đang dùng bản mới nhất.")?;

    let mut downloaded: u64 = 0;
    let h1 = app.clone();
    let h2 = app.clone();
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = h1.emit(
                    "update-progress",
                    UpdateProgress { phase: "downloading".into(), downloaded, total: total.unwrap_or(0) },
                );
            },
            move || {
                let _ = h2.emit(
                    "update-progress",
                    UpdateProgress { phase: "installing".into(), downloaded: 0, total: 0 },
                );
            },
        )
        .await
        .map_err(|e| format!("Cập nhật thất bại: {e}"))?;

    app.restart()
}

/// Mở trang tải bản mới bằng trình duyệt mặc định (chỉ cho phép đúng repo của app)
#[tauri::command]
async fn open_release_page(url: String) -> Result<(), String> {
    let prefix = format!("https://github.com/{UPDATE_REPO}");
    if !(url == prefix || url.starts_with(&format!("{prefix}/"))) {
        return Err("Địa chỉ không hợp lệ.".into());
    }
    let c = if cfg!(target_os = "macos") {
        let mut c = new_cmd("open");
        c.arg(&url);
        c
    } else if cfg!(target_os = "windows") {
        let mut c = new_cmd("rundll32");
        c.arg("url.dll,FileProtocolHandler").arg(&url);
        c
    } else {
        let mut c = new_cmd("xdg-open");
        c.arg(&url);
        c
    };
    run_cmd(c, None).map(|_| ())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // ssh gọi lại chính file này làm SSH_ASKPASS để điền mật khẩu: không mở giao diện
    if let Ok(id) = std::env::var("MA_ASKPASS_ID") {
        askpass_mode(&id);
        return;
    }
    tauri::Builder::default()
        .manage(Sessions::default())
        .manage(AuthState::default())
        .manage(StatsState { sys: Mutex::new(sysinfo::System::new()), started: std::time::Instant::now() })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            user_home, get_stats, get_security, set_security, reveal_passphrase, backup_export, backup_inspect, backup_import, ssh_keygen, ssh_public_key, open_url, rules_list, rules_save, rules_delete, rules_sync, reveal_secret, reveal_password, list_hosts, save_host, delete_host, sftp_list, sftp_download, sftp_upload, sftp_mkdir, sftp_rename, sftp_remove, term_open,
            deploy_run, deploy_detect, deploy_inspect, k8s_manage::deploy_k8s, k8s_manage::sudo_pw_get, k8s_manage::sudo_pw_set, k8s_manage::sudo_pw_clear, deploy_versions, term_write, term_resize, term_close,
            list_profiles,
            save_profile,
            delete_profile,
            apply_profile,
            get_current,
            test_profile,
            check_update,
            install_update,
            open_release_page
        ])
        .build(tauri::generate_context!())
        .expect("lỗi khi chạy ứng dụng Tauri")
        .run(|app, event| {
            // Thoát app thì đóng hẳn mọi phiên ssh đang mở, không để tiến trình ssh chạy ngầm
            if let tauri::RunEvent::Exit = event {
                if let Ok(mut m) = app.state::<Sessions>().0.lock() {
                    for (_, s) in m.iter_mut() {
                        let _ = s.child.kill();
                    }
                    m.clear();
                }
            }
        });
}
