use serde_json::json;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use vox_core::{ComputeBackend, VoxError, VoxErrorKind, VoxResult};

#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(not(unix))]
use std::net::{TcpListener, TcpStream};

pub(crate) enum Endpoint {
    #[cfg(unix)]
    Unix(PathBuf),
    #[cfg(not(unix))]
    Tcp(u16),
}

/// High-throughput local GGUF engine backed by a managed `llama-server` sidecar.
/// Uses Unix domain sockets on macOS/Linux (zero TCP port / firewall overhead)
/// and localhost TCP on Windows, with Metal/CUDA FlashAttention, KV prefix reuse,
/// and N-gram prompt-lookup speculative decoding.
pub struct LlamaServerEngine {
    child: Child,
    endpoint: Endpoint,
    backend_label: String,
}

impl LlamaServerEngine {
    pub fn try_start(gguf_path: &Path, compute: ComputeBackend) -> Option<Self> {
        if std::env::var("VOXDOCK_LLM_ENGINE")
            .is_ok_and(|v| v.eq_ignore_ascii_case("candle"))
        {
            return None;
        }
        let bin = find_llama_server_binary()?;
        let ngl = match compute {
            ComputeBackend::Metal | ComputeBackend::Cuda | ComputeBackend::Vulkan => "99",
            ComputeBackend::Cpu => "0",
        };
        let label = format!("llama-server({compute:?})");
        let gpu_opt: &[&str] = &[
            "-fa",
            "on",
            "--cache-reuse",
            "32",
            "--spec-type",
            "ngram-simple",
            "--offline",
        ];
        let cpu_opt: &[&str] = &[
            "--device",
            "none",
            "--cache-reuse",
            "32",
            "--spec-type",
            "ngram-simple",
            "--offline",
        ];
        let cpu_min: &[&str] = &["--device", "none"];

        // Try optimized flags first (FlashAttention + KV reuse + N-gram lookup),
        // then minimal flags for older builds, then CPU (--device none) if GPU init fails.
        let mut plans: Vec<(&str, &[&str], &str)> = Vec::new();
        if ngl != "0" {
            plans.push((ngl, gpu_opt, &label));
            plans.push((ngl, &[], &label));
            plans.push(("0", cpu_opt, "llama-server(CpuFallback)"));
            plans.push(("0", cpu_min, "llama-server(CpuFallback)"));
            plans.push(("0", &[], "llama-server(CpuFallback)"));
        } else {
            plans.push(("0", cpu_opt, &label));
            plans.push(("0", cpu_min, &label));
            plans.push(("0", &[], &label));
        }

        for (layers, args, tier_label) in plans {
            if let Ok(engine) = Self::spawn_and_wait(&bin, gguf_path, layers, args, tier_label) {
                return Some(engine);
            }
        }
        tracing::warn!("llama-server unavailable; falling back to embedded Candle");
        None
    }

    pub fn backend_label(&self) -> &str {
        &self.backend_label
    }

    pub fn complete(&mut self, prompt: &str, max_new_tokens: usize) -> VoxResult<String> {
        let body = json!({
            "prompt": prompt,
            "n_predict": max_new_tokens,
            "temperature": 0.0,
            "top_k": 1,
            "cache_prompt": true,
            "stream": false,
            "stop": ["<|im_end|>", "<|endoftext|>", "</s>"],
        })
        .to_string();

        let (status, resp_body) = http_request(&self.endpoint, "POST", "/completion", Some(&body))?;
        if status != 200 {
            return Err(VoxError::new(
                VoxErrorKind::WorkerCrashed,
                format!("llama-server /completion returned HTTP {status}: {resp_body}"),
            ));
        }
        let parsed: serde_json::Value = serde_json::from_str(&resp_body).map_err(|err| {
            VoxError::new(
                VoxErrorKind::WorkerCrashed,
                format!("parse llama-server response failed: {err}"),
            )
        })?;
        Ok(parsed
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string())
    }

    fn spawn_and_wait(
        bin: &Path,
        gguf_path: &Path,
        ngl: &str,
        extra_args: &[&str],
        label: &str,
    ) -> Result<Self, String> {
        let (endpoint, bind_args) = prepare_endpoint()?;
        let mut cmd = Command::new(bin);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.arg("-m")
            .arg(gguf_path)
            .args(["-c", "1024", "-np", "1", "-ngl", ngl, "--no-ui"])
            .args(&bind_args)
            .args(extra_args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        let mut child = cmd.spawn().map_err(|e| format!("spawn failed: {e}"))?;
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            if let Ok(Some(exit)) = child.try_wait() {
                cleanup_endpoint(&endpoint);
                return Err(format!("exited early with {exit}"));
            }
            if let Ok((200, _)) = http_request(&endpoint, "GET", "/health", None) {
                tracing::info!("loaded GGUF polisher via {label} ({})", bin.display());
                return Ok(Self {
                    child,
                    endpoint,
                    backend_label: label.to_string(),
                });
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        let _ = child.kill();
        let _ = child.wait();
        cleanup_endpoint(&endpoint);
        Err("health check timed out after 15s".into())
    }
}

impl Drop for LlamaServerEngine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        cleanup_endpoint(&self.endpoint);
    }
}

