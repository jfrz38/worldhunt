use std::io;

use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    application::{StartGame, SubmitGuess, SubmitGuessOutcome},
    domain::{
        CountryId, Game, GameStatus, Guess, GuessClue, GuessInput,
        ports::{CountryProximity, TargetSelector},
    },
    infrastructure::language::Language,
};

use super::{
    EventAction, LocalizedCatalog,
    input::{self, InputAction},
    map::Map,
};

const MINIMUM_WIDTH: u16 = 48;
const MINIMUM_HEIGHT: u16 = 20;
const SUGGESTION_LIMIT: usize = 5;
const COMMANDS: [&str; 3] = ["/hint", "/language", "/surrender"];
const APPLICATION_VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Copy)]
enum MessageState {
    Hint,
    Surrendered,
    Won,
    EmptyInput,
    UnknownCountry,
    DuplicateGuess,
    GameCompleted,
    ProximityUnavailable,
    StartFailed,
    InvalidLanguage,
    LanguageChanged,
}

pub(super) struct TuiApp<'a, Catalog, ProximityPort, Selector> {
    catalog: &'a Catalog,
    proximity: &'a ProximityPort,
    selector: &'a mut Selector,
    game: Game,
    input: String,
    message: Option<String>,
    message_state: Option<MessageState>,
    selected_suggestion: Option<usize>,
    hint_count: usize,
    surrendered: bool,
    should_quit: bool,
    language: Language,
}

