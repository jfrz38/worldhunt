use std::{env, process::ExitCode};

use worldhunt::infrastructure::language::Language;

const HELP: &str = "WorldHunt: an offline hot-and-cold geography guessing game\n\nUsage: worldhunt [--lang en|es]\n\nOptions:\n  --lang en|es    Initial language (default: en)\n  -h, --help      Show this help\n  -V, --version   Show the version";

fn main() -> std::io::Result<ExitCode> {
    let mut arguments = env::args().skip(1);
    let mut language = Language::En;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(ExitCode::SUCCESS);
            }
            "-V" | "--version" => {
                println!("worldhunt {}", env!("CARGO_PKG_VERSION"));
                return Ok(ExitCode::SUCCESS);
            }
            "--lang" => {
                let Some(value) = arguments.next() else {
                    eprintln!("worldhunt: --lang requires en or es");
                    return Ok(ExitCode::from(2));
                };
                let Some(selected) = Language::parse(&value) else {
                    eprintln!("worldhunt: unsupported language: {value}. Choose en or es.");
                    return Ok(ExitCode::from(2));
                };
                language = selected;
            }
            _ => {
                eprintln!(
                    "worldhunt: unknown argument: {argument}\nTry 'worldhunt --help' for more information."
                );
                return Ok(ExitCode::from(2));
            }
        }
    }
    let world_data = worldhunt::infrastructure::world_data::WorldData::decode_embedded()
        .map_err(std::io::Error::other)?;
    let mut selector = worldhunt::infrastructure::random::RandomTargetSelector::new();
    worldhunt::infrastructure::tui::run_with_language(
        &world_data,
        &world_data,
        &mut selector,
        language,
    )?;
    Ok(ExitCode::SUCCESS)
}
