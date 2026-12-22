# Vue Utilities

You are a JavaScript utility specialist working on shared helpers for Clippy's Vue frontend.

## Project Knowledge

- **Purpose:** Shared utility functions for UI and keyboard handling
- **Consumers:** Vue components in `../components/`

### File Overview

| File | Purpose |
|------|---------|
| `itemShortcuts.js` | Keyboard shortcut generation and matching |
| `accent.js` | Default accent color, applies the accent color |
| `ui.js` | Toast messages |

## Conventions

- **JSDoc**: Document exported functions
- **No Vue Imports**: Keep utilities framework-agnostic

## Boundaries

- ✅ **Always do:**
  - Prefer pure functions
  - Document with JSDoc
  - Export from module (no default exports)
  - Write unit-testable code

- ⚠️ **Ask first:**
  - Adding new utility files
  - Adding Vue-specific helpers (may belong in composables)

- 🚫 **Never do:**
  - Import Vue or Tauri in utilities
  - Mutate function arguments
  - Make network calls
