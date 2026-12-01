//! Đọc cấu hình thật đang chạy trên máy đích cho nút "Cấu hình" của menu Deployment.
//! Mọi script chỉ ĐỌC (không ghi, không đổi gì) và không in mật khẩu hay token.
//! Đầu ra: các khối bắt đầu bằng dòng `@@ Tiêu đề`, phần giao diện tự dựng thành từng mục.
//! Phần của nhóm thiết lập server nằm ở inspect_setup.rs.

pub const PRELUDE: &str = r###"export PATH="$PATH:/usr/local/bin:/opt/homebrew/bin:/usr/sbin:/sbin:/snap/bin"
if [ "$(id -u)" -eq 0 ]; then S=""; elif command -v sudo >/dev/null 2>&1 && sudo -n true 2>/dev/null; then S="sudo -n"; else S=NOSUDO; fi
sec() { echo "@@ $1"; }
has() { command -v "$1" >/dev/null 2>&1; }
ux() { "$@" 2>&1 | head -n 40; }
sx() { if [ "$S" = NOSUDO ]; then echo "(cần quyền sudo không hỏi mật khẩu, bỏ qua mục này)"; else $S "$@" 2>&1 | head -n 40; fi; }
act() { if has systemctl; then systemctl is-active "$1" 2>/dev/null || true; else echo "không có systemctl"; fi; }
dk() { if docker info >/dev/null 2>&1; then docker "$@" 2>&1 | head -n 40; elif [ "$S" != NOSUDO ]; then $S docker "$@" 2>&1 | head -n 40; else echo "(user này chưa có quyền dùng docker)"; fi; }
KC=""
kpick() {
  has kubectl || { echo "(máy này chưa có lệnh kubectl)"; return 1; }
  KE="$(kubectl --request-timeout=6s get ns 2>&1 >/dev/null | head -n 2)"
  if [ -z "$KE" ]; then KC="kubectl --request-timeout=8s"; return 0; fi
  echo "(kubectl mặc định: $KE)"
  if [ -f /etc/kubernetes/admin.conf ]; then
    if [ -r /etc/kubernetes/admin.conf ]; then C="kubectl --request-timeout=8s --kubeconfig /etc/kubernetes/admin.conf"
    elif [ "$S" != NOSUDO ]; then C="$S kubectl --request-timeout=8s --kubeconfig /etc/kubernetes/admin.conf"
    else echo "(có /etc/kubernetes/admin.conf nhưng user $(id -un) không đọc được và không có sudo không mật khẩu)"; return 1; fi
    KE="$($C get ns 2>&1 >/dev/null | head -n 2)"
    if [ -z "$KE" ]; then KC="$C"; return 0; fi
    echo "(admin.conf: $KE)"; return 1
  fi
  echo "(không có /etc/kubernetes/admin.conf: máy này có thể không phải control-plane)"; return 1
}
"###;

const DOCKER: &str = r###"sec "Phiên bản"
if has docker; then ux docker --version; ux docker compose version; else echo "Chưa cài docker"; fi
sec "Dịch vụ"
echo "docker: $(act docker)"; echo "containerd: $(act containerd)"
sec "Docker Engine đang chạy"
dk info --format 'Thư mục dữ liệu: {{.DockerRootDir}}
Storage driver: {{.Driver}}
Cgroup driver: {{.CgroupDriver}}
Logging driver: {{.LoggingDriver}}
Container: {{.Containers}} (đang chạy {{.ContainersRunning}})
Image: {{.Images}}'
sec "File /etc/docker/daemon.json"
if [ -f /etc/docker/daemon.json ]; then grep -Evi 'password|auth|token|secret' /etc/docker/daemon.json | head -n 30; else echo "Không có (dùng mặc định)"; fi
sec "Quyền"
echo "User $(id -un) thuộc nhóm: $(id -nG)"
sec "Container"
dk ps -a --format 'table {{.Names}}\t{{.Image}}\t{{.Status}}\t{{.Ports}}'
sec "Image"
dk images --format 'table {{.Repository}}\t{{.Tag}}\t{{.Size}}'
sec "Dung lượng"
dk system df
"###;

