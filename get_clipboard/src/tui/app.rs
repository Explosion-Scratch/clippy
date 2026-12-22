use crate::data::store::{copy_item, delete_entry, load_history_items, load_item_preview};
use crate::search::{SearchOptions, parse_search_query};
use crate::tui::state::{AppState, PreviewState};
use crate::tui::view::draw_frame;
use crate::util::cancel::CancelFlag;
use crate::util::text::clip_chars;
use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::io::{Stdout, stdout};
use std::time::Duration;

const PAGE_SIZE: usize = 100;
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(80);
const PAGE_STEP: usize = 10;

/// Restores the terminal however the TUI ends, including on errors.
struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> Result<Self> {
        terminal::enable_raw_mode().context("The interactive mode needs a terminal")?;
        let guard = TerminalGuard;
        execute!(stdout(), EnterAlternateScreen)?;
        Ok(guard)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = execute!(stdout(), LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

enum Outcome {
    Continue,
    Exit(Option<String>),
}

pub fn start(query: Option<String>) -> Result<()> {
    let message = {
        let _guard = TerminalGuard::enter()?;
        let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))?;
        let mut state = AppState::new(query.unwrap_or_default());
        run(&mut terminal, &mut state)?
    };
    if let Some(message) = message {
        eprintln!("{message}");
    }
    Ok(())
}

fn run(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    state: &mut AppState,
) -> Result<Option<String>> {
    terminal.draw(|frame| draw_frame(frame, state))?;
    loop {
        if state.should_reload(SEARCH_DEBOUNCE) {
            reload(state)?;
        }
        ensure_preview(state);
        terminal.draw(|frame| draw_frame(frame, state))?;

        // Only wake up early while a search is about to start.
        let timeout = if state.is_reload_pending() {
            SEARCH_DEBOUNCE
        } else {
            Duration::from_secs(3_600)
        };
        if !event::poll(timeout)? {
            continue;
        }
        if let Event::Key(key) = event::read()?
            && key.kind != KeyEventKind::Release
            && let Outcome::Exit(message) = handle_key(state, key)?
        {
            return Ok(message);
        }
    }
}

fn handle_key(state: &mut AppState, key: KeyEvent) -> Result<Outcome> {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    state.status = None;
    match key.code {
        KeyCode::Esc => return Ok(Outcome::Exit(None)),
        KeyCode::Char('c' | 'd') if control => return Ok(Outcome::Exit(None)),
        KeyCode::Char('u') if control => state.set_filter(String::new()),
        KeyCode::Char('n') if control => select_next(state, 1)?,
        KeyCode::Char('p') if control => state.previous(1),
        KeyCode::Enter => {
            // What is on screen may not match what was just typed.
            if state.is_reload_pending() {
                reload(state)?;
            }
            let Some(item) = state.selected_item() else {
                return Ok(Outcome::Continue);
            };
            let message = format!("Copied {}", clip_chars(item.summary(), 70));
            copy_item(&item.metadata.hash)?;
            if !key
                .modifiers
                .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT)
            {
                return Ok(Outcome::Exit(Some(message)));
            }
            state.status = Some(message);
        }
        KeyCode::Backspace | KeyCode::Delete if alt => {
            if let Some(item) = state.selected_item() {
                delete_entry(&item.metadata.hash)?;
                state.remove_selected();
                state.status = Some("Deleted item".into());
            }
        }
        KeyCode::Backspace => {
            let mut filter = state.filter.clone();
            if filter.pop().is_some() {
                state.set_filter(filter);
            }
        }
        KeyCode::Down => select_next(state, 1)?,
        KeyCode::Up => state.previous(1),
        KeyCode::PageDown => select_next(state, PAGE_STEP)?,
        KeyCode::PageUp => state.previous(PAGE_STEP),
        KeyCode::Home => state.previous(usize::MAX),
        KeyCode::Char(character) if !control && !alt => {
            state.set_filter(format!("{}{character}", state.filter));
        }
        _ => {}
    }
    Ok(Outcome::Continue)
}

fn select_next(state: &mut AppState, step: usize) -> Result<()> {
    if state.has_more && state.selected + step >= state.items.len() {
        let (items, has_more) = load_page(state, state.items.len())?;
        state.append(items, has_more);
    }
    state.next(step);
    Ok(())
}

fn reload(state: &mut AppState) -> Result<()> {
    match load_page(state, 0) {
        Ok((items, has_more)) => state.replace(items, has_more),
        // Half-typed patterns are not a reason to leave.
        Err(error) if error.is::<regex::Error>() => {
            state.replace(Vec::new(), false);
            state.status = Some(format!("{error:#}"));
        }
        Err(error) => return Err(error),
    }
    Ok(())
}

fn load_page(
    state: &AppState,
    offset: usize,
) -> Result<(Vec<crate::data::store::HistoryItem>, bool)> {
    let (query, regex, filter) = parse_search_query(state.filter.trim(), false);
    let options = SearchOptions {
        query: Some(query),
        regex,
        filter,
        offset,
        limit: Some(PAGE_SIZE),
        ..Default::default()
    };
    load_history_items(&options, &CancelFlag::default())
}

fn ensure_preview(state: &mut AppState) {
    let Some(item) = state.selected_item() else {
        state.preview = None;
        return;
    };
    let hash = item.metadata.hash.clone();
    if state
        .preview
        .as_ref()
        .is_some_and(|preview| preview.hash == hash)
    {
        return;
    }
    state.preview = load_item_preview(&item.metadata)
        .ok()
        .map(|content| PreviewState { hash, content });
}
