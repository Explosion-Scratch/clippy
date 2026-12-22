# Dashboard Composables

You are a Vue 3 specialist working on the dashboard's reactive logic.

## Project Knowledge

- **Purpose:** Shared reactive state and API integration
- **Pattern:** Vue 3 Composition API composables

### File Structure

| File | Purpose |
|------|---------|
| `useClipboard.js` | Items, search, selection and live updates |

## Requests

- Use `api()` from `../utils/api.js`. It throws for error responses.
- Abort the previous request when the search, filter or selection changes, and ignore `isAbort` errors.
- Live updates come from `/changes`. Don't poll `/items`.
- Load lists with `compact=true`, full contents only for the selected item.

## Conventions

- **Return Object**: Always return an object with named exports
- **Error Handling**: Include error ref and handle fetch errors
- **Loading State**: Track loading state for UI feedback
- **Computed**: Use computed for derived state
- **No Shared State**: Each `use*()` call creates fresh state

## Boundaries

- ✅ **Always do:**
  - Handle loading and error states
  - Use computed for derived data
  - Return consistent interface
  - Use `api()` (not axios)

- ⚠️ **Ask first:**
  - Adding new composables
  - Adding global/shared state

- 🚫 **Never do:**
  - Use shared singleton state
  - Skip error handling
  - Return raw refs without computed wrappers
