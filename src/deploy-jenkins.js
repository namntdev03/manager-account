// Jenkins cho menu Deployment: Linux (apt/dnf/yum, repo LTS chính thức pkg.jenkins.io), macOS (Homebrew jenkins-lts),
// Windows (MSI chính thức từ get.jenkins.io, kiểm tra chữ ký số). Nạp sau deploy.js.
// Quy ước như deploy.js: trong script không dùng dấu backtick và không dùng dạng ${...}.
(function () {
  const JENKINS = String.raw`JV="@VERSION@"
if [ -n "$JV" ] && ! printf '%s' "$JV" | grep -Eq '^[0-9]+[.][0-9]+[.][0-9]+$'; then echo "Phiên bản không hợp lệ: $JV"; exit 1; fi
if [ "$PM" = mac ]; then
  echo "Máy chưa có Homebrew nên chưa cài Jenkins tự động được."
  echo "Hãy cài Homebrew (https://brew.sh) rồi chạy lại, hoặc dùng bản cài chính thức của Jenkins."
  exit 1
fi
port_check 8080
JM=0
if command -v java >/dev/null 2>&1; then
  JM="$(java -version 2>&1 | awk -F'"' '/version/ {split($2,a,"."); if (a[1]=="1") print a[2]; else print a[1]; exit}')"
  if [ -z "$JM" ]; then JM=0; fi
fi
echo "Java hiện có: bản $JM (Jenkins mới cần Java 21 trở lên)"
if [ -n "$JV" ]; then echo "Sẽ cài Jenkins LTS $JV từ repo chính thức pkg.jenkins.io."; else echo "Sẽ cài Jenkins LTS mới nhất từ repo chính thức pkg.jenkins.io."; fi
echo "Jenkins nghe HTTP ở cổng 8080 trên mọi địa chỉ: hãy đặt firewall hoặc reverse proxy HTTPS phía trước."
confirm
case "$PM" in
  apt)
    $SUDO apt-get update
    $SUDO apt-get install -y curl ca-certificates fontconfig
    if [ "$JM" -lt 21 ]; then
      $SUDO apt-get install -y openjdk-21-jre-headless || { echo "Không cài được Java 21 từ repo của hệ điều hành này. Hãy cài Java 21 (ví dụ Temurin) rồi chạy lại."; exit 1; }
    fi
    $SUDO mkdir -p /etc/apt/keyrings
    $SUDO curl -fsSL -o /etc/apt/keyrings/jenkins-keyring.asc https://pkg.jenkins.io/debian-stable/jenkins.io-2026.key || $SUDO curl -fsSL -o /etc/apt/keyrings/jenkins-keyring.asc https://pkg.jenkins.io/debian-stable/jenkins.io-2023.key
    echo "deb [signed-by=/etc/apt/keyrings/jenkins-keyring.asc] https://pkg.jenkins.io/debian-stable binary/" | $SUDO tee /etc/apt/sources.list.d/jenkins.list >/dev/null
    $SUDO apt-get update
    if [ -n "$JV" ]; then
      $SUDO apt-get install -y "jenkins=$JV" || { echo "Không tìm thấy phiên bản $JV trong repo. Các phiên bản có sẵn:"; apt-cache madison jenkins | head -10; exit 1; }
    else
      $SUDO apt-get install -y jenkins
    fi
    $SUDO systemctl enable --now jenkins || true
    ;;
  dnf|yum)
    if [ "$JM" -lt 21 ]; then
      $SUDO $PM install -y java-21-openjdk || { echo "Không cài được Java 21 từ repo của hệ điều hành này. Hãy cài Java 21 rồi chạy lại."; exit 1; }
    fi
    $SUDO $PM install -y fontconfig curl
    $SUDO curl -fsSL -o /etc/yum.repos.d/jenkins.repo https://pkg.jenkins.io/rpm-stable/jenkins.repo
    if [ -n "$JV" ]; then $SUDO $PM install -y "jenkins-$JV"; else $SUDO $PM install -y jenkins; fi
    $SUDO systemctl daemon-reload
    $SUDO systemctl enable --now jenkins
    ;;
  brew)
    brew install jenkins-lts
    brew services start jenkins-lts
    ;;
esac
PWF=/var/lib/jenkins/secrets/initialAdminPassword
if [ "$PM" = brew ]; then PWF="$HOME/.jenkins/secrets/initialAdminPassword"; fi
echo "Đang chờ Jenkins khởi động lần đầu (tối đa 3 phút)..."
i=0
while [ "$i" -lt 36 ]; do
  if $SUDO_RM test -s "$PWF"; then break; fi
  i=$((i+1)); sleep 5
done
if $SUDO_RM test -s "$PWF"; then
  echo "Mật khẩu mở khoá lần đầu (Unlock Jenkins): $($SUDO_RM cat "$PWF")"
else
  echo "Chưa thấy file mật khẩu. Khi Jenkins chạy xong, đọc bằng: $SUDO_RM cat $PWF"
fi
echo "Mở http://<địa chỉ máy>:8080 để thiết lập Jenkins."
echo "Hoàn tất cài Jenkins."
`;

  const JENKINS_UN = String.raw`echo "=== Gỡ Jenkins và xoá sạch dữ liệu ==="
echo "Sẽ xoá TOÀN BỘ job, cấu hình, plugin, credential và build đang lưu trong Jenkins. Java KHÔNG bị gỡ (có thể ứng dụng khác dùng)."
echo "Sẽ xoá:"
case "$PM" in
  brew|mac)
    show_path "$HOME/.jenkins"
    show_path "$BP/var/log/jenkins"
    ;;
  *)
    show_path /var/lib/jenkins
    show_path /var/log/jenkins
    show_path /var/cache/jenkins
    ;;
esac
case "$PM" in
  apt)
    begin 3
    step "Dừng Jenkins"
    $SUDO systemctl disable --now jenkins 2>/dev/null || true
    step "Gỡ gói Jenkins"
    if dpkg -s jenkins >/dev/null 2>&1; then $SUDO apt-get purge -y jenkins; fi
    step "Xoá dữ liệu và repo"
    rmp /var/lib/jenkins /var/log/jenkins /var/cache/jenkins /etc/default/jenkins /etc/systemd/system/jenkins.service.d /etc/apt/sources.list.d/jenkins.list /etc/apt/keyrings/jenkins-keyring.asc /usr/share/keyrings/jenkins-keyring.asc
    $SUDO userdel jenkins 2>/dev/null || true
    $SUDO groupdel jenkins 2>/dev/null || true
    ;;
  dnf|yum)
    begin 3
    step "Dừng Jenkins"
    $SUDO systemctl disable --now jenkins 2>/dev/null || true
    step "Gỡ gói Jenkins"
    if rpm -q jenkins >/dev/null 2>&1; then $SUDO $PM remove -y jenkins; fi
    step "Xoá dữ liệu và repo"
    rmp /var/lib/jenkins /var/log/jenkins /var/cache/jenkins /etc/sysconfig/jenkins /etc/systemd/system/jenkins.service.d /etc/yum.repos.d/jenkins.repo
    $SUDO userdel jenkins 2>/dev/null || true
    $SUDO groupdel jenkins 2>/dev/null || true
    ;;
  brew|mac)
    begin 2
    step "Gỡ Jenkins (Homebrew)"
    if brew_has jenkins-lts; then
      brew services stop jenkins-lts || true
      brew uninstall --force jenkins-lts || echo "Không gỡ được jenkins-lts bằng brew."
    fi
    step "Xoá dữ liệu"
    rmp "$HOME/.jenkins" "$BP/var/log/jenkins"
    ;;
esac
echo "Đã gỡ Jenkins và xoá dữ liệu."
echo "##P done"
`;

  const JENKINS_WIN = String.raw`$JV = "@VERSION@"
if ($JV -ne '' -and $JV -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') { Write-Host "Phiên bản không hợp lệ: $JV"; exit 1 }
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { Write-Host "Cài Jenkins thành dịch vụ Windows cần quyền quản trị. Hãy mở app bằng Run as administrator rồi chạy lại."; exit 1 }
if (Get-NetTCPConnection -LocalPort 8080 -State Listen -ErrorAction SilentlyContinue) { Write-Host "CẢNH BÁO: cổng 8080 đang được một tiến trình khác sử dụng." }
if ($JV -eq '') {
  $JV = ([string](Invoke-WebRequest -UseBasicParsing "https://updates.jenkins.io/stable/latestCore.txt").Content).Trim()
  if ($JV -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') { Write-Host "Không đọc được phiên bản LTS mới nhất từ jenkins.io."; exit 1 }
}
function Java-Major {
  if (-not (Get-Command java -ErrorAction SilentlyContinue)) { return 0 }
  $o = (& cmd /c "java -version 2>&1" | Select-Object -First 1)
  if ($o -match '"(\d+)(\.(\d+))?') { if ($Matches[1] -eq '1') { return [int]$Matches[3] } else { return [int]$Matches[1] } }
  return 0
}
$jm = Java-Major
Write-Host ("Java hiện có: bản " + $jm + " (Jenkins mới cần Java 21 trở lên)")
Write-Host ("Sẽ cài Jenkins LTS " + $JV + " từ get.jenkins.io (MSI chính thức, kiểm tra chữ ký số), dịch vụ Windows tên jenkins, cổng 8080.")
if ($jm -lt 21) { Write-Host "Sẽ cài thêm Java 21 (Eclipse Temurin JRE) bằng winget." }
Write-Host "Mặc định dịch vụ chạy bằng tài khoản LocalSystem và nghe HTTP cổng 8080: hãy đặt firewall hoặc reverse proxy HTTPS phía trước."
Confirm-Go
if ($jm -lt 21) {
  Need-Winget
  Wg install --id EclipseAdoptium.Temurin.21.JRE -e --accept-package-agreements --accept-source-agreements
}
$jh = $null
$jd = Get-ChildItem (Join-Path $env:ProgramFiles "Eclipse Adoptium") -Directory -Filter "jre-21*" -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
if ($jd) { $jh = $jd.FullName }
$url = "https://get.jenkins.io/windows-stable/" + $JV + "/jenkins.msi"
$msi = Join-Path $env:TEMP ("jenkins-" + $JV + ".msi")
$log = Join-Path $env:TEMP ("jenkins-" + $JV + "-install.log")
Invoke-WebRequest -UseBasicParsing $url -OutFile $msi
$sig = Get-AuthenticodeSignature $msi
if ($sig.Status -ne 'Valid') { Write-Host ("Chữ ký số của file MSI không hợp lệ (" + $sig.Status + "). Dừng để an toàn."); Remove-Item -Force $msi; exit 1 }
Write-Host ("Chữ ký số hợp lệ: " + $sig.SignerCertificate.Subject)
try {
  $c = (Invoke-WebRequest -UseBasicParsing ($url + ".sha256")).Content
  if ($c -is [byte[]]) { $c = [System.Text.Encoding]::ASCII.GetString($c) }
  $want = ([string]$c).Trim().Split()[0].ToUpper()
  $have = (Get-FileHash $msi -Algorithm SHA256).Hash.ToUpper()
  if ($want -match '^[0-9A-F]{64}$') {
    if ($want -ne $have) { Write-Host "SHA-256 không khớp với get.jenkins.io. Dừng để an toàn."; Remove-Item -Force $msi; exit 1 }
    Write-Host "SHA-256 khớp."
  }
} catch { Write-Host "Không lấy được file SHA-256 để đối chiếu (đã có chữ ký số hợp lệ)." }
$a = @("/i", ('"' + $msi + '"'), "/qn", "/norestart", "/L*v", ('"' + $log + '"'), "PORT=8080")
if ($jh) { $a += ('JAVA_HOME="' + $jh + '"') }
$p = Start-Process -FilePath msiexec.exe -ArgumentList $a -Wait -PassThru
Remove-Item -Force $msi -ErrorAction SilentlyContinue
if ($p.ExitCode -ne 0 -and $p.ExitCode -ne 3010) { Write-Host ("msiexec báo lỗi, mã " + $p.ExitCode + ". Xem log: " + $log); exit 1 }
$pw = Join-Path $env:ProgramFiles "Jenkins\secrets\initialAdminPassword"
Write-Host "Đang chờ Jenkins khởi động lần đầu (tối đa 3 phút)..."
for ($i = 0; $i -lt 36 -and -not (Test-Path $pw); $i++) { Start-Sleep -Seconds 5 }
if (Test-Path $pw) { Write-Host ("Mật khẩu mở khoá lần đầu (Unlock Jenkins): " + (Get-Content $pw -Raw).Trim()) }
else { Write-Host ("Chưa thấy file mật khẩu. Khi Jenkins chạy xong, mở: " + $pw) }
Write-Host "Mở http://localhost:8080 để thiết lập Jenkins."
Write-Host ("Hoàn tất cài Jenkins " + $JV)
`;

  const JENKINS_WIN_UN = String.raw`Write-Host "=== Gỡ Jenkins và xoá sạch dữ liệu ==="
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { Write-Host "Gỡ Jenkins cần quyền quản trị. Hãy mở app bằng Run as administrator rồi chạy lại."; exit 1 }
Write-Host "Sẽ xoá TOÀN BỘ job, cấu hình, plugin, credential và build đang lưu trong Jenkins. Java KHÔNG bị gỡ."
$keys = @("HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*", "HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*")
$jk = Get-ItemProperty $keys -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -like 'Jenkins*' } | Select-Object -First 1
$dirs = @((Join-Path $env:ProgramFiles "Jenkins"), (Join-Path $env:ProgramData "Jenkins"))
Write-Host "Sẽ xoá:"
foreach ($d in $dirs) { Show-Path $d }
Begin 3
Step "Dừng dịch vụ Jenkins"
Stop-Service -Name jenkins -Force -ErrorAction SilentlyContinue
Step "Gỡ Jenkins"
if ($jk -and ($jk.UninstallString -match '\{[0-9A-Fa-f-]{36}\}')) {
  $p = Start-Process -FilePath msiexec.exe -ArgumentList @("/x", $Matches[0], "/qn", "/norestart") -Wait -PassThru
  if ($p.ExitCode -ne 0 -and $p.ExitCode -ne 3010) { Write-Host ("msiexec báo lỗi, mã " + $p.ExitCode) }
} else { Write-Host "Không thấy Jenkins cài bằng MSI trên máy này." }
Step "Xoá dữ liệu còn sót"
foreach ($d in $dirs) { Rmp $d }
Write-Host "Đã gỡ Jenkins và xoá dữ liệu."
Write-Host "##P done"
`;

  window.DEPLOY_LOGOS = Object.assign(window.DEPLOY_LOGOS || {}, { jenkins: "M2.872 24h-.975a3.866 3.866 0 01-.07-.197c-.215-.666-.594-1.49-.692-2.154-.146-.984.78-1.039 1.374-1.465.915-.66 1.635-1.025 2.627-1.62.295-.179 1.182-.624 1.281-.829.201-.408-.345-.982-.49-1.3-.225-.507-.345-.937-.376-1.435-.824-.13-1.455-.627-1.844-1.185-.63-.925-1.066-2.635-.525-3.936.045-.103.254-.305.285-.463.06-.308-.105-.72-.12-1.048-.06-1.692.284-3.15 1.425-3.66.463-1.84 2.113-2.453 3.673-3.367.58-.342 1.224-.562 1.89-.807 2.372-.877 6.027-.712 7.994.783.836.633 2.176 1.97 2.656 2.939 1.262 2.555 1.17 6.825.287 9.934-.12.421-.29 1.032-.533 1.533-.168.35-.689 1.05-.625 1.36.064.314 1.19 1.17 1.432 1.395.434.422 1.26.975 1.324 1.5.07.557-.248 1.336-.41 1.875-.217.721-.436 1.441-.654 2.131H2.87zm11.104-3.54c-.545-.3-1.361-.622-2.065-.757-.87-.164-.78 1.188-.75 1.994.03.643.36 1.316.51 1.744.076.197.09.41.256.449.3.068 1.29-.326 1.575-.479.6-.328 1.064-.844 1.574-1.189.016-.17.016-.34.03-.508a2.648 2.648 0 00-1.095-.277c.314-.15.75-.15 1.035-.332l.016-.193c-.496-.03-.69-.254-1.021-.436zm7.454 2.935a17.78 17.78 0 00.465-1.752c.06-.287.215-.918.178-1.176-.059-.459-.684-.799-1.004-1.086-.584-.525-.95-.975-1.56-1.469-.249.375-.78.615-.983.914 1.447-.689 1.71 2.625 1.141 3.69.09.329.391.45.514.735l-.086.166h1.29c.013 0 .03 0 .044.014zm-6.634-.012c-.05-.074-.1-.135-.15-.209l-.301.195h.45zm2.77 0c.008-.209.018-.404.03-.598-.53.029-.825-.48-1.196-.527-.324-.045-.6.361-1.02.195-.095.105-.183.227-.284.316.154.18.295.375.424.584h.815c.014-.164.135-.285.3-.285.165 0 .284.121.284.27h.66zm2.116 0c-.314-.479-.947-.898-1.68-.555l-.03.541h1.71zm-8.51 0l-.104-.344c-.225-.72-.36-1.26-.405-1.68-.914-.436-1.875-.87-2.654-1.426-.15-.105-1.109-1.35-1.23-1.305-1.739.676-3.359 1.86-4.814 2.984.256.557.48 1.141.69 1.74h8.505zm8.265-2.113c-.029-.512-.164-1.56-.48-1.74-.66-.39-1.846.78-2.34.943.045.15.135.271.15.48.285-.074.645-.029.898.092-.299.03-.629.03-.824.164-.074.195.016.48-.029.764.69.197 1.5.303 2.385.332.164-.227.225-.645.211-1.082zm-4.08-.36c-.044.375.046.51.12.943 1.26.391 1.034-1.74-.135-.959zM8.76 19.5c-.45.457 1.27 1.082 1.814 1.115 0-.29.165-.564.135-.77-.65-.118-1.502-.042-1.945-.347zm5.565.215c0 .043-.061.03-.068.064.58.451 1.014.545 1.802.51.354-.262.67-.563 1.043-.807-.855.074-1.931.607-2.774.23zm3.42-17.726c-1.606-.906-4.35-1.591-6.076-.731-1.38.692-3.27 1.84-3.899 3.292.6 1.402-.166 2.686-.226 4.109-.018.757.36 1.42.391 2.242-.2.338-.825.38-1.26.356-.146-.729-.4-1.549-1.155-1.63-1.064-.116-1.845.764-1.89 1.683-.06 1.08.833 2.864 2.085 2.745.488-.046.608-.54 1.139-.54.285.57-.445.75-.523 1.154-.016.105.06.511.104.705.233.944.744 2.16 1.245 2.88.635.9 1.884 1.051 3.229 1.141.24-.525 1.125-.48 1.706-.346-.691-.27-1.336-.945-1.875-1.529-.615-.676-1.23-1.41-1.261-2.28 1.155 1.604 2.1 3 4.2 3.704 1.59.525 3.45-.254 4.664-1.109.51-.359.811-.93 1.17-1.439 1.35-1.936 1.98-4.71 1.846-7.394-.06-1.111-.06-2.221-.436-2.955-.389-.781-1.695-1.471-2.475-.781-.15-.764.63-1.23 1.545-.96-.66-.854-1.336-1.858-2.266-2.384zM13.58 14.896c.615 1.544 2.724 1.363 4.505 1.323-.084.194-.256.435-.465.515-.57.232-2.145.408-2.937-.012-.506-.27-.824-.873-1.102-1.227-.137-.172-.795-.608-.012-.609zm.164-.87c.893.464 2.52.517 3.731.48.066.267.066.593.068.913-1.55.08-3.386-.304-3.794-1.395h-.005zm6.675-.586c-.473.9-1.145 1.897-2.539 1.928-.023-.284-.045-.735 0-.904 1.064-.103 1.727-.646 2.543-1.017zm-.649-.667c-1.02.66-2.154 1.375-3.824 1.21-.351-.31-.485-1-.14-1.458.181.313.06.885.57.97.944.165 2.038-.579 2.73-.84.42-.713-.046-.976-.42-1.433-.782-.93-1.83-2.1-1.802-3.51.314-.224.346.346.391.45.404.96 1.424 2.175 2.174 3 .18.21.48.39.51.524.092.39-.254.854-.209 1.11zm-13.439-.675c-.314-.184-.393-.99-.768-1.01-.535-.03-.438 1.05-.436 1.68-.37-.33-.435-1.365-.164-1.89-.308-.15-.445.164-.618.284.22-1.59 2.34-.734 1.99.96zM4.713 5.995c-.685.756-.54 2.174-.459 3.188 1.244-.785 2.898.06 2.883 1.394.595-.016.223-.744.115-1.215-.353-1.528.592-3.187.041-4.59-1.064.084-1.939.52-2.578 1.215zm9.12 1.113c.307.562.404 1.148.84 1.57.195.19.574.424.387.95-.045.121-.365.391-.551.45-.674.195-2.254.03-1.721-.81.563.015 1.314.36 1.732-.045-.314-.524-.885-1.53-.674-2.13zm6.198-.013h.068c.33.668.6 1.375 1.004 1.965-.27.628-2.053 1.19-2.023.057.39-.17 1.05-.035 1.395-.25-.193-.556-.48-1.006-.434-1.771zm-6.927-1.617c-1.422-.33-2.131.592-2.56 1.553-.384-.094-.231-.615-.135-.883.255-.701 1.28-1.633 2.119-1.506.359.057.848.386.576.834zM9.642 1.593c-1.56.44-3.56 1.574-4.2 2.974.495-.07.84-.321 1.33-.351.186-.016.428.074.641.015.424-.104.78-1.065 1.102-1.41.31-.345.685-.496.94-.81.167-.09.409-.074.42-.33-.073-.075-.15-.135-.232-.105v.017z" });
  window.DEPLOY.APPS.push({
    id: "jenkins", color: "#D24939", sup: "Linux · macOS · Windows", only: "", name: "Jenkins", logo: "jenkins",
    os: "Debian/Ubuntu, RHEL/Rocky/Alma, macOS, Windows",
    desc: "Máy chủ CI/CD (bản LTS từ repo chính thức, cần Java 21)",
    versions: [{ v: "", label: "Mới nhất (LTS)" }],
    script: JENKINS, uninstall: JENKINS_UN, win: { script: JENKINS_WIN, uninstall: JENKINS_WIN_UN },
  });
})();
