use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use crate::{
    domain::{
        CountryId, GuessClue, GuessInput, Proximity,
        ports::{CountryCatalog, CountryProximity, TargetSelector},
    },
    infrastructure::tui::{EventAction, app::TuiApp, input, map::Map},
};

struct Catalog;

impl CountryCatalog for Catalog {
    fn playable(&self) -> &[CountryId] {
        static COUNTRIES: [CountryId; 4] = [
            CountryId::new(0),
            CountryId::new(1),
            CountryId::new(2),
            CountryId::new(3),
        ];
        &COUNTRIES
    }

    fn name(&self, country: CountryId) -> Option<&str> {
        match country.value() {
            0 => Some("France"),
            1 => Some("Spain"),
            2 => Some("Guinea-Bissau"),
            3 => Some("Timor-Leste"),
            _ => None,
        }
    }

    fn search(&self, input: &GuessInput, _: usize) -> Vec<CountryId> {
        (input.as_str() == "Sp")
            .then_some(CountryId::new(1))
            .into_iter()
            .collect()
    }

    fn suggestions(
        &self,
        input: &GuessInput,
        _: usize,
    ) -> Vec<crate::domain::ports::CountrySuggestion> {
        match input.as_str() {
            "/" | "/h" => vec![crate::domain::ports::CountrySuggestion {
                country: CountryId::new(0),
                completion: "France".to_owned(),
            }],
            "Sp" => vec![crate::domain::ports::CountrySuggestion {
                country: CountryId::new(1),
                completion: "Spain".to_owned(),
            }],
            "Mo" => vec![
                crate::domain::ports::CountrySuggestion {
                    country: CountryId::new(0),
                    completion: "Moldova".to_owned(),
                },
                crate::domain::ports::CountrySuggestion {
                    country: CountryId::new(1),
                    completion: "Monaco".to_owned(),
                },
                crate::domain::ports::CountrySuggestion {
                    country: CountryId::new(0),
                    completion: "Mongolia".to_owned(),
                },
            ],
            _ => Vec::new(),
        }
    }

    fn resolve(&self, input: &GuessInput) -> Option<CountryId> {
        match input.as_str() {
            "France" => Some(CountryId::new(0)),
            "Spain" => Some(CountryId::new(1)),
            "Guinea-Bissau" => Some(CountryId::new(2)),
            "Timor-Leste" => Some(CountryId::new(3)),
            _ => None,
        }
    }
}

struct ProximityPort;

impl CountryProximity for ProximityPort {
    fn between(&self, _: CountryId, _: CountryId) -> Option<Proximity> {
        Some(Proximity::new(0, true))
    }
}

struct Selector(CountryId);

impl TargetSelector for Selector {
    fn select(&mut self, _: &[CountryId]) -> CountryId {
        self.0
    }
}

fn app<'a>(selector: &'a mut Selector) -> TuiApp<'a, Catalog, ProximityPort, Selector> {
    TuiApp::new(&Catalog, &ProximityPort, selector).expect("game starts")
}

#[test]
fn accepted_guess_clears_the_input_and_is_shown_in_history() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    for character in "Spain".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);

    assert!(app.input.is_empty());
    assert_eq!(app.game.guesses().len(), 1);
    assert!(app.message.is_none());
}

#[test]
fn hyphen_starts_zooming_only_with_an_empty_input() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");
    let (_, _, zoom) = map.camera();

    app.handle(EventAction::ZoomOutOrInsertHyphen, &mut map);
    assert!(map.camera().2 < zoom);

    app.handle(
        EventAction::Input(input::InputAction::Insert('G')),
        &mut map,
    );
    app.handle(EventAction::ZoomOutOrInsertHyphen, &mut map);
    assert_eq!(app.input, "G-");
}

#[test]
fn canonical_hyphenated_country_names_can_be_entered_and_submitted() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    for name in ["Guinea-Bissau", "Timor-Leste"] {
        for character in name.chars() {
            let action = if character == '-' {
                EventAction::ZoomOutOrInsertHyphen
            } else {
                EventAction::Input(input::InputAction::Insert(character))
            };
            app.handle(action, &mut map);
        }
        app.handle(EventAction::Input(input::InputAction::Submit), &mut map);
    }

    assert_eq!(app.game.guesses().len(), 2);
    assert!(app.input.is_empty());
}

