use phistudio_plugins::{create_plugin_template, inspect_external_package, pack_external_package};
use std::path::Path;

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["docs"] => {
            let status = std::process::Command::new("cargo")
                .args(["doc", "--no-deps", "--manifest-path"])
                .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../phistudio-sdk/Cargo.toml"))
                .status()
                .map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("SDK documentation build failed".into());
            }
        }
        ["check", source, version] => {
            let info = inspect_external_package(Path::new(source))?;
            let manifest: phistudio_sdk::Manifest =
                serde_json::from_value(info["manifest"].clone()).map_err(|e| e.to_string())?;
            let version = phistudio_sdk::Version::parse(version).map_err(|e| e.to_string())?;
            if !manifest.minimum_editor.matches(&version) {
                return Err(format!("Requires editor {}", manifest.minimum_editor));
            }
            println!("{} supports editor {version}", manifest.id);
        }
        ["new", destination, id] => {
            let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../phistudio-sdk");
            create_plugin_template(Path::new(destination), id, &sdk)?;
            println!("Created {destination}");
        }
        [command, source] if matches!(*command, "validate" | "inspect") => {
            let info = inspect_external_package(Path::new(source))?;
            if *command == "inspect" {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&info).map_err(|e| e.to_string())?
                );
            } else {
                println!(
                    "Valid package: {} {}",
                    info["manifest"]["id"].as_str().unwrap_or(""),
                    info["manifest"]["version"].as_str().unwrap_or("")
                );
            }
        }
        ["pack", source, destination] => {
            pack_external_package(Path::new(source), Path::new(destination))?;
            println!("Created {destination}");
        }
        ["--help"] | ["-h"] | [] => println!(
            "phistudio-plugin docs\nphistudio-plugin check <directory-or-zip> <editor-version>\nphistudio-plugin new <directory> <id>\nphistudio-plugin validate <directory-or-zip>\nphistudio-plugin inspect <directory-or-zip>\nphistudio-plugin pack <directory-or-zip> <output.zip>"
        ),
        _ => return Err("Unknown arguments; use --help".into()),
    }
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