pub fn find_llama_server_binary() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("VOXDOCK_LLAMA_SERVER") {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return Some(p);
        }
    }

    let exe_name = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };

    if let Ok(cur_exe) = std::env::current_exe()
        && let Some(dir) = cur_exe.parent()
    {
        let sibling = dir.join(exe_name);
        if sibling.is_file() {
            return Some(sibling);
        }
    }

    #[cfg(target_os = "macos")]
    for candidate in [
        "/opt/homebrew/bin/llama-server",
        "/usr/local/bin/llama-server",
    ] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some(p);
        }
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let p = dir.join(exe_name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub(crate) fn prepare_endpoint() -> Result<(Endpoint, Vec<String>), String> {
    #[cfg(unix)]
    {
        let short_id = &uuid::Uuid::new_v4().simple().to_string()[..8];
        let sock = PathBuf::from(format!("/tmp/vd-llama-{}-{short_id}.sock", std::process::id()));
        let _ = std::fs::remove_file(&sock);
        let sock_str = sock.to_string_lossy().to_string();
        Ok((Endpoint::Unix(sock), vec!["--host".into(), sock_str]))
    }
    #[cfg(not(unix))]
    {
        let listener =
            TcpListener::bind("127.0.0.1:0").map_err(|e| format!("bind free port failed: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("local_addr failed: {e}"))?
            .port();
        drop(listener);
        Ok((
            Endpoint::Tcp(port),
            vec!["--host".into(), "127.0.0.1".into(), "--port".into(), port.to_string()],
        ))
    }
}

pub(crate) fn cleanup_endpoint(endpoint: &Endpoint) {
    #[cfg(unix)]
    {
        let Endpoint::Unix(path) = endpoint;
        let _ = std::fs::remove_file(path);
    }
    #[cfg(not(unix))]
    {
        let _ = endpoint;
    }
}

pub(crate) fn http_request(
    endpoint: &Endpoint,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> VoxResult<(u16, String)> {
    if let Some(payload) = body {
        return http_post_bytes(endpoint, path, "application/json", payload.as_bytes());
    }
    let raw_req = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    let raw_resp = send_raw(endpoint, raw_req.as_bytes())?;
    parse_http_response(&raw_resp)
}

pub(crate) fn http_post_bytes(
    endpoint: &Endpoint,
    path: &str,
    content_type: &str,
    payload: &[u8],
) -> VoxResult<(u16, String)> {
    let header = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    let mut raw_req = Vec::with_capacity(header.len() + payload.len());
    raw_req.extend_from_slice(header.as_bytes());
    raw_req.extend_from_slice(payload);
    let raw_resp = send_raw(endpoint, &raw_req)?;
    parse_http_response(&raw_resp)
}

fn send_raw(endpoint: &Endpoint, bytes: &[u8]) -> VoxResult<Vec<u8>> {
    let mut buf = Vec::with_capacity(4096);
    #[cfg(unix)]
    {
        let Endpoint::Unix(sock) = endpoint;
        let mut stream = UnixStream::connect(sock).map_err(map_io)?;
        stream.set_write_timeout(Some(Duration::from_secs(5))).map_err(map_io)?;
        stream.set_read_timeout(Some(Duration::from_secs(30))).map_err(map_io)?;
        stream.write_all(bytes).map_err(map_io)?;
        stream.read_to_end(&mut buf).map_err(map_io)?;
    }
    #[cfg(not(unix))]
    {
        let Endpoint::Tcp(port) = endpoint;
        let mut stream = TcpStream::connect(("127.0.0.1", *port)).map_err(map_io)?;
        stream.set_write_timeout(Some(Duration::from_secs(5))).map_err(map_io)?;
        stream.set_read_timeout(Some(Duration::from_secs(30))).map_err(map_io)?;
        stream.write_all(bytes).map_err(map_io)?;
        stream.read_to_end(&mut buf).map_err(map_io)?;
    }
    Ok(buf)
}

fn parse_http_response(raw: &[u8]) -> VoxResult<(u16, String)> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| VoxError::new(VoxErrorKind::WorkerCrashed, "malformed HTTP response"))?;
    let header_str = String::from_utf8_lossy(&raw[..split]);
    let status = header_str
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or_else(|| VoxError::new(VoxErrorKind::WorkerCrashed, "missing HTTP status"))?;

    let is_chunked = header_str
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked");
    let body_bytes = &raw[split + 4..];
    let body = if is_chunked {
        decode_chunked(body_bytes)
    } else {
        String::from_utf8_lossy(body_bytes).to_string()
    };
    Ok((status, body))
}

fn decode_chunked(mut data: &[u8]) -> String {
    let mut out = Vec::new();
    while let Some(pos) = data.windows(2).position(|w| w == b"\r\n") {
        let size_hex = String::from_utf8_lossy(&data[..pos]);
        let size = usize::from_str_radix(size_hex.trim(), 16).unwrap_or(0);
        data = &data[pos + 2..];
        if size == 0 || data.len() < size {
            break;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if data.starts_with(b"\r\n") {
            data = &data[2..];
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn map_io(err: std::io::Error) -> VoxError {
    VoxError::new(VoxErrorKind::Io, format!("llama-server IPC failed: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_chunked_http_responses() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 15\r\n\r\n{\"content\":\"a\"}";
        let (code, body) = parse_http_response(plain).unwrap();
        assert_eq!(code, 200);
        assert_eq!(body, "{\"content\":\"a\"}");

        let chunked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n";
        let (code2, body2) = parse_http_response(chunked).unwrap();
        assert_eq!(code2, 200);
        assert_eq!(body2, "hello");
    }
}
