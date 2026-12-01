//! Tạo / cập nhật secret Kubernetes. Giá trị đi qua stdin dạng base64 (không nằm trong tham số lệnh, không lộ trong `ps`),
//! script ghi vào file tạm quyền 600 rồi xoá ngay. Khoá bị xoá được gửi với giá trị "-".
//! args: [namespace, tên, khoá1, giá_trị1_base64_hoặc_-, khoá2, ...]

const MAX_PAIRS: usize = 100;
const MAX_BYTES: usize = 1_000_000;

pub fn valid_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 253
        && k != "."
        && k != ".."
        && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

fn valid_val(v: &str) -> bool {
    v == "-" || v.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '=')
}

/// Kiểm tra tham số và trả về nội dung stdin: mỗi dòng `khoá<TAB>giá_trị`.
pub fn payload(args: &[String]) -> Result<String, String> {
    let rest = args.get(2..).unwrap_or(&[]);
    if rest.is_empty() || rest.len() % 2 != 0 {
        return Err("Thiếu khoá hoặc giá trị".to_string());
    }
    if rest.len() / 2 > MAX_PAIRS {
        return Err("Quá nhiều khoá trong một secret".to_string());
    }
    let mut out = String::new();
    for p in rest.chunks(2) {
        if !valid_key(&p[0]) {
            return Err(format!("Tên khoá không hợp lệ: {} (chỉ chữ, số, '-', '_', '.')", p[0]));
        }
        if !valid_val(&p[1]) {
            return Err("Giá trị không đúng định dạng".to_string());
        }
        out.push_str(&format!("{}\t{}\n", p[0], p[1]));
    }
    if out.len() > MAX_BYTES {
        return Err("Secret quá lớn (tối đa khoảng 1 MB)".to_string());
    }
    Ok(out)
}

const TAIL: &str = r###"PAY="$(cat)"
umask 077
T="$(mktemp)" || { echo "ERR Không tạo được file tạm"; exit 0; }
trap 'rm -f "$T"' EXIT
DATA() { printf '%s\n' "$PAY" | awk -F'\t' 'NF>=2 { v = ($2=="-") ? "null" : "\"" $2 "\""; printf "%s\"%s\":%s", (n++ ? "," : ""), $1, v }'; }
if $KC -n @NS@ get secret @NAME@ >/dev/null 2>&1; then
  { printf '{"data":{'; DATA; printf '}}'; } > "$T"
  if O=$($KC -n @NS@ patch secret @NAME@ --type merge --patch-file "$T" 2>&1); then echo "OK $O"; else echo "ERR $O"; fi
else
  { printf '{"apiVersion":"v1","kind":"Secret","metadata":{"name":"@NAMERAW@","namespace":"@NSRAW@"},"type":"Opaque","data":{'; DATA; printf '}}'; } > "$T"
  if O=$($KC create -f "$T" 2>&1); then echo "OK $O"; else echo "ERR $O"; fi
fi
"###;

/// ns và name đã được kiểm tra DNS-1123 ở k8s_manage trước khi gọi.
pub fn tail(ns: &str, name: &str) -> String {
    TAIL.replace("@NSRAW@", ns)
        .replace("@NAMERAW@", name)
        .replace("@NS@", &crate::sh_quote(ns))
        .replace("@NAME@", &crate::sh_quote(name))
}
