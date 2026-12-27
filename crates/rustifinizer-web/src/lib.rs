use rustifinizer_analyzer::analyze_codebase;
use rustifinizer_architect::{plan_architecture, render_architecture_markdown};
use rustifinizer_codegen::generate_rust_project;
use rustifinizer_core::{
    CodegenConfig, JsonValue, Result, RustifinizerError, TargetRuntime, ToJson,
};
use rustifinizer_verifier::verify_generated_project;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::thread;
use std::time::Duration;

const DASHBOARD_HTML: &str = include_str!("ui.html");
const MAX_REQUEST_BODY_BYTES: usize = 4 * 1024 * 1024; // 4 MiB
const MAX_PREVIEW_FILE_BYTES: u64 = 512 * 1024; // 512 KiB

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
    Options,
    Other(String),
}

impl HttpMethod {
    fn parse(s: &str) -> Self {
        match s {
            "GET" => HttpMethod::Get,
            "POST" => HttpMethod::Post,
            "OPTIONS" => HttpMethod::Options,
            other => HttpMethod::Other(other.to_string()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub path: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status_code: u16,
    pub status_text: &'static str,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn ok_html(html: &str) -> Self {
        Self {
            status_code: 200,
            status_text: "OK",
            content_type: "text/html; charset=utf-8",
            body: html.as_bytes().to_vec(),
        }
    }

    pub fn ok_json(value: &JsonValue) -> Self {
        Self {
            status_code: 200,
            status_text: "OK",
            content_type: "application/json; charset=utf-8",
            body: value.to_compact_string().into_bytes(),
        }
    }

    pub fn no_content() -> Self {
        Self {
            status_code: 204,
            status_text: "No Content",
            content_type: "text/plain; charset=utf-8",
            body: Vec::new(),
        }
    }

    pub fn error_json(status_code: u16, status_text: &'static str, message: impl Into<String>) -> Self {
        let mut map = BTreeMap::new();
        map.insert("error".into(), JsonValue::Str(message.into()));
        Self {
            status_code,
            status_text,
            content_type: "application/json; charset=utf-8",
            body: JsonValue::Object(map).to_compact_string().into_bytes(),
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let header = format!(
            "HTTP/1.1 {} {}\r\n\
             Content-Type: {}\r\n\
             Content-Length: {}\r\n\
             Access-Control-Allow-Origin: *\r\n\
             Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
             Access-Control-Allow-Headers: Content-Type, Accept\r\n\
             Connection: close\r\n\
             \r\n",
            self.status_code,
            self.status_text,
            self.content_type,
            self.body.len()
        );
        let mut out = Vec::with_capacity(header.len() + self.body.len());
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(&self.body);
        out
    }
}

/// Parse an HTTP/1.1 request from any buffered reader.
pub fn parse_http_request<R: BufRead>(reader: &mut R) -> std::result::Result<HttpRequest, (u16, &'static str, String)> {
    let mut request_line = String::new();
    let bytes_read = reader
        .read_line(&mut request_line)
        .map_err(|e| (400, "Bad Request", format!("Failed to read request line: {}", e)))?;

    if bytes_read == 0 {
        return Err((400, "Bad Request", "Empty HTTP request".to_string()));
    }

    let trimmed = request_line.trim_end_matches(&['\r', '\n'][..]);
    let mut parts = trimmed.split_whitespace();
    let method_str = parts
        .next()
        .ok_or_else(|| (400, "Bad Request", "Missing HTTP method".to_string()))?;
    let raw_target = parts
        .next()
        .ok_or_else(|| (400, "Bad Request", "Missing request target".to_string()))?;
    let _version = parts
        .next()
        .ok_or_else(|| (400, "Bad Request", "Missing HTTP version".to_string()))?;

    let path = raw_target.split('?').next().unwrap_or(raw_target).to_string();
    let method = HttpMethod::parse(method_str);

    let mut headers = BTreeMap::new();
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| (400, "Bad Request", format!("Failed to read header: {}", e)))?;
        if n == 0 {
            break;
        }
        let header_line = line.trim_end_matches(&['\r', '\n'][..]);
        if header_line.is_empty() {
            break;
        }
        if let Some((k, v)) = header_line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_length = match headers.get("content-length") {
        Some(raw_len) => raw_len.parse::<usize>().map_err(|_| {
            (
                400,
                "Bad Request",
                format!("Invalid Content-Length header: {}", raw_len),
            )
        })?,
        None => 0,
    };

    if content_length > MAX_REQUEST_BODY_BYTES {
        return Err((
            413,
            "Payload Too Large",
            format!("Request body exceeds {} bytes limit", MAX_REQUEST_BODY_BYTES),
        ));
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader
            .read_exact(&mut body)
            .map_err(|e| (400, "Bad Request", format!("Incomplete request body: {}", e)))?;
    }

    Ok(HttpRequest {
        method,
        path,
        headers,
        body,
    })
}

/// Route a parsed HTTP request to the appropriate handler.
pub fn route_request(req: &HttpRequest) -> HttpResponse {
    if req.method == HttpMethod::Options {
        return HttpResponse::no_content();
    }

    match (&req.method, req.path.as_str()) {
        (HttpMethod::Get, "/") => HttpResponse::ok_html(DASHBOARD_HTML),
        (HttpMethod::Get, "/api/health") => handle_health(),
        (HttpMethod::Get, "/api/examples") => handle_examples(Path::new("./examples")),
        (HttpMethod::Post, "/api/analyze") => handle_analyze(&req.body),
        (HttpMethod::Post, "/api/convert") => handle_convert(&req.body),
        (HttpMethod::Post, "/api/file") => handle_file(&req.body),
        (_, "/" | "/api/health" | "/api/examples" | "/api/analyze" | "/api/convert" | "/api/file") => {
            HttpResponse::error_json(405, "Method Not Allowed", "Method not allowed for this endpoint")
        }
        _ => HttpResponse::error_json(404, "Not Found", format!("Unknown endpoint: {}", req.path)),
    }
}

fn handle_health() -> HttpResponse {
    let mut map = BTreeMap::new();
    map.insert("status".into(), JsonValue::Str("ok".into()));
    map.insert("service".into(), JsonValue::Str("rustifinizer".into()));
    HttpResponse::ok_json(&JsonValue::Object(map))
}

fn handle_examples(examples_dir: &Path) -> HttpResponse {
    let mut items = Vec::new();
    if let Ok(entries) = fs::read_dir(examples_dir) {
        let mut dirs: Vec<(String, String)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if !name.starts_with('.') {
                        let normalized = path.to_string_lossy().replace('\\', "/");
                        dirs.push((name.to_string(), normalized));
                    }
                }
            }
        }
        dirs.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, path) in dirs {
            let mut obj = BTreeMap::new();
            obj.insert("name".into(), JsonValue::Str(name));
            obj.insert("path".into(), JsonValue::Str(path));
            items.push(JsonValue::Object(obj));
        }
    }
    HttpResponse::ok_json(&JsonValue::Array(items))
}

