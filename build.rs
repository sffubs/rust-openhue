use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let src = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let spec_path = src.join("openhue-api.yaml");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let out_file = out_dir.join("hue_client.rs");

    // Tell cargo to rerun if the spec changes
    println!("cargo:rerun-if-changed={}", spec_path.display());

    // Read and parse the OpenAPI spec
    let spec_content = fs::read_to_string(&spec_path)
        .expect("Failed to read OpenAPI spec file");
    
    let spec: openapiv3::OpenAPI = serde_yaml::from_str(&spec_content)
        .expect("Failed to parse OpenAPI spec");

    // Generate the client code
    let mut settings = progenitor::GenerationSettings::default();
    settings.with_derive("Clone");
    
    let tokens = progenitor::Generator::new(&settings)
        .generate_tokens(&spec)
        .expect("Failed to generate code from OpenAPI spec");

    let ast = syn::parse2(tokens).expect("Failed to parse generated code");
    let content = prettyplease::unparse(&ast);

    fs::write(&out_file, content)
        .expect("Failed to write generated client file");

    println!("cargo:warning=Generated Hue client at {}", out_file.display());
}
