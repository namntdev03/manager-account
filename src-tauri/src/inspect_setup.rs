//! Đọc cấu hình thật cho các thẻ "Thiết lập server" (chỉ đọc, không in bí mật).
use crate::inspect::PRELUDE;

const HARDEN: &str = r###"sec "Người dùng đăng nhập được"
awk -F: '$7 !~ /(nologin|false)$/ && ($3>=1000 || $1=="root"){print $1 "  (uid " $3 ")  shell " $7}' /etc/passwd | head -n 20
sec "SSH (sshd -T)"
sx sshd -T 2>/dev/null | grep -E '^(port|permitrootlogin|passwordauthentication|pubkeyauthentication|maxauthtries|allowusers|x11forwarding) ' | head -n 12
sec "Tường lửa"
if has ufw; then sx ufw status; elif has firewall-cmd; then sx firewall-cmd --list-all; else echo "Không thấy ufw / firewalld"; fi
sec "fail2ban"
echo "dịch vụ: $(act fail2ban)"
if has fail2ban-client; then sx fail2ban-client status; fi
sec "Tự cập nhật bản vá"
echo "unattended-upgrades: $(act unattended-upgrades)"; echo "dnf-automatic.timer: $(act dnf-automatic.timer)"
sec "Đồng bộ giờ"
if has timedatectl; then timedatectl 2>/dev/null | grep -E 'Time zone|synchronized|NTP service'; fi
sec "Hostname, swap, giới hạn log"
echo "hostname: $(hostname)"
echo "swap: $(swapon --show --noheadings 2>/dev/null | wc -l | tr -d ' ') vùng"
grep -E '^(SystemMaxUse|MaxUse)' /etc/systemd/journald.conf /etc/systemd/journald.conf.d/*.conf 2>/dev/null | head -n 4
if [ -f /etc/docker/daemon.json ]; then grep -E 'max-size|max-file' /etc/docker/daemon.json; fi
"###;

const HTTPS: &str = r###"sec "Công cụ"
if has certbot; then ux certbot --version; else echo "Chưa cài certbot"; fi
if has nginx; then ux nginx -v; else echo "Chưa cài nginx"; fi
echo "nginx: $(act nginx)"
sec "Chứng chỉ (certbot)"
if has certbot; then sx certbot certificates 2>/dev/null | grep -E 'Certificate Name|Domains|Expiry Date' ; fi
sec "Tự gia hạn"
if has systemctl; then systemctl list-timers --all 2>/dev/null | grep -i certbot | head -n 3; fi
sec "Site do Manager Account tạo"
grep -l 'managed-by: Manager Account (https-proxy)' /etc/nginx/conf.d/*.conf 2>/dev/null | while read f; do echo "$f"; grep -E '^[[:space:]]*(server_name|proxy_pass)' "$f" | sed 's/^[[:space:]]*/   /'; done
"###;

const MONITOR: &str = r###"sec "Container (/opt/monitoring)"
if [ -d /opt/monitoring ]; then dk compose -f /opt/monitoring/docker-compose.yml ps --format 'table {{.Name}}\t{{.Image}}\t{{.Status}}'; else echo "Chưa có /opt/monitoring"; fi
sec "Kiểm tra sức khoẻ"
for u in "Prometheus http://127.0.0.1:9090/-/healthy" "node-exporter http://127.0.0.1:9100/metrics" "Grafana http://127.0.0.1:3000/api/health"; do
  n="${u%% *}"; url="${u#* }"
  if has curl && curl -fsS -m 4 -o /dev/null "$url" 2>/dev/null; then echo "  [chạy]  $n"; else echo "  [không phản hồi]  $n"; fi
done
sec "Nguồn Prometheus đang thu thập"
if has curl; then curl -fsS -m 4 http://127.0.0.1:9090/api/v1/targets 2>/dev/null | grep -o '"job":"[^"]*"\|"health":"[^"]*"' | paste -sd' ' - | sed 's/"job"/\n  job/g' | head -n 10; fi
"###;

const BACKUP: &str = r###"sec "Cấu hình (/etc/manager-backup.conf, bỏ khoá bí mật)"
sx grep -Evi 'pass|secret|token|key' /etc/manager-backup.conf
sec "Lịch chạy"
if has systemctl; then systemctl list-timers --all 2>/dev/null | grep -i manager-backup | head -n 3; echo "timer: $(act manager-backup.timer)"; fi
sec "Lần chạy gần nhất"
if has journalctl; then sx journalctl -u manager-backup.service -n 6 --no-pager; fi
sec "Bản sao lưu"
BD="$(sx awk -F= '/^(BACKUP_DIR|DEST)=/{gsub(/"/,"",$2);print $2;exit}' /etc/manager-backup.conf 2>/dev/null)"
if [ -n "$BD" ] && [ -d "$BD" ]; then ls -lh "$BD" | tail -n 15; du -sh "$BD" | awk '{print "Tổng: " $1}'; else echo "Chưa xác định thư mục sao lưu"; fi
"###;

const PIPELINE: &str = r###"sec "Mẫu CI/CD đã tạo (~/cicd-template)"
if [ -d "$HOME/cicd-template" ]; then ls -1 "$HOME/cicd-template" | while read d; do echo "$d: $(ls "$HOME/cicd-template/$d" | paste -sd' ' -)"; done; else echo "Chưa tạo mẫu nào"; fi
sec "Công cụ liên quan"
for c in git docker kubectl trivy; do if has $c; then echo "  [có]   $c"; else echo "  [chưa] $c"; fi; done
"###;

pub fn script(id: &str) -> Option<String> {
    let body = match id {
        "harden" => HARDEN,
        "https" => HTTPS,
        "monitor" => MONITOR,
        "backup" => BACKUP,
        "pipeline" => PIPELINE,
        _ => return None,
    };
    Some(format!("{}{}", PRELUDE, body))
}