#[test]
fn tab_selects_the_first_suggestion() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    for character in "Sp".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Complete), &mut map);

    assert_eq!(app.input, "Sp");
    assert_eq!(app.selected_suggestion, Some(0));
}

#[test]
fn tab_completion_clears_a_previous_recoverable_message() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    app.handle(
        EventAction::Input(input::InputAction::Insert('X')),
        &mut map,
    );
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);
    app.handle(EventAction::Input(input::InputAction::Backspace), &mut map);
    for character in "Sp".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Complete), &mut map);
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);

    assert_eq!(app.input, "Spain");
    assert!(app.message.is_none());
}

#[test]
fn render_shows_suggestions_next_to_the_input() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let map = Map::load().expect("embedded map is valid");
    let mut input_map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).expect("test terminal starts");

    for character in "Sp".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut input_map,
        );
    }
    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    let input_row = terminal_row(&terminal, 25);
    let status_row = terminal_row(&terminal, 28);
    assert!(input_row.contains("Sp | Tab: Spain"));
    assert!(!status_row.contains("Tab:"));
}

#[test]
fn tab_completes_the_matching_short_alias() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    for character in "Mo".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Complete), &mut map);
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);

    assert_eq!(app.input, "Moldova");
}

#[test]
fn tab_cycles_suggestions_and_enter_completes_the_selected_one() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    for character in "Mo".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Complete), &mut map);
    app.handle(EventAction::Input(input::InputAction::Complete), &mut map);
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);

    assert_eq!(app.input, "Monaco");
    assert!(app.selected_suggestion.is_none());
    assert!(app.game.guesses().is_empty());
}

#[test]
fn suggestions_hide_countries_already_guessed() {
    let mut selector = Selector(CountryId::new(3));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    for character in "France".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);
    for character in "Mo".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }

    assert_eq!(app.suggestions(), ["Monaco"]);
}

#[test]
fn selected_suggestion_uses_inverse_video() {
    use ratatui::style::Modifier;

    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let map = Map::load().expect("embedded map is valid");
    let mut input_map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).expect("test terminal starts");

    for character in "Mo".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut input_map,
        );
    }
    app.handle(
        EventAction::Input(input::InputAction::Complete),
        &mut input_map,
    );
    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    assert!(terminal_row(&terminal, 25).contains("Mo | Tab: Moldova | Monaco | Mongolia"));
    assert!(
        terminal.backend().buffer()[(11, 25)]
            .style()
            .add_modifier
            .contains(Modifier::REVERSED)
    );
}

#[test]
fn selected_suggestion_remains_visible_when_the_list_is_truncated() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    app.input = "Mo".to_owned();
    app.selected_suggestion = Some(2);

    let suggestions = app.visible_suggestions(8);

    assert_eq!(
        suggestions
            .iter()
            .map(|(_, suggestion)| suggestion.as_str())
            .collect::<Vec<_>>(),
        ["Mongolia"]
    );
}

#[test]
fn slash_shows_commands_instead_of_country_suggestions() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).expect("test terminal starts");

    app.handle(
        EventAction::Input(input::InputAction::Insert('/')),
        &mut map,
    );
    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    assert_eq!(app.suggestions(), ["/hint", "/surrender"]);
    assert!(terminal_row(&terminal, 25).contains("/ | Tab: /hint | /surrender"));
    assert!(!terminal_row(&terminal, 25).contains("France"));
}

#[test]
fn command_suggestions_match_the_typed_prefix_only() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    for (query, expected) in [
        ("/h", vec!["/hint"]),
        ("/S", vec!["/surrender"]),
        ("/unknown", vec![]),
    ] {
        app.input.clear();
        for character in query.chars() {
            app.handle(
                EventAction::Input(input::InputAction::Insert(character)),
                &mut map,
            );
        }
        assert_eq!(app.suggestions(), expected);
    }
}

#[test]
fn tab_cycles_commands_and_enter_completes_then_submits_the_selected_one() {
    let mut selector = Selector(CountryId::new(1));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    app.handle(
        EventAction::Input(input::InputAction::Insert('/')),
        &mut map,
    );
    app.handle(EventAction::Input(input::InputAction::Complete), &mut map);
    app.handle(EventAction::Input(input::InputAction::Complete), &mut map);
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);

    assert_eq!(app.input, "/surrender");
    assert!(!app.surrendered);
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);
    assert!(app.surrendered);
    assert!(app.game.guesses().is_empty());
}

