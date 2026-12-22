use crate::api;
use crate::cli::args::{
    ApiArgs, Cli, Command, DirCommand, EntryKind as CliEntryKind, FilterFlags, HistoryArgs,
    HistorySort, PermissionsCmd, SearchArgs, SearchSort, ServiceAction,
};
use crate::cli::stats_view;
use crate::clipboard::plugins::{self, DisplayContent, ImageDisplay};
use crate::data::index::data_dir;
use crate::data::model::EntryMetadata;
use crate::data::store::{
    HistoryItem, Located, copy_item, delete_entry, find_item, human_size, import_dir, item_dir,
    load_history_items, load_metadata, move_data_dir, store_json_item, stream_history_items,
    use_data_dir,
};
use crate::fs::layout::write_atomic;
use crate::search::{SearchOptions, SelectionFilter, SortOrder, parse_search_query};
use crate::service::{self, ServiceStatus, permissions, watch};
use crate::tui;
use crate::util::cancel::CancelFlag;
use crate::util::paste;
use crate::util::text::{clip_chars, collapse_whitespace, fit_width};
use crate::util::time::{OffsetDateTime, format_human, parse_date, to_local};
use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::to_string_pretty;
use std::{
    env,
    io::{self, ErrorKind, IsTerminal, Write},
    path::Path,
};
use viuer::Config as ViuerConfig;

#[derive(Debug, Clone, Copy)]
enum OutputMode {
    Text,
    JsonSimple,
    JsonFull,
}

pub fn dispatch(cli: Cli) -> Result<()> {
    let command = cli
        .command
        .unwrap_or(Command::History(HistoryArgs::default()));
    match command {
        Command::Interactive { query } => tui::start(query),
        Command::Copy { selector, filters } => copy_entry(&selector, &filters),
        Command::Delete { selector, filters } => delete_item(&selector, &filters),
        Command::Show {
            selector,
            filters,
            json,
        } => {
            let mode = if json {
                OutputMode::JsonFull
            } else {
                OutputMode::Text
            };
            show_item(&selector, &filters, mode)
        }
        Command::Watch => watch::run_watch(),
        Command::Service(args) => run_service(args.action),
        Command::Dir(args) => run_dir(args.command),
        Command::Search(args) => {
            let mode = if args.json {
                if args.full {
                    OutputMode::JsonFull
                } else {
                    OutputMode::JsonSimple
                }
            } else {
                OutputMode::Text
            };
            run_search(args, mode)
        }
        Command::Api(args) => run_api(args),
        Command::History(args) => {
            let mode = if args.json {
                if args.full {
                    OutputMode::JsonFull
                } else {
                    OutputMode::JsonSimple
                }
            } else {
                OutputMode::Text
            };
            print_history(args, mode)
        }
        Command::Paste { selector, filters } => {
            copy_entry(&selector, &filters)?;
            paste::simulate_paste()?;
            Ok(())
        }
        Command::Export { path } => export_command(&path),
        Command::Import { path } => import_command(&path),
        Command::Stats { json } => stats_view::run(json),
        Command::Permissions { subcommand } => match subcommand {
            PermissionsCmd::Check => {
                if permissions::check_accessibility() {
                    println!("Accessibility permissions granted");
                    Ok(())
                } else {
                    bail!("Accessibility permissions NOT granted");
                }
            }
            PermissionsCmd::Request => {
                permissions::request_accessibility()?;
                println!("Opened System Settings to request permissions");
                Ok(())
            }
        },
    }
}

/// Find an item by index, hash, the beginning of a hash or a search term.
fn find(selector: &str, filters: &FilterFlags) -> Result<Located> {
    let filter = build_selection_filter(filters, None);
    if let Some(located) = find_item(selector, &filter)? {
        return Ok(located);
    }
    if selector.parse::<usize>().is_err() {
        // Searching also matches the beginning of a hash.
        let options = SearchOptions {
            query: Some(selector.to_string()),
            filter,
            limit: Some(1),
            ..Default::default()
        };
        if let Some(item) = load_history_items(&options, &CancelFlag::default())?
            .0
            .pop()
        {
            return Ok(Located {
                hash: item.metadata.hash,
                offset: item.offset,
                global_offset: item.global_offset,
            });
        }
    }
    bail!("No clipboard item found for {selector}")
}

fn copy_entry(selector: &str, filters: &FilterFlags) -> Result<()> {
    let metadata = copy_item(&find(selector, filters)?.hash)?;
    log_copy(&metadata);
    Ok(())
}

