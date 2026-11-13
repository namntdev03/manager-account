// "Mẫu pipeline CI/CD" cho menu Deployment: sinh bộ file mẫu Jenkinsfile (test, build, quét Trivy, push Harbor, cập nhật manifest,
// duyệt trước khi lên production) + manifest Kustomize + ArgoCD Application vào ~/cicd-template/<app>. Linux và macOS. Nạp sau deploy.js.
// Quy ước như deploy.js: trong script không dùng dấu backtick và không dùng dạng ${...}.
(function () {
  const MARK = ".managed-by-manager-account";
  const PIPE = String.raw`APP='@APP@'; REG='@REGISTRY@'; PRJ='@PROJECT@'; MREPO='@MANIFESTREPO@'
OUT="$HOME/cicd-template/$APP"
echo "Sẽ tạo bộ file mẫu trong $OUT:"
echo "  Jenkinsfile                          test, build, quét lỗ hổng (Trivy), push $REG/$PRJ/$APP, cập nhật manifest, duyệt rồi lên production"
echo "  manifests/base, overlays/staging|prod  Kustomize (namespace $APP-staging và $APP-prod)"
echo "  argocd/staging.yaml, prod.yaml       ArgoCD Application trỏ vào repo manifest $MREPO"
echo "  README.txt                           các bước thiết lập (credential, robot account, webhook)"
echo "Đây là file MẪU để bạn chép vào repo của mình và sửa lại cho đúng dự án. Không có gì được chạy hay đẩy lên đâu cả."
if [ -e "$OUT" ]; then echo "Thư mục $OUT đã tồn tại. Hãy gỡ hoặc đổi tên app rồi chạy lại."; exit 1; fi
confirm
begin 4
step "Tạo thư mục"
mkdir -p "$OUT/manifests/base" "$OUT/manifests/overlays/staging" "$OUT/manifests/overlays/prod" "$OUT/argocd"
echo "pipeline-template" > "$OUT/` + MARK + String.raw`"
step "Ghi Jenkinsfile"
cat > "$OUT/Jenkinsfile" <<'EOF'
// Mẫu pipeline: Git -> test -> build image -> quét lỗ hổng -> push Harbor -> cập nhật manifest -> ArgoCD tự đồng bộ.
// Dùng Multibranch Pipeline để điều kiện branch hoạt động. Cần Docker trên agent chạy job.
def bump(String overlay) {
  withCredentials([usernamePassword(credentialsId: 'git-manifest', usernameVariable: 'GU', passwordVariable: 'GP')]) {
    withEnv(["OVERLAY=" + overlay]) {
      sh '''
        set -e
        H='!f() { echo username=$GU; echo password=$GP; }; f'
        rm -rf manifests-repo
        git -c credential.helper="$H" clone --depth 1 $MANIFEST_REPO manifests-repo
        cd manifests-repo
        sed -i "s/newTag:.*/newTag: $TAG/" $APP_DIR/overlays/$OVERLAY/kustomization.yaml
        git config user.name "jenkins"
        git config user.email "jenkins@localhost"
        git add -A
        git commit -m "ci: $OVERLAY -> $TAG" || { echo "Không có thay đổi để commit"; exit 0; }
        git -c credential.helper="$H" push origin HEAD
      '''
    }
  }
}

pipeline {
  agent any
  options { timestamps(); disableConcurrentBuilds(); timeout(time: 45, unit: 'MINUTES') }
  environment {
    REGISTRY      = '@REGISTRY@'
    IMAGE         = '@REGISTRY@/@PROJECT@/@APP@'
    MANIFEST_REPO = '@MANIFESTREPO@'
    APP_DIR       = 'manifests/@APP@'
  }
  stages {
    stage('Checkout') {
      steps {
        checkout scm
        script { env.TAG = sh(returnStdout: true, script: 'git rev-parse --short=8 HEAD').trim() }
      }
    }
    stage('Test') {
      steps { sh 'echo "Thay bằng lệnh test của dự án: npm test, mvn test, go test ./..."' }
    }
    stage('Build image') {
      steps { sh 'docker build -t $IMAGE:$TAG .' }
    }
    stage('Quét lỗ hổng') {
      steps {
        sh 'docker run --rm -v /var/run/docker.sock:/var/run/docker.sock aquasec/trivy:0.65.0 image --exit-code 1 --severity HIGH,CRITICAL --ignore-unfixed $IMAGE:$TAG'
      }
    }
    stage('Push Harbor') {
      when { branch 'main' }
      steps {
        withCredentials([usernamePassword(credentialsId: 'harbor-robot', usernameVariable: 'HU', passwordVariable: 'HP')]) {
          sh 'echo "$HP" | docker login $REGISTRY -u "$HU" --password-stdin'
          sh 'docker push $IMAGE:$TAG'
        }
      }
    }
    stage('Deploy staging') {
      when { branch 'main' }
      steps { script { bump('staging') } }
    }
    stage('Duyệt production') {
      when { branch 'main' }
      steps { timeout(time: 1, unit: 'DAYS') { input message: 'Triển khai lên production?', ok: 'Triển khai' } }
    }
    stage('Deploy production') {
      when { branch 'main' }
      steps { script { bump('prod') } }
    }
  }
  post {
    always { sh 'docker image rm $IMAGE:$TAG || true' }
  }
}
EOF
step "Ghi manifest Kustomize và ArgoCD"
cat > "$OUT/manifests/base/deployment.yaml" <<'EOF'
apiVersion: apps/v1
kind: Deployment
metadata:
  name: @APP@
spec:
  replicas: 1
  selector:
    matchLabels: { app: @APP@ }
  template:
    metadata:
      labels: { app: @APP@ }
    spec:
      containers:
        - name: @APP@
          image: @REGISTRY@/@PROJECT@/@APP@:latest
          ports: [{ containerPort: 8080 }]
          resources:
            requests: { cpu: 50m, memory: 64Mi }
            limits: { cpu: 500m, memory: 256Mi }
          readinessProbe:
            httpGet: { path: /, port: 8080 }
      imagePullSecrets:
        - name: harbor-pull
EOF
cat > "$OUT/manifests/base/service.yaml" <<'EOF'
apiVersion: v1
kind: Service
metadata:
  name: @APP@
spec:
  selector: { app: @APP@ }
  ports: [{ port: 80, targetPort: 8080 }]
EOF
printf 'apiVersion: kustomize.config.k8s.io/v1beta1\nkind: Kustomization\nresources:\n  - deployment.yaml\n  - service.yaml\n' > "$OUT/manifests/base/kustomization.yaml"
for E in staging prod; do
  printf 'apiVersion: kustomize.config.k8s.io/v1beta1\nkind: Kustomization\nnamespace: @APP@-%s\nresources:\n  - ../../base\nimages:\n  - name: @REGISTRY@/@PROJECT@/@APP@\n    newTag: latest\n' "$E" > "$OUT/manifests/overlays/$E/kustomization.yaml"
  printf 'apiVersion: argoproj.io/v1alpha1\nkind: Application\nmetadata:\n  name: @APP@-%s\n  namespace: argocd\nspec:\n  project: default\n  source:\n    repoURL: @MANIFESTREPO@\n    targetRevision: HEAD\n    path: manifests/@APP@/overlays/%s\n  destination:\n    server: https://kubernetes.default.svc\n    namespace: @APP@-%s\n  syncPolicy:\n    automated: { prune: true, selfHeal: true }\n    syncOptions: [CreateNamespace=true]\n' "$E" "$E" "$E" > "$OUT/argocd/$E.yaml"
done
step "Ghi hướng dẫn"
cat > "$OUT/README.txt" <<'EOF'
Cách dùng bộ mẫu CI/CD cho @APP@

1. Hai repo: repo MÃ NGUỒN (chứa Jenkinsfile, Dockerfile) và repo MANIFEST (@MANIFESTREPO@).
   Chép NỘI DUNG thư mục manifests/ (base, overlays) vào repo manifest ở đường dẫn manifests/@APP@/, còn Jenkinsfile vào repo mã nguồn.
2. Harbor: tạo project @PROJECT@ và một robot account chỉ có quyền push/pull project đó.
3. Jenkins > Credentials (Username with password):
     harbor-robot  = robot account của Harbor
     git-manifest  = token có quyền ghi vào repo manifest (token riêng, quyền tối thiểu, có hạn)
4. Jenkins: tạo Multibranch Pipeline trỏ vào repo mã nguồn, agent phải có Docker. Thêm webhook từ GitHub/GitLab tới Jenkins.
5. Kubernetes: tạo Secret kéo image trong hai namespace (tên harbor-pull, kiểu docker-registry) bằng robot account (quyền pull).
6. ArgoCD: cho ArgoCD quyền đọc repo manifest, rồi: kubectl apply -f argocd/staging.yaml -f argocd/prod.yaml
7. Luồng chạy: đẩy lên nhánh main -> Jenkins test/build/quét/push -> cập nhật tag ở overlays/staging -> ArgoCD triển khai staging
   -> Jenkins chờ bạn duyệt -> cập nhật overlays/prod -> ArgoCD triển khai production.
8. Rollback: git revert commit cập nhật tag trong repo manifest, ArgoCD tự quay về bản cũ.
Lưu ý: sửa Dockerfile, lệnh test, cổng và probe cho đúng ứng dụng. Trivy gắn phiên bản cố định trong Jenkinsfile, cập nhật định kỳ.
EOF
echo "Xong. Các file mẫu nằm ở: $OUT"
ls -R "$OUT" | head -30
`;

  const PIPE_UN = String.raw`echo "=== Xoá các bộ mẫu CI/CD do app tạo ==="
echo "Chỉ xoá thư mục trong ~/cicd-template có dấu ` + MARK + String.raw`. File bạn đã chép đi chỗ khác không bị đụng tới."
LIST=""
for d in "$HOME"/cicd-template/*/; do
  [ -f "$d` + MARK + String.raw`" ] && { echo "  - $d"; LIST="$LIST $d"; }
done
begin 1
step "Xoá bộ mẫu"
if [ -z "$LIST" ]; then echo "Không có bộ mẫu nào."; fi
for d in $LIST; do rm -rf "$d"; echo "  xoá $d"; done
rmdir "$HOME/cicd-template" 2>/dev/null || true
echo "##P done"
`;

  window.DEPLOY_LOGOS = Object.assign(window.DEPLOY_LOGOS || {}, {
    flow: "M3 3h7v7H3V3zm11 0h7v7h-7V3zM8.5 14h7v7h-7v-7zM6 10h2v2h8v-2h2v4h-1.5v-2h-9v2H6v-4z",
  });
  window.DEPLOY.APPS.push({
    id: "pipeline", tool: true, color: "#D97706", sup: "Linux · macOS", only: "", name: "Mẫu pipeline CI/CD", logo: "flow",
    os: "Debian/Ubuntu, RHEL/Rocky/Alma, macOS",
    desc: "Bộ file mẫu: Jenkinsfile (build, quét, push Harbor, duyệt production) + Kustomize + ArgoCD",
    versions: [],
    params: [
      { id: "APP", label: "Tên ứng dụng", ph: "myapp", re: "^[a-z][a-z0-9-]{1,40}$" },
      { id: "REGISTRY", label: "Địa chỉ Harbor / registry", ph: "harbor.example.com", re: "^[A-Za-z0-9]([A-Za-z0-9.-]*[A-Za-z0-9])?(:[0-9]{2,5})?$" },
      { id: "PROJECT", label: "Tên project trong Harbor", ph: "myteam", re: "^[a-z0-9][a-z0-9._-]{1,40}$" },
      { id: "MANIFESTREPO", label: "URL repo manifest (https, không kèm mật khẩu)", ph: "https://github.com/org/app-manifests.git", re: "^https://[A-Za-z0-9.-]+(/[A-Za-z0-9._-]+)+$" },
    ],
    script: PIPE, uninstall: PIPE_UN,
  });
})();
