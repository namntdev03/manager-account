//! Bảng "Cấu hình" của Kubernetes: đọc namespace/service/deployment/pod thật và thao tác (tạo, xoá namespace, restart deployment).
//! Tham số được kiểm tra chặt (tên DNS-1123) trước khi đưa vào script.
use crate::inspect::PRELUDE;

// Thao tác đơn lẻ: không chạy lại bước dò kết nối (danh sách đã dò rồi), chọn cấu hình theo file có sẵn.
const FAST_KPICK: &str = r###"kpick() {
  has kubectl || { echo "(máy này chưa có lệnh kubectl)"; return 1; }
  if [ -n "$KUBECONFIG" ] || [ -f "$HOME/.kube/config" ]; then KC="kubectl --request-timeout=15s"; return 0; fi
  if [ -r /etc/kubernetes/admin.conf ]; then KC="kubectl --request-timeout=15s --kubeconfig /etc/kubernetes/admin.conf"; return 0; fi
  if [ "$S" != NOSUDO ] && [ -f /etc/kubernetes/admin.conf ]; then KC="$S kubectl --request-timeout=15s --kubeconfig /etc/kubernetes/admin.conf"; return 0; fi
  echo "(không tìm thấy kubeconfig dùng được)"; return 1
}
"###;

const ROOT_FAST: &str = r###"kpick() {
  has kubectl || { echo "(máy này chưa có lệnh kubectl)"; return 1; }
  if [ "$(id -u)" -eq 0 ]; then P=""; else P=sudo_pw; fi
  KC="$P kubectl --request-timeout=15s --kubeconfig /etc/kubernetes/admin.conf"
  return 0
}
"###;

const PROTECTED: [&str; 4] = ["default", "kube-system", "kube-public", "kube-node-lease"];

const LIST: &str = r###"echo "@@ nodes"
$KC get nodes --no-headers 2>&1 | head -n 50
echo "@@ ns"
$KC get ns -o jsonpath='{range .items[*]}{.metadata.name}{"\t"}{.status.phase}{"\n"}{end}' 2>&1
echo "@@ svc"
$KC get svc -A -o jsonpath='{range .items[*]}{.metadata.namespace}{"\t"}{.metadata.name}{"\t"}{.spec.type}{"\t"}{.spec.clusterIP}{"\t"}{.spec.ports[*].port}{"\n"}{end}' 2>&1
echo "@@ deploy"
$KC get deploy -A -o jsonpath='{range .items[*]}{.metadata.namespace}{"\t"}{.metadata.name}{"\t"}{.status.readyReplicas}{"/"}{.spec.replicas}{"\n"}{end}' 2>&1
echo "@@ secret"
$KC get secret -A -o go-template='{{range .items}}{{if ne .type "helm.sh/release.v1"}}{{.metadata.namespace}}{{"\t"}}{{.metadata.name}}{{"\t"}}{{.type}}{{"\t"}}{{range $k,$v := .data}}{{$k}} {{end}}{{"\n"}}{{end}}{{end}}' 2>&1
echo "@@ pods"
$KC get pods -A -o jsonpath='{range .items[*]}{.metadata.namespace}{"\t"}{.metadata.name}{"\t"}{.status.phase}{"\n"}{end}' 2>&1
"###;

fn dns(s: Option<&String>) -> Result<String, String> {
    let s = s.ok_or("Thiếu tham số")?;
    let ok = !s.is_empty()
        && s.len() <= 63
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !s.starts_with('-')
        && !s.ends_with('-');
    if ok { Ok(s.clone()) } else { Err(format!("Tên không hợp lệ: {} (chỉ a-z, 0-9, dấu gạch ngang, tối đa 63 ký tự)", s)) }
}

// Chế độ root: mật khẩu sudo đọc từ DÒNG ĐẦU của stdin (không nằm trong tham số lệnh, không lưu ra đĩa).
const ROOT_MODE: &str = r###"IFS= read -r PW
sudo_pw() { printf '%s\n' "$PW" | sudo -S -p '' "$@"; }
kpick() {
  has kubectl || { echo "(máy này chưa có lệnh kubectl)"; return 1; }
  if [ "$(id -u)" -eq 0 ]; then P=""; else P=sudo_pw; fi
  C="$P kubectl --request-timeout=8s --kubeconfig /etc/kubernetes/admin.conf"
  KE="$($C get ns 2>&1 >/dev/null | head -n 2)"
  if [ -z "$KE" ]; then KC="$C"; return 0; fi
  echo "(quyền root: $KE)"; return 1
}
"###;