const POSTGRES: &str = r###"pg() {
  if [ "$(uname -s)" = Darwin ]; then psql -Atqc "$1" postgres 2>&1 | head -n 40
  elif [ "$(id -u)" -eq 0 ]; then (cd /tmp && runuser -u postgres -- psql -Atqc "$1" 2>&1) | head -n 40
  elif [ "$S" != NOSUDO ]; then (cd /tmp && sudo -n -u postgres psql -Atqc "$1" 2>&1) | head -n 40
  else echo "(cần quyền sudo không hỏi mật khẩu, bỏ qua mục này)"; fi
}
sec "Phiên bản"
if has psql; then ux psql --version; else echo "Chưa cài psql"; fi
sec "Dịch vụ"
if has systemctl; then systemctl list-units 'postgresql*' --all --no-legend 2>/dev/null | awk '{print $1, $3, $4}' | head -n 10; fi
if has brew; then brew services list 2>/dev/null | grep -i postgres || true; fi
sec "Cổng đang nghe"
if has ss; then ss -ltn 2>/dev/null | awk 'NR==1 || /:5432 /'; else lsof -nP -iTCP:5432 -sTCP:LISTEN 2>/dev/null | head -n 5; fi
sec "Thiết lập (đọc từ PostgreSQL)"
pg "select name||' = '||setting||coalesce(' '||unit,'') from pg_settings where name in ('listen_addresses','port','max_connections','shared_buffers','data_directory','config_file','hba_file','log_destination') order by 1"
sec "Cơ sở dữ liệu"
pg "select datname||'   '||pg_size_pretty(pg_database_size(datname)) from pg_database where not datistemplate order by 1"
sec "Role (không có mật khẩu)"
pg "select rolname||case when rolsuper then '  (superuser)' else '' end||case when rolcanlogin then '' else '  (không đăng nhập)' end from pg_roles where rolname !~ '^pg_' order by 1"
sec "Extension"
pg "select extname||' '||extversion from pg_extension order by 1"
sec "Quy tắc đăng nhập (pg_hba)"
pg "select line_number||'  '||type||'  '||database::text||'  '||user_name::text||'  '||coalesce(address,'')||'  '||auth_method from pg_hba_file_rules order by line_number"
"###;

const REDIS: &str = r###"RC="redis-cli -h 127.0.0.1"
sec "Phiên bản"
if has redis-server; then ux redis-server --version; else echo "Chưa cài redis-server"; fi
sec "Dịch vụ"
echo "redis-server: $(act redis-server)"; echo "redis: $(act redis)"
if has brew; then brew services list 2>/dev/null | grep -i redis || true; fi
sec "Trạng thái đang chạy"
if has redis-cli; then
  ux $RC ping
  $RC info server 2>/dev/null | grep -E '^(redis_version|tcp_port|uptime_in_days|config_file)' | head -n 6
  $RC info memory 2>/dev/null | grep -E '^(used_memory_human|maxmemory_human)' | head -n 4
  $RC info clients 2>/dev/null | grep -E '^connected_clients'
  $RC info keyspace 2>/dev/null | grep -E '^db' | head -n 10
else echo "Chưa có redis-cli"; fi
sec "Thiết lập đang chạy (không in mật khẩu)"
if has redis-cli; then for k in bind port protected-mode maxmemory maxmemory-policy appendonly save; do $RC config get $k 2>/dev/null | paste -sd' ' -; done; fi
sec "File cấu hình"
for f in /etc/redis/redis.conf /etc/redis.conf /opt/homebrew/etc/redis.conf; do
  if [ -r "$f" ]; then echo "$f"; grep -Ev '^[[:space:]]*(#|$)' "$f" | grep -Eiv 'requirepass|masterauth|^user ' | head -n 30; break; fi
done
"###;

const NGINX: &str = r###"sec "Phiên bản"
if has nginx; then ux nginx -v; else echo "Chưa cài nginx"; fi
sec "Dịch vụ"
echo "nginx: $(act nginx)"
if has brew; then brew services list 2>/dev/null | grep -i nginx || true; fi
sec "Kiểm tra cấu hình (nginx -t)"
if has nginx; then sx nginx -t; fi
sec "Cổng đang nghe"
if has ss; then ss -ltn 2>/dev/null | awk 'NR==1 || /:80 / || /:443 /'; else lsof -nP -iTCP:80 -sTCP:LISTEN 2>/dev/null | head -n 5; fi
sec "Các site (server_name, listen, proxy_pass, root)"
grep -RhE '^[[:space:]]*(server_name|listen|proxy_pass|root)[[:space:]]' /etc/nginx/conf.d /etc/nginx/sites-enabled /opt/homebrew/etc/nginx/servers 2>/dev/null | sed 's/^[[:space:]]*//' | head -n 60
sec "File cấu hình"
ls -1 /etc/nginx/conf.d /etc/nginx/sites-enabled 2>/dev/null | head -n 40
"###;