#[test]
fn keeps_the_selected_suggestion_in_its_original_position_when_all_fit() {
    use ratatui::style::Modifier;

    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let map = Map::load().expect("embedded map is valid");
    let mut input_map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).expect("test terminal starts");

    for character in "Mo".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut input_map,
        );
    }
    for _ in 0..3 {
        app.handle(
            EventAction::Input(input::InputAction::Complete),
            &mut input_map,
        );
    }
    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    assert!(terminal_row(&terminal, 25).contains("Mo | Tab: Moldova | Monaco | Mongolia"));
    assert!(
        terminal.backend().buffer()[(30, 25)]
            .style()
            .add_modifier
            .contains(Modifier::REVERSED)
    );
}

#[test]
fn measures_terminal_display_width_instead_of_character_count() {
    assert_eq!(super::display_width("A界"), 3);
}

#[test]
fn status_uses_one_content_row_when_its_message_fits() {
    assert_eq!(super::status_height("Enter: submit", 48), 3);
}

#[test]
fn status_uses_two_content_rows_when_its_message_wraps() {
    assert_eq!(
        super::status_height(
            "Surrendered. The target was Spain. Press N for a new game or Esc to quit.",
            48,
        ),
        4
    );
}

#[test]
fn status_shows_how_to_discover_commands_at_the_minimum_size() {
    let mut selector = Selector(CountryId::new(0));
    let app = app(&mut selector);
    let map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(48, 20)).expect("test terminal starts");

    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    let status = format!(
        "{}{}",
        terminal_row(&terminal, 17),
        terminal_row(&terminal, 18)
    );
    assert!(status.contains("Type / for commands"));
    assert!(status.contains("Esc: quit"));
}

#[test]
fn status_explains_that_enter_completes_a_selected_suggestion() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let map = Map::load().expect("embedded map is valid");
    let mut input_map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).expect("test terminal starts");

    for character in "Mo".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut input_map,
        );
    }
    app.handle(
        EventAction::Input(input::InputAction::Complete),
        &mut input_map,
    );
    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    assert!(terminal_row(&terminal, 28).contains("Enter: complete selection"));
}

#[test]
fn render_prioritizes_recoverable_messages_over_suggestions() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let map = Map::load().expect("embedded map is valid");
    let mut input_map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).expect("test terminal starts");

    for character in "Sp".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut input_map,
        );
    }
    app.message = Some("Unknown country.".to_owned());
    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    let content = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(content.contains("Unknown country."));
    assert!(!content.contains("Tab: Spain"));
}

#[test]
fn hint_reveals_one_more_target_letter_without_an_attempt() {
    let mut selector = Selector(CountryId::new(1));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    for character in "/hint".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);

    assert_eq!(app.message.as_deref(), Some("Hint: S____"));
    assert!(app.game.guesses().is_empty());
}

#[test]
fn surrender_reveals_the_target_and_allows_a_new_game() {
    let mut selector = Selector(CountryId::new(1));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    for character in "/surrender".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);

    assert!(app.surrendered);
    assert!(
        app.message
            .as_deref()
            .is_some_and(|message| message.contains("Spain"))
    );
    assert!(app.game.guesses().is_empty());

    app.handle(
        EventAction::Input(input::InputAction::Insert('n')),
        &mut map,
    );
    assert!(!app.surrendered);
    assert!(app.message.is_none());
}

#[test]
fn surrender_highlights_the_target_in_the_map_without_recording_a_guess() {
    let mut selector = Selector(CountryId::new(1));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    for character in "/surrender".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);

    let guesses = app.rendered_guesses_for_map();

    assert!(app.game.guesses().is_empty());
    assert!(guesses.iter().any(|guess| {
        guess.country() == CountryId::new(1) && guess.clue() == GuessClue::Target
    }));
}

#[test]
fn status_keeps_a_surrender_message_visible_at_the_minimum_size() {
    let mut selector = Selector(CountryId::new(1));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(48, 20)).expect("test terminal starts");

    for character in "/surrender".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);
    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    let status = format!(
        "{}{}",
        terminal_row(&terminal, 17),
        terminal_row(&terminal, 18)
    );
    assert!(status.contains("Surrendered. The target was Spain."));
    assert!(status.contains("Esc to quit."));
}