fn delete_item(selector: &str, filters: &FilterFlags) -> Result<()> {
    // Deleting whatever happens to match a search term would be a surprise.
    let located = find_item(selector, &build_selection_filter(filters, None))?
        .with_context(|| format!("No clipboard item with index or hash {selector}"))?;
    let metadata = load_metadata(&located.hash)?;
    delete_entry(&located.hash)?;
    let summary = metadata.summary.unwrap_or(located.hash);
    println!("Deleted {}", clip_chars(&summary, 100));
    Ok(())
}

fn show_item(selector: &str, filters: &FilterFlags, mode: OutputMode) -> Result<()> {
    let located = find(selector, filters)?;
    let metadata = load_metadata(&located.hash)?;
    let selector_index = Some(located.offset);
    let item_dir = item_dir(&metadata.hash)?;
    let preferred_plugin = preferred_display_plugin(filters);
    let is_tty = io::stdout().is_terminal();

    match mode {
        OutputMode::JsonFull => {
            let json_item =
                plugins::build_full_json_item(&metadata, &item_dir, selector_index, None)?;
            let output = to_string_pretty(&json_item)?;
            if !write_line(&output)? {
                return Ok(());
            }
        }
        OutputMode::JsonSimple => {
            let json_item = plugins::build_json_item_with_preference(
                &metadata,
                &item_dir,
                selector_index.unwrap_or(0),
                preferred_plugin,
                None,
            )?;
            let output = to_string_pretty(&json_item)?;
            if !write_line(&output)? {
                return Ok(());
            }
        }
        OutputMode::Text => {
            let content = plugins::build_display_content_with_preference(
                &metadata,
                &item_dir,
                preferred_plugin,
            )?;
            render_display(content, is_tty)?;
            log_item_details(&metadata, &item_dir)?;
        }
    }

    Ok(())
}

fn run_service(action: ServiceAction) -> Result<()> {
    match action {
        ServiceAction::Install => {
            service::install_agent()?;
            if let Ok(status) = service::service_status() {
                print_service_status(&status);
            }
            Ok(())
        }
        ServiceAction::Uninstall => {
            service::uninstall_agent()?;
            if let Ok(status) = service::service_status() {
                print_service_status(&status);
            }
            Ok(())
        }
        ServiceAction::Start => service::start_agent(),
        ServiceAction::Stop => service::stop_agent(),
        ServiceAction::Status => {
            let status = service::service_status()?;
            print_service_status(&status);
            Ok(())
        }
        ServiceAction::Logs { lines, follow } => service::print_logs(lines, follow),
    }
}

fn run_api(args: ApiArgs) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("Failed to initialize async runtime")?;
    runtime.block_on(api::serve(args.port, args.exit_with_parent))?;
    Ok(())
}

fn run_dir(command: DirCommand) -> Result<()> {
    match command {
        DirCommand::Get => println!("{}", data_dir()?.display()),
        DirCommand::Set { path } => {
            println!("Using data directory {}", use_data_dir(&path)?.display());
        }
        DirCommand::Import { path } => {
            let report = import_dir(&path)?;
            println!(
                "Added {} items, combined {} that existed in both",
                report.added, report.combined
            );
            if report.failed > 0 {
                bail!("{} items could not be read", report.failed);
            }
        }
        DirCommand::Move { path } => {
            println!(
                "Moved data directory to {}",
                move_data_dir(&path)?.display()
            );
        }
    }
    Ok(())
}

fn export_command(path: &Path) -> Result<()> {
    #[derive(Serialize)]
    struct ExportData {
        version: &'static str,
        items: Vec<plugins::ClipboardJsonFullItem>,
    }

    let mut items = Vec::new();
    stream_history_items(&SearchOptions::default(), &CancelFlag::default(), |item| {
        let dir = item_dir(&item.metadata.hash)?;
        match plugins::build_full_json_item(&item.metadata, &dir, Some(item.offset), None) {
            Ok(full_item) => items.push(full_item),
            Err(error) => eprintln!("Skipped item {}: {error:#}", item.metadata.hash),
        }
        Ok(true)
    })?;
    let count = items.len();
    let json = serde_json::to_vec_pretty(&ExportData {
        version: env!("CARGO_PKG_VERSION"),
        items,
    })?;
    write_atomic(path, &json)?;
    println!("Exported {count} items to {}", path.display());
    Ok(())
}

fn import_command(path: &Path) -> Result<()> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read {}", path.display()))?;
    let items = plugins::parse_export(&content)?;
    println!("Importing {} items…", items.len());

    let mut imported = 0;
    let mut failed = 0;
    for item in &items {
        match store_json_item(item) {
            Ok(_) => imported += 1,
            Err(error) => {
                let summary = clip_chars(item.summary.as_deref().unwrap_or("(no summary)"), 50);
                eprintln!("Failed to import {summary}: {error:#}");
                failed += 1;
            }
        }
    }
    println!("Imported {imported} items, {failed} failed");
    Ok(())
}