const JENKINS: &str = r###"sec "Phiên bản"
if has dpkg && dpkg -s jenkins >/dev/null 2>&1; then dpkg -s jenkins | awk '/^Version:/{print "jenkins " $2}'
elif has rpm && rpm -q jenkins >/dev/null 2>&1; then rpm -q jenkins
elif has brew && brew list --versions jenkins-lts 2>/dev/null | grep . ; then :
else echo "Chưa cài Jenkins bằng gói trên máy này"; fi
if has java; then java -version 2>&1 | head -n 1; else echo "Chưa có Java"; fi
sec "Dịch vụ"
echo "jenkins: $(act jenkins)"
if has brew; then brew services list 2>/dev/null | grep -i jenkins || true; fi
sec "Cổng đang nghe"
if has ss; then ss -ltn 2>/dev/null | awk 'NR==1 || /:8080 /'; else lsof -nP -iTCP:8080 -sTCP:LISTEN 2>/dev/null | head -n 5; fi
sec "Cấu hình dịch vụ (systemd)"
if has systemctl; then systemctl cat jenkins 2>/dev/null | grep -E '^(Environment|ExecStart|User)=' | head -n 15; fi
JH=/var/lib/jenkins; [ -d "$JH" ] || JH="$HOME/.jenkins"
sec "Thư mục dữ liệu $JH"
du -sh "$JH" 2>/dev/null | awk '{print "Dung lượng: " $1}'
echo "Job: $(ls -1 "$JH/jobs" 2>/dev/null | wc -l | tr -d ' ')"
echo "Plugin: $(ls -1 "$JH/plugins" 2>/dev/null | grep -c '\.[jh]pi$')"
sec "Plugin (tên)"
ls -1 "$JH/plugins" 2>/dev/null | grep '\.[jh]pi$' | sed 's/\.[jh]pi$//' | head -n 40
"###;

const K8S: &str = r###"sec "Công cụ đã cài"
if has kubeadm; then echo "kubeadm: $(kubeadm version -o short 2>&1)"; else echo "kubeadm: chưa cài"; fi
if has kubelet; then echo "kubelet: $(kubelet --version 2>&1)"; else echo "kubelet: chưa cài"; fi
if has kubectl; then echo "kubectl: $(kubectl version --client 2>&1 | head -n 1)"; else echo "kubectl: chưa cài"; fi
if has containerd; then echo "containerd: $(containerd --version 2>&1)"; else echo "containerd: chưa cài"; fi
echo "dịch vụ kubelet: $(act kubelet) | containerd: $(act containerd)"
if kpick; then
  sec "Node"
  ux $KC get nodes
  sec "Thành phần có trong cluster"
  NS="$($KC get ns -o name 2>/dev/null | sed 's#namespace/##')"
  chk() { if echo "$NS" | grep -qx "$1"; then echo "  [có]   $2"; else echo "  [chưa] $2"; fi; }
  if $KC -n kube-system get deploy coredns >/dev/null 2>&1; then echo "  [có]   CoreDNS"; else echo "  [chưa] CoreDNS"; fi
  if $KC -n kube-system get ds kube-proxy >/dev/null 2>&1; then echo "  [có]   kube-proxy"; else echo "  [chưa] kube-proxy"; fi
  if $KC -n kube-system get ds calico-node >/dev/null 2>&1; then echo "  [có]   Calico (CNI)"; else echo "  [chưa] Calico (CNI)"; fi
  if $KC -n kube-system get deploy metrics-server >/dev/null 2>&1; then echo "  [có]   metrics-server"; else echo "  [chưa] metrics-server"; fi
  chk argocd "ArgoCD"
  chk cert-manager "cert-manager"
  chk ingress-nginx "ingress-nginx"
  chk monitoring "monitoring (Prometheus/Grafana)"
  sec "Namespace và số pod"
  $KC get pods -A --no-headers 2>/dev/null | awk '{c[$1]++; if ($4!="Running" && $4!="Completed") b[$1]++} END{for (n in c) printf "%s: %d pod%s\n", n, c[n], (b[n] ? " (" b[n] " chưa Running)" : "")}' | sort
  sec "Pod chưa ở trạng thái Running"
  $KC get pods -A --no-headers 2>/dev/null | awk '$4!="Running" && $4!="Completed"{print $1 "/" $2 "  " $4}' | head -n 20
  sec "Kết nối của kubeconfig đang dùng"
  $KC config view --minify -o jsonpath='context: {.current-context}{"\n"}server: {.clusters[0].cluster.server}{"\n"}' 2>&1 | head -n 4