impl<'a, Catalog, ProximityPort, Selector> TuiApp<'a, Catalog, ProximityPort, Selector>
where
    Catalog: LocalizedCatalog,
    ProximityPort: CountryProximity,
    Selector: TargetSelector,
{
    pub(super) fn new(
        catalog: &'a Catalog,
        proximity: &'a ProximityPort,
        selector: &'a mut Selector,
    ) -> io::Result<Self> {
        Self::new_with_language(catalog, proximity, selector, Language::En)
    }

    pub(super) fn new_with_language(
        catalog: &'a Catalog,
        proximity: &'a ProximityPort,
        selector: &'a mut Selector,
        language: Language,
    ) -> io::Result<Self> {
        catalog.set_language(language);
        let game = StartGame::new(catalog, selector)
            .dispatch()
            .map_err(|error| io::Error::other(format!("cannot start game: {error:?}")))?;
        Ok(Self {
            catalog,
            proximity,
            selector,
            game,
            input: String::new(),
            message: None,
            message_state: None,
            selected_suggestion: None,
            hint_count: 0,
            surrendered: false,
            should_quit: false,
            language,
        })
    }

    pub(super) fn should_quit(&self) -> bool {
        self.should_quit
    }

    pub(super) fn handle(&mut self, action: EventAction, map: &mut Map) {
        match action {
            EventAction::Quit => self.should_quit = true,
            EventAction::Zoom(steps) => {
                for _ in 0..steps.unsigned_abs() {
                    if steps.is_positive() {
                        map.zoom_in();
                    } else {
                        map.zoom_out();
                    }
                }
            }
            EventAction::ZoomOutOrInsertHyphen => {
                if self.input.is_empty() {
                    map.zoom_out();
                } else {
                    self.handle_input(InputAction::Insert('-'), map);
                }
            }
            EventAction::Pan(horizontal, vertical) => map.pan(horizontal, vertical),
            EventAction::Input(action) => self.handle_input(action, map),
            EventAction::Redraw | EventAction::Wait => {}
        }
    }

    fn set_message(&mut self, state: MessageState) {
        self.message_state = Some(state);
        self.message = Some(self.message_text(state));
    }

    fn message_text(&self, state: MessageState) -> String {
        let text = |en, es| self.language.text(en, es);
        match state {
            MessageState::Hint => format!("{}: {}", text("Hint", "Pista"), self.hint_text()),
            MessageState::Surrendered => format!(
                "{} {}. {}",
                text(
                    "Surrendered. The target was",
                    "Te rendiste. El objetivo era"
                ),
                self.country_name(self.game.target()),
                text(
                    "Press N for a new game or Esc to quit.",
                    "Pulsa N para otra partida o Esc para salir."
                )
            ),
            MessageState::Won => format!(
                "{} {} {} {}. {}",
                text("You found", "Encontraste"),
                self.country_name(self.game.target()),
                text("in", "en"),
                if self.language == Language::Es {
                    format!("{} intentos", self.game.guesses().len())
                } else {
                    format!("{} attempts", self.game.guesses().len())
                },
                text(
                    "Press N for a new game or Esc to quit.",
                    "Pulsa N para otra partida o Esc para salir."
                )
            ),
            MessageState::EmptyInput => {
                text("Enter a country name.", "Escribe un país.").to_owned()
            }
            MessageState::UnknownCountry => text(
                "Unknown country. Try a canonical name or known alias.",
                "País desconocido. Prueba otro nombre o alias.",
            )
            .to_owned(),
            MessageState::DuplicateGuess => text(
                "That country has already been guessed.",
                "Ya has probado ese país.",
            )
            .to_owned(),
            MessageState::GameCompleted => text(
                "Press N for a new game or Esc to quit.",
                "Pulsa N para otra partida o Esc para salir.",
            )
            .to_owned(),
            MessageState::ProximityUnavailable => text(
                "Distance data is unavailable for that country.",
                "No hay datos de distancia para ese país.",
            )
            .to_owned(),
            MessageState::StartFailed => text(
                "Cannot start a new game.",
                "No se puede iniciar otra partida.",
            )
            .to_owned(),
            MessageState::InvalidLanguage => text(
                "Choose a language: /language en or /language es.",
                "Elige un idioma: /language en o /language es.",
            )
            .to_owned(),
            MessageState::LanguageChanged => format!(
                "{}: {}",
                text("Language", "Idioma"),
                text("English", "Español")
            ),
        }
    }

    fn switch_language(&mut self, language: Language) {
        self.language = language;
        self.catalog.set_language(language);
        self.input.clear();
        self.selected_suggestion = None;
        self.set_message(MessageState::LanguageChanged);
    }

    pub(super) fn render(&self, frame: &mut Frame, map: &Map) {
        let area = frame.area();
        if area.width < MINIMUM_WIDTH || area.height < MINIMUM_HEIGHT {
            frame.render_widget(
                Paragraph::new(self.language.text(
                    "Resize terminal to at least 48 x 20 to play WorldHunt.",
                    "Amplía la terminal a 48 x 20 como mínimo para jugar.",
                ))
                .block(Block::default().borders(Borders::ALL).title(" WorldHunt "))
                .wrap(Wrap { trim: true }),
                area,
            );
            return;
        }

        let status_message = self.status_message();
        let sections = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(8),
                Constraint::Length(3),
                Constraint::Length(status_height(&status_message, area.width)),
            ])
            .split(area);
        let content = if area.width >= 90 {
            Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(75), Constraint::Percentage(25)])
                .split(sections[0])
        } else {
            // At the minimum supported height, keep enough space for the map.
            let history_height = if area.height == MINIMUM_HEIGHT { 4 } else { 6 };
            Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(8), Constraint::Length(history_height)])
                .split(sections[0])
        };

        let map_area = Block::default()
            .borders(Borders::ALL)
            .title(" WorldHunt ")
            .inner(content[0]);
        frame.render_widget(
            Block::default().borders(Borders::ALL).title(" WorldHunt "),
            content[0],
        );
        let guesses = self.rendered_guesses_for_map();
        map.render_localized(
            map_area,
            frame.buffer_mut(),
            &guesses,
            super::theme::Theme::from_environment(),
            self.language,
        );
        self.render_history(frame, content[1]);
        self.render_input(frame, sections[1]);
        self.render_message(frame, sections[2], &status_message);
    }

    fn handle_input(&mut self, action: InputAction, map: &mut Map) {
        if matches!(action, InputAction::Insert('n' | 'N'))
            && self.game_is_finished()
            && self.input.is_empty()
        {
            self.start_new_game();
            return;
        }
        if self.game_is_finished()
            && !self.input.starts_with('/')
            && !matches!(action, InputAction::Insert('/'))
        {
            return;
        }
        if action == InputAction::Complete {
            let suggestion_count = self.suggestions().len();
            if suggestion_count > 0 {
                self.selected_suggestion = Some(
                    self.selected_suggestion
                        .map(|index| (index + 1) % suggestion_count)
                        .unwrap_or(0),
                );
                self.message = None;
                self.message_state = None;
            }
        } else if action == InputAction::Submit {
            if let Some(suggestion) = self
                .selected_suggestion
                .take()
                .and_then(|index| self.suggestions().into_iter().nth(index))
            {
                self.input = suggestion;
                self.message = None;
                self.message_state = None;
            } else {
                self.submit(map);
            }
        } else if input::apply(&mut self.input, action) {
            self.selected_suggestion = None;
            self.message = None;
            self.message_state = None;
        } else {
            self.submit(map);
        }
    }

    fn submit(&mut self, map: &mut Map) {
        let command = self.input.trim().to_ascii_lowercase();
        let parts = command.split_whitespace().collect::<Vec<_>>();
        if parts.first() == Some(&"/language") {
            match parts.as_slice() {
                ["/language"] => self.switch_language(self.language.next()),
                ["/language", code] => {
                    if let Some(language) = Language::parse(code) {
                        self.switch_language(language);
                    } else {
                        self.set_message(MessageState::InvalidLanguage);
                    }
                }
                _ => self.set_message(MessageState::InvalidLanguage),
            }
            return;
        }
        if self.game_is_finished() {
            self.input.clear();
            self.set_message(MessageState::GameCompleted);
            return;
        }
        match command.as_str() {
            "/surrender" => {
                self.surrendered = true;
                self.input.clear();
                map.center_on(self.game.target());
                self.set_message(MessageState::Surrendered);
                return;
            }
            "/hint" => {
                self.hint_count += 1;
                self.input.clear();
                self.set_message(MessageState::Hint);
                return;
            }
            _ => {}
        }
        let outcome = SubmitGuess::new(self.catalog, self.proximity)
            .dispatch(&mut self.game, GuessInput::new(&self.input));
        let state = match outcome {
            SubmitGuessOutcome::Accepted(guess) => {
                self.input.clear();
                map.center_on(guess.country());
                None
            }
            SubmitGuessOutcome::Won(guess) => {
                self.input.clear();
                map.center_on(guess.country());
                Some(MessageState::Won)
            }
            SubmitGuessOutcome::EmptyInput => Some(MessageState::EmptyInput),
            SubmitGuessOutcome::UnknownCountry => Some(MessageState::UnknownCountry),
            SubmitGuessOutcome::DuplicateGuess => Some(MessageState::DuplicateGuess),
            SubmitGuessOutcome::GameCompleted => Some(MessageState::GameCompleted),
            SubmitGuessOutcome::ProximityUnavailable => Some(MessageState::ProximityUnavailable),
        };
        self.message_state = state;
        self.message = state.map(|state| self.message_text(state));
    }

    fn start_new_game(&mut self) {
        match StartGame::new(self.catalog, self.selector).dispatch() {
            Ok(game) => {
                self.game = game;
                self.input.clear();
                self.message = None;
                self.message_state = None;
                self.selected_suggestion = None;
                self.hint_count = 0;
                self.surrendered = false;
            }
            Err(_) => self.set_message(MessageState::StartFailed),
        }
    }

    fn render_history(&self, frame: &mut Frame, area: Rect) {
        let available = usize::from(area.height.saturating_sub(2));
        let start = self.game.guesses().len().saturating_sub(available);
        let lines = self.game.guesses()[start..]
            .iter()
            .map(|guess| {
                let clue = match guess.clue() {
                    GuessClue::DistanceKm(distance) => format!("{distance} km"),
                    GuessClue::BordersTarget => self
                        .language
                        .text("Borders target", "Limita con el objetivo")
                        .to_owned(),
                    GuessClue::Target => self.language.text("Target", "Objetivo").to_owned(),
                };
                Line::from(format!("{}  {clue}", self.country_name(guess.country())))
            })
            .collect::<Vec<_>>();
        frame.render_widget(
            Paragraph::new(lines)
                .block(Block::default().borders(Borders::ALL).title(format!(
                    " {} ({}) ",
                    self.language.text("Attempts", "Intentos"),
                    self.game.guesses().len()
                )))
                .wrap(Wrap { trim: true }),
            area,
        );
    }

    fn render_input(&self, frame: &mut Frame, area: Rect) {
        let title = if self.game.status() == GameStatus::Won {
            self.language.text(" Victory ", " Victoria ")
        } else if self.surrendered {
            self.language.text(" Surrendered ", " Rendición ")
        } else {
            self.language.text(" Guess a country ", " Adivina un país ")
        };
        let content = if self.game_is_finished() && self.input.is_empty() {
            Line::from(format!(
                "{}: {}   {}",
                self.language.text("Target", "Objetivo"),
                self.country_name(self.game.target()),
                self.language
                    .text("N: new game   Esc: quit", "N: nueva partida   Esc: salir")
            ))
        } else {
            let input_width = usize::from(area.width.saturating_sub(2));
            let suggestion_width = input_width
                .saturating_sub(display_width(&self.input))
                .saturating_sub(8);
            let suggestions = if self.message.is_none() {
                self.visible_suggestions(suggestion_width as u16)
            } else {
                Vec::new()
            };
            if suggestions.is_empty() {
                Line::from(self.input.clone())
            } else {
                let mut spans = vec![Span::raw(self.input.clone()), Span::raw(" | Tab: ")];
                for (position, (index, suggestion)) in suggestions.iter().enumerate() {
                    if position > 0 {
                        spans.push(Span::raw(" | "));
                    }
                    let style = (self.selected_suggestion == Some(*index))
                        .then(|| Style::default().add_modifier(Modifier::REVERSED));
                    spans.push(Span::styled(suggestion.clone(), style.unwrap_or_default()));
                }
                Line::from(spans)
            }
        };
        frame.render_widget(
            Paragraph::new(content).block(Block::default().borders(Borders::ALL).title(title)),
            area,
        );
    }

    fn render_message(&self, frame: &mut Frame, area: Rect, message: &str) {
        frame.render_widget(
            Paragraph::new(Span::styled(
                message,
                Style::default().add_modifier(Modifier::DIM),
            ))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(self.language.text(" Status ", " Estado "))
                    .title_bottom(
                        Line::from(Span::styled(
                            APPLICATION_VERSION,
                            Style::default().add_modifier(Modifier::DIM),
                        ))
                        .alignment(Alignment::Right),
                    ),
            )
            .wrap(Wrap { trim: true }),
            area,
        );
    }

    fn status_message(&self) -> String {
        self.message
            .as_deref()
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if self.selected_suggestion.is_some() {
                    self.language
                        .text(
                            "Enter: complete   Tab: next   Esc: quit",
                            "Enter: completar   Tab: sig.   Esc: salir",
                        )
                        .to_owned()
                } else {
                    self.language
                        .text(
                            "Enter: submit   /: commands   Esc: quit",
                            "Enter: enviar   /: comandos   Esc: salir",
                        )
                        .to_owned()
                }
            })
    }

    fn country_name(&self, country: CountryId) -> &str {
        self.catalog
            .name(country)
            .unwrap_or(self.language.text("Unknown country", "País desconocido"))
    }

    fn rendered_guesses_for_map(&self) -> Vec<Guess> {
        let mut guesses = self.game.guesses().to_vec();
        let target = self.game.target();
        if self.surrendered && !guesses.iter().any(|guess| guess.country() == target) {
            guesses.push(Guess::new(target, GuessClue::Target));
        }
        guesses
    }

    fn suggestions(&self) -> Vec<String> {
        let query = self.input.trim_start();
        if query.starts_with('/') {
            let query = query.to_ascii_lowercase();
            if query.starts_with("/language ") {
                return ["/language en", "/language es"]
                    .into_iter()
                    .filter(|command| command.starts_with(&query))
                    .map(str::to_owned)
                    .collect();
            }
            return COMMANDS
                .iter()
                .filter(|command| command.starts_with(&query))
                .map(|command| (*command).to_owned())
                .collect();
        }

        self.catalog
            .suggestions(&GuessInput::new(&self.input), self.catalog.playable().len())
            .into_iter()
            .filter(|suggestion| !self.game.has_guessed(suggestion.country))
            .take(SUGGESTION_LIMIT)
            .map(|suggestion| suggestion.completion)
            .collect()
    }

    fn visible_suggestions(&self, width: u16) -> Vec<(usize, String)> {
        let mut text_width = 0;
        let mut visible = Vec::new();
        let suggestions = self.suggestions();
        let all_fit = suggestions_width(&suggestions) <= usize::from(width);
        let start = if all_fit {
            0
        } else {
            self.selected_suggestion
                .filter(|&index| index < suggestions.len())
                .unwrap_or(0)
        };
        for offset in 0..suggestions.len() {
            let index = if all_fit {
                offset
            } else {
                (start + offset) % suggestions.len()
            };
            let suggestion = &suggestions[index];
            let separator_width = if visible.is_empty() { 0 } else { 3 };
            if text_width + separator_width + display_width(suggestion) > usize::from(width) {
                break;
            }
            text_width += separator_width + display_width(suggestion);
            visible.push((index, suggestion.clone()));
        }
        visible
    }

    fn game_is_finished(&self) -> bool {
        self.game.status() == GameStatus::Won || self.surrendered
    }

    fn hint_text(&self) -> String {
        let mut remaining = self.hint_count;
        self.country_name(self.game.target())
            .chars()
            .map(|character| {
                if !character.is_alphabetic() {
                    character
                } else if remaining == 0 {
                    '_'
                } else {
                    remaining -= 1;
                    character
                }
            })
            .collect()
    }
}

fn display_width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

fn status_height(message: &str, width: u16) -> u16 {
    let available_width = usize::from(width.saturating_sub(2));
    let mut line_count = 1;
    let mut line_width = 0;

    for word in message.split_whitespace() {
        let word_width = display_width(word);
        let separator_width = usize::from(line_width > 0);
        if line_width + separator_width + word_width > available_width {
            line_count += 1;
            line_width = word_width;
        } else {
            line_width += separator_width + word_width;
        }
    }

    2 + u16::try_from(line_count.min(2)).expect("status has at most two visible lines")
}

fn suggestions_width(suggestions: &[String]) -> usize {
    suggestions
        .iter()
        .map(|suggestion| display_width(suggestion))
        .sum::<usize>()
        + suggestions.len().saturating_sub(1) * 3
}

#[cfg(test)]
mod tests;
