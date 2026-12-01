// Nội dung nút "Chi tiết" của từng thẻ Deployment (nhóm gói cài đặt): gồm những gì, thay đổi gì trên máy, không có gì.
// Mỗi dòng văn bản là cặp [tiếng Việt, tiếng Anh]. Phần thiết lập server nằm ở deploy-detail-setup.js.
(function () {
  window.DEPLOY_DETAIL = Object.assign(window.DEPLOY_DETAIL || {}, {
    docker: {
      sum: ["Docker Engine và các công cụ đi kèm để chạy container.", "Docker Engine and its companion tools for running containers."],
      inc: [
        ["docker-ce (Docker Engine)", ["Dịch vụ dockerd chạy container.", "The dockerd service that runs containers."]],
        ["docker-ce-cli", ["Lệnh docker.", "The docker command."]],
        ["containerd.io", ["Runtime chạy container ở tầng dưới (Kubernetes cũng dùng).", "Low-level container runtime (Kubernetes uses it too)."]],
        ["docker-buildx-plugin", ["Build image nâng cao (docker buildx).", "Advanced image builds (docker buildx)."]],
        ["docker-compose-plugin", ["Lệnh docker compose.", "The docker compose command."]],
      ],
      chg: [
        ["Linux: chạy script chính thức get.docker.com, thêm repo Docker, bật dịch vụ docker.", "Linux: runs the official get.docker.com script, adds the Docker repository, enables the docker service."],
        ["Thêm user hiện tại vào nhóm docker (nhóm này tương đương quyền root trên máy).", "Adds the current user to the docker group (this group is equivalent to root on the machine)."],
        ["macOS: cài Docker Desktop bằng Homebrew. Windows: Docker Desktop bằng winget (cần WSL2 hoặc Hyper-V).", "macOS: installs Docker Desktop with Homebrew. Windows: Docker Desktop with winget (needs WSL2 or Hyper-V)."],
      ],
      exc: [["Kubernetes, Harbor hay registry riêng (có thẻ riêng).", "Kubernetes, Harbor or a private registry (separate cards)."]],
    },
    postgres: {
      sum: ["Máy chủ cơ sở dữ liệu PostgreSQL từ repo chính thức PGDG.", "PostgreSQL database server from the official PGDG repository."],
      inc: [
        ["PostgreSQL server", ["Phiên bản bạn chọn (14 đến 18), tự khởi tạo cụm dữ liệu và bật dịch vụ.", "The version you pick (14 to 18); initializes the cluster and enables the service."]],
        ["psql và thư viện client", ["Dòng lệnh kết nối và truy vấn.", "Command-line client."]],
        ["Repo PGDG", ["Nguồn gói chính thức của PostgreSQL để cập nhật về sau.", "The official PostgreSQL package source, for later updates."]],
      ],
      chg: [
        ["Chỉ nghe localhost:5432, chưa đặt mật khẩu cho user postgres (script hướng dẫn lệnh đặt).", "Listens on localhost:5432 only; the postgres user has no password yet (the script prints how to set one)."],
        ["Dữ liệu: /var/lib/postgresql (Debian/Ubuntu) hoặc /var/lib/pgsql (RHEL).", "Data: /var/lib/postgresql (Debian/Ubuntu) or /var/lib/pgsql (RHEL)."],
        ["Windows: gói EDB bằng winget, mật khẩu tự sinh in ra một lần.", "Windows: EDB package via winget, the generated password is printed once."],
      ],
      exc: [["pgAdmin, PostGIS và các extension khác, sao lưu, replication.", "pgAdmin, PostGIS and other extensions, backups, replication."]],
    },
    redis: {
      sum: ["Redis dùng cho cache và hàng đợi.", "Redis for caching and queues."],
      inc: [
        ["redis-server", ["Máy chủ Redis, bật dịch vụ nền.", "The Redis server, enabled as a background service."]],
        ["redis-cli và redis-tools", ["Công cụ dòng lệnh.", "Command-line tools."]],
      ],
      chg: [
        ["Debian/Ubuntu: thêm repo packages.redis.io. RHEL: dùng gói Redis của bản phân phối (không chọn được phiên bản).", "Debian/Ubuntu: adds the packages.redis.io repository. RHEL: uses the distribution's Redis package (no version choice)."],
        ["macOS: Homebrew, hoặc biên dịch từ mã nguồn vào ~/.local/redis (chọn được phiên bản).", "macOS: Homebrew, or build from source into ~/.local/redis (version selectable)."],
        ["Chỉ nghe localhost:6379.", "Listens on localhost:6379 only."],
      ],
      exc: [["Mật khẩu (requirepass), Sentinel, Cluster, replication. Hãy tự cấu hình nếu mở ra ngoài.", "Password (requirepass), Sentinel, Cluster, replication. Configure them yourself if you expose it."]],
    },
    nginx: {
      sum: ["Web server và reverse proxy từ repo nginx.org.", "Web server and reverse proxy from the nginx.org repository."],
      inc: [
        ["nginx", ["Bản stable hoặc mainline bạn chọn, bật dịch vụ.", "The stable or mainline build you pick, service enabled."]],
        ["Repo nginx.org", ["Nguồn gói chính thức để cập nhật.", "The official package source for updates."]],
      ],
      chg: [
        ["Cấu hình ở /etc/nginx, log ở /var/log/nginx, nghe cổng 80.", "Config in /etc/nginx, logs in /var/log/nginx, listens on port 80."],
        ["Windows: giải nén bản zip vào thư mục của bạn, chỉ nghe 127.0.0.1:80, không chạy như dịch vụ.", "Windows: unpacks the zip into your folder, listens on 127.0.0.1:80 only, not a service."],
      ],
      exc: [["Chứng chỉ HTTPS (dùng thẻ HTTPS (Certbot)), PHP, ứng dụng web của bạn.", "HTTPS certificates (use the HTTPS (Certbot) card), PHP, your web apps."]],
    },
    jenkins: {
      sum: ["Máy chủ CI/CD Jenkins bản LTS.", "Jenkins CI/CD server, LTS release."],
      inc: [
        ["Jenkins LTS", ["Gói jenkins từ repo chính thức, chạy như dịch vụ ở cổng 8080.", "The jenkins package from the official repository, running as a service on port 8080."]],
        ["Java 21 (JRE)", ["Cài thêm nếu máy chưa có Java 21: openjdk (Linux), Temurin (Windows).", "Installed if Java 21 is missing: openjdk (Linux), Temurin (Windows)."]],
        ["Repo pkg.jenkins.io", ["Nguồn gói LTS chính thức (Linux).", "The official LTS package source (Linux)."]],
      ],
      chg: [
        ["Dữ liệu ở /var/lib/jenkins (Linux), ~/.jenkins (macOS), C:\\Program Files\\Jenkins (Windows).", "Data in /var/lib/jenkins (Linux), ~/.jenkins (macOS), C:\\Program Files\\Jenkins (Windows)."],
        ["Script in mật khẩu quản trị lần đầu để mở trang thiết lập.", "The script prints the first-run admin password for the setup page."],
        ["Windows: file MSI chính thức, bắt buộc có chữ ký số hợp lệ.", "Windows: the official MSI, a valid digital signature is required."],
      ],
      exc: [
        ["Docker để build image (cài thẻ Docker), agent build, HTTPS.", "Docker for building images (use the Docker card), build agents, HTTPS."],
        ["Plugin: cài trong trang thiết lập của Jenkins.", "Plugins: installed from Jenkins' own setup page."],
      ],
    },
    k8s: {
      sum: ["Một cluster Kubernetes 1 node (control plane) dựng bằng kubeadm.", "A single-node Kubernetes cluster (control plane) built with kubeadm."],
      inc: [
        ["containerd", ["Runtime container, cài nếu chưa có và bật SystemdCgroup.", "Container runtime, installed if missing, with SystemdCgroup enabled."]],
        ["kubeadm", ["Công cụ dựng cluster, chạy kubeadm init.", "Cluster bootstrap tool, runs kubeadm init."]],
        ["kubelet", ["Agent chạy trên node, quản lý các pod.", "The node agent that manages pods."]],
        ["kubectl", ["Dòng lệnh điều khiển cluster.", "Command-line client for the cluster."]],
        ["Control plane", ["etcd, kube-apiserver, kube-controller-manager, kube-scheduler chạy dạng static pod do kubeadm tạo.", "etcd, kube-apiserver, kube-controller-manager and kube-scheduler as static pods created by kubeadm."]],
        ["Add-on mặc định của kubeadm", ["CoreDNS và kube-proxy.", "CoreDNS and kube-proxy."]],
      ],
      chg: [
        ["Tắt swap (comment dòng swap trong /etc/fstab), nạp module overlay và br_netfilter, bật ip_forward.", "Turns swap off (comments the swap line in /etc/fstab), loads overlay and br_netfilter, enables ip_forward."],
        ["Pod CIDR 192.168.0.0/16 (hợp với Calico), bỏ taint control-plane để chạy workload ngay trên node này.", "Pod CIDR 192.168.0.0/16 (matches Calico), removes the control-plane taint so workloads run on this node."],
        ["kubeconfig ghi vào ~/.kube/config (nếu đã có thì ghi vào ~/.kube/config.kubeadm, không ghi đè).", "kubeconfig goes to ~/.kube/config (to ~/.kube/config.kubeadm if one exists, never overwritten)."],
        ["Giữ phiên bản kubelet, kubeadm, kubectl (apt-mark hold) để không tự nâng cấp ngoài ý muốn.", "Holds the kubelet, kubeadm and kubectl versions (apt-mark hold) so they do not upgrade unexpectedly."],
      ],
      exc: [
        ["Plugin mạng CNI: node ở trạng thái NotReady cho tới khi cài Calico (có thẻ riêng).", "CNI network plugin: the node stays NotReady until Calico is installed (separate card)."],
        ["ArgoCD (thẻ riêng), cert-manager, ingress controller, metrics-server, StorageClass, load balancer, Helm: hiện app chưa cài sẵn, hãy cài riêng.", "ArgoCD (separate card), cert-manager, an ingress controller, metrics-server, a StorageClass, a load balancer, Helm: not installed by the app, add them yourself."],
      ],
      note: [["Giới hạn cổng 6443 (API server) bằng tường lửa, chỉ cho IP tin cậy.", "Restrict port 6443 (API server) with a firewall to trusted IPs only."]],
    },
    calico: {
      sum: ["Plugin mạng (CNI) cho cluster Kubernetes, cài bằng manifest chính thức.", "Network plugin (CNI) for a Kubernetes cluster, installed from the official manifest."],
      inc: [
        ["calico-node", ["DaemonSet chạy trên mọi node, lo mạng và chính sách mạng.", "A DaemonSet on every node handling networking and network policy."]],
        ["calico-kube-controllers", ["Deployment đồng bộ các tài nguyên Calico với Kubernetes.", "A Deployment that syncs Calico resources with Kubernetes."]],
        ["CRD của Calico", ["Các kiểu tài nguyên projectcalico.org (IPPool, NetworkPolicy…).", "The projectcalico.org resource types (IPPool, NetworkPolicy…)."]],
      ],
      chg: [
        ["Chạy kubectl apply manifest calico.yaml của đúng phiên bản vào namespace kube-system của cluster đang chọn.", "Runs kubectl apply of the matching calico.yaml into kube-system of the selected cluster."],
        ["Script in tên cluster trước và hỏi xác nhận.", "The script prints the cluster name first and asks to confirm."],
      ],
      exc: [["Cluster Kubernetes (cài thẻ Kubernetes trước), calicoctl, các NetworkPolicy của bạn.", "A Kubernetes cluster (install the Kubernetes card first), calicoctl, your own NetworkPolicies."]],
    },
    argocd: {
      sum: ["ArgoCD: GitOps, tự đồng bộ ứng dụng từ Git lên Kubernetes.", "ArgoCD: GitOps, syncs applications from Git to Kubernetes."],
      inc: [
        ["argocd-server", ["API và giao diện web.", "API and web UI."]],
        ["argocd-application-controller", ["So sánh Git với cluster và đồng bộ.", "Compares Git with the cluster and syncs."]],
        ["argocd-repo-server", ["Đọc và render manifest từ Git.", "Reads and renders manifests from Git."]],
        ["argocd-redis, argocd-dex-server", ["Cache và đăng nhập SSO.", "Cache and SSO login."]],
        ["applicationset và notifications controller", ["Tạo ứng dụng hàng loạt và gửi thông báo.", "Bulk application generation and notifications."]],
        ["CRD", ["Application, AppProject, ApplicationSet.", "Application, AppProject, ApplicationSet."]],
      ],
      chg: [
        ["Tạo namespace argocd và apply install.yaml của đúng phiên bản.", "Creates the argocd namespace and applies the matching install.yaml."],
        ["Giữ ClusterIP, không mở cổng ra ngoài. Truy cập bằng port-forward.", "Keeps ClusterIP, no port exposed. Access with port-forward."],
        ["Mật khẩu admin ban đầu nằm trong secret argocd-initial-admin-secret, hãy đổi sau khi đăng nhập.", "The initial admin password is in the argocd-initial-admin-secret secret; change it after logging in."],
      ],
      exc: [["Lệnh argocd (CLI), Ingress/HTTPS, SSO, và các Application của bạn.", "The argocd CLI, Ingress/HTTPS, SSO and your own Applications."]],
    },
    harbor: {
      sum: ["Harbor: registry riêng cho image container.", "Harbor: a private registry for container images."],
      inc: [
        ["harbor-core, harbor-portal", ["API và giao diện web.", "API and web UI."]],
        ["registry, registryctl", ["Nơi lưu và phục vụ image.", "Stores and serves the images."]],
        ["harbor-db", ["PostgreSQL riêng của Harbor.", "Harbor's own PostgreSQL."]],
        ["redis, harbor-jobservice", ["Cache và hàng đợi công việc nền.", "Cache and background job queue."]],
        ["nginx, harbor-log", ["Proxy nội bộ của Harbor và thu log.", "Harbor's internal proxy and log collector."]],
      ],
      chg: [
        ["Tải bộ cài online vào /opt/harbor và chạy bằng docker compose.", "Downloads the online installer into /opt/harbor and runs it with docker compose."],
        ["Mật khẩu admin tự sinh, in ra một lần, lưu trong /opt/harbor/harbor.yml (chỉ root đọc).", "The admin password is generated, printed once and stored in /opt/harbor/harbor.yml (root only)."],
        ["Chỉ HTTP ở cổng bạn đặt, tắt phần HTTPS của Harbor.", "HTTP only on the port you choose; Harbor's HTTPS section is disabled."],
      ],
      exc: [
        ["Docker (cài thẻ Docker trước).", "Docker (install the Docker card first)."],
        ["Quét lỗ hổng Trivy, HTTPS (đặt reverse proxy bằng thẻ HTTPS (Certbot)), replication.", "Trivy vulnerability scanning, HTTPS (put a reverse proxy via the HTTPS (Certbot) card), replication."],
      ],
    },
    pipeline: {
      sum: ["Bộ file mẫu CI/CD để chép vào dự án của bạn. Không cài gì lên máy.", "Sample CI/CD files to copy into your project. Installs nothing on the machine."],
      inc: [
        ["Jenkinsfile", ["Test, build image, quét Trivy, push Harbor, cập nhật manifest, chờ duyệt rồi lên production.", "Test, build image, Trivy scan, push to Harbor, update manifest, wait for approval, then production."]],
        ["manifests/ (Kustomize)", ["base cùng overlay staging và prod (namespace app-staging, app-prod).", "A base plus staging and prod overlays (namespaces app-staging, app-prod)."]],
        ["argocd/staging.yaml, prod.yaml", ["Hai Application trỏ vào repo manifest.", "Two Applications pointing at the manifest repo."]],
        ["README.txt", ["Các bước thiết lập credential, robot account, webhook.", "Setup steps for credentials, robot account and webhook."]],
      ],
      chg: [["Chỉ tạo thư mục ~/cicd-template/tên-app. Không chạy hay đẩy gì lên đâu.", "Only creates ~/cicd-template/app-name. Nothing is run or pushed anywhere."]],
      exc: [["Jenkins, Harbor, ArgoCD, Kubernetes (cài ở các thẻ tương ứng).", "Jenkins, Harbor, ArgoCD, Kubernetes (their own cards)."]],
    },
  });
})();