fn print_history(args: HistoryArgs, mode: OutputMode) -> Result<()> {
    let is_tty = io::stdout().is_terminal();
    let options = SearchOptions {
        limit: args.limit.or(is_tty.then_some(100)),
        query: args.query,
        regex: args.regex,
        filter: build_selection_filter(&args.filters, args.kind),
        from: args.from.as_deref().map(parse_date).transpose()?,
        to: args.to.as_deref().map(parse_date).transpose()?,
        sort: match args.sort {
            HistorySort::Date => SortOrder::Date,
            HistorySort::Copies => SortOrder::Copies,
            HistorySort::Type => SortOrder::Type,
        },
        ..Default::default()
    };
    print_items(&options, mode)
}

fn run_search(args: SearchArgs, mode: OutputMode) -> Result<()> {
    let (query, regex, mut filter) = parse_search_query(&args.query, args.regex);
    let flags = build_selection_filter(&args.filters, None);
    filter.include_text |= flags.include_text;
    filter.include_image |= flags.include_image;
    filter.include_file |= flags.include_file;
    filter.include_formats.extend(flags.include_formats);
    let options = SearchOptions {
        limit: args.limit,
        query: Some(query),
        regex,
        filter,
        sort: match args.sort {
            SearchSort::Date => SortOrder::Date,
            SearchSort::Copies => SortOrder::Copies,
            SearchSort::Type => SortOrder::Type,
            SearchSort::Relevance => SortOrder::Relevance,
        },
        ..Default::default()
    };
    print_items(&options, mode)
}

fn print_items(options: &SearchOptions, mode: OutputMode) -> Result<()> {
    let cancel = CancelFlag::default();
    let json = match mode {
        OutputMode::Text => {
            let is_tty = io::stdout().is_terminal();
            let width = terminal_width();
            stream_history_items(options, &cancel, |item| print_row(&item, is_tty, width))?;
            return Ok(());
        }
        OutputMode::JsonFull => {
            let mut items = Vec::new();
            stream_history_items(options, &cancel, |item| {
                let dir = item_dir(&item.metadata.hash)?;
                items.push(plugins::build_full_json_item(
                    &item.metadata,
                    &dir,
                    Some(item.offset),
                    None,
                )?);
                Ok(true)
            })?;
            to_string_pretty(&items)?
        }
        OutputMode::JsonSimple => {
            let mut items = Vec::new();
            stream_history_items(options, &cancel, |item| {
                let dir = item_dir(&item.metadata.hash)?;
                items.push(plugins::build_json_item(&item.metadata, &dir, item.offset)?);
                Ok(true)
            })?;
            to_string_pretty(&items)?
        }
    };
    write_line(&json)?;
    Ok(())
}

/// Columns of the terminal, or 80 when the output is not a terminal.
pub(super) fn terminal_width() -> usize {
    crossterm::terminal::size().map_or(80, |(width, _)| usize::from(width))
}

/// Every item takes exactly one row, whatever it contains.
fn print_row(item: &HistoryItem, is_tty: bool, width: usize) -> Result<bool> {
    let summary = plugins::build_summary(&item.metadata, &item_dir(&item.metadata.hash)?, is_tty)
        .unwrap_or_else(|| item.summary().to_string());
    // The second number is the position in the whole history. It only differs
    // from the first one in filtered lists.
    let position = if item.offset == item.global_offset {
        format!("{:>5}", item.offset)
    } else {
        format!("{:>5} ({:>5})", item.offset, item.global_offset)
    };
    let copies = format!("x{}", item.metadata.copy_count);
    let prefix = format!(
        "{position}  {}  {copies:<4}  ",
        format_history_timestamp(item.metadata.last_seen)
    );
    if is_tty {
        let summary = fit_width(&summary, width.saturating_sub(prefix.len()));
        write_line(&format!("\u{1b}[2m{prefix}\u{1b}[0m{summary}"))
    } else {
        write_line(&format!("{prefix}{}", collapse_whitespace(&summary)))
    }
}

fn render_display(content: DisplayContent, is_tty: bool) -> Result<()> {
    match content {
        DisplayContent::Text(text) => {
            if !write_line(&text)? {
                return Ok(());
            }
            Ok(())
        }
        DisplayContent::Lines(lines) => {
            for line in lines {
                if !write_line(&line)? {
                    break;
                }
            }
            Ok(())
        }
        DisplayContent::Image(image) => render_image(&image, is_tty),
        DisplayContent::Empty => Ok(()),
    }
}

