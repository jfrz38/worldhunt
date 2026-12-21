use std::process::Command;
use worldhunt::infrastructure::{random::RandomTargetSelector, tui, world_data::WorldData};

#[test]
fn production_wiring_decodes_the_embedded_asset_and_renders_an_initial_frame() {
    let world_data = WorldData::decode_embedded().expect("embedded world data is valid");
    let mut selector = RandomTargetSelector::seeded(7);

    tui::render_initial_frame(&world_data, &world_data, &mut selector, 100, 30)
        .expect("initial frame renders without a TTY");
}

#[test]
fn cli_documents_and_validates_initial_language_before_opening_terminal() {
    let binary = env!("CARGO_BIN_EXE_worldhunt");
    let help = Command::new(binary)
        .arg("--help")
        .output()
        .expect("binary runs");
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--lang en|es"));

    for args in [vec!["--lang"], vec!["--lang", "fr"]] {
        let output = Command::new(binary)
            .args(args)
            .output()
            .expect("binary runs");
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("en or es"));
    }
}
