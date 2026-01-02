use clap::Parser;
use openhue::{HueClient, Result};
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Parser)]
#[command(name = "hue")]
#[command(about = "Control your Philips Hue devices", long_about = None)]
struct Cli {
    /// Authenticate with a Hue bridge
    #[arg(long)]
    authenticate: bool,

    /// Show detailed device information
    #[arg(long)]
    detail: bool,

    /// Watch for state changes (omit device to watch all events)
    #[arg(long)]
    watch: bool,

    /// External executable to call with event data (for --watch)
    #[arg(long)]
    exec: Option<String>,

    /// Device name
    device: Option<String>,

    /// Action to perform on device (on, off, toggle, help)
    action: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct Config {
    bridge: Bridge,
}

#[derive(Deserialize, Serialize)]
struct Bridge {
    address: String,
    api_key: String,
}

#[derive(Debug)]
struct Device {
    name: String,
    light_id: Option<String>,
    product_name: String,
    model_id: String,
    manufacturer: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Handle authenticate flag
    if cli.authenticate {
        authenticate().await?;
        return Ok(());
    }

    // Load config from ~/.hue.toml
    let home_dir = std::env::var("HOME").expect("HOME environment variable not set");
    let config_path = format!("{}/.hue.toml", home_dir);

    let config_str = fs::read_to_string(&config_path)
        .unwrap_or_else(|_| panic!("Failed to read config file at {}", config_path));
    let config: Config = toml::from_str(&config_str)
        .unwrap_or_else(|e| panic!("Failed to parse {}: {}", config_path, e));

    // Connect to bridge
    let client = HueClient::new(&config.bridge.address, &config.bridge.api_key)?;
    let bridge_address = config.bridge.address.clone();

    // Handle watch mode
    if cli.watch {
        if let Some(device_name) = cli.device {
            // Watch specific device
            watch_device(
                &config.bridge.address,
                &config.bridge.api_key,
                &device_name,
                cli.exec,
            )
            .await?;
        } else {
            // Watch all events
            watch_all(&config.bridge.address, &config.bridge.api_key, cli.exec).await?;
        }
        return Ok(());
    }

    match (cli.device, cli.action) {
        (None, None) => {
            // No arguments - list all devices
            list_devices(&client, &bridge_address).await?;
        }
        (Some(device_name), None) => {
            // Device name only - show device status
            show_device_status(&client, &bridge_address, &device_name, cli.detail).await?;
        }
        (Some(device_name), Some(action)) => {
            // Check for help action
            if action.eq_ignore_ascii_case("help") {
                show_device_help(&client, &bridge_address, &device_name).await?;
            } else {
                // Device name and action - perform action
                perform_action(&client, &bridge_address, &device_name, &action).await?;
            }
        }
        (None, Some(_)) => {
            eprintln!("Error: action provided without device name");
            std::process::exit(1);
        }
    }