// Tên secret là DNS subdomain: cho phép thêm dấu chấm.
fn dns_sub(s: Option<&String>) -> Result<String, String> {
    let s = s.ok_or("Thiếu tham số")?;
    let ok = !s.is_empty()
        && s.len() <= 253
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
        && s.chars().next().map(|c| c.is_ascii_alphanumeric()).unwrap_or(false)
        && s.chars().last().map(|c| c.is_ascii_alphanumeric()).unwrap_or(false);
    if ok { Ok(s.clone()) } else { Err(format!("Tên không hợp lệ: {}", s)) }
}

fn build(action: &str, args: &[String], root: bool) -> Result<String, String> {
    let q = |s: &str| crate::sh_quote(s);
    let tail = match action {
        "list" => LIST.to_string(),
        "ns_create" => {
            let n = dns(args.get(0))?;
            format!("mut create namespace {}\n", q(&n))
        }
        "ns_delete" => {
            let n = dns(args.get(0))?;
            if PROTECTED.contains(&n.as_str()) {
                return Err(format!("Namespace hệ thống '{}' không được xoá ở đây", n));
            }
            format!("mut delete namespace {} --wait=false\n", q(&n))
        }
        "deploy_restart" => {
            let ns = dns(args.get(0))?;
            let d = dns(args.get(1))?;
            format!("mut -n {} rollout restart deployment {}\n", q(&ns), q(&d))
        }
        // Xem giá trị một secret (giải mã base64 trên server). Chỉ chạy khi người dùng bấm "Xem"; không ghi log, không lưu.
        "secret_get" => {
            let ns = dns(args.get(0))?;
            let n = dns_sub(args.get(1))?;
            // args[2..]: các khoá cần xem (rỗng = tất cả). Chỉ giải mã đúng những khoá được chọn.
            let keys = args.get(2..).unwrap_or(&[]);
            let tpl = if keys.is_empty() {
                "{{range $k,$v := .data}}{{\"@@KEY \"}}{{$k}}{{\"\\n\"}}{{$v | base64decode}}{{\"\\n\"}}{{end}}".to_string()
            } else {
                let mut t = String::new();
                for k in keys {
                    if !crate::k8s_secret::valid_key(k) {
                        return Err(format!("Tên khoá không hợp lệ: {}", k));
                    }
                    t.push_str(&format!("{{{{\"@@KEY {k}\"}}}}{{{{\"\\n\"}}}}{{{{index .data \"{k}\" | base64decode}}}}{{{{\"\\n\"}}}}"));
                }
                t
            };
            format!(
                "if O=$($KC -n {} get secret {} -o go-template={} 2>&1); then echo OK; printf '%s\\n' \"$O\" | head -c 30000; else echo \"ERR $O\"; fi\n",
                q(&ns),
                q(&n),
                q(&tpl)
            )
        }
        "secret_set" => {
            let ns = dns(args.get(0))?;
            let n = dns_sub(args.get(1))?;
            crate::k8s_secret::tail(&ns, &n)
        }
        _ => return Err("Thao tác không được hỗ trợ".to_string()),
    };
    let helper = "mut() { if O=$($KC \"$@\" 2>&1); then echo \"OK $O\"; else echo \"ERR $O\"; fi; }\n";
    let guard = "kpick || { echo \"ERR Không kết nối được cluster (kiểm tra kubectl/quyền)\"; exit 0; }\n";
    let mut mode = if root { ROOT_MODE.to_string() } else { String::new() };
    if action != "list" {
        // sau phần dò đầy đủ, ghi đè bằng bản nhanh (không gọi kubectl thêm lần nữa)
        mode.push_str(if root { ROOT_FAST } else { FAST_KPICK });
    }
    Ok(format!("{}{}{}{}{}", PRELUDE, mode, helper, guard, tail))
}

