//! In-process HTTP server and canned responses for unit tests.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio::sync::oneshot;

pub(crate) type Handler = Arc<dyn Fn(&TestRequest) -> TestResponse + Send + Sync>;

type RequestLog = Arc<Mutex<Vec<TestRequest>>>;

#[derive(Debug, Clone)]
pub(crate) struct TestRequest {
    pub(crate) method: String,
    pub(crate) target: String,
    pub(crate) headers: HashMap<String, String>,
    pub(crate) body: String,
}

#[derive(Debug, Clone)]
pub(crate) struct TestResponse {
    status: u16,
    body: String,
    content_type: &'static str,
}

pub(crate) struct TestServer {
    pub(crate) base_url: String,
    requests: RequestLog,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl TestServer {
    pub(crate) async fn spawn(handler: Handler) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind test server");
        let addr = listener.local_addr().expect("get local addr");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

        tokio::spawn(accept_connections(
            listener,
            Arc::clone(&requests),
            handler,
            shutdown_rx,
        ));

        Self {
            base_url: format!("http://{addr}"),
            requests,
            shutdown_tx: Some(shutdown_tx),
        }
    }

    pub(crate) async fn requests(&self) -> Vec<TestRequest> {
        self.requests.lock().await.clone()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "shutdown receiver may already be gone when the server is dropped"
            )]
            let _ = tx.send(());
        }
    }
}

async fn accept_connections(
    listener: TcpListener,
    requests: RequestLog,
    handler: Handler,
    mut shutdown_rx: oneshot::Receiver<()>,
) {
    loop {
        let accepted = tokio::select! {
            _ = &mut shutdown_rx => break,
            accepted = listener.accept() => accepted,
        };
        let Ok((stream, _)) = accepted else {
            break;
        };
        tokio::spawn(serve_connection(
            stream,
            Arc::clone(&requests),
            Arc::clone(&handler),
        ));
    }
}

async fn serve_connection(mut stream: TcpStream, requests: RequestLog, handler: Handler) {
    let Some(request) = read_request(&mut stream).await else {
        return;
    };
    requests.lock().await.push(request.clone());
    let response = handler(&request);
    #[expect(
        clippy::let_underscore_must_use,
        reason = "best-effort response write to a test client that may have disconnected"
    )]
    let _ = write_response(&mut stream, response).await;
}

async fn read_request(stream: &mut TcpStream) -> Option<TestRequest> {
    let mut raw = Vec::new();
    let mut buf = [0_u8; 1024];

    let header_end = loop {
        let read = stream.read(&mut buf).await.ok()?;
        if read == 0 {
            return None;
        }
        if let Some(chunk) = buf.get(..read) {
            raw.extend_from_slice(chunk);
        }
        if let Some(pos) = find_header_end(&raw) {
            break pos;
        }
    };

    let head_bytes = raw
        .get(..header_end)
        .expect("header_end is a valid offset within raw");
    let head = String::from_utf8_lossy(head_bytes).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next()?.to_string();
    let mut request_line_parts = request_line.split_whitespace();
    let method = request_line_parts.next()?.to_string();
    let target = request_line_parts.next()?.to_string();

    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }

    let content_length = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);

    let mut body = raw
        .get(header_end + 4..)
        .expect("header end offset is within raw")
        .to_vec();
    while body.len() < content_length {
        let read = stream.read(&mut buf).await.ok()?;
        if read == 0 {
            break;
        }
        if let Some(chunk) = buf.get(..read) {
            body.extend_from_slice(chunk);
        }
    }

    let body_len = content_length.min(body.len());
    let body_bytes = body
        .get(..body_len)
        .expect("body_len is within body length");
    let body = String::from_utf8_lossy(body_bytes).to_string();

    Some(TestRequest {
        method,
        target,
        headers,
        body,
    })
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

async fn write_response(stream: &mut TcpStream, response: TestResponse) -> std::io::Result<()> {
    let reason = match response.status {
        401 => "Unauthorized",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let body = response.body;
    let reply = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        response.status,
        reason,
        response.content_type,
        body.len(),
        body
    );
    stream.write_all(reply.as_bytes()).await
}

pub(crate) fn json_response(status: u16, body: &str) -> TestResponse {
    TestResponse {
        status,
        body: body.to_string(),
        content_type: "application/json",
    }
}

pub(crate) fn text_response(status: u16, body: &str) -> TestResponse {
    TestResponse {
        status,
        body: body.to_string(),
        content_type: "text/plain",
    }
}

/// Response bodies served in order; the last body repeats once the others are
/// used.
pub(crate) struct ReplySequence {
    bodies: Vec<&'static str>,
    served: AtomicUsize,
}

impl ReplySequence {
    pub(crate) fn new(bodies: impl Into<Vec<&'static str>>) -> Self {
        Self {
            bodies: bodies.into(),
            served: AtomicUsize::new(0),
        }
    }

    pub(crate) fn next_body(&self) -> &'static str {
        let index = self.served.fetch_add(1, Ordering::SeqCst);
        self.bodies
            .get(index)
            .or(self.bodies.last())
            .copied()
            .expect("a reply sequence has at least one body")
    }
}

/// Answer each request with a 200 JSON reply from the first route whose prefix
/// begins the request target, or from `fallback` when no prefix matches. Each
/// route serves its bodies as a [`ReplySequence`].
pub(crate) fn route_by_prefix(
    routes: &'static [(&'static str, &'static [&'static str])],
    fallback: &'static [&'static str],
) -> Handler {
    let routes: Vec<(&str, ReplySequence)> = routes
        .iter()
        .map(|&(prefix, bodies)| (prefix, ReplySequence::new(bodies)))
        .collect();
    let fallback = ReplySequence::new(fallback);
    Arc::new(move |request| {
        let replies = routes
            .iter()
            .find(|(prefix, _)| request.target.starts_with(prefix))
            .map_or(&fallback, |(_, replies)| replies);
        json_response(200, replies.next_body())
    })
}
