# OpenHUE - Rust Bindings and CLI tool for Philips Hue API (CLIP v2)

Rust bindings for the Philips Hue Bridge REST API v2 (CLIP API), automatically generated from the [OpenHUE](https://github.com/openhue/openhue-api) OpenAPI specification using [progenitor](https://github.com/oxidecomputer/progenitor).

## Features

- **Rust Library**: Type-safe bindings for the Hue Bridge API v2
- **CLI Tool**: Command-line interface for device control and monitoring
- **Real-time Events**: Stream device state changes via Server-Sent Events
- **Authentication**: Built-in bridge authentication flow
- **Device Control**: Turn lights on/off, toggle, and check status
- **Detailed Information**: View device properties, modes, and capabilities

## Installation

```bash
cargo install --path .
```

Or build from source:

```bash
cargo build --release
```

## CLI Usage

### Initial Setup

First, authenticate with your Hue Bridge:

```bash
hue --authenticate
```

This will:
1. Discover Hue bridges on your network
2. Prompt you to press the button on your bridge
3. Save credentials to `~/.hue.toml`

### List All Devices

```bash
hue
```

Shows all devices connected to your bridge with their current status.

### Check Device Status

```bash
hue "Living Room"
```

Shows basic status for a specific device.

Add `--detail` for comprehensive information:

```bash
hue "Living Room" --detail
```

Shows additional details including:
- Device mode and archetype
- Dynamics capabilities
- Alert actions
- Signaling capabilities
- Manufacturer and model information

### Control Devices

Turn a device on:
```bash
hue "Living Room" on
```

Turn a device off:
```bash
hue "Living Room" off
```

Toggle a device:
```bash
hue "Living Room" toggle
```

### Device-Specific Help

Get information about what you can do with a specific device:

```bash
hue "Living Room" help
```

### Watch for State Changes

Watch all events on the bridge:
```bash
hue --watch
```

Watch a specific device for state changes:
```bash
hue --watch "Living Room"
```

Execute a command when events occur:
```bash
hue --watch "Living Room" --exec 'jq -r ".on.on" | xargs -I {} echo "Light is: {}"'
```

The event data (as JSON) is piped to stdin of the executed command.

### Examples

**Monitor all bridge events and extract device IDs:**
```bash
hue --watch --exec 'jq -r ".id"'
```

**Watch a switch and trigger an action:**
```bash
hue --watch "Dimmer Switch" --exec './notify.sh'
```

**Check if heating is on:**
```bash
hue --watch Heating --exec 'jq -r ".on.on" | xargs -I {} echo "Heating is: {}"'
```

## Library Usage

Add to your `Cargo.toml`:

```toml
[dependencies]
openhue = { path = "../openhue" }
tokio = { version = "1.0", features = ["full"] }
futures-util = "0.3"
```

### Basic Example

```rust
use openhue::{HueClient, Result};

#[tokio::main]
async fn main() -> Result<()> {
    // Connect to bridge
    let client = HueClient::new("192.168.1.100", "your-api-key")?;
    
    // Get all lights
    let lights = client.client().light_get().await?;
    
    for light in lights.into_inner().data {
        println!("{}: {:?}", light.metadata.name, light.on);
    }
    
    Ok(())
}
```

### Authentication

```rust
use openhue::HueClient;

#[tokio::main]
async fn main() -> openhue::Result<()> {
    // Discover bridges
    let bridges = HueClient::discover().await?;
    
    // Authenticate (user must press bridge button first)
    let api_key = HueClient::authenticate(
        &bridges[0],
        "my-app",
        "instance-1"
    ).await?;
    
    println!("API Key: {}", api_key);
    Ok(())
}
```

### Stream Events

Watch all events:
```rust
use openhue::HueClient;
use futures_util::StreamExt;

#[tokio::main]
async fn main() -> openhue::Result<()> {
    let mut stream = HueClient::watch("192.168.1.100", "your-api-key").await?;
    
    while let Some(event) = stream.next().await {
        println!("Event: {}", serde_json::to_string_pretty(&event).unwrap());
    }
    
    Ok(())
}
```

Watch a specific device:
```rust
use openhue::HueClient;
use futures_util::StreamExt;

#[tokio::main]
async fn main() -> openhue::Result<()> {
    let mut stream = HueClient::watch_device(
        "192.168.1.100",
        "your-api-key",
        "light-id-here"
    ).await?;
    
    while let Some(event) = stream.next().await {
        println!("Device changed: {}", serde_json::to_string_pretty(&event).unwrap());
    }
    
    Ok(())
}
```

## Configuration

The CLI stores configuration in `~/.hue.toml`:

```toml
[bridge]
address = "192.168.1.100"
api_key = "your-generated-api-key"
```

## Requirements

- Rust 1.70 or later
- A Philips Hue Bridge (v2 API support)
- Network access to the bridge

## License

rust-openhue is distributed under the Apache License 2.0.
