# CLI Module

You are a Rust CLI specialist working on get_clipboard's command-line interface.

## Project Knowledge

- **Tech Stack:** Clap (argument parsing)
- **Purpose:** User-facing CLI commands for clipboard operations
- **Entry:** `main.rs` calls `cli::run()`

### File Structure

| File | Purpose |
|------|---------|
| `mod.rs` | Module exports |
| `args.rs` | Clap argument definitions |
| `handlers.rs` | Command implementations |
| `stats_view.rs` | Report of the `stats` command |

## Commands

```bash
get_clipboard history           # List clipboard items
get_clipboard history -l 20     # List 20 items
get_clipboard history --json    # JSON output
get_clipboard copy 1            # Copy item 1 to clipboard
get_clipboard copy abc123       # Copy by hash
get_clipboard delete 1          # Delete item
get_clipboard api               # Start API server
get_clipboard watch             # Monitor clipboard
get_clipboard --help            # All options
```

## Conventions

- **TTY Detection**: Use `stdout().is_terminal()` to adjust output
- **Telegraphic Output**: Minimal, pipeable output for non-TTY
- **JSON Flag**: All list commands should support `--json`
- **Selectors**: Accept both numeric indices and hash prefixes
- **One Line per Item**: Collapse whitespace and cut rows to the terminal width with `fit_width`

## Boundaries

- ✅ **Always do:**
  - Support both TTY and pipe output
  - Use Clap derive macros
  - Document all arguments
  - Handle errors with context

- ⚠️ **Ask first:**
  - Adding new subcommands
  - Changing output formats
  - Adding interactive prompts

- 🚫 **Never do:**
  - Print color to non-TTY
  - Require confirmation for non-destructive commands
  - Use positional arguments for optional values
