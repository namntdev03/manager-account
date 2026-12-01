//! Bảng "Cấu hình" của Kubernetes: đọc namespace/service/deployment/pod thật và thao tác (tạo, xoá namespace, restart deployment).
//! Tham số được kiểm tra chặt (tên DNS-1123) trước khi đưa vào script.
use crate::inspect::PRELUDE;

const PROTECTED: [&str; 4] = ["default", "kube-system", "kube-public", "kube-node-lease"];

const LIST: &str = r###"echo "@@ nodes"
$KC get nodes --no-headers 2>&1 | head -n 50
echo "@@ ns"
$KC get ns -o jsonpath='{range .items[*]}{.metadata.name}{"\t"}{.status.phase}{"\n"}{end}' 2>&1
echo "@@ svc"
$KC get svc -A -o jsonpath='{range .items[*]}{.metadata.namespace}{"\t"}{.metadata.name}{"\t"}{.spec.type}{"\t"}{.spec.clusterIP}{"\t"}{.spec.ports[*].port}{"\n"}{end}' 2>&1
echo "@@ deploy"
$KC get deploy -A -o jsonpath='{range .items[*]}{.metadata.namespace}{"\t"}{.metadata.name}{"\t"}{.status.readyReplicas}{"/"}{.spec.replicas}{"\n"}{end}' 2>&1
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

fn build(action: &str, args: &[String]) -> Result<String, String> {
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
        _ => return Err("Thao tác không được hỗ trợ".to_string()),
    };
    let helper = "mut() { if O=$($KC \"$@\" 2>&1); then echo \"OK $O\"; else echo \"ERR $O\"; fi; }\n";
    let guard = "kpick || { echo \"ERR Không kết nối được cluster (kiểm tra kubectl/quyền)\"; exit 0; }\n";
    Ok(format!("{}{}{}{}", PRELUDE, helper, guard, tail))
}

#[tauri::command]
pub async fn deploy_k8s(
    app: tauri::AppHandle,
    host_id: Option<String>,
    account_id: Option<String>,
    action: String,
    args: Vec<String>,
) -> Result<String, String> {
    let script = build(&action, &args)?;
    tauri::async_runtime::spawn_blocking(move || match host_id.filter(|s| !s.is_empty()) {
        Some(hid) => {
            let cmd = format!("sh -c {}", crate::sh_quote(&script));
            let out = crate::remote_run(&app, &hid, account_id.as_deref().unwrap_or(""), &cmd, None, None)?;
            Ok(String::from_utf8_lossy(&out).to_string())
        }
        None => {
            #[cfg(windows)]
            {
                let _ = (&app, &script);
                return Err("Chưa hỗ trợ trên Windows".to_string());
            }
            #[cfg(not(windows))]
            {
                let mut c = crate::new_cmd("sh");
                c.args(["-c", script.as_str()]);
                let o = crate::run_cmd(c, None)?;
                return Ok(o.stdout);
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
