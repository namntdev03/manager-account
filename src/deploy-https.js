// "HTTPS (Certbot)" cho menu Deployment: Nginx reverse proxy cho một tên miền + chứng chỉ Let's Encrypt tự gia hạn.
// Chỉ Linux (apt / dnf / yum), cần Nginx đã cài sẵn. Nạp sau deploy.js.
// Quy ước như deploy.js: trong script không dùng dấu backtick và không dùng dạng ${...}.
(function () {
  const MARK = "# managed-by: Manager Account (https-proxy)";
  const HTTPS = String.raw`linux_only "HTTPS (Certbot)"
DOM='@DOMAIN@'; UP='@UPSTREAM@'; MAIL='@EMAIL@'
DOM="$(printf '%s' "$DOM" | tr -d ' ')"; UP="$(printf '%s' "$UP" | tr -d ' ')"; MAIL="$(printf '%s' "$MAIL" | tr -d ' ')"
if ! command -v nginx >/dev/null 2>&1; then echo "Chưa có Nginx. Hãy cài Nginx ở menu Deployment trước rồi chạy lại."; exit 1; fi
CF="/etc/nginx/conf.d/$DOM.conf"
echo "Tên miền: $DOM  ->  ứng dụng nội bộ: http://$UP"
echo "Email nhận cảnh báo hết hạn: $MAIL"
RES="$(getent hosts "$DOM" | awk '{print $1; exit}')"
MINE="$(hostname -I 2>/dev/null | awk '{print $1}')"
SHOW_R="$RES"; [ -n "$SHOW_R" ] || SHOW_R="CHƯA CÓ BẢN GHI"
SHOW_M="$MINE"; [ -n "$SHOW_M" ] || SHOW_M="không rõ"
echo "DNS của $DOM đang trỏ tới: $SHOW_R"
echo "IP của máy này: $SHOW_M"
if [ -z "$RES" ]; then echo "CẢNH BÁO: tên miền chưa phân giải được. Let's Encrypt sẽ thất bại nếu DNS chưa trỏ về server này."; fi
if [ -e "$CF" ]; then echo "CẢNH BÁO: $CF đã tồn tại và sẽ bị ghi đè."; fi
echo "Yêu cầu: cổng 80 và 443 của server phải truy cập được từ internet (tường lửa, security group của nhà cung cấp)."
echo "Let's Encrypt giới hạn số lần cấp trùng tên miền mỗi tuần, đừng chạy lặp lại nhiều lần khi chưa chắc DNS đúng."
confirm
begin 5
step "Cài Certbot"
if [ "$PM" = apt ]; then
  $SUDO apt-get update -y
  $SUDO apt-get install -y certbot python3-certbot-nginx
else
  $SUDO $PM install -y epel-release || echo "Không thêm được EPEL (bỏ qua nếu certbot đã có sẵn)."
  $SUDO $PM install -y certbot python3-certbot-nginx
fi
step "Tạo cấu hình reverse proxy cho $DOM"
sed -e "s/__DOMAIN__/$DOM/g" -e "s#__UP__#$UP#g" <<'NGX' | $SUDO tee "$CF" >/dev/null
` + MARK + String.raw`
server {
    listen 80;
    server_name __DOMAIN__;
    client_max_body_size 1g;
    location / {
        proxy_pass http://__UP__;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_read_timeout 300s;
    }
}
NGX
if ! $SUDO nginx -t; then $SUDO rm -f "$CF"; echo "Cấu hình Nginx không hợp lệ, đã xoá file vừa tạo."; exit 1; fi
$SUDO systemctl reload nginx 2>/dev/null || $SUDO nginx -s reload
step "Xin chứng chỉ Let's Encrypt và bật chuyển hướng HTTPS"
$SUDO certbot --nginx -d "$DOM" -m "$MAIL" --agree-tos --no-eff-email --redirect -n
step "Bật tự gia hạn"
$SUDO systemctl enable --now certbot.timer 2>/dev/null || $SUDO systemctl enable --now certbot-renew.timer 2>/dev/null || echo "Không tìm thấy timer của certbot, hãy kiểm tra cron gia hạn."
step "Chạy thử gia hạn"
$SUDO certbot renew --dry-run
echo "Xong. Mở https://$DOM để kiểm tra."
`;

  const HTTPS_UN = String.raw`echo "=== Gỡ cấu hình HTTPS do app tạo ==="
echo "Chỉ xoá các file Nginx có dấu 'managed-by: Manager Account (https-proxy)' và chứng chỉ của chính các tên miền đó."
echo "KHÔNG gỡ Nginx hay Certbot."
FILES="$($SUDO grep -l 'managed-by: Manager Account (https-proxy)' /etc/nginx/conf.d/*.conf 2>/dev/null || true)"
if [ -z "$FILES" ]; then echo "Không tìm thấy cấu hình nào do app tạo."; echo "##P done"; exit 0; fi
DOMS=""
for f in $FILES; do
  d="$($SUDO awk '/server_name/{gsub(";","",$2); print $2; exit}' "$f")"
  echo "  - $f  (tên miền: $d)"
  DOMS="$DOMS $d"
done
begin 2
step "Xoá cấu hình Nginx"
for f in $FILES; do rmp "$f"; done
if $SUDO nginx -t 2>/dev/null; then $SUDO systemctl reload nginx 2>/dev/null || $SUDO nginx -s reload; fi
step "Xoá chứng chỉ"
for d in $DOMS; do
  if command -v certbot >/dev/null 2>&1 && [ -n "$d" ]; then $SUDO certbot delete --cert-name "$d" -n || echo "Không xoá được chứng chỉ $d (có thể không tồn tại)."; fi
done
echo "##P done"
`;

  window.DEPLOY_LOGOS = Object.assign(window.DEPLOY_LOGOS || {}, {
    lock: "M7 10V7a5 5 0 0110 0v3h1.5A1.5 1.5 0 0120 11.5v9a1.5 1.5 0 01-1.5 1.5h-13A1.5 1.5 0 014 20.5v-9A1.5 1.5 0 015.5 10H7zm2 0h6V7a3 3 0 00-6 0v3z",
  });
  window.DEPLOY.APPS.push({
    id: "https", tool: true, color: "#2563EB", sup: "Chỉ Linux", only: "linux", name: "HTTPS (Certbot)", logo: "lock",
    os: "Debian/Ubuntu, RHEL/Rocky/Alma (Linux)",
    desc: "Nginx reverse proxy cho một tên miền + chứng chỉ Let's Encrypt tự gia hạn (cần cài Nginx trước)",
    versions: [],
    params: [
      { id: "DOMAIN", label: "Tên miền (đã trỏ DNS về server này, chữ thường)", ph: "jenkins.example.com", re: "^([a-z0-9]([a-z0-9-]*[a-z0-9])?[.])+[a-z]{2,}$" },
      { id: "UPSTREAM", label: "Ứng dụng nội bộ cần đưa ra HTTPS (host:cổng)", ph: "127.0.0.1:8080", def: "127.0.0.1:8080", re: "^([A-Za-z0-9.-]+):[0-9]{2,5}$" },
      { id: "EMAIL", label: "Email nhận cảnh báo hết hạn chứng chỉ", ph: "ban@example.com", re: "^[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+[.][A-Za-z]{2,}$" },
    ],
    script: HTTPS, uninstall: HTTPS_UN,
  });
})();
