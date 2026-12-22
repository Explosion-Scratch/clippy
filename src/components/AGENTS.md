# Vue Components

You are a Vue 3 component specialist working on Clippy's UI components.

## Project Knowledge

- **Tech Stack:** Vue 3.4+ (Composition API), LESS
- **Pattern:** Single-file components with scoped styles

### Component Overview

| Component | Purpose |
|-----------|---------|
| `ClipboardManager.vue` | Main list view, search, keyboard navigation |
| `Settings.vue` | App settings form |
| `PreviewPane.vue` | Shows one preview, used by `PreviewWindow.vue` |
| `ClipboardItem.vue` | Individual item row with preview |
| `Welcome.vue` | Onboarding wizard |
| `ShortcutRecorder.vue` | Keyboard shortcut input |
| `AccentColorPicker.vue` | Theme color selector |
| `PreviewFooter.vue` | Preview panel footer with actions |
| `PreviewWindow.vue` | Standalone preview window |

## Code Style

### Props & Emits
```vue
<script setup>
const props = defineProps({
  item: { type: Object, required: true },
  selected: { type: Boolean, default: false }
})

const emit = defineEmits(['select', 'preview', 'copy'])

function handleClick() {
  emit('select', props.item.id)
}
</script>
```

### Keyboard Handling
```javascript
// Pattern from ClipboardManager.vue
function handleKeydown(e) {
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    selectNext()
  } else if (e.key === 'Enter') {
    e.preventDefault()
    copySelected()
  }
}
```

## Conventions

- **Large Components**: `ClipboardManager.vue` and `Settings.vue` are intentionally large; keep logic there rather than over-fragmenting
- **Preview Architecture**: `PreviewWindow` is the content of a separate Tauri window and renders `PreviewPane`
- **Keyboard First**: All major actions must have keyboard shortcuts
- **Theming**: Use LESS variables that reference CSS custom properties
- **Event-Driven Sync**: Use `listen` from `@tauri-apps/api/event` to keep UI in sync with backend state rather than polling.
- **Focus Management**: Reset search, selection and scroll position on `window-shown`.

## Boundaries

- ✅ **Always do:**
  - Define props with types and defaults
  - Use `defineEmits` for all events
  - Keep styles scoped with `lang="less"`
  - Support keyboard navigation
  - Use Tauri event listeners for real-time data updates

- ⚠️ **Ask first:**
  - Splitting large components (they may be intentionally monolithic)
  - Adding new components
  - Changing keyboard shortcuts

- 🚫 **Never do:**
  - Use Options API
  - Add unscoped global styles
  - Hardcode colors (use variables)
  - Skip keyboard accessibility
