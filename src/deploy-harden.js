// "Chuẩn bị server" cho menu Deployment: user deploy, khoá SSH bằng key, tường lửa, fail2ban,
// tự cập nhật bản vá, đồng bộ giờ, swap, giới hạn log. Chỉ Linux (apt / dnf / yum). Nạp sau deploy.js.
// Quy ước như deploy.js: trong script không dùng dấu backtick và không dùng dạng ${...}.
(function () {
  const HARDEN = String.raw`linux_only "Chuẩn bị server"
DU='@SSHUSER@'; KEY='@SSHKEY@'; EXTRA='@EXTRAPORTS@'; NEWHOST='@NEWHOST@'; SWAPGB='@SWAPGB@'
DU="$(printf '%s' "$DU" | tr -d ' ')"; EXTRA="$(printf '%s' "$EXTRA" | tr -d ' ')"; NEWHOST="$(printf '%s' "$NEWHOST" | tr -d ' ')"; SWAPGB="$(printf '%s' "$SWAPGB" | tr -d ' ')"
if [ "$DU" = root ]; then echo "Tên user deploy không được là root."; exit 1; fi
SSHPORT="$($SUDO sshd -T 2>/dev/null | awk '/^port /{print $2; exit}')"
[ -n "$SSHPORT" ] || SSHPORT=22
SHOW_X="$EXTRA"; [ -n "$SHOW_X" ] || SHOW_X="không"
SHOW_H="$NEWHOST"; [ -n "$SHOW_H" ] || SHOW_H="giữ nguyên"
SHOW_S="$SWAPGB"; [ -n "$SHOW_S" ] || SHOW_S="không tạo"
echo "Sẽ làm (theo thứ tự, mỗi bước an toàn nếu chạy lại):"
echo "  1. Cài ufw/firewalld, fail2ban, tự cập nhật bản vá, chrony"
echo "  2. Tạo user $DU (có sudo không cần mật khẩu, vì chỉ đăng nhập bằng SSH key)"
echo "  3. Nạp SSH public key cho $DU"
echo "  4. Tường lửa: chặn mọi thứ vào, chỉ mở SSH ($SSHPORT), 80, 443 và cổng thêm: $SHOW_X"
echo "  5. fail2ban chống dò mật khẩu SSH, tự cập nhật bản vá bảo mật, đồng bộ giờ"
echo "  6. Hostname: $SHOW_H | Swap: $SHOW_S GB | giới hạn dung lượng log"
echo "  7. CUỐI CÙNG, sau khi bạn tự đăng nhập thử user mới thành công: tắt root login và đăng nhập bằng mật khẩu"
echo "Cổng SSH hiện tại $SSHPORT được giữ nguyên. Cổng do Docker publish vẫn đi vòng qua ufw (đặc điểm của Docker)."
confirm
pk() { case "$PM" in apt) $SUDO apt-get install -y "$@" ;; *) $SUDO $PM install -y "$@" ;; esac; }
begin 9
step "Cài các gói cần thiết"
if [ "$PM" = apt ]; then
  $SUDO apt-get update -y
  pk ufw fail2ban unattended-upgrades chrony sudo
else
  $SUDO $PM install -y epel-release || echo "Không thêm được EPEL (bỏ qua nếu fail2ban đã có sẵn)."
  pk firewalld fail2ban chrony sudo
  if [ "$PM" = dnf ]; then pk dnf-automatic; fi
fi
step "Tạo user $DU"
if id "$DU" >/dev/null 2>&1; then echo "User $DU đã có, giữ nguyên."; else $SUDO useradd -m -s /bin/bash "$DU"; fi
if getent group sudo >/dev/null 2>&1; then G=sudo; else G=wheel; fi
$SUDO usermod -aG "$G" "$DU"
SF="/etc/sudoers.d/90-deploy-$DU"
printf '%s ALL=(ALL) NOPASSWD:ALL\n' "$DU" | $SUDO tee "$SF" >/dev/null
$SUDO chmod 440 "$SF"
if ! $SUDO visudo -cf "$SF" >/dev/null 2>&1; then $SUDO rm -f "$SF"; echo "File sudoers không hợp lệ, đã huỷ."; exit 1; fi
step "Nạp SSH public key"
H="$(getent passwd "$DU" | cut -d: -f6)"
AK="$H/.ssh/authorized_keys"
$SUDO install -d -m 700 -o "$DU" -g "$DU" "$H/.ssh"
$SUDO touch "$AK"
if ! $SUDO grep -qxF "$KEY" "$AK"; then printf '%s\n' "$KEY" | $SUDO tee -a "$AK" >/dev/null; fi
$SUDO chown "$DU:$DU" "$AK"
$SUDO chmod 600 "$AK"
echo "Đã nạp key vào $AK"
step "Tường lửa"
XP="$(printf '%s' "$EXTRA" | tr ',' ' ')"
if [ "$PM" = apt ]; then
  $SUDO ufw allow "$SSHPORT/tcp"
  $SUDO ufw allow 80/tcp
  $SUDO ufw allow 443/tcp
  for p in $XP; do $SUDO ufw allow "$p/tcp"; done
  $SUDO ufw default deny incoming
  $SUDO ufw default allow outgoing
  $SUDO ufw --force enable
else
  $SUDO systemctl enable --now firewalld
  $SUDO firewall-cmd --permanent --add-port="$SSHPORT/tcp"
  $SUDO firewall-cmd --permanent --add-service=http --add-service=https
  for p in $XP; do $SUDO firewall-cmd --permanent --add-port="$p/tcp"; done
  $SUDO firewall-cmd --reload
fi
step "fail2ban chống dò mật khẩu SSH"
$SUDO mkdir -p /etc/fail2ban/jail.d
printf '[DEFAULT]\nbantime = 1h\nfindtime = 10m\nmaxretry = 5\n\n[sshd]\nenabled = true\nport = %s\nbackend = systemd\n' "$SSHPORT" | $SUDO tee /etc/fail2ban/jail.d/90-manager-account.conf >/dev/null
$SUDO systemctl enable fail2ban
$SUDO systemctl restart fail2ban
step "Tự cập nhật bản vá bảo mật"
if [ "$PM" = apt ]; then
  printf 'APT::Periodic::Update-Package-Lists "1";\nAPT::Periodic::Unattended-Upgrade "1";\n' | $SUDO tee /etc/apt/apt.conf.d/20auto-upgrades >/dev/null
  echo "Đã bật unattended-upgrades (không tự khởi động lại máy)."
elif [ "$PM" = dnf ]; then
  $SUDO sed -i 's/^upgrade_type.*/upgrade_type = security/; s/^apply_updates.*/apply_updates = yes/' /etc/dnf/automatic.conf
  $SUDO systemctl enable --now dnf-automatic.timer
  echo "Đã bật dnf-automatic (chỉ bản vá bảo mật)."
else
  echo "yum cũ không có công cụ tự cập nhật gọn nhẹ, hãy tự cập nhật định kỳ."
fi
step "Đồng bộ giờ và hostname"
$SUDO systemctl enable --now chrony 2>/dev/null || $SUDO systemctl enable --now chronyd 2>/dev/null || echo "Không bật được chrony."
if [ -n "$NEWHOST" ]; then
  $SUDO hostnamectl set-hostname "$NEWHOST"
  if ! grep -q "$NEWHOST" /etc/hosts; then printf '127.0.1.1 %s\n' "$NEWHOST" | $SUDO tee -a /etc/hosts >/dev/null; fi
  echo "Đã đặt hostname: $NEWHOST"
fi
step "Swap và giới hạn dung lượng log"
if [ -n "$SWAPGB" ] && [ "$SWAPGB" -gt 0 ] 2>/dev/null; then
  if [ -n "$(swapon --show --noheadings 2>/dev/null)" ]; then echo "Máy đã có swap, giữ nguyên."
  elif [ -e /swapfile ]; then echo "/swapfile đã tồn tại, bỏ qua."
  else
    $SUDO fallocate -l "$SWAPGB"G /swapfile 2>/dev/null || $SUDO dd if=/dev/zero of=/swapfile bs=1M count=$((SWAPGB*1024)) status=none
    $SUDO chmod 600 /swapfile
    $SUDO mkswap /swapfile >/dev/null
    $SUDO swapon /swapfile
    echo '/swapfile none swap sw 0 0' | $SUDO tee -a /etc/fstab >/dev/null
    echo 'vm.swappiness=10' | $SUDO tee /etc/sysctl.d/90-swappiness.conf >/dev/null
    $SUDO sysctl -q -p /etc/sysctl.d/90-swappiness.conf || true
    echo "Đã tạo swap $SWAPGB GB."
  fi
fi
$SUDO mkdir -p /etc/systemd/journald.conf.d
printf '[Journal]\nSystemMaxUse=500M\nMaxRetentionSec=1month\n' | $SUDO tee /etc/systemd/journald.conf.d/90-limit.conf >/dev/null
$SUDO systemctl restart systemd-journald || true
if command -v docker >/dev/null 2>&1 && [ ! -e /etc/docker/daemon.json ]; then
  $SUDO mkdir -p /etc/docker
  printf '{\n  "log-driver": "json-file",\n  "log-opts": { "max-size": "10m", "max-file": "3" }\n}\n' | $SUDO tee /etc/docker/daemon.json >/dev/null
  echo "Đã giới hạn log Docker (10MB x 3 file). Áp dụng cho container tạo mới sau khi bạn khởi động lại docker."
fi
step "Khoá SSH: tắt root login và mật khẩu"
IP="$(hostname -I 2>/dev/null | awk '{print $1}')"; [ -n "$IP" ] || IP="<ip-server>"
echo
echo "QUAN TRỌNG: hãy mở một cửa sổ terminal KHÁC và đăng nhập thử bằng key:"
echo "    ssh -p $SSHPORT $DU@$IP"
echo "rồi chạy: sudo whoami   (phải in ra root)."
echo "Chỉ khi thử được, mới khoá SSH. Nếu không, gõ ký tự bất kỳ khác để bỏ qua (làm lại sau cũng được)."
printf "Gõ DANGNHAPOK nếu đã đăng nhập thử thành công: "
read -r ans
if [ "$ans" != DANGNHAPOK ]; then
  echo "Bỏ qua bước khoá SSH. Root login và mật khẩu SSH vẫn đang BẬT."
else
  $SUDO mkdir -p /etc/ssh/sshd_config.d
  if ! $SUDO grep -Eiq '^[[:space:]]*Include[[:space:]]+/etc/ssh/sshd_config.d' /etc/ssh/sshd_config; then
    $SUDO sed -i '1i Include /etc/ssh/sshd_config.d/*.conf' /etc/ssh/sshd_config
  fi
  printf 'PermitRootLogin no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nPubkeyAuthentication yes\nMaxAuthTries 4\n' | $SUDO tee /etc/ssh/sshd_config.d/00-hardening.conf >/dev/null
  if $SUDO sshd -t; then
    $SUDO systemctl reload ssh 2>/dev/null || $SUDO systemctl reload sshd
    echo "Đã tắt root login và đăng nhập bằng mật khẩu. Phiên hiện tại không bị ngắt."
    echo "Việc cần làm: trong app, đổi tài khoản SSH của server này sang user $DU (dùng key)."
  else
    $SUDO rm -f /etc/ssh/sshd_config.d/00-hardening.conf
    echo "Cấu hình sshd không hợp lệ, đã hoàn tác. SSH vẫn như cũ."
  fi
fi
echo "Xong. Kiểm tra: $SUDO ufw status | systemctl status fail2ban"
`;

  const HARDEN_UN = String.raw`echo "=== Hoàn tác phần cấu hình do 'Chuẩn bị server' thêm ==="
echo "Sẽ gỡ cấu hình sau (nếu có):"
show_path /etc/ssh/sshd_config.d/00-hardening.conf
show_path /etc/fail2ban/jail.d/90-manager-account.conf
show_path /etc/systemd/journald.conf.d/90-limit.conf
echo "KHÔNG đụng tới: user deploy và key của nó, sudoers, tường lửa, các gói đã cài, swap, tự cập nhật."
echo "Lưu ý: gỡ khoá SSH nghĩa là root login và mật khẩu SSH có thể BẬT lại theo cấu hình gốc của máy."
begin 3
step "Gỡ khoá SSH"
rmp /etc/ssh/sshd_config.d/00-hardening.conf
if $SUDO sshd -t 2>/dev/null; then $SUDO systemctl reload ssh 2>/dev/null || $SUDO systemctl reload sshd 2>/dev/null || true; fi
step "Gỡ cấu hình fail2ban"
rmp /etc/fail2ban/jail.d/90-manager-account.conf
$SUDO systemctl restart fail2ban 2>/dev/null || true
step "Gỡ giới hạn log"
rmp /etc/systemd/journald.conf.d/90-limit.conf
$SUDO systemctl restart systemd-journald 2>/dev/null || true
echo "Đã hoàn tác. Muốn xoá user hoặc tắt tường lửa, hãy làm thủ công (ví dụ: ufw disable, userdel -r tên-user)."
echo "##P done"
`;

  window.DEPLOY_LOGOS = Object.assign(window.DEPLOY_LOGOS || {}, {
    shield: "M12 2 4 5.5v6c0 4.7 3.2 8.9 8 10.5 4.8-1.6 8-5.8 8-10.5v-6L12 2zm-1.2 13.6-3.4-3.4 1.4-1.4 2 2 4.4-4.4 1.4 1.4-5.8 5.8z",
  });
  window.DEPLOY.APPS.push({
    id: "harden", tool: true, color: "#0F766E", sup: "Chỉ Linux", only: "linux", name: "Chuẩn bị server", logo: "shield",
    os: "Debian/Ubuntu, RHEL/Rocky/Alma (Linux)",
    desc: "User deploy + SSH key, tường lửa, fail2ban, tự cập nhật, chrony, swap, giới hạn log",
    versions: [],
    params: [
      { id: "SSHUSER", label: "Tên user deploy (sẽ được tạo, có sudo)", ph: "deploy", def: "deploy", re: "^[a-z][a-z0-9_-]{1,30}$" },
      { id: "SSHKEY", label: "SSH public key của bạn (một dòng, ví dụ nội dung ~/.ssh/id_ed25519.pub)", ph: "ssh-ed25519 AAAA... ban@may", re: "^(ssh-ed25519|ssh-rsa|ecdsa-sha2-nistp(256|384|521)) [A-Za-z0-9+/=]{20,}( [A-Za-z0-9@._-]+)?$" },
      { id: "EXTRAPORTS", label: "Cổng thêm cần mở, cách nhau dấu phẩy (tuỳ chọn)", ph: "8443,5060", def: "", re: "^([0-9]{1,5}(,[0-9]{1,5})*)?$" },
      { id: "NEWHOST", label: "Đặt hostname (tuỳ chọn)", ph: "prod-01", def: "", re: "^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)?$" },
      { id: "SWAPGB", label: "Tạo swap, số GB (tuỳ chọn, để trống nếu không)", ph: "2", def: "", re: "^([0-9]|1[0-9]|2[0-9])?$" },
    ],
    script: HARDEN, uninstall: HARDEN_UN,
  });
})();