fn parse_json_body(body: &[u8]) -> std::result::Result<JsonValue, HttpResponse> {
    let text = std::str::from_utf8(body).map_err(|e| {
        HttpResponse::error_json(400, "Bad Request", format!("Request body is not valid UTF-8: {}", e))
    })?;
    JsonValue::parse(text).map_err(|e| {
        HttpResponse::error_json(400, "Bad Request", format!("Invalid JSON body: {}", e))
    })
}

fn required_string<'a>(json: &'a JsonValue, key: &str) -> std::result::Result<&'a str, HttpResponse> {
    match json.get(key).and_then(JsonValue::as_str) {
        Some(s) if !s.trim().is_empty() => Ok(s.trim()),
        _ => Err(HttpResponse::error_json(
            400,
            "Bad Request",
            format!("Missing or empty required string field '{}'", key),
        )),
    }
}

fn handle_analyze(body: &[u8]) -> HttpResponse {
    let payload = match parse_json_body(body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let path_str = match required_string(&payload, "path") {
        Ok(s) => s,
        Err(resp) => return resp,
    };

    let ir = match analyze_codebase(Path::new(path_str)) {
        Ok(ir) => ir,
        Err(err) => {
            return HttpResponse::error_json(400, "Bad Request", format!("Analysis failed: {}", err));
        }
    };

    let plan = plan_architecture(&ir);
    let architecture_md = render_architecture_markdown(&ir, &plan);

    let mut out = BTreeMap::new();
    out.insert("ir".into(), ir.to_json());
    out.insert("plan".into(), plan.to_json());
    out.insert("architecture_md".into(), JsonValue::Str(architecture_md));
    HttpResponse::ok_json(&JsonValue::Object(out))
}

fn handle_convert(body: &[u8]) -> HttpResponse {
    let payload = match parse_json_body(body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let source_path = match required_string(&payload, "source_path") {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let output_path = match required_string(&payload, "output_path") {
        Ok(s) => s,
        Err(resp) => return resp,
    };

    let runtime = match payload.get("runtime").and_then(JsonValue::as_str) {
        None | Some("standalone") => TargetRuntime::Standalone,
        Some("idiomatic") => TargetRuntime::Idiomatic,
        Some(other) => {
            return HttpResponse::error_json(
                400,
                "Bad Request",
                format!("Unsupported runtime '{}'. Expected 'standalone' or 'idiomatic'", other),
            );
        }
    };

    let verify = payload.get("verify").and_then(JsonValue::as_bool).unwrap_or(false);

    let ir = match analyze_codebase(Path::new(source_path)) {
        Ok(ir) => ir,
        Err(err) => {
            return HttpResponse::error_json(400, "Bad Request", format!("Analysis failed: {}", err));
        }
    };

    let plan = plan_architecture(&ir);
    let config = CodegenConfig {
        target_runtime: runtime,
        ..CodegenConfig::default()
    };

    let out_dir = Path::new(output_path);
    let generation = match generate_rust_project(&ir, &plan, out_dir, &config) {
        Ok(report) => report,
        Err(err) => {
            return HttpResponse::error_json(
                500,
                "Internal Server Error",
                format!("Code generation failed: {}", err),
            );
        }
    };

    let verification_json = if verify {
        match verify_generated_project(&ir, &plan, out_dir) {
            Ok(report) => report.to_json(),
            Err(err) => {
                return HttpResponse::error_json(
                    500,
                    "Internal Server Error",
                    format!("Verification failed: {}", err),
                );
            }
        }
    } else {
        JsonValue::Null
    };

    let mut out = BTreeMap::new();
    out.insert("ir".into(), ir.to_json());
    out.insert("plan".into(), plan.to_json());
    out.insert("generation".into(), generation.to_json());
    out.insert("verification".into(), verification_json);
    HttpResponse::ok_json(&JsonValue::Object(out))
}

fn handle_file(body: &[u8]) -> HttpResponse {
    let payload = match parse_json_body(body) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let path_str = match required_string(&payload, "path") {
        Ok(s) => s,
        Err(resp) => return resp,
    };

    let path = Path::new(path_str);
    let metadata = match fs::metadata(path) {
        Ok(m) => m,
        Err(err) => {
            return HttpResponse::error_json(
                404,
                "Not Found",
                format!("Cannot access '{}': {}", path_str, err),
            );
        }
    };

    if !metadata.is_file() {
        return HttpResponse::error_json(
            400,
            "Bad Request",
            format!("Path '{}' is not a regular file", path_str),
        );
    }

    if metadata.len() > MAX_PREVIEW_FILE_BYTES {
        return HttpResponse::error_json(
            413,
            "Payload Too Large",
            format!(
                "File '{}' is {} bytes, exceeding the 512KB preview limit",
                path_str,
                metadata.len()
            ),
        );
    }

    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(err) => {
            return HttpResponse::error_json(
                500,
                "Internal Server Error",
                format!("Failed to read '{}': {}", path_str, err),
            );
        }
    };

    let content = String::from_utf8_lossy(&bytes).into_owned();
    let mut out = BTreeMap::new();
    out.insert("path".into(), JsonValue::Str(path_str.to_string()));
    out.insert("content".into(), JsonValue::Str(content));
    HttpResponse::ok_json(&JsonValue::Object(out))
}

fn handle_connection(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let mut reader = BufReader::new(&stream);
    let response = match parse_http_request(&mut reader) {
        Ok(req) => route_request(&req),
        Err((code, text, msg)) => HttpResponse::error_json(code, text, msg),
    };

    let _ = stream.write_all(&response.to_bytes());
    let _ = stream.flush();
}

/// Start the zero-dependency Rustifinizer Web Dashboard HTTP server on `127.0.0.1:<port>`.
pub fn serve_dashboard(port: u16) -> Result<()> {
    let addr = format!("127.0.0.1:{}", port);
    let listener = TcpListener::bind(&addr).map_err(|e| {
        RustifinizerError::new(
            "BIND_ERROR",
            format!("Failed to bind dashboard server on {}: {}", addr, e),
        )
    })?;

    println!("Rustifinizer Web Dashboard listening at http://{}", addr);

    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                thread::spawn(move || handle_connection(stream));
            }
            Err(err) => {
                eprintln!("Connection accept error: {}", err);
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read};

    fn parse_raw(raw: &str) -> HttpRequest {
        let mut cursor = Cursor::new(raw.as_bytes());
        parse_http_request(&mut cursor).expect("request should parse")
    }

    #[test]
    fn parses_get_request_and_strips_query() {
        let req = parse_raw(
            "GET /api/health?verbose=1 HTTP/1.1\r\n\
             Host: localhost:3000\r\n\
             Accept: application/json\r\n\
             \r\n",
        );
        assert_eq!(req.method, HttpMethod::Get);
        assert_eq!(req.path, "/api/health");
        assert_eq!(req.headers.get("host").map(String::as_str), Some("localhost:3000"));
        assert!(req.body.is_empty());
    }

    #[test]
    fn parses_post_request_with_content_length() {
        let body = r#"{"path":"./examples/demo"}"#;
        let raw = format!(
            "POST /api/analyze HTTP/1.1\r\n\
             Content-Type: application/json\r\n\
             Content-Length: {}\r\n\
             \r\n\
             {}",
            body.len(),
            body
        );
        let req = parse_raw(&raw);
        assert_eq!(req.method, HttpMethod::Post);
        assert_eq!(req.path, "/api/analyze");
        assert_eq!(std::str::from_utf8(&req.body).unwrap(), body);
    }

    #[test]
    fn routes_root_dashboard_html() {
        let req = parse_raw("GET / HTTP/1.1\r\nHost: localhost\r\n\r\n");
        let resp = route_request(&req);
        assert_eq!(resp.status_code, 200);
        assert_eq!(resp.content_type, "text/html; charset=utf-8");
        let html = String::from_utf8(resp.body).unwrap();
        assert!(html.contains("Rustifinizer"));
        assert!(html.contains("/api/analyze"));
        assert!(html.contains("/api/convert"));
    }

    #[test]
    fn routes_health_endpoint() {
        let req = parse_raw("GET /api/health HTTP/1.1\r\n\r\n");
        let resp = route_request(&req);
        assert_eq!(resp.status_code, 200);
        assert_eq!(resp.content_type, "application/json; charset=utf-8");
        let parsed = JsonValue::parse(std::str::from_utf8(&resp.body).unwrap()).unwrap();
        assert_eq!(parsed.get("status").and_then(JsonValue::as_str), Some("ok"));
        assert_eq!(
            parsed.get("service").and_then(JsonValue::as_str),
            Some("rustifinizer")
        );
    }

    #[test]
    fn routes_options_cors_preflight() {
        let req = parse_raw("OPTIONS /api/convert HTTP/1.1\r\n\r\n");
        let resp = route_request(&req);
        assert_eq!(resp.status_code, 204);
        let wire = String::from_utf8(resp.to_bytes()).unwrap();
        assert!(wire.contains("Access-Control-Allow-Origin: *"));
        assert!(wire.contains("Access-Control-Allow-Methods: GET, POST, OPTIONS"));
    }

    #[test]
    fn routes_unknown_path_and_method_not_allowed() {
        let not_found = route_request(&parse_raw("GET /api/does-not-exist HTTP/1.1\r\n\r\n"));
        assert_eq!(not_found.status_code, 404);

        let wrong_method = route_request(&parse_raw("POST /api/health HTTP/1.1\r\n\r\n"));
        assert_eq!(wrong_method.status_code, 405);
    }

    #[test]
    fn handles_file_preview_and_size_limit() {
        let temp_dir = std::env::temp_dir().join("rustifinizer_web_test_files");
        let _ = fs::create_dir_all(&temp_dir);

        let small_file = temp_dir.join("sample.rs");
        fs::write(&small_file, "fn main() { println!(\"hi\"); }\n").unwrap();

        let body = format!(
            "{{\"path\":\"{}\"}}",
            small_file.to_string_lossy().replace('\\', "\\\\")
        );
        let req = HttpRequest {
            method: HttpMethod::Post,
            path: "/api/file".into(),
            headers: BTreeMap::new(),
            body: body.into_bytes(),
        };
        let resp = route_request(&req);
        assert_eq!(resp.status_code, 200);
        let parsed = JsonValue::parse(std::str::from_utf8(&resp.body).unwrap()).unwrap();
        assert!(parsed
            .get("content")
            .and_then(JsonValue::as_str)
            .unwrap()
            .contains("fn main()"));

        // Oversized file (> 512KB) must be rejected with 413
        let large_file = temp_dir.join("large.txt");
        fs::write(&large_file, vec![b'a'; (MAX_PREVIEW_FILE_BYTES as usize) + 16]).unwrap();
        let large_body = format!(
            "{{\"path\":\"{}\"}}",
            large_file.to_string_lossy().replace('\\', "\\\\")
        );
        let large_req = HttpRequest {
            method: HttpMethod::Post,
            path: "/api/file".into(),
            headers: BTreeMap::new(),
            body: large_body.into_bytes(),
        };
        let large_resp = route_request(&large_req);
        assert_eq!(large_resp.status_code, 413);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn validates_analyze_and_convert_payloads() {
        let bad_analyze = HttpRequest {
            method: HttpMethod::Post,
            path: "/api/analyze".into(),
            headers: BTreeMap::new(),
            body: b"{}".to_vec(),
        };
        assert_eq!(route_request(&bad_analyze).status_code, 400);

        let bad_runtime = HttpRequest {
            method: HttpMethod::Post,
            path: "/api/convert".into(),
            headers: BTreeMap::new(),
            body: br#"{"source_path":"./a","output_path":"./b","runtime":"invalid"}"#.to_vec(),
        };
        assert_eq!(route_request(&bad_runtime).status_code, 400);
    }

    #[test]
    fn handles_examples_directory_scan() {
        let temp_dir = std::env::temp_dir().join("rustifinizer_web_test_examples");
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(temp_dir.join("beta_app")).unwrap();
        fs::create_dir_all(temp_dir.join("alpha_app")).unwrap();
        fs::write(temp_dir.join("README.md"), "ignored file").unwrap();

        let resp = handle_examples(&temp_dir);
        assert_eq!(resp.status_code, 200);
        let parsed = JsonValue::parse(std::str::from_utf8(&resp.body).unwrap()).unwrap();
        match parsed {
            JsonValue::Array(arr) => {
                assert_eq!(arr.len(), 2);
                assert_eq!(arr[0].get("name").and_then(JsonValue::as_str), Some("alpha_app"));
                assert_eq!(arr[1].get("name").and_then(JsonValue::as_str), Some("beta_app"));
            }
            _ => panic!("Expected JSON array"),
        }

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn tcp_roundtrip_health_without_blocking() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                handle_connection(stream);
            }
        });

        let mut client = TcpStream::connect(addr).unwrap();
        client
            .write_all(b"GET /api/health HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut resp = String::new();
        client.read_to_string(&mut resp).unwrap();

        server.join().unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(resp.contains(r#""service":"rustifinizer""#));
        assert!(resp.contains(r#""status":"ok""#));
    }
}