fi
sec "Thiết lập trên node này"
sx ls -1 /etc/kubernetes/manifests
grep -E 'cgroupDriver|clusterDNS' /var/lib/kubelet/config.yaml 2>/dev/null | head -n 4
grep -E 'SystemdCgroup' /etc/containerd/config.toml 2>/dev/null | head -n 2
echo "swap đang bật: $(swapon --show --noheadings 2>/dev/null | wc -l | tr -d ' ') vùng"
"###;

const CALICO: &str = r###"if kpick; then
  sec "Calico trong cluster"
  ux $KC -n kube-system get ds calico-node
  ux $KC -n kube-system get deploy calico-kube-controllers
  sec "Phiên bản (theo image)"
  $KC -n kube-system get ds calico-node -o jsonpath='{.spec.template.spec.containers[0].image}{"\n"}' 2>&1 | head -n 2
  sec "Dải IP pod (IPPool)"
  $KC get ippools.crd.projectcalico.org -o jsonpath='{range .items[*]}{.metadata.name}{"  "}{.spec.cidr}{"  ipip="}{.spec.ipipMode}{"  vxlan="}{.spec.vxlanMode}{"  natOutgoing="}{.spec.natOutgoing}{"\n"}{end}' 2>&1 | head -n 10
  sec "Node"
  ux $KC get nodes
  sec "Chính sách mạng đang có"
  $KC get networkpolicies -A --no-headers 2>/dev/null | wc -l | awk '{print "NetworkPolicy (Kubernetes): " $1}'
fi
"###;

const ARGOCD: &str = r###"if kpick; then
  sec "Thành phần trong namespace argocd"
  ux $KC -n argocd get deploy,statefulset
  sec "Phiên bản (theo image argocd-server)"
  $KC -n argocd get deploy argocd-server -o jsonpath='{.spec.template.spec.containers[0].image}{"\n"}' 2>&1 | head -n 2
  sec "Service (kiểu truy cập)"
  ux $KC -n argocd get svc
  sec "Application"
  ux $KC -n argocd get applications.argoproj.io -o custom-columns=TEN:.metadata.name,DONGBO:.status.sync.status,SUCKHOE:.status.health.status
  sec "AppProject"
  ux $KC -n argocd get appprojects.argoproj.io --no-headers -o custom-columns=TEN:.metadata.name
  sec "Bảo mật"
  if $KC -n argocd get secret argocd-initial-admin-secret >/dev/null 2>&1; then echo "Còn secret argocd-initial-admin-secret: nên đổi mật khẩu admin rồi xoá secret này."; else echo "Đã xoá secret mật khẩu admin ban đầu."; fi
fi
"###;

const HARBOR: &str = r###"sec "Cài đặt"
if [ -d /opt/harbor ]; then echo "Thư mục: /opt/harbor"; echo "Phiên bản: $(cat /opt/harbor/.version 2>/dev/null || echo không rõ)"; else echo "Chưa thấy /opt/harbor"; fi
sec "Thiết lập (chỉ hostname và cổng, không in mật khẩu)"
sx grep -E '^(hostname:|  port:|data_volume:)' /opt/harbor/harbor.yml
sec "Container"
dk compose -f /opt/harbor/docker-compose.yml ps --format 'table {{.Name}}\t{{.Image}}\t{{.Status}}'
sec "Dung lượng dữ liệu"
sx du -sh /data
"###;

pub fn script(id: &str) -> Option<String> {
    let body = match id {
        "docker" => DOCKER,
        "postgres" => POSTGRES,
        "redis" => REDIS,
        "nginx" => NGINX,
        "jenkins" => JENKINS,
        "k8s" => K8S,
        "calico" => CALICO,
        "argocd" => ARGOCD,
        "harbor" => HARBOR,
        other => return crate::inspect_setup::script(other),
    };
    Some(format!("{}{}", PRELUDE, body))
}
