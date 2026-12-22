# get_clipboard

A fast, local-first clipboard manager CLI for macOS with a built-in web dashboard.

**[Download Latest Release](https://github.com/Explosion-Scratch/clippy/releases/latest)**

## Installation

```bash
# Download and extract
curl -LO https://github.com/Explosion-Scratch/clippy/releases/latest/download/get_clipboard
chmod +x get_clipboard
mv get_clipboard ~/.local/bin
```

## Quick Start

```bash
# Start the background service (monitors clipboard)
get_clipboard service install
get_clipboard service start

# Open dashboard at http://127.0.0.1:3016/dashboard/
get_clipboard api # --port ___
```

---

## Storage

Items are stored in `~/Library/Application Support/com.clippy.get_clipboard/`, or in the directory you choose with `dir set` or `dir move`:

```
objects/
└── a1/b2/                      # First 4 characters of the hash (2+2)
    └── a1b2c3d4e5f6…/          # SHA-256 of the contents
        ├── metadata.json       # Dates, copy count, formats, summary
        ├── text__content.txt   # One file per format
        └── html__content.html
index.log                       # Search index, rebuilt from objects/ if missing
cache/                          # Thumbnails, safe to delete
```

Copying the same content again updates `copy_count` and `last_seen` instead of creating a duplicate. The directories of items are the source of truth. Histories from older versions, which were organized by date, are converted automatically on first use.

Contents that apps mark as confidential, such as passwords copied from a password manager, are not recorded.

---

## Commands

### Core

| Command | Description |
|---------|-------------|
| `history` | List clipboard items |
| `search <query>` | Search the full text of every item |
| `show <selector>` | Display item details |
| `copy <selector>` | Copy item to clipboard |
| `paste <selector>` | Copy + simulate Cmd+V |
| `delete <selector>` | Remove item |
| `interactive` | TUI mode with live filtering |
| `stats` | Statistics over the whole history |

**Selectors**: An index (`0` = most recent), a hash or a search term. `delete` only accepts an index or a full hash.

### Service

```bash
get_clipboard service install    # Create launchd plist
get_clipboard service start      # Start background monitor
get_clipboard service stop       # Stop monitor
get_clipboard service status     # Check if running
get_clipboard service logs -f    # Tail logs
get_clipboard service uninstall  # Remove plist
```

### Data Management

```bash
get_clipboard dir get                        # Print data directory
get_clipboard dir set /path/to/new           # Change directory (no move)
get_clipboard dir move /path/to/new          # Move data to new location
get_clipboard dir import /path/to/other      # Merge the items of another data directory
get_clipboard export ./backup.json           # Export all items
get_clipboard import ./backup.json           # Import items
get_clipboard stats                          # Statistics (--json for all details)
```

### API & Dashboard

```bash
get_clipboard api --port 3016    # Start REST API + dashboard
```
Dashboard: `http://127.0.0.1:3016/dashboard/`

### Permissions

```bash
get_clipboard permissions check     # Verify accessibility access
get_clipboard permissions request   # Open System Settings
```

---

## Usage Examples

### Basic

```bash
# Show last 10 items
get_clipboard history -l 10

# Copy most recent item
get_clipboard copy 0

# Show 5th most recent
get_clipboard show 4

# Pipe
get_clipboard show --image 0 > img.png

# Delete the most recent item
get_clipboard delete 0
```

### Search & Filtering

```bash
# Find items that contain all words, in any order
get_clipboard search "meeting notes"

# Regex search
get_clipboard search --regex "^\d{4}-\d{2}-\d{2}"

# Search by shortcut - @email, @link, @image, @file, @html, @color, @path supported
get_clipboard search "@link"

# Filter by type
get_clipboard history --text        # Text only
get_clipboard history --image       # Images only
get_clipboard history --file        # Files only
get_clipboard history --html        # HTML only

# Date range
get_clipboard history --from 2025-12-01 --to 2025-12-05
get_clipboard history --from 7d

# Sort options
get_clipboard history --sort copies   # Most copied first
get_clipboard search "api" --sort relevance
```

### JSON Output

```bash
# Simple JSON (metadata only)
get_clipboard history --json

# Full JSON (includes content)
get_clipboard history --json --full

# Pipe to jq
get_clipboard history --json | jq '.[0].id'

# Export specific items
get_clipboard show 0 --json > item.json
```

### Interactive TUI

```bash
# Open interactive mode
get_clipboard interactive

# Pre-filter with query
get_clipboard interactive -q "password"
```

**TUI Controls:**
- `↑/↓` Navigate items
- `Enter` Copy selected
- `Shift+Enter` Copy selected and stay open
- `Alt+Delete` / `Alt+Backspace` Delete item
- `PageUp/PageDown`, `Home` Jump
- `Ctrl+U` Clear the search
- `Esc` / `Ctrl+C` Quit
- Type to search automatically

### Scripting

```bash
# Find items containing URLs
get_clipboard search --regex "https?://" --json | jq -r '.[].id'

# Auto-copy most copied item
get_clipboard history --sort copies --json | jq -r '.[0].id' | xargs get_clipboard copy

# Grep through all text items
get_clipboard history --text --full --json | jq -r '.[] | select(.formats[]?.data | strings | test("TODO"))'

# Monitor clipboard changes
get_clipboard watch

# Pipe clipboard to file
get_clipboard show 0 > /tmp/clipboard.txt
```

### Statistics

```bash
get_clipboard stats          # Report with charts
get_clipboard stats --json   # Everything, including new items per day
```

The report shows totals, streaks and the busiest day, new items by month, weekday and hour, and the most copied and largest items.

---

## Common Flags

| Flag | Description |
|------|-------------|
| `--json` | Output as JSON |
| `--text` | Filter to text items |
| `--image` | Filter to images |
| `--file` | Filter to files |
| `--html` | Filter to HTML |
| `--rtf` | Filter to RTF |

---

## Dashboard

Start with `get_clipboard api --port 3016`, then open `http://127.0.0.1:3016/dashboard/`.

**Features:**
- Browse/search all clipboard items
- View different formats (text, HTML, image, files)
- Multi-select with Cmd+Click
- Statistics with charts back to the first item
- Import/export data
- Configure data directory

**Keyboard shortcuts:**
- `/` Focus search
- `↑/↓` Select the previous or next item
- `Esc` Close a dialog or clear the selection

---

## API

REST API served on the same port as dashboard. See [API.md](API.md) for full documentation.

Quick reference:
```bash
curl "localhost:3016/items?count=10"            # List items
curl localhost:3016/item/0                      # Get item metadata
curl localhost:3016/item/0/data                 # Get full item data
curl "localhost:3016/search?query=test"         # Search
curl -X POST localhost:3016/item/0/copy         # Copy to clipboard
curl -X DELETE localhost:3016/item/0            # Delete item
```

---

## Formats Supported

| Format | Storage | Searchable |
|--------|---------|------------|
| Plain text | `text__content.txt` | ✓ |
| HTML | `html__content.html` | ✓ |
| RTF | `rtf__content.rtf` | ✓ |
| Images | `image__full.png` | — |
| Files | `files__paths.txt` | Paths only |

Items can contain multiple formats simultaneously (e.g., copying from a browser gives both text and HTML).

---

## License

MIT