#[test]
fn accepted_guess_centers_the_map_without_changing_its_zoom() {
    let mut selector = Selector(CountryId::new(1));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");
    let (center_x, center_y, zoom) = map.camera();

    for character in "France".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);

    let (new_center_x, new_center_y, new_zoom) = map.camera();
    assert_eq!(new_zoom, zoom);
    assert_ne!((new_center_x, new_center_y), (center_x, center_y));
}

#[test]
fn unknown_input_is_recoverable_and_preserves_editable_text() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    app.handle(
        EventAction::Input(input::InputAction::Insert('X')),
        &mut map,
    );
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);

    assert_eq!(app.input, "X");
    assert_eq!(
        app.message.as_deref(),
        Some("Unknown country. Try a canonical name or known alias.")
    );
    assert!(app.game.guesses().is_empty());
}

#[test]
fn winning_game_allows_n_to_start_a_fresh_game() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");

    for character in "France".chars() {
        app.handle(
            EventAction::Input(input::InputAction::Insert(character)),
            &mut map,
        );
    }
    app.handle(EventAction::Input(input::InputAction::Submit), &mut map);
    app.handle(
        EventAction::Input(input::InputAction::Insert('n')),
        &mut map,
    );

    assert!(app.game.guesses().is_empty());
    assert!(app.message.is_none());
}

#[test]
fn wide_frame_contains_history_and_input() {
    let mut selector = Selector(CountryId::new(0));
    let app = app(&mut selector);
    let map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).expect("test terminal starts");

    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    let buffer = terminal.backend().buffer();
    let content = buffer
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(content.contains("Attempts (0)"));
    assert!(content.contains("Guess a country"));
    assert!(content.contains("Enter: submit"));
    assert_eq!(
        input::action_for(KeyCode::Char('q')),
        Some(input::InputAction::Insert('q'))
    );
}

#[test]
fn render_shows_the_application_version_in_the_bottom_right_corner() {
    let mut selector = Selector(CountryId::new(0));
    let app = app(&mut selector);
    let map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).expect("test terminal starts");

    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    assert!(terminal_row(&terminal, 29).contains(concat!("v", env!("CARGO_PKG_VERSION"))));
}

#[test]
fn narrow_frame_stacks_the_map_history_and_input() {
    let mut selector = Selector(CountryId::new(0));
    let app = app(&mut selector);
    let map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(70, 24)).expect("test terminal starts");

    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    let content = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(content.contains("Attempts (0)"));
    assert!(content.contains("Guess a country"));
}

#[test]
fn too_small_frame_explains_how_to_recover() {
    let mut selector = Selector(CountryId::new(0));
    let app = app(&mut selector);
    let map = Map::load().expect("embedded map is valid");
    let mut terminal = Terminal::new(TestBackend::new(47, 19)).expect("test terminal starts");

    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("frame renders");

    let content = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(content.contains("Resize terminal"));
}

#[test]
fn resize_redraws_all_supported_boundary_sizes_without_changing_game_state() {
    let mut selector = Selector(CountryId::new(0));
    let mut app = app(&mut selector);
    let mut map = Map::load().expect("embedded map is valid");
    app.handle(
        EventAction::Input(input::InputAction::Insert('S')),
        &mut map,
    );
    app.handle(
        EventAction::Input(input::InputAction::Insert('p')),
        &mut map,
    );

    for (width, height) in [
        (1, 1),
        (47, 20),
        (48, 19),
        (48, 20),
        (89, 30),
        (90, 30),
        (200, 60),
    ] {
        let mut terminal =
            Terminal::new(TestBackend::new(width, height)).expect("test terminal starts");
        terminal
            .draw(|frame| app.render(frame, &map))
            .expect("resize frame renders without panic");
        app.handle(EventAction::Redraw, &mut map);
    }

    assert_eq!(app.input, "Sp");
    assert!(app.game.guesses().is_empty());
    assert_eq!(app.selected_suggestion, None);
}

fn terminal_row(terminal: &Terminal<TestBackend>, row: u16) -> String {
    (0..terminal.backend().buffer().area().width)
        .map(|column| terminal.backend().buffer()[(column, row)].symbol())
        .collect()
}
