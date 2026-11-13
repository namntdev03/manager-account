// "Giám sát (Prometheus + Grafana)" cho menu Deployment: node_exporter + Prometheus + Grafana bằng Docker Compose,
// tất cả chỉ nghe 127.0.0.1 (truy cập qua SSH tunnel hoặc qua mục HTTPS). Chỉ Linux có Docker. Nạp sau deploy.js.
// Quy ước như deploy.js: trong script không dùng dấu backtick và không dùng dạng ${...}.
(function () {
  const MON = String.raw`linux_only "Giám sát"
if ! command -v docker >/dev/null 2>&1; then echo "Chưa có Docker. Hãy cài Docker ở menu Deployment trước rồi chạy lại."; exit 1; fi
if ! $SUDO docker compose version >/dev/null 2>&1; then echo "Chưa có Docker Compose plugin (docker compose)."; exit 1; fi
D=/opt/monitoring
IMG_PROM="prom/prometheus:v3.5.0"; IMG_NODE="prom/node-exporter:v1.9.1"; IMG_GRAF="grafana/grafana:12.2.0"
port_check 9090; port_check 9100; port_check 3000
echo "Sẽ dựng trong $D (Docker Compose, mạng host, chỉ nghe 127.0.0.1):"
echo "  - node_exporter  127.0.0.1:9100  (số liệu CPU, RAM, ổ đĩa, mạng của máy)"
echo "  - Prometheus     127.0.0.1:9090  (lưu 15 ngày, có sẵn luật cảnh báo: máy chết, ổ đĩa gần đầy, thiếu RAM)"
echo "  - Grafana        127.0.0.1:3000  (đã nối sẵn Prometheus, mật khẩu admin tự sinh in ra ở cuối)"
echo "Image: $IMG_PROM, $IMG_NODE, $IMG_GRAF"
echo "Không mở cổng ra ngoài. Muốn xem: ssh -L 3000:127.0.0.1:3000 <user>@<server> rồi mở http://localhost:3000,"
echo "hoặc đưa ra HTTPS bằng mục 'HTTPS (Certbot)' với ứng dụng nội bộ 127.0.0.1:3000."
confirm
begin 4
step "Tạo thư mục và cấu hình"
$SUDO mkdir -p $D/prometheus $D/grafana/provisioning/datasources
$SUDO tee $D/prometheus/prometheus.yml >/dev/null <<'CFG'
global:
  scrape_interval: 15s
rule_files:
  - /etc/prometheus/rules.yml
scrape_configs:
  - job_name: prometheus
    static_configs:
      - targets: ["127.0.0.1:9090"]
  - job_name: node
    static_configs:
      - targets: ["127.0.0.1:9100"]
CFG
$SUDO tee $D/prometheus/rules.yml >/dev/null <<'CFG'
groups:
  - name: host
    rules:
      - alert: NodeDown
        expr: up{job="node"} == 0
        for: 2m
        annotations:
          summary: "node_exporter không phản hồi"
      - alert: DiskAlmostFull
        expr: node_filesystem_avail_bytes{fstype!~"tmpfs|overlay|squashfs"} / node_filesystem_size_bytes < 0.15
        for: 10m
        annotations:
          summary: "Ổ đĩa còn dưới 15%"
      - alert: LowMemory
        expr: node_memory_MemAvailable_bytes / node_memory_MemTotal_bytes < 0.10
        for: 10m
        annotations:
          summary: "RAM khả dụng dưới 10%"
CFG
$SUDO tee $D/grafana/provisioning/datasources/prometheus.yml >/dev/null <<'CFG'
apiVersion: 1
datasources:
  - name: Prometheus
    type: prometheus
    access: proxy
    url: http://127.0.0.1:9090
    isDefault: true
CFG
$SUDO chmod -R a+rX $D/prometheus $D/grafana
step "Tạo docker-compose.yml và mật khẩu Grafana"
if [ -f $D/.env ]; then echo "Đã có $D/.env, giữ mật khẩu cũ."; PW=""; else
  PW="$(head -c 24 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 20)"
  printf 'GF_SECURITY_ADMIN_PASSWORD=%s\nGF_SERVER_HTTP_ADDR=127.0.0.1\nGF_USERS_ALLOW_SIGN_UP=false\n' "$PW" | $SUDO tee $D/.env >/dev/null
  $SUDO chmod 600 $D/.env
fi
sed -e "s#__PROM__#$IMG_PROM#" -e "s#__NODE__#$IMG_NODE#" -e "s#__GRAF__#$IMG_GRAF#" <<'CFG' | $SUDO tee $D/docker-compose.yml >/dev/null
# managed-by: Manager Account (monitoring)
name: monitoring
services:
  node-exporter:
    image: __NODE__
    network_mode: host
    pid: host
    restart: unless-stopped
    command: ["--path.rootfs=/host", "--web.listen-address=127.0.0.1:9100"]
    volumes: ["/:/host:ro,rslave"]
  prometheus:
    image: __PROM__
    network_mode: host
    restart: unless-stopped
    command: ["--config.file=/etc/prometheus/prometheus.yml", "--storage.tsdb.path=/prometheus", "--storage.tsdb.retention.time=15d", "--web.listen-address=127.0.0.1:9090"]
    volumes: ["./prometheus:/etc/prometheus:ro", "prom-data:/prometheus"]
  grafana:
    image: __GRAF__
    network_mode: host
    restart: unless-stopped
    env_file: .env
    volumes: ["grafana-data:/var/lib/grafana", "./grafana/provisioning:/etc/grafana/provisioning:ro"]
volumes:
  prom-data: {}
  grafana-data: {}
CFG
step "Khởi chạy"
cd $D && $SUDO docker compose up -d
step "Kiểm tra"
sleep 8
for u in 127.0.0.1:9100/metrics 127.0.0.1:9090/-/ready 127.0.0.1:3000/api/health; do
  if curl -fsS -o /dev/null "http://$u"; then echo "OK   http://$u"; else echo "CHƯA SẴN SÀNG http://$u (đợi thêm rồi kiểm tra lại: docker compose -f $D/docker-compose.yml ps)"; fi
done
echo
if [ -n "$PW" ]; then echo "Grafana: user admin, mật khẩu $PW   (chỉ in một lần, cũng lưu ở $D/.env)"; else echo "Grafana: mật khẩu admin nằm ở $D/.env"; fi
echo "Gợi ý: trong Grafana, Dashboards > New > Import, nhập ID 1860 (Node Exporter Full) để có bảng theo dõi máy."
`;

  const MON_UN = String.raw`D=/opt/monitoring
echo "=== Gỡ giám sát (Prometheus + Grafana + node_exporter) ==="
echo "Sẽ xoá container, volume dữ liệu (số liệu 15 ngày và dashboard Grafana tự tạo) và thư mục $D:"
show_path $D
begin 2
step "Dừng và xoá container, volume"
if [ -f $D/docker-compose.yml ] && command -v docker >/dev/null 2>&1; then
  (cd $D && $SUDO docker compose down -v) || echo "Không chạy được docker compose down."
else
  echo "Không thấy $D/docker-compose.yml, bỏ qua."
fi
step "Xoá thư mục cấu hình"
rmp $D
echo "Image đã tải vẫn còn trong Docker. Xoá bằng: docker image prune -a (cẩn thận)."
echo "##P done"
`;

  window.DEPLOY_LOGOS = Object.assign(window.DEPLOY_LOGOS || {}, {
    chart: "M3 3h2v16h16v2H3V3zm5 9h2v5H8v-5zm4-5h2v10h-2V7zm4 3h2v7h-2v-7z",
  });
  window.DEPLOY.APPS.push({
    id: "monitor", tool: true, color: "#E6522C", sup: "Chỉ Linux", only: "linux", name: "Giám sát", logo: "chart",
    os: "Linux có Docker",
    desc: "Prometheus + Grafana + node_exporter (Docker Compose, chỉ nghe localhost, có luật cảnh báo cơ bản)",
    versions: [],
    script: MON, uninstall: MON_UN,
  });
})();