fn render_image(image: &ImageDisplay, is_tty: bool) -> Result<()> {
    if !is_tty {
        let bytes = std::fs::read(&image.path)
            .with_context(|| format!("Failed to read image file: {}", image.path.display()))?;
        let mut stdout = io::stdout();
        stdout.write_all(&bytes)?;
        stdout.flush()?;
        return Ok(());
    }

    if terminal_supports_images() {
        let mut config = ViuerConfig::default();
        config.restore_cursor = false;
        let decoded = image::open(&image.path);
        if decoded.is_ok_and(|decoded| viuer::print(&decoded, &config).is_ok()) {
            return Ok(());
        }
    }
    if let Some(fallback) = &image.fallback {
        if !write_line(fallback)? {
            return Ok(());
        }
    } else {
        let path_text = format!("{}", image.path.display());
        if !write_line(&path_text)? {
            return Ok(());
        }
    }
    Ok(())
}

fn terminal_supports_images() -> bool {
    env::var("ITERM_SESSION_ID").is_ok()
        || env::var("TERM_PROGRAM")
            .map(|value| {
                value.eq_ignore_ascii_case("WezTerm") || value.eq_ignore_ascii_case("iTerm.app")
            })
            .unwrap_or(false)
        || env::var("TERM")
            .map(|term| term.contains("kitty") || term.contains("wezterm"))
            .unwrap_or(false)
        || env::var("WEZTERM_PANE").is_ok()
}

fn build_selection_filter(filters: &FilterFlags, kind: Option<CliEntryKind>) -> SelectionFilter {
    let mut selection = SelectionFilter::default();
    if filters.text || matches!(kind, Some(CliEntryKind::Text)) {
        selection.include_text = true;
    }
    if filters.image || matches!(kind, Some(CliEntryKind::Image)) {
        selection.include_image = true;
    }
    if filters.file || matches!(kind, Some(CliEntryKind::File)) {
        selection.include_file = true;
    }
    if matches!(kind, Some(CliEntryKind::Other)) {
        selection.include_other = true;
    }
    if filters.html {
        selection.include_formats.push("html".to_string());
    }
    if filters.rtf {
        selection.include_formats.push("rtf".to_string());
    }
    selection
}

fn preferred_display_plugin(filters: &FilterFlags) -> Option<&'static str> {
    if filters.file {
        return Some("files");
    }
    if filters.html {
        return Some("html");
    }
    if filters.rtf {
        return Some("rtf");
    }
    if filters.text {
        return Some("text");
    }
    if filters.image {
        return Some("image");
    }
    None
}

fn print_service_status(status: &ServiceStatus) {
    println!("Service installed: {}", bool_word(status.installed));
    println!("Service running: {}", bool_word(status.running));
    if !status.details.is_empty() {
        for (key, value) in &status.details {
            println!("{}: {}", key, value);
        }
    }
}

fn bool_word(flag: bool) -> &'static str {
    if flag { "yes" } else { "no" }
}

fn log_copy(metadata: &EntryMetadata) {
    let summary = metadata.summary.as_deref().unwrap_or(&metadata.hash);
    eprintln!("Copied: {}", clip_chars(summary, 100));
}

/// Details go to standard error so that the content can be piped.
fn log_item_details(metadata: &EntryMetadata, item_dir: &Path) -> Result<()> {
    let mut details = vec![
        ("first copied", format_human(metadata.first_seen)),
        ("last copied", format_human(metadata.last_seen)),
        ("copies", metadata.copy_count.to_string()),
        ("size", human_size(metadata.byte_size)),
        ("hash", metadata.hash.clone()),
        ("path", item_dir.display().to_string()),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), value))
    .collect::<Vec<_>>();
    details.extend(plugins::build_detail_log(metadata, item_dir)?);
    let is_tty = io::stderr().is_terminal();
    for (key, value) in details {
        if is_tty {
            eprintln!("\u{1b}[2m{key:>12}  {value}\u{1b}[0m");
        } else {
            eprintln!("{key}: {value}");
        }
    }
    Ok(())
}

fn format_history_timestamp(dt: OffsetDateTime) -> String {
    use time::macros::format_description;
    let format = format_description!("[year]-[month]-[day] [hour]:[minute]");
    to_local(dt)
        .format(&format)
        .unwrap_or_else(|_| dt.to_string())
}

pub(super) fn write_line(line: &str) -> Result<bool> {
    let mut stdout = io::stdout();
    match writeln!(stdout, "{}", line) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == ErrorKind::BrokenPipe => Ok(false),
        Err(err) => Err(err.into()),
    }
}