    Ok(())
}

async fn list_devices(client: &HueClient, bridge_address: &str) -> Result<()> {
    let devices = get_all_devices(client, bridge_address).await?;

    for device in devices {
        println!("{}", device.name);
    }

    Ok(())
}

async fn show_device_status(
    client: &HueClient,
    bridge_address: &str,
    device_name: &str,
    detail: bool,
) -> Result<()> {
    let device = find_device(client, bridge_address, device_name).await?;

    if let Some(light_id) = &device.light_id {
        let light = client.client().get_light(light_id).await?;
        let data = light.into_inner();

        if let Some(light_data) = data.data.first() {
            let is_on = light_data.on.as_ref().and_then(|on| on.on).unwrap_or(false);

            if detail {
                println!("Status: {}", if is_on { "on" } else { "off" });

                if let Some(mode) = &light_data.mode {
                    println!("Mode: {}", mode);
                }

                if let Some(dynamics) = &light_data.dynamics {
                    if let Some(status) = &dynamics.status {
                        println!("Dynamics Status: {}", status);
                    }
                }

                // alert is a Map, not an Option
                if !light_data.alert.is_empty() {
                    if let Some(action_values) = light_data.alert.get("action_values") {
                        println!("Alert Actions: {}", action_values);
                    }
                }

                if let Some(signaling) = &light_data.signaling {
                    if !signaling.signal_values.is_empty() {
                        println!("Signaling: {:?}", signaling.signal_values);
                    }
                }
            } else {
                println!("{}", if is_on { "on" } else { "off" });
            }
        }
    } else {
        println!("no-light");
    }

    Ok(())
}

async fn show_device_help(
    client: &HueClient,
    bridge_address: &str,
    device_name: &str,
) -> Result<()> {
    let device = find_device(client, bridge_address, device_name).await?;

    println!("Device: {}", device.name);
    println!("  Product: {}", device.product_name);
    println!("  Model: {}", device.model_id);
    println!("  Manufacturer: {}", device.manufacturer);
    println!();

    if device.light_id.is_some() {
        println!("Available actions:");
        println!("  on      - Turn the device on");
        println!("  off     - Turn the device off");
        println!("  toggle  - Toggle the device on/off");
        println!();
        println!("Examples:");
        println!("  hue \"{}\" on", device.name);
        println!("  hue \"{}\" off", device.name);
        println!("  hue \"{}\" toggle", device.name);
    } else {
        println!("This device does not have controllable light services.");
    }

    Ok(())
}

async fn perform_action(
    client: &HueClient,
    bridge_address: &str,
    device_name: &str,
    action: &str,
) -> Result<()> {
    let device = find_device(client, bridge_address, device_name).await?;

    let light_id = device
        .light_id
        .as_ref()
        .ok_or_else(|| openhue::Error::InvalidResponse)?;

    match action.to_lowercase().as_str() {
        "on" => {
            set_light_state(client, light_id, true).await?;
        }
        "off" => {
            set_light_state(client, light_id, false).await?;
        }
        "toggle" => {
            toggle_light(client, light_id).await?;
        }
        _ => {
            eprintln!("error: unknown action '{}'", action);
            eprintln!("available actions: on, off, toggle");
            std::process::exit(1);
        }
    }

    Ok(())
}

async fn get_all_devices(client: &HueClient, bridge_address: &str) -> Result<Vec<Device>> {
    let url = format!("https://{}/clip/v2/resource/device", bridge_address);
    let response = client.client().client().get(&url).send().await?;

    let json: serde_json::Value = response.json().await?;
    let mut devices = Vec::new();

    if let Some(data) = json.get("data").and_then(|v| v.as_array()) {
        for device in data {
            let name = device
                .get("metadata")
                .and_then(|m| m.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or("Unknown")
                .to_string();

            let product_data = device.get("product_data");
            let product_name = product_data
                .and_then(|p| p.get("product_name"))
                .and_then(|p| p.as_str())
                .unwrap_or("Unknown")
                .to_string();

            let model_id = product_data
                .and_then(|p| p.get("model_id"))
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown")
                .to_string();

            let manufacturer = product_data
                .and_then(|p| p.get("manufacturer_name"))
                .and_then(|m| m.as_str())
                .unwrap_or("Unknown")
                .to_string();

            // Find light service
            let light_id = device
                .get("services")
                .and_then(|s| s.as_array())
                .and_then(|services| {
                    services.iter().find(|service| {
                        service.get("rtype").and_then(|r| r.as_str()) == Some("light")
                    })
                })
                .and_then(|service| service.get("rid"))
                .and_then(|rid| rid.as_str())
                .map(|s| s.to_string());

            devices.push(Device {
                name,
                light_id,
                product_name,
                model_id,
                manufacturer,
            });
        }
    }

    Ok(devices)
}

async fn find_device(
    client: &HueClient,
    bridge_address: &str,
    device_name: &str,
) -> Result<Device> {
    let devices = get_all_devices(client, bridge_address).await?;

    // Try exact match first
    if let Some(device) = devices
        .iter()
        .find(|d| d.name.eq_ignore_ascii_case(device_name))
    {
        return Ok(Device {
            name: device.name.clone(),
            light_id: device.light_id.clone(),
            product_name: device.product_name.clone(),
            model_id: device.model_id.clone(),
            manufacturer: device.manufacturer.clone(),
        });
    }

    // Try partial match
    if let Some(device) = devices
        .iter()
        .find(|d| d.name.to_lowercase().contains(&device_name.to_lowercase()))
    {
        return Ok(Device {
            name: device.name.clone(),
            light_id: device.light_id.clone(),
            product_name: device.product_name.clone(),
            model_id: device.model_id.clone(),
            manufacturer: device.manufacturer.clone(),
        });
    }

    println!("Device '{}' not found", device_name);
    println!();
    println!("Available devices:");
    for device in devices {
        println!("  - {}", device.name);
    }

    Err(openhue::Error::InvalidResponse)
}

async fn set_light_state(client: &HueClient, light_id: &str, on: bool) -> Result<()> {
    let update = openhue::types::LightPut {
        type_: None,
        on: Some(openhue::types::On { on: Some(on) }),
        dimming: None,
        dimming_delta: None,
        color_temperature: None,
        color_temperature_delta: None,
        color: None,
        dynamics: None,
        alert: None,
        signaling: None,
        mode: None,
        gradient: None,
        effects: None,
        timed_effects: None,
        powerup: None,
    };

    client.client().update_light(light_id, &update).await?;
    Ok(())
}

async fn toggle_light(client: &HueClient, light_id: &str) -> Result<()> {
    // Get current state
    let light = client.client().get_light(light_id).await?;
    let data = light.into_inner();

    let current_state = data
        .data
        .first()
        .and_then(|d| d.on.as_ref())
        .and_then(|on| on.on)
        .unwrap_or(false);

    // Toggle to opposite state
    set_light_state(client, light_id, !current_state).await
}

async fn authenticate() -> Result<()> {
    use std::io::{self, Write};

    println!("Discovering Hue bridges on the network...");
    let bridges = HueClient::discover().await?;

    if bridges.is_empty() {
        eprintln!("No Hue bridges found on the network");
        return Ok(());
    }

    println!("Found bridges:");
    for bridge in &bridges {
        println!("  {}", bridge);
    }

    // Use the first bridge
    let bridge_ip = &bridges[0];
    println!("\nUsing bridge at {}", bridge_ip);

    // Prompt user to press the link button
    println!("\nPress the link button on your Hue bridge, then press Enter...");
    print!("Waiting for button press... ");
    io::stdout().flush().unwrap();

    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();

    println!("Authenticating...");

    match HueClient::authenticate(bridge_ip, "openhue-cli", "hue-cli").await {
        Ok(app_key) => {
            println!("Authentication successful!\n");

            // Save to ~/.hue.toml
            let home_dir = std::env::var("HOME").expect("HOME environment variable not set");
            let config_path = format!("{}/.hue.toml", home_dir);

            // Load existing config if it exists, otherwise create new one
            let mut config = if std::path::Path::new(&config_path).exists() {
                let existing_config = fs::read_to_string(&config_path).unwrap_or_else(|e| {
                    panic!("Failed to read existing config at {}: {}", config_path, e)
                });
                toml::from_str::<Config>(&existing_config).unwrap_or_else(|e| {
                    panic!("Failed to parse existing config at {}: {}", config_path, e)
                })
            } else {
                Config {
                    bridge: Bridge {
                        address: String::new(),
                        api_key: String::new(),
                    },
                }
            };

            // Update bridge settings
            config.bridge.address = bridge_ip.to_string();
            config.bridge.api_key = app_key.clone();

            // Serialize and write back
            let config_content = toml::to_string(&config)
                .unwrap_or_else(|e| panic!("Failed to serialize config: {}", e));

            fs::write(&config_path, config_content)
                .unwrap_or_else(|e| panic!("Failed to write config to {}: {}", config_path, e));

            println!("Configuration saved to {}", config_path);
            println!("  Bridge: {}", bridge_ip);
            println!("  API Key: {}", app_key);
            println!("\nYou can now use the hue command to control your devices!");
        }
        Err(e) => {
            eprintln!("Authentication failed: {}", e);
            eprintln!("\nMake sure you pressed the link button on the bridge!");
            eprintln!("The button needs to be pressed within 30 seconds of running this command.");
            std::process::exit(1);
        }
    }

    Ok(())
}

async fn watch_device(
    bridge_address: &str,
    api_key: &str,
    device_name: &str,
    exec_command: Option<String>,
) -> Result<()> {
    use futures_util::StreamExt;
    use std::io::Write;
    use std::process::{Command, Stdio};

    // First, find the device to get its light_id
    let client = HueClient::new(bridge_address, api_key)?;
    let device = find_device(&client, bridge_address, device_name).await?;

    let light_id = device.light_id.ok_or_else(|| {
        eprintln!(
            "Device '{}' does not have a controllable light",
            device_name
        );
        openhue::Error::InvalidResponse
    })?;

    println!("Watching device: {}", device.name);
    println!("Light ID: {}", light_id);
    if let Some(ref cmd) = exec_command {
        println!("Executing: {} (with event data on stdin)", cmd);
    }
    println!("Press Ctrl+C to stop\n");

    // Get stream of events for this device
    let mut stream = HueClient::watch_device(bridge_address, api_key, &light_id).await?;

    // Process each event from the stream
    while let Some(event) = stream.next().await {
        let event_json = serde_json::to_string_pretty(&event).unwrap_or_else(|_| event.to_string());

        if let Some(ref cmd) = exec_command {
            // Execute external command with event data on stdin
            if let Ok(mut child) = Command::new("sh")
                .arg("-c")
                .arg(cmd)
                .stdin(Stdio::piped())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(event_json.as_bytes());
                }
                let _ = child.wait();
            }
        } else {
            // Just print to stdout
            println!("{}", event_json);
            println!();
        }
    }

    Ok(())
}

async fn watch_all(
    bridge_address: &str,
    api_key: &str,
    exec_command: Option<String>,
) -> Result<()> {
    use futures_util::StreamExt;
    use std::io::Write;
    use std::process::{Command, Stdio};

    println!("Watching all events on bridge: {}", bridge_address);
    if let Some(ref cmd) = exec_command {
        println!("Executing: {} (with event data on stdin)", cmd);
    }
    println!("Press Ctrl+C to stop\n");

    // Get stream of all events from the bridge
    let mut stream = HueClient::watch(bridge_address, api_key).await?;

    // Process each event from the stream
    while let Some(event) = stream.next().await {
        let event_json = serde_json::to_string_pretty(&event).unwrap_or_else(|_| event.to_string());

        if let Some(ref cmd) = exec_command {
            // Execute external command with event data on stdin
            if let Ok(mut child) = Command::new("sh")
                .arg("-c")
                .arg(cmd)
                .stdin(Stdio::piped())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(event_json.as_bytes());
                }
                let _ = child.wait();
            }
        } else {
            // Just print to stdout
            println!("{}", event_json);
            println!();
        }
    }

    Ok(())
}
