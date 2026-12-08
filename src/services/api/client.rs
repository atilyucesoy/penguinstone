//! Base HTTP client with retry logic, caching, and rate limiting.

use reqwest::header::HeaderMap;
use reqwest::{Client, Response, StatusCode};
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tracing::{debug, warn};

/// Cache entry with timestamp.
struct CacheEntry {
    data: String,
    created: Instant,
}

impl CacheEntry {
    fn is_valid(&self, ttl: Duration) -> bool {
        self.created.elapsed() < ttl
    }
}

/// In-flight request tracker for deduplication.
struct InFlightRequest {
    result: Arc<Mutex<Option<Result<String, ApiError>>>>,
}

/// API client with retry logic, caching, and request deduplication.
pub struct ApiClient {
    client: Client,
    cache: Arc<Mutex<HashMap<String, CacheEntry>>>,
    in_flight: Arc<Mutex<HashMap<String, InFlightRequest>>>,
    cache_ttl: Duration,
    max_retries: u32,
    base_retry_delay: Duration,
}

/// Errors that can occur during API requests.
#[derive(Debug, Clone)]
pub enum ApiError {
    /// Network or connection error
    Network(String),
    /// Server returned an error status code
    ServerError(u16, String),
    /// Request timed out after all retries
    Timeout,
    /// Failed to deserialize response
    ParseError(String),
    /// Authentication required but not available
    Unauthorized,
    /// Rate limited by server
    RateLimited,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Network(msg) => write!(f, "Network error: {}", msg),
            ApiError::ServerError(code, msg) => write!(f, "Server error {}: {}", code, msg),
            ApiError::Timeout => write!(f, "Request timed out after retries"),
            ApiError::ParseError(msg) => write!(f, "Parse error: {}", msg),
            ApiError::Unauthorized => write!(f, "Authentication required"),
            ApiError::RateLimited => write!(f, "Rate limited by server"),
        }
    }
}

impl std::error::Error for ApiError {}

impl Default for ApiClient {
    fn default() -> Self {
        Self::new()
    }
}

/// User agent string identifying this application.
const USER_AGENT: &str = "BattlegroundsTrackerLinux/0.1.0";

impl ApiClient {
    /// Create a new API client with default settings.
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent(USER_AGENT)
            .build()
            .expect("Failed to create HTTP client - TLS initialization error");

