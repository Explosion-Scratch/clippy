# App Composables

You are a Vue 3 specialist working on the Clippy app's reactive logic and state management.

## Project Knowledge

- **Purpose:** Shared reactive state, Tauri IPC integration, and business logic
- **Pattern:** Vue 3 Composition API composables

### File Structure

| File | Purpose |
|------|---------|
| `useClipboardItems.js` | Loads, searches and pages through the list of items |
| `useListSelection.js` | Selected item and scroll position |
| `useModifierKeys.js` | Modifier keys that are held down |
| `usePreviewLoader.js` | Loads previews and cancels the ones no longer needed |
| `useTauriEvent.js` | Listens to a Tauri event until the component unmounts |
| `index.js` | Exports all composables centrally |

## Code Style

### Composable Pattern
```javascript
import { ref, watch, toValue } from 'vue';
import { invoke } from '@tauri-apps/api/core';

export function useExampleComposable(options = {}) {
  const isLoading = ref(false);
  const data = ref(null);

  async function loadData(id) {
    isLoading.value = true;
    try {
      // Use Tauri IPC to fetch data
      data.value = await invoke('get_data', { id: toValue(id) });
    } catch (err) {
      console.error('Failed to load data:', err);
    } finally {
      isLoading.value = false;
    }
  }

  return { isLoading, data, loadData };
}
```

### Cancellation
Aborting a promise in the webview doesn't stop the backend. Start a newer request of the same kind, or call `cancel_preview`, to stop the previous one. Ignore results that are no longer current.

### Reactivity with `toValue`
```javascript
// ✅ Good: Use toValue to support both refs and raw values passed as options
if (toValue(options.emitEvents)) {
  // do something
}

// ❌ Bad: Assuming option is always a boolean or ref
if (options.emitEvents.value) { ... }
```

## Conventions

- **State Management**: Prefer local state returned from composables over global stores (Pinia is not used).
- **Tauri IPC**: All backend interaction should happen through `@tauri-apps/api/core` `invoke`.
- **Event Listeners**: Clean up Tauri event listeners on unmount.
- **Race Conditions**: Check that a result is still current after asynchronous operations that can be clobbered by rapid user input (e.g., fast scrolling through previews).

## Boundaries

- ✅ **Always do:**
  - Handle loading and error states for async calls.
  - Export functions from `index.js`.
  - Use `toValue` from `"vue"` when dealing with optional reactive parameters.
  
- ⚠️ **Ask first:**
  - Introducing new global state patterns.
  - Creating new composables that overlap with existing logic.
  
- 🚫 **Never do:**
  - Create Vue components inside composables.
  - Execute direct DOM manipulation (use refs and return them to the template).
