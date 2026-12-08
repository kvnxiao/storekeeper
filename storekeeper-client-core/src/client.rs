//! HTTP client builder utilities.

use crate::error::ClientError;
use crate::error::Result;
use crate::retry::DEFAULT_BASE_DELAY_MS;
use crate::retry::DEFAULT_MAX_DELAY_MS;
use reqwest::header::HeaderMap;
use reqwest::header::HeaderValue;
use reqwest::header::USER_AGENT;
use reqwest_middleware::ClientBuilder;
use reqwest_middleware::ClientWithMiddleware;
use reqwest_retry::RetryTransientMiddleware;
use reqwest_retry::policies::ExponentialBackoff;
use std::time::Duration;

/// Default User-Agent string for API clients.
pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

/// Builder for creating configured HTTP clients.
///
/// Setters store their values; `build` and `build_with_retry` construct the
/// client.
#[derive(Debug, Default)]
pub struct HttpClientBuilder {
    headers: HeaderMap,
    user_agent: Option<String>,
}

impl HttpClientBuilder {
    /// Creates a new HTTP client builder with default settings.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the User-Agent header.
    ///
    /// If not called, uses the default User-Agent string.
    #[must_use]
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = Some(user_agent.into());
        self
    }

    /// Adds a header to the default headers.
    ///
    /// # Errors
    ///
    /// Returns an error if the header value is invalid.
    pub fn header(
        mut self,
        name: impl reqwest::header::IntoHeaderName,
        value: &str,
    ) -> Result<Self> {
        let header_value = HeaderValue::from_str(value)
            .map_err(|e| ClientError::invalid_config(format!("Invalid header value: {e}")))?;
        self.headers.insert(name, header_value);
        Ok(self)
    }

    /// Adds a static header to the default headers.
    ///
    /// Use this when the header value is a compile-time constant.
    #[must_use]
    pub fn header_static(
        mut self,
        name: impl reqwest::header::IntoHeaderName,
        value: &'static str,
    ) -> Self {
        self.headers.insert(name, HeaderValue::from_static(value));
        self
    }

    /// Builds the configured `reqwest::Client`.
    ///
    /// # Errors
    ///
    /// Returns an error if the HTTP client cannot be created.
    pub fn build(mut self) -> Result<reqwest::Client> {
        let user_agent = self.user_agent.as_deref().unwrap_or(DEFAULT_USER_AGENT);
        let user_agent_value = HeaderValue::from_str(user_agent)
            .map_err(|e| ClientError::invalid_config(format!("Invalid User-Agent: {e}")))?;
        self.headers.insert(USER_AGENT, user_agent_value);

        reqwest::Client::builder()
            .default_headers(self.headers)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(ClientError::HttpRequest)
    }

    /// Builds a client with retry middleware for HTTP-level failures.
    ///
    /// This adds automatic retry with exponential backoff for transient errors:
    /// - HTTP 5xx server errors
    /// - Connection timeouts
    /// - Network failures
    ///
    /// Note: This does NOT retry on 4xx client errors or successful responses.
    /// For application-level retries (e.g., based on response body content),
    /// use the [`RetryConfig`](crate::retry::RetryConfig) utility directly.
    ///
    /// # Arguments
    ///
    /// # Errors
    ///
    /// Returns an error if the HTTP client cannot be created.
    pub fn build_with_retry(self, max_retries: u32) -> Result<ClientWithMiddleware> {
        let base_client = self.build()?;

        let retry_policy = ExponentialBackoff::builder()
            .retry_bounds(
                Duration::from_millis(DEFAULT_BASE_DELAY_MS),
                Duration::from_millis(DEFAULT_MAX_DELAY_MS),
            )
            .jitter(reqwest_retry::Jitter::Bounded)
            .build_with_max_retries(max_retries);

        let client = ClientBuilder::new(base_client)
            .with(RetryTransientMiddleware::new_with_policy(retry_policy))
            .build();

        Ok(client)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::Mutex;
    use tokio::io::AsyncReadExt;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;
    use tokio::net::TcpStream;

    type RequestHeads = Arc<Mutex<Vec<String>>>;

    async fn serve(statuses: &'static [u16]) -> (String, RequestHeads) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind the test server");
        let url = format!(
            "http://{}",
            listener.local_addr().expect("read the server address")
        );
        let heads = RequestHeads::default();
        tokio::spawn(answer_in_order(listener, statuses, Arc::clone(&heads)));
        (url, heads)
    }

    async fn answer_in_order(listener: TcpListener, statuses: &'static [u16], heads: RequestHeads) {
        for index in 0_usize.. {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };
            let head = read_head(&mut stream).await;
            heads.lock().expect("lock the request log").push(head);
            let status = statuses
                .get(index)
                .or(statuses.last())
                .copied()
                .unwrap_or(200);
            let reply =
                format!("HTTP/1.1 {status} Test\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            stream
                .write_all(reply.as_bytes())
                .await
                .expect("write the response");
        }
    }

    async fn read_head(stream: &mut TcpStream) -> String {
        let mut head = Vec::new();
        let mut buf = [0_u8; 1024];
        while !head.ends_with(b"\r\n\r\n") {
            let read = stream.read(&mut buf).await.expect("read the request");
            if read == 0 {
                break;
            }
            head.extend_from_slice(&buf[..read]);
        }
        String::from_utf8_lossy(&head).into_owned()
    }

    fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
        head.lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim())
    }

    fn only_head(heads: &RequestHeads) -> String {
        let heads = heads.lock().expect("lock the request log");
        assert_eq!(heads.len(), 1, "expected one request, got {heads:?}");
        heads[0].clone()
    }

    fn request_count(heads: &RequestHeads) -> usize {
        heads.lock().expect("lock the request log").len()
    }

    #[tokio::test]
    async fn build_sends_the_default_user_agent() {
        let (url, heads) = serve(&[200]).await;
        let client = HttpClientBuilder::new().build().expect("build the client");

        client.get(&url).send().await.expect("send the request");

        assert_eq!(
            header(&only_head(&heads), "user-agent"),
            Some(DEFAULT_USER_AGENT)
        );
    }

    #[tokio::test]
    async fn build_sends_the_custom_user_agent_and_every_added_header() {
        let (url, heads) = serve(&[200]).await;
        let client = HttpClientBuilder::new()
            .user_agent("storekeeper-test")
            .header("x-rpc-language", "en-us")
            .expect("accept the header value")
            .header_static("x-rpc-client_type", "5")
            .build()
            .expect("build the client");

        client.get(&url).send().await.expect("send the request");

        let head = only_head(&heads);
        assert_eq!(header(&head, "user-agent"), Some("storekeeper-test"));
        assert_eq!(header(&head, "x-rpc-language"), Some("en-us"));
        assert_eq!(header(&head, "x-rpc-client_type"), Some("5"));
    }

    #[tokio::test]
    async fn a_later_header_replaces_an_earlier_one_with_the_same_name() {
        let (url, heads) = serve(&[200]).await;
        let client = HttpClientBuilder::new()
            .header_static("x-rpc-language", "en-us")
            .header("x-rpc-language", "ja-jp")
            .expect("accept the header value")
            .build()
            .expect("build the client");

        client.get(&url).send().await.expect("send the request");

        let head = only_head(&heads);
        assert_eq!(header(&head, "x-rpc-language"), Some("ja-jp"));
        assert_eq!(head.matches("x-rpc-language").count(), 1, "{head}");
    }

    #[test]
    fn header_rejects_a_value_with_a_line_break() {
        let result = HttpClientBuilder::new().header("x-rpc-language", "en\nus");

        assert!(
            matches!(result, Err(ClientError::InvalidConfig(_))),
            "got {result:?}"
        );
    }

    #[test]
    fn build_rejects_a_user_agent_with_a_line_break() {
        let result = HttpClientBuilder::new()
            .user_agent("storekeeper\ntest")
            .build();

        assert!(
            matches!(result, Err(ClientError::InvalidConfig(_))),
            "got {result:?}"
        );
    }

    #[tokio::test]
    async fn build_with_retry_retries_a_server_error() {
        let (url, heads) = serve(&[503, 200]).await;
        let client = HttpClientBuilder::new()
            .build_with_retry(1)
            .expect("build the client");

        let response = client.get(&url).send().await.expect("send the request");

        assert_eq!(response.status(), 200);
        assert_eq!(request_count(&heads), 2);
    }

    #[tokio::test]
    async fn build_with_retry_returns_the_last_response_after_the_retry_limit() {
        let (url, heads) = serve(&[500]).await;
        let client = HttpClientBuilder::new()
            .build_with_retry(1)
            .expect("build the client");

        let response = client.get(&url).send().await.expect("send the request");

        assert_eq!(response.status(), 500);
        assert_eq!(request_count(&heads), 2);
    }

    #[tokio::test]
    async fn build_with_retry_does_not_retry_a_client_error() {
        let (url, heads) = serve(&[404]).await;
        let client = HttpClientBuilder::new()
            .build_with_retry(3)
            .expect("build the client");

        let response = client.get(&url).send().await.expect("send the request");

        assert_eq!(response.status(), 404);
        assert_eq!(request_count(&heads), 1);
    }
}