        Self {
            client,
            cache: Arc::new(Mutex::new(HashMap::new())),
            in_flight: Arc::new(Mutex::new(HashMap::new())),
            cache_ttl: Duration::from_secs(5),
            max_retries: 3,
            base_retry_delay: Duration::from_millis(500),
        }
    }

    /// Create a client with custom settings.
    pub fn with_settings(cache_ttl_secs: u64, max_retries: u32) -> Self {
        let mut client = Self::new();
        client.cache_ttl = Duration::from_secs(cache_ttl_secs);
        client.max_retries = max_retries;
        client
    }

    /// Make a GET request with caching and retry logic.
    pub async fn get<T: DeserializeOwned>(&self, url: &str) -> Result<T, ApiError> {
        let body = self.get_raw(url).await?;
        serde_json::from_str(&body).map_err(|e| ApiError::ParseError(e.to_string()))
    }

    /// Make a GET request and return raw response body.
    pub async fn get_raw(&self, url: &str) -> Result<String, ApiError> {
        let cache_key = url.to_string();

        // Check cache first
        {
            let cache = self.cache.lock().await;
            if let Some(entry) = cache.get(&cache_key)
                && entry.is_valid(self.cache_ttl)
            {
                debug!("Cache hit for {}", url);
                return Ok(entry.data.clone());
            }
        }

        // Check for in-flight request (deduplication)
        {
            let in_flight = self.in_flight.lock().await;
            if let Some(request) = in_flight.get(&cache_key) {
                debug!("Waiting for in-flight request: {}", url);
                let result = request.result.clone();
                drop(in_flight);

                // Wait for the in-flight request to complete
                loop {
                    let guard = result.lock().await;
                    if let Some(ref res) = *guard {
                        return res.clone();
                    }
                    drop(guard);
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }
        }

        // Register this request as in-flight
        let result_holder = Arc::new(Mutex::new(None));
        {
            let mut in_flight = self.in_flight.lock().await;
            in_flight.insert(
                cache_key.clone(),
                InFlightRequest {
                    result: result_holder.clone(),
                },
            );
        }

        // Make the actual request with retries
        let result = self.request_with_retry(url).await;

        // Store result for waiting requests
        {
            let mut guard = result_holder.lock().await;
            *guard = Some(result.clone());
        }

        // Remove from in-flight
        {
            let mut in_flight = self.in_flight.lock().await;
            in_flight.remove(&cache_key);
        }

        // Cache successful responses
        if let Ok(ref body) = result {
            let mut cache = self.cache.lock().await;
            cache.insert(
                cache_key,
                CacheEntry {
                    data: body.clone(),
                    created: Instant::now(),
                },
            );
        }

        result
    }

    /// Make a POST request with JSON body.
    pub async fn post<T: DeserializeOwned, B: serde::Serialize>(
        &self,
        url: &str,
        body: &B,
    ) -> Result<T, ApiError> {
        let response_body = self.post_raw(url, body).await?;
        serde_json::from_str(&response_body).map_err(|e| ApiError::ParseError(e.to_string()))
    }

    /// Make a POST request and return raw response body.
    pub async fn post_raw<B: serde::Serialize>(
        &self,
        url: &str,
        body: &B,
    ) -> Result<String, ApiError> {
        // POST requests are not cached or deduplicated
        self.post_with_retry(url, body, None).await
    }

    /// Make a POST request with custom headers and JSON body.
    ///
    /// This method provides retry logic for POST requests that require
    /// authentication headers (e.g., Bearer token, X-Trial-Token).
    pub async fn post_with_headers<T: DeserializeOwned, B: serde::Serialize>(
        &self,
        url: &str,
        body: &B,
        headers: HeaderMap,
    ) -> Result<T, ApiError> {
        let response_body = self.post_with_retry(url, body, Some(headers)).await?;
        serde_json::from_str(&response_body).map_err(|e| ApiError::ParseError(e.to_string()))
    }

    /// Make a request with exponential backoff retry.
    async fn request_with_retry(&self, url: &str) -> Result<String, ApiError> {
        let mut last_error = ApiError::Timeout;
        let mut delay = self.base_retry_delay;

        for attempt in 0..=self.max_retries {
            if attempt > 0 {
                debug!("Retry attempt {} for {} after {:?}", attempt, url, delay);
                tokio::time::sleep(delay).await;
                delay *= 2; // Exponential backoff
            }

            match self.client.get(url).send().await {
                Ok(response) => {
                    match self.handle_response(response).await {
                        Ok(body) => return Ok(body),
                        Err(e) => {
                            // Don't retry client errors (4xx except 429)
                            if matches!(e, ApiError::Unauthorized | ApiError::ParseError(_)) {
                                return Err(e);
                            }
                            last_error = e;
                        }
                    }
                }
                Err(e) => {
                    warn!("Request failed: {}", e);
                    last_error = ApiError::Network(e.to_string());
                }
            }
        }

        Err(last_error)
    }

    /// Make a POST request with retry logic.
    ///
    /// Supports optional custom headers for authenticated requests.
    async fn post_with_retry<B: serde::Serialize>(
        &self,
        url: &str,
        body: &B,
        headers: Option<HeaderMap>,
    ) -> Result<String, ApiError> {
        let mut last_error = ApiError::Timeout;
        let mut delay = self.base_retry_delay;

        for attempt in 0..=self.max_retries {
            if attempt > 0 {
                debug!(
                    "Retry attempt {} for POST {} after {:?}",
                    attempt, url, delay
                );
                tokio::time::sleep(delay).await;
                delay *= 2;
            }

            let mut request = self.client.post(url).json(body);
            if let Some(ref h) = headers {
                request = request.headers(h.clone());
            }

            match request.send().await {
                Ok(response) => match self.handle_response(response).await {
                    Ok(body) => return Ok(body),
                    Err(e) => {
                        if matches!(e, ApiError::Unauthorized | ApiError::ParseError(_)) {
                            return Err(e);
                        }
                        last_error = e;
                    }
                },
                Err(e) => {
                    warn!("POST request failed: {}", e);
                    last_error = ApiError::Network(e.to_string());
                }
            }
        }

        Err(last_error)
    }

    /// Handle response status codes.
    async fn handle_response(&self, response: Response) -> Result<String, ApiError> {
        let status = response.status();

        match status {
            StatusCode::OK | StatusCode::CREATED | StatusCode::ACCEPTED => response
                .text()
                .await
                .map_err(|e| ApiError::ParseError(e.to_string())),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(ApiError::Unauthorized),
            StatusCode::TOO_MANY_REQUESTS => Err(ApiError::RateLimited),
            _ if status.is_server_error() => {
                let body = response.text().await.unwrap_or_default();
                Err(ApiError::ServerError(status.as_u16(), body))
            }
            _ => {
                let body = response.text().await.unwrap_or_default();
                Err(ApiError::ServerError(status.as_u16(), body))
            }
        }
    }

    /// Clear the response cache.
    pub async fn clear_cache(&self) {
        let mut cache = self.cache.lock().await;
        cache.clear();
    }

    /// Get the underlying reqwest client for custom requests.
    pub fn inner(&self) -> &Client {
        &self.client
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cache_entry_validity() {
        let entry = CacheEntry {
            data: "test".to_string(),
            created: Instant::now(),
        };

        // Should be valid immediately
        assert!(entry.is_valid(Duration::from_secs(5)));

        // Create an expired entry by backdating
        let old_entry = CacheEntry {
            data: "test".to_string(),
            created: Instant::now() - Duration::from_secs(10),
        };
        assert!(!old_entry.is_valid(Duration::from_secs(5)));
    }

    #[test]
    fn test_api_error_display() {
        assert_eq!(
            ApiError::Network("connection refused".to_string()).to_string(),
            "Network error: connection refused"
        );
        assert_eq!(
            ApiError::ServerError(500, "internal error".to_string()).to_string(),
            "Server error 500: internal error"
        );
        assert_eq!(
            ApiError::Timeout.to_string(),
            "Request timed out after retries"
        );
        assert_eq!(
            ApiError::Unauthorized.to_string(),
            "Authentication required"
        );
        assert_eq!(ApiError::RateLimited.to_string(), "Rate limited by server");
    }

    #[test]
    fn test_client_creation() {
        let client = ApiClient::new();
        assert_eq!(client.max_retries, 3);
        assert_eq!(client.cache_ttl, Duration::from_secs(5));
    }

    #[test]
    fn test_client_with_custom_settings() {
        let client = ApiClient::with_settings(10, 5);
        assert_eq!(client.max_retries, 5);
        assert_eq!(client.cache_ttl, Duration::from_secs(10));
    }

    #[test]
    fn test_header_map_construction() {
        // Verify HeaderMap can be constructed with auth headers
        use reqwest::header::{AUTHORIZATION, HeaderValue};

        let mut headers = HeaderMap::new();

        // OAuth Bearer token
        let bearer = HeaderValue::from_str("Bearer test-token-123").unwrap();
        headers.insert(AUTHORIZATION, bearer);
        assert!(headers.contains_key(AUTHORIZATION));

        // Trial token
        let mut trial_headers = HeaderMap::new();
        let trial = HeaderValue::from_str("trial-token-abc").unwrap();
        trial_headers.insert("X-Trial-Token", trial);
        assert!(trial_headers.contains_key("X-Trial-Token"));
    }

    #[test]
    fn test_header_map_clone_for_retry() {
        // Verify headers can be cloned (needed for retry logic)
        use reqwest::header::{AUTHORIZATION, HeaderValue};

        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str("Bearer token").unwrap(),
        );

        // Clone should preserve the header
        let cloned = headers.clone();
        assert_eq!(
            cloned.get(AUTHORIZATION).unwrap().to_str().unwrap(),
            "Bearer token"
        );
    }
}
