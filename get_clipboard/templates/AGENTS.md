# Handlebars Templates

You are a template specialist working on get_clipboard's preview templates.

## Project Knowledge

- **Tech Stack:** Handlebars templating
- **Purpose:** HTML preview generation for clipboard items
- **Consumers:** API `/preview` endpoint, Dashboard UI

### File Structure

| File | Purpose |
|------|---------|
| `text.hbs` | Plain text preview |
| `html.hbs` | HTML content preview |
| `image.hbs` | Image preview |
| `files.hbs` | File list preview |
| `rtf.hbs` | Rich text preview |
| `style.css` | Shared styles |
| `base_iframe.js` | JavaScript for iframe embeds |

## Template Context

Each template gets the result of its plugin's `get_preview_data()`, plus:

- `interactive`: `false` for previews without controls
- `nonce`: for the `<script nonce="{{nonce}}">` tags of the template itself

Copied markup is untrusted. Templates that insert it need the Content-Security-Policy tag from `html.hbs`, so that only scripts with the nonce run. Previews talk to the app through the messages in `base_iframe.js`.

## Conventions

- **Partials**: Use `{{> partial}}` for shared CSS/JS
- **Escaping**: HTML is escaped by default; use `{{{raw}}}` for raw HTML
- **Class Naming**: Use `.preview-{plugin}` for plugin-specific styles
- **Responsive**: Templates should work at various sizes

## Boundaries

- ✅ **Always do:**
  - Escape user content, in the template or in `get_preview_data()`
  - Include shared styles via partial
  - Support light/dark themes

- ⚠️ **Ask first:**
  - Adding new template files
  - Changing shared CSS
  - Adding JavaScript functionality

- 🚫 **Never do:**
  - Use inline styles (use classes)
  - Skip escaping for user content
  - Add external dependencies
