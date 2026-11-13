// "Sao lưu tự động" cho menu Deployment: systemd timer chạy mỗi ngày, sao lưu PostgreSQL, Jenkins, /etc và các thư mục thêm,
// kiểm tra toàn vẹn (sha256, gzip, tar), xoay vòng theo số ngày, có thể đẩy sang máy khác bằng rsync. Chỉ Linux. Nạp sau deploy.js.
// Quy ước như deploy.js: trong script không dùng dấu backtick và không dùng dạng ${...}.
(function () {
  const BACKUP = String.raw`linux_only "Sao lưu tự động"
BDIR='@BACKUPDIR@'; KEEP='@KEEPDAYS@'; HOUR='@HOUR@'; REMOTE='@REMOTE@'; EXTRA='@EXTRADIRS@'
BDIR="$(printf '%s' "$BDIR" | tr -d ' ')"; KEEP="$(printf '%s' "$KEEP" | tr -d ' ')"; HOUR="$(printf '%s' "$HOUR" | tr -d ' ')"
REMOTE="$(printf '%s' "$REMOTE" | tr -d ' ')"; EXTRA="$(printf '%s' "$EXTRA" | tr -d ' ')"
case "$BDIR" in /|/etc|/usr|/var|/home|/root|/bin|/boot) echo "Thư mục sao lưu không hợp lệ: $BDIR"; exit 1 ;; esac
echo "Mỗi ngày lúc $HOUR:00 sẽ sao lưu vào $BDIR (giữ $KEEP ngày):"
echo "  - PostgreSQL (pg_dumpall) nếu máy có PostgreSQL"
echo "  - Dữ liệu Jenkins /var/lib/jenkins (bỏ workspace, cache) nếu có"
echo "  - Cấu hình /etc"
[ -z "$EXTRA" ] || echo "  - Thư mục thêm: $EXTRA"
[ -z "$REMOTE" ] || echo "  - Đẩy bản sao sang $REMOTE bằng rsync + SSH key (key phải được cấu hình sẵn cho root)"
echo "Kèm sha256, kiểm tra toàn vẹn gzip/tar sau mỗi lần chạy. Đây là kiểm tra file không hỏng, KHÔNG phải khôi phục thử."
echo "Bản sao lưu chứa mật khẩu, khoá và cấu hình nhạy cảm: thư mục để quyền 700, nếu đẩy ra ngoài hãy dùng nơi tin cậy."
echo "Harbor: chỉ nên sao lưu registry (/data) bằng công cụ riêng của Harbor, script này không sao lưu image."
confirm
begin 4
step "Cài công cụ cần thiết"
if [ "$PM" = apt ]; then $SUDO apt-get update -y; $SUDO apt-get install -y rsync gzip tar; else $SUDO $PM install -y rsync gzip tar; fi
step "Ghi cấu hình và script sao lưu"
$SUDO mkdir -p "$BDIR"
$SUDO chmod 700 "$BDIR"
printf '# managed-by: Manager Account (backup)\nBACKUP_DIR="%s"\nKEEP_DAYS="%s"\nREMOTE="%s"\nEXTRA_DIRS="%s"\n' "$BDIR" "$KEEP" "$REMOTE" "$EXTRA" | $SUDO tee /etc/manager-backup.conf >/dev/null
$SUDO chmod 600 /etc/manager-backup.conf
$SUDO tee /usr/local/sbin/manager-backup >/dev/null <<'BAK'
#!/bin/bash
# managed-by: Manager Account (backup)
# Dùng: manager-backup [run|verify|list]
set -u
set -o pipefail
. /etc/manager-backup.conf
umask 077
cmd=run
[ $# -gt 0 ] && cmd="$1"
verify_dir() {
  local d="$1" bad=0 f
  [ -f "$d/SHA256SUMS" ] || { echo "Thiếu SHA256SUMS trong $d"; return 1; }
  (cd "$d" && sha256sum -c --quiet SHA256SUMS) || bad=1
  for f in "$d"/*.gz; do
    [ -e "$f" ] || continue
    case "$f" in
      *.tar.gz) tar -tzf "$f" >/dev/null 2>&1 || { echo "Hỏng: $f"; bad=1; } ;;
      *) gzip -t "$f" 2>/dev/null || { echo "Hỏng: $f"; bad=1; } ;;
    esac
  done
  [ "$bad" = 0 ] && echo "OK  $d" || echo "LỖI $d"
  return "$bad"
}
latest() { ls -1d "$BACKUP_DIR"/20*-* 2>/dev/null | sort | tail -1; }
case "$cmd" in
  list) ls -1d "$BACKUP_DIR"/20*-* 2>/dev/null | while read -r d; do echo "$d  $(du -sh "$d" | cut -f1)"; done; exit 0 ;;
  verify) d=""; [ $# -ge 2 ] && d="$2"; [ -n "$d" ] || d="$(latest)"; [ -n "$d" ] || { echo "Chưa có bản sao lưu nào."; exit 1; }; verify_dir "$d"; exit $? ;;
esac
FAIL=0
FREE="$(df -Pk "$BACKUP_DIR" | awk 'NR==2{print $4}')"
if [ "$FREE" -lt 1048576 ]; then echo "Ổ đĩa còn dưới 1GB, huỷ sao lưu."; exit 1; fi
D="$BACKUP_DIR/$(date +%Y%m%d-%H%M%S)"
mkdir -p "$D"
echo "Sao lưu vào $D"
if command -v pg_dumpall >/dev/null 2>&1 && (cd /tmp && runuser -u postgres -- psql -Atc 'select 1' >/dev/null 2>&1); then
  if ! { (cd /tmp && runuser -u postgres -- pg_dumpall) | gzip > "$D/postgres.sql.gz"; }; then echo "Lỗi pg_dumpall"; FAIL=1; fi
fi
if [ -d /var/lib/jenkins ]; then
  tar -czf "$D/jenkins.tar.gz" --exclude='var/lib/jenkins/workspace' --exclude='var/lib/jenkins/caches' --exclude='var/lib/jenkins/war' -C / var/lib/jenkins
  [ $? -le 1 ] || { echo "Lỗi sao lưu Jenkins"; FAIL=1; }
fi
tar -czf "$D/etc.tar.gz" -C / etc
[ $? -le 1 ] || { echo "Lỗi sao lưu /etc"; FAIL=1; }
for p in $(echo "$EXTRA_DIRS" | tr ',' ' '); do
  if [ -d "$p" ]; then
    n="dir$(echo "$p" | tr '/' '_').tar.gz"
    tar -czf "$D/$n" -C / "$(echo "$p" | sed "s#^/##")"
    [ $? -le 1 ] || { echo "Lỗi sao lưu $p"; FAIL=1; }
  else
    echo "Bỏ qua $p (không phải thư mục)"
  fi
done
(cd "$D" && sha256sum ./*.gz > SHA256SUMS)
verify_dir "$D" || FAIL=1
if [ -n "$REMOTE" ]; then
  rsync -a -e "ssh -o BatchMode=yes -o ConnectTimeout=20" "$D" "$REMOTE/" && echo "Đã đẩy sang $REMOTE" || { echo "Lỗi rsync tới $REMOTE"; FAIL=1; }
fi
find "$BACKUP_DIR" -mindepth 1 -maxdepth 1 -type d -name '20*-*' -mtime +"$KEEP_DAYS" -exec rm -rf {} +
exit "$FAIL"
BAK
$SUDO chmod 750 /usr/local/sbin/manager-backup
step "Tạo bộ hẹn giờ systemd"
printf '[Unit]\nDescription=Manager Account backup\n\n[Service]\nType=oneshot\nExecStart=/usr/local/sbin/manager-backup run\n' | $SUDO tee /etc/systemd/system/manager-backup.service >/dev/null
printf '[Unit]\nDescription=Daily Manager Account backup\n\n[Timer]\nOnCalendar=*-*-* %02d:00:00\nPersistent=true\nRandomizedDelaySec=10m\n\n[Install]\nWantedBy=timers.target\n' "$HOUR" | $SUDO tee /etc/systemd/system/manager-backup.timer >/dev/null
$SUDO systemctl daemon-reload
$SUDO systemctl enable --now manager-backup.timer
step "Chạy thử một lần và kiểm tra"
$SUDO /usr/local/sbin/manager-backup run || echo "Lần chạy thử có lỗi, xem thông báo ở trên."
$SUDO /usr/local/sbin/manager-backup list
echo
echo "Xem lịch: systemctl list-timers manager-backup.timer | Kiểm tra: sudo manager-backup verify | Danh sách: sudo manager-backup list"
echo "Khôi phục PostgreSQL: gunzip -c postgres.sql.gz | sudo -u postgres psql   (thử trên máy khác trước khi cần dùng thật)"
echo "Khôi phục Jenkins: dừng jenkins, giải nén jenkins.tar.gz với tar -xzf jenkins.tar.gz -C /, rồi chạy lại jenkins."
`;

  const BACKUP_UN = String.raw`echo "=== Gỡ sao lưu tự động ==="
echo "Sẽ gỡ bộ hẹn giờ, script và cấu hình. Các bản sao lưu đã tạo được GIỮ NGUYÊN, bạn tự xoá nếu muốn."
if [ -f /etc/manager-backup.conf ]; then echo "Thư mục sao lưu hiện tại: $($SUDO sed -n 's/^BACKUP_DIR="\(.*\)"/\1/p' /etc/manager-backup.conf)"; fi
begin 2
step "Dừng bộ hẹn giờ"
$SUDO systemctl disable --now manager-backup.timer 2>/dev/null || true
step "Xoá script và cấu hình"
rmp /etc/systemd/system/manager-backup.timer /etc/systemd/system/manager-backup.service /usr/local/sbin/manager-backup /etc/manager-backup.conf
$SUDO systemctl daemon-reload 2>/dev/null || true
echo "##P done"
`;

  window.DEPLOY_LOGOS = Object.assign(window.DEPLOY_LOGOS || {}, {
    backup: "M12 2C7.6 2 4 3.3 4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5c0-1.7-3.6-3-8-3zm0 2c3.9 0 6 .9 6 1s-2.1 1-6 1-6-.9-6-1 2.1-1 6-1zm6 15c0 .1-2.1 1-6 1s-6-.9-6-1v-2.2c1.5.8 3.7 1.2 6 1.2s4.5-.4 6-1.2V19zm0-5c0 .1-2.1 1-6 1s-6-.9-6-1v-2.2c1.5.8 3.7 1.2 6 1.2s4.5-.4 6-1.2V14zm0-4.2c-1.5.8-3.7 1.2-6 1.2s-4.5-.4-6-1.2V7.8C7.5 8.6 9.7 9 12 9s4.5-.4 6-1.2V9.8z",
  });
  window.DEPLOY.APPS.push({
    id: "backup", tool: true, color: "#7C3AED", sup: "Chỉ Linux", only: "linux", name: "Sao lưu tự động", logo: "backup",
    os: "Debian/Ubuntu, RHEL/Rocky/Alma (Linux)",
    desc: "Mỗi ngày sao lưu PostgreSQL, Jenkins, /etc; kiểm tra toàn vẹn, xoay vòng, đẩy sang máy khác (tuỳ chọn)",
    versions: [],
    params: [
      { id: "BACKUPDIR", label: "Thư mục lưu bản sao lưu", ph: "/var/backups/manager", def: "/var/backups/manager", re: "^/[A-Za-z0-9._/-]{3,100}$" },
      { id: "KEEPDAYS", label: "Giữ bao nhiêu ngày", ph: "7", def: "7", re: "^[0-9]{1,3}$" },
      { id: "HOUR", label: "Giờ chạy mỗi ngày (0 đến 23)", ph: "2", def: "2", re: "^([0-9]|1[0-9]|2[0-3])$" },
      { id: "REMOTE", label: "Đẩy sang máy khác qua rsync (tuỳ chọn, user@host:/thư-mục)", ph: "backup@10.0.0.5:/srv/backups", def: "", re: "^([A-Za-z0-9._-]+@[A-Za-z0-9.-]+:/[A-Za-z0-9._/~-]*)?$" },
      { id: "EXTRADIRS", label: "Thư mục thêm cần sao lưu, cách nhau dấu phẩy (tuỳ chọn)", ph: "/opt/app,/srv/data", def: "", re: "^(/[A-Za-z0-9._/-]+(,/[A-Za-z0-9._/-]+)*)?$" },
    ],
    script: BACKUP, uninstall: BACKUP_UN,
  });
})();
