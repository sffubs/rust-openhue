//! # OpenHUE - Rust bindings for the Philips Hue REST API (CLIP v2)
//!
//! This library provides comprehensive Rust bindings for the Philips Hue Bridge
//! REST API v2 (CLIP API), automatically generated from the OpenHUE
//! OpenAPI specification using progenitor.
//!
//! ## Example
//!
//! ```no_run
//! use openhue::{HueClient, Result};
//!
//! #[tokio::main]
//! async fn main() -> Result<()> {
//!     let client = HueClient::new("192.168.1.100", "your-app-key")?;
//!     
//!     // List all lights
//!     let lights = client.light().get_all().send().await?;
//!     println!("Lights: {:?}", lights);
//!     
//!     Ok(())
//! }
//! ```

use reqwest::Client as HttpClient;
use std::sync::Arc;

// Include the generated client code
mod generated {
    include!(concat!(env!("OUT_DIR"), "/hue_client.rs"));
}

// Re-export generated types
pub use generated::types;
pub use generated::Client as GeneratedClient;

/// Error type for HueClient operations
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Progenitor client error: {0}")]
    Client(#[from] generated::Error<generated::types::ErrorResponse>),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Link button not pressed")]
    LinkButtonNotPressed,

    #[error("Authentication failed: {0}")]
    AuthenticationFailed(String),

    #[error("Invalid response")]
    InvalidResponse,

    #[error("URL parse error: {0}")]
    UrlParse(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Main client for interacting with the Hue Bridge API
#[derive(Clone)]
pub struct HueClient {
    inner: Arc<GeneratedClient>,
}

impl HueClient {
    /// Create a new HueClient with the bridge IP address and application key
    ///
    /// # Arguments
    /// * `bridge_ip` - IP address of the Hue Bridge (e.g., "192.168.1.100")
    /// * `app_key` - Application key obtained through authentication
    ///
    /// # Example
    /// ```no_run
    /// use openhue::HueClient;
    ///
    /// let client = HueClient::new("192.168.1.100", "your-app-key").unwrap();
    /// ```
    pub fn new(bridge_ip: &str, app_key: &str) -> Result<Self> {
        let base_url = format!("https://{}", bridge_ip);

        // Create custom headers with the app key for authentication
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            "hue-application-key",
            reqwest::header::HeaderValue::from_str(app_key)
                .map_err(|e| Error::UrlParse(e.to_string()))?,
        );

        let http_client = HttpClient::builder()
            .danger_accept_invalid_certs(true) // Hue bridges use self-signed certificates
            .default_headers(headers)
            .build()?;

        let inner = GeneratedClient::new_with_client(&base_url, http_client);

        Ok(Self {
            inner: Arc::new(inner),
        })
    }

    /// Get the underlying generated client for advanced usage
    pub fn client(&self) -> &GeneratedClient {
        &self.inner
    }

    /// Authenticate with the bridge to obtain an application key
    ///
    /// This requires the link button on the bridge to be pressed before calling.
    /// Note: This uses the legacy v1 API endpoint for authentication.
    ///
    /// # Arguments
    /// * `bridge_ip` - IP address of the Hue Bridge
    /// * `app_name` - Name of your application
    /// * `instance_name` - Instance identifier for your application
    ///
    /// # Returns
    /// The application key (username) to use for future requests
    ///
    /// # Example
    /// ```no_run
    /// # async fn example() -> openhue::Result<()> {
    /// use openhue::HueClient;
    ///
    /// let app_key = HueClient::authenticate("192.168.1.100", "MyApp", "instance1").await?;
    /// println!("App key: {}", app_key);
    /// # Ok(())
    /// # }
    /// ```
    pub async fn authenticate(
        bridge_ip: &str,
        app_name: &str,
        instance_name: &str,
    ) -> Result<String> {
        // Use an unauthenticated client for the authentication request
        let http_client = HttpClient::builder()
            .danger_accept_invalid_certs(true)
            .build()?;

        let client =
            GeneratedClient::new_with_client(&format!("https://{}", bridge_ip), http_client);

        let body = generated::types::AuthenticateBody {
            devicetype: Some(format!("{}#{}", app_name, instance_name)),
            generateclientkey: Some(true),
        };

        let response = client.authenticate(&body).await?;
        let response_data = response.into_inner();

        // Response is an array with one element
        let item = &response_data.0[0];

        if let Some(success) = &item.success {
            if let Some(username) = &success.username {
                return Ok(username.clone());
            }
        }

        if let Some(error) = &item.error {
            if let Some(error_type) = error.type_ {
                if error_type == 101 {
                    return Err(Error::LinkButtonNotPressed);
                }
            }
            let description = error
                .description
                .as_ref()
                .map(|s| s.as_str())
                .unwrap_or("Unknown error");
            return Err(Error::AuthenticationFailed(description.to_string()));
        }

        Err(Error::InvalidResponse)
    }

    /// Discover Hue bridges on the local network
    ///
    /// Uses the Philips Hue discovery service to find bridges.
    ///
    /// # Returns
    /// A vector of bridge IP addresses
    pub async fn discover() -> Result<Vec<String>> {
        use serde::Deserialize;

        #[derive(Deserialize)]
        struct DiscoveryResponse {
            #[serde(rename = "internalipaddress")]
            internal_ip_address: String,
        }

        let http_client = HttpClient::new();
        let response = http_client
            .get("https://discovery.meethue.com")
            .send()
            .await?;

        let bridges: Vec<DiscoveryResponse> = response.json().await?;
        Ok(bridges.into_iter().map(|b| b.internal_ip_address).collect())
    }

    /// Watch all events from the Hue Bridge via Server-Sent Events
    ///
    /// Returns a stream of all events from the bridge. Each item in the stream
    /// is a JSON value representing a device state change or other event.
    ///
    /// # Arguments
    /// * `bridge_address` - IP address of the Hue Bridge
    /// * `api_key` - Application key for authentication
    ///
    /// # Example
    /// ```no_run
    /// # async fn example() -> openhue::Result<()> {
    /// use openhue::HueClient;
    /// use futures_util::StreamExt;
    ///
    /// let mut stream = HueClient::watch("192.168.1.100", "your-api-key").await?;
    /// while let Some(event) = stream.next().await {
    ///     println!("Event: {}", serde_json::to_string_pretty(&event).unwrap());
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn watch(
        bridge_address: &str,
        api_key: &str,
    ) -> Result<impl futures_util::Stream<Item = serde_json::Value> + Unpin> {
        use futures_util::stream::StreamExt;
        use tokio::io::BufReader;
        use tokio_util::io::StreamReader;

        let http_client = HttpClient::builder()
            .danger_accept_invalid_certs(true)
            .build()?;

        let url = format!("https://{}/eventstream/clip/v2", bridge_address);
        let response = http_client
            .get(&url)
            .header("hue-application-key", api_key)
            .header("Accept", "text/event-stream")
            .send()
            .await?;

        let stream_reader =
            StreamReader::new(response.bytes_stream().map(|result| {
                result.map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))
            }));
        let stream = BufReader::new(stream_reader);

        Ok(Box::pin(Self::parse_sse_stream(stream)))
    }

    /// Watch a specific device for state changes via Server-Sent Events
    ///
    /// Returns a stream of events filtered to a specific device. Each item in the stream
    /// is a JSON value representing that device's state change.
    ///
    /// # Arguments
    /// * `bridge_address` - IP address of the Hue Bridge
    /// * `api_key` - Application key for authentication
    /// * `light_id` - ID of the light/device to watch
    ///
    /// # Example
    /// ```no_run
    /// # async fn example() -> openhue::Result<()> {
    /// use openhue::HueClient;
    /// use futures_util::StreamExt;
    ///
    /// let mut stream = HueClient::watch_device(
    ///     "192.168.1.100",
    ///     "your-api-key",
    ///     "light-id"
    /// ).await?;
    /// while let Some(event) = stream.next().await {
    ///     println!("Device changed: {}", serde_json::to_string_pretty(&event).unwrap());
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn watch_device(
        bridge_address: &str,
        api_key: &str,
        light_id: &str,
    ) -> Result<impl futures_util::Stream<Item = serde_json::Value> + Unpin> {
        use futures_util::StreamExt;

        let light_id = light_id.to_string();
        let stream = Self::watch(bridge_address, api_key).await?;

        Ok(Box::pin(stream.filter(move |event| {
            let matches = event["id"].as_str() == Some(light_id.as_str());
            async move { matches }
        })))
    }

    /// Parse Server-Sent Events stream into individual event JSON values
    fn parse_sse_stream(
        mut stream: tokio::io::BufReader<
            tokio_util::io::StreamReader<
                impl futures_util::Stream<Item = std::result::Result<bytes::Bytes, std::io::Error>>
                    + Unpin,
                bytes::Bytes,
            >,
        >,
    ) -> impl futures_util::Stream<Item = serde_json::Value> {
        async_stream::stream! {
            use tokio::io::AsyncBufReadExt;

            let mut buffer = String::new();
            let mut event_data = String::new();

            loop {
                buffer.clear();
                let bytes_read = match stream.read_line(&mut buffer).await {
                    Ok(n) => n,
                    Err(_) => break,
                };

                if bytes_read == 0 {
                    break; // Stream ended
                }

                let line = buffer.trim();

                if line.starts_with("data: ") {
                    event_data = line[6..].to_string();
                } else if line.is_empty() && !event_data.is_empty() {
                    // End of an event, process it
                    if let Ok(events) = serde_json::from_str::<Vec<serde_json::Value>>(&event_data) {
                        for event in events {
                            if let Some(data_array) = event["data"].as_array() {
                                for item in data_array {
                                    yield item.clone();
                                }
                            }
                        }
                    }
                    event_data.clear();
                }
            }
        }
    }
}