fn ssh_with_input(app: &tauri::AppHandle, hid: &str, account: &str, cmd: &str, input: &str) -> Result<String, String> {
    let hosts = crate::load_hosts(app)?;
    let h = hosts.iter().find(|x| x.id == hid).ok_or("Không tìm thấy SSH host này")?;
    let acct = if account.is_empty() { None } else { Some(crate::find_profile(app, account)?) };
    let (mut args, envs) = crate::ssh_args(h, acct.as_ref())?;
    if !acct.as_ref().map(|p| p.has_token || p.has_passphrase).unwrap_or(false) {
        args.splice(0..0, ["-o".to_string(), "BatchMode=yes".to_string()]);
    }
    args.push(cmd.to_string());
    let mut c = crate::new_cmd("ssh");
    c.args(&args);
    for (k, v) in &envs {
        c.env(k, v);
    }
    let o = crate::run_cmd(c, Some(input))?;
    if !o.ok {
        return Err(if o.stderr.is_empty() { "Lệnh trên server thất bại".to_string() } else { o.stderr });
    }
    Ok(o.stdout)
}

#[tauri::command]
pub async fn deploy_k8s(
    app: tauri::AppHandle,
    host_id: Option<String>,
    account_id: Option<String>,
    action: String,
    args: Vec<String>,
    sudo_password: Option<String>,
) -> Result<String, String> {
    let pw = sudo_password.filter(|p| !p.is_empty());
    if let Some(p) = &pw {
        if p.contains('\n') || p.contains('\r') {
            return Err("Mật khẩu không hợp lệ".to_string());
        }
    }
    let script = build(&action, &args, pw.is_some())?;
    // stdin: dòng đầu là mật khẩu sudo (nếu có), sau đó là dữ liệu secret (nếu có)
    let mut inp = String::new();
    if let Some(p) = &pw {
        inp.push_str(p);
        inp.push('\n');
    }
    if action == "secret_set" {
        inp.push_str(&crate::k8s_secret::payload(&args)?);
    }
    let input = if inp.is_empty() { None } else { Some(inp) };
    tauri::async_runtime::spawn_blocking(move || match host_id.filter(|s| !s.is_empty()) {
        Some(hid) => {
            let cmd = format!("sh -c {}", crate::sh_quote(&script));
            match &input {
                Some(i) => ssh_with_input(&app, &hid, account_id.as_deref().unwrap_or(""), &cmd, i),
                None => {
                    let out = crate::remote_run(&app, &hid, account_id.as_deref().unwrap_or(""), &cmd, None, None)?;
                    Ok(String::from_utf8_lossy(&out).to_string())
                }
            }
        }
        None => {
            #[cfg(windows)]
            {
                let _ = (&app, &script, &input);
                return Err("Chưa hỗ trợ trên Windows".to_string());
            }
            #[cfg(not(windows))]
            {
                let mut c = crate::new_cmd("sh");
                c.args(["-c", script.as_str()]);
                let o = crate::run_cmd(c, input.as_deref())?;
                return Ok(o.stdout);
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

// Mật khẩu sudo ghi nhớ nằm trong Keychain/Credential Manager của hệ điều hành (không ghi ra file).
fn pw_key(host_id: &Option<String>, account_id: &Option<String>) -> String {
    format!(
        "sudo:{}:{}",
        host_id.as_deref().filter(|s| !s.is_empty()).unwrap_or("local"),
        account_id.as_deref().unwrap_or("")
    )
}

#[tauri::command]
pub fn sudo_pw_get(host_id: Option<String>, account_id: Option<String>) -> Result<Option<String>, String> {
    match crate::entry(&pw_key(&host_id, &account_id))?.get_password() {
        Ok(p) => Ok(Some(p)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Lỗi keychain: {e}")),
    }
}

#[tauri::command]
pub fn sudo_pw_set(host_id: Option<String>, account_id: Option<String>, pw: String) -> Result<(), String> {
    crate::entry(&pw_key(&host_id, &account_id))?
        .set_password(&pw)
        .map_err(|e| format!("Lỗi keychain: {e}"))
}

#[tauri::command]
pub fn sudo_pw_clear(host_id: Option<String>, account_id: Option<String>) -> Result<(), String> {
    match crate::entry(&pw_key(&host_id, &account_id))?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Lỗi keychain: {e}")),
    }
}
