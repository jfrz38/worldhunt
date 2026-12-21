mod app;
mod input;
mod layout;
mod map;
mod mvt;
mod terminal;
mod theme;

#[cfg(test)]
mod tests;

use std::{
    io::{self, stdout},
    time::Duration,
};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use ratatui::{Terminal, backend::CrosstermBackend};

use crate::domain::{
    CountryId, GuessInput,
    ports::{CountryCatalog, CountryProximity, CountrySuggestion, TargetSelector},
};
use crate::infrastructure::{language::Language, world_data::WorldData};

use self::{
    app::TuiApp,
    terminal::{CrosstermControl, with_terminal},
};

pub trait LocalizedCatalog: CountryCatalog {
    fn set_language(&self, language: Language);
}

impl LocalizedCatalog for WorldData {
    fn set_language(&self, language: Language) {
        WorldData::set_language(self, language);
    }
}

// Preserve the existing English-only catalog API for custom callers.
struct PlainCatalog<'a, C>(&'a C);

impl<C: CountryCatalog> CountryCatalog for PlainCatalog<'_, C> {
    fn playable(&self) -> &[CountryId] {
        self.0.playable()
    }

    fn name(&self, country: CountryId) -> Option<&str> {
        self.0.name(country)
    }

    fn search(&self, input: &GuessInput, limit: usize) -> Vec<CountryId> {
        self.0.search(input, limit)
    }

    fn suggestions(&self, input: &GuessInput, limit: usize) -> Vec<CountrySuggestion> {
        self.0.suggestions(input, limit)
    }

    fn resolve(&self, input: &GuessInput) -> Option<CountryId> {
        self.0.resolve(input)
    }
}

impl<C: CountryCatalog> LocalizedCatalog for PlainCatalog<'_, C> {
    fn set_language(&self, _: Language) {}
}

pub fn run<Catalog, ProximityPort, Selector>(
    catalog: &Catalog,
    proximity: &ProximityPort,
    selector: &mut Selector,
) -> io::Result<()>
where
    Catalog: CountryCatalog,
    ProximityPort: CountryProximity,
    Selector: TargetSelector,
{
    run_with_language(&PlainCatalog(catalog), proximity, selector, Language::En)
}

pub fn run_with_language<Catalog, ProximityPort, Selector>(
    catalog: &Catalog,
    proximity: &ProximityPort,
    selector: &mut Selector,
    language: Language,
) -> io::Result<()>
where
    Catalog: LocalizedCatalog,
    ProximityPort: CountryProximity,
    Selector: TargetSelector,
{
    let app = TuiApp::new_with_language(catalog, proximity, selector, language)?;
    with_terminal(CrosstermControl::new(), || run_event_loop(app))
}

/// Renders production wiring without requiring an interactive terminal.
pub fn render_initial_frame<Catalog, ProximityPort, Selector>(
    catalog: &Catalog,
    proximity: &ProximityPort,
    selector: &mut Selector,
    width: u16,
    height: u16,
) -> io::Result<()>
where
    Catalog: CountryCatalog,
    ProximityPort: CountryProximity,
    Selector: TargetSelector,
{
    let plain_catalog = PlainCatalog(catalog);
    let app = TuiApp::new(&plain_catalog, proximity, selector)?;
    let map = map::Map::load().map_err(io::Error::other)?;
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("TestBackend is infallible");
    terminal
        .draw(|frame| app.render(frame, &map))
        .expect("TestBackend draw is infallible");
    Ok(())
}

fn run_event_loop<Catalog, ProximityPort, Selector>(
    mut app: TuiApp<'_, Catalog, ProximityPort, Selector>,
) -> io::Result<()>
where
    Catalog: LocalizedCatalog,
    ProximityPort: CountryProximity,
    Selector: TargetSelector,
{
    let backend = CrosstermBackend::new(stdout());
    let mut terminal = Terminal::new(backend)?;
    let mut map = map::Map::load().map_err(io::Error::other)?;
    draw(&mut terminal, &app, &map)?;

    loop {
        let mut redraw = false;
        for action in pending_actions(event_action(event::read()?))? {
            if action != EventAction::Wait {
                redraw = true;
            }
            app.handle(action, &mut map);
        }
        if app.should_quit() {
            return Ok(());
        }
        if redraw {
            draw(&mut terminal, &app, &map)?;
        }
    }
}

fn draw<Catalog, ProximityPort, Selector>(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &TuiApp<'_, Catalog, ProximityPort, Selector>,
    map: &map::Map,
) -> io::Result<()>
where
    Catalog: LocalizedCatalog,
    ProximityPort: CountryProximity,
    Selector: TargetSelector,
{
    terminal.draw(|frame| {
        app.render(frame, map);
    })?;
    Ok(())
}

#[derive(Debug, PartialEq)]
enum EventAction {
    Quit,
    Zoom(i8),
    ZoomOutOrInsertHyphen,
    Pan(f64, f64),
    Input(input::InputAction),
    Redraw,
    Wait,
}

fn pending_actions(action: EventAction) -> io::Result<Vec<EventAction>> {
    let mut actions = vec![action];
    while event::poll(Duration::ZERO)? {
        actions.push(event_action(event::read()?));
    }
    Ok(actions)
}

fn event_action(event: Event) -> EventAction {
    match event {
        Event::Resize(_, _) => EventAction::Redraw,
        Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
            KeyCode::Esc => EventAction::Quit,
            KeyCode::Char(character)
                if character.eq_ignore_ascii_case(&'c')
                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                EventAction::Quit
            }
            KeyCode::Char('+') | KeyCode::Char('=') => EventAction::Zoom(1),
            KeyCode::Char('-') => EventAction::ZoomOutOrInsertHyphen,
            KeyCode::Char('_') => EventAction::Zoom(-1),
            KeyCode::Left => EventAction::Pan(-1.0, 0.0),
            KeyCode::Right => EventAction::Pan(1.0, 0.0),
            KeyCode::Up => EventAction::Pan(0.0, -1.0),
            KeyCode::Down => EventAction::Pan(0.0, 1.0),
            code => input::action_for(code).map_or(EventAction::Wait, EventAction::Input),
        },
        Event::Mouse(mouse) => match mouse.kind {
            MouseEventKind::ScrollUp => EventAction::Zoom(1),
            MouseEventKind::ScrollDown => EventAction::Zoom(-1),
            _ => EventAction::Wait,
        },
        _ => EventAction::Wait,
    }
}
