// Nội dung nút "Chi tiết" của các thẻ thiết lập server (xem deploy-detail.js cho nhóm gói cài đặt).
(function () {
  window.DEPLOY_DETAIL = Object.assign(window.DEPLOY_DETAIL || {}, {
    harden: {
      sum: ["Chuẩn bị một server Linux mới cho an toàn trước khi cài ứng dụng.", "Prepares a fresh Linux server securely before installing applications."],
      inc: [
        ["User deploy", ["Tạo user riêng có sudo, nạp SSH public key của bạn vào authorized_keys.", "Creates a dedicated user with sudo and installs your SSH public key in authorized_keys."]],
        ["Tường lửa", ["ufw (Debian/Ubuntu) hoặc firewalld (RHEL): chặn mọi thứ vào, chỉ mở SSH, 80, 443 và cổng thêm.", "ufw (Debian/Ubuntu) or firewalld (RHEL): blocks everything inbound except SSH, 80, 443 and extra ports."]],
        ["fail2ban", ["Khoá tạm IP dò mật khẩu SSH (5 lần sai trong 10 phút, khoá 1 giờ).", "Temporarily bans IPs guessing SSH passwords (5 failures in 10 minutes, 1 hour ban)."]],
        ["Tự cập nhật bản vá", ["unattended-upgrades (apt) hoặc dnf-automatic (chỉ bản vá bảo mật), không tự khởi động lại máy.", "unattended-upgrades (apt) or dnf-automatic (security fixes only), no automatic reboot."]],
        ["chrony", ["Đồng bộ giờ.", "Time synchronization."]],
        ["Tuỳ chọn", ["Đặt hostname, tạo swap, giới hạn dung lượng log hệ thống (500MB) và log Docker (10MB x 3).", "Set hostname, create swap, cap system logs (500MB) and Docker logs (10MB x 3)."]],
      ],
      chg: [
        ["Cuối cùng mới tắt root login và đăng nhập bằng mật khẩu SSH, và chỉ sau khi bạn tự đăng nhập thử user mới rồi gõ DANGNHAPOK.", "Root login and SSH password login are turned off last, and only after you test the new user and type DANGNHAPOK."],
        ["Giữ nguyên cổng SSH hiện tại. Cổng Docker publish vẫn đi vòng qua ufw (đặc điểm của Docker).", "Keeps the current SSH port. Ports published by Docker still bypass ufw (a Docker trait)."],
      ],
      exc: [["Đổi cổng SSH, 2FA, chặn theo quốc gia, quét virus.", "Changing the SSH port, 2FA, geo-blocking, malware scanning."]],
    },
    https: {
      sum: ["Đưa một ứng dụng nội bộ ra HTTPS bằng tên miền, chứng chỉ Let's Encrypt tự gia hạn.", "Puts an internal app behind HTTPS on a domain with an auto-renewing Let's Encrypt certificate."],
      inc: [
        ["certbot và plugin nginx", ["Xin và gia hạn chứng chỉ, sửa cấu hình Nginx giúp bạn.", "Requests and renews the certificate and edits the Nginx config for you."]],
        ["Cấu hình reverse proxy", ["File /etc/nginx/conf.d/tên-miền.conf chuyển tiếp tới ứng dụng nội bộ (hỗ trợ WebSocket, upload tối đa 1GB).", "/etc/nginx/conf.d/domain.conf forwarding to the internal app (WebSocket support, up to 1GB uploads)."]],
        ["Tự gia hạn", ["Bật timer của certbot và chạy thử gia hạn.", "Enables the certbot timer and runs a renewal dry run."]],
      ],
      chg: [
        ["Chuyển hướng HTTP sang HTTPS. Chứng chỉ ở /etc/letsencrypt.", "Redirects HTTP to HTTPS. Certificates live in /etc/letsencrypt."],
        ["Yêu cầu Nginx đã cài, DNS đã trỏ về server, cổng 80 và 443 mở ra internet.", "Requires Nginx installed, DNS pointing to the server, and ports 80 and 443 reachable."],
      ],
      exc: [["Cài Nginx (thẻ Nginx), cấp chứng chỉ wildcard, nhiều tên miền trong một lần.", "Installing Nginx (the Nginx card), wildcard certificates, several domains in one run."]],
    },
    monitor: {
      sum: ["Theo dõi tài nguyên máy chủ bằng Prometheus và Grafana.", "Monitors server resources with Prometheus and Grafana."],
      inc: [
        ["node_exporter", ["Thu số liệu CPU, RAM, ổ đĩa, mạng của máy (127.0.0.1:9100).", "Collects CPU, RAM, disk and network metrics (127.0.0.1:9100)."]],
        ["Prometheus", ["Lưu số liệu 15 ngày, có luật cảnh báo: máy chết, ổ đĩa còn dưới 15%, RAM khả dụng dưới 10% (127.0.0.1:9090).", "Stores metrics for 15 days with alert rules: node down, disk under 15%, available RAM under 10% (127.0.0.1:9090)."]],
        ["Grafana", ["Giao diện biểu đồ, đã nối sẵn Prometheus (127.0.0.1:3000).", "Dashboard UI with Prometheus already connected (127.0.0.1:3000)."]],
      ],
      chg: [
        ["Chạy bằng Docker Compose ở /opt/monitoring, chỉ nghe localhost: xem bằng SSH tunnel hoặc đưa ra HTTPS.", "Runs with Docker Compose in /opt/monitoring, localhost only: view via an SSH tunnel or put it behind HTTPS."],
        ["Mật khẩu admin Grafana tự sinh, in ra một lần, lưu ở /opt/monitoring/.env.", "The Grafana admin password is generated, printed once and stored in /opt/monitoring/.env."],
      ],
      exc: [
        ["Docker (cài thẻ Docker trước).", "Docker (install the Docker card first)."],
        ["Alertmanager (gửi cảnh báo Telegram/Slack), dashboard dựng sẵn: import ID 1860 trong Grafana.", "Alertmanager (Telegram/Slack alerts) and ready-made dashboards: import ID 1860 in Grafana."],
      ],
    },
    backup: {
      sum: ["Sao lưu tự động hằng ngày kèm kiểm tra file không hỏng.", "Automatic daily backups with integrity checks."],
      inc: [
        ["Sao lưu PostgreSQL", ["pg_dumpall nén gzip, nếu máy có PostgreSQL.", "A gzip-compressed pg_dumpall, if the machine has PostgreSQL."]],
        ["Sao lưu Jenkins", ["/var/lib/jenkins (bỏ workspace, cache, war), nếu có.", "/var/lib/jenkins (without workspace, caches, war), if present."]],
        ["Sao lưu /etc và thư mục thêm", ["Cấu hình hệ thống và các thư mục bạn chỉ định.", "System config and any folders you specify."]],
        ["Kiểm tra toàn vẹn và xoay vòng", ["sha256, gzip, tar sau mỗi lần chạy; xoá bản cũ quá số ngày giữ lại.", "sha256, gzip and tar checks after every run; removes copies older than the retention days."]],
        ["Đẩy sang máy khác (tuỳ chọn)", ["rsync qua SSH tới địa chỉ bạn đặt.", "rsync over SSH to the address you set."]],
      ],
      chg: [
        ["Lệnh /usr/local/sbin/manager-backup (run, verify, list), cấu hình /etc/manager-backup.conf, systemd service và timer chạy mỗi ngày.", "The /usr/local/sbin/manager-backup command (run, verify, list), /etc/manager-backup.conf, and a daily systemd service and timer."],
        ["Bản sao lưu chứa mật khẩu và khoá: thư mục để quyền 700.", "Backups contain secrets: the folder is mode 700."],
      ],
      exc: [
        ["Image trong Harbor (dùng công cụ sao lưu của Harbor).", "Images in Harbor (use Harbor's own backup tooling)."],
        ["Khôi phục thử tự động: script chỉ kiểm tra file không hỏng, hãy tự thử khôi phục trên máy khác.", "Automatic test restores: the script only checks files are not corrupt; test a restore on another machine yourself."],
      ],
    },
  });
})();
