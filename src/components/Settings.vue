<script setup>
import { ref, onMounted, onUnmounted } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { getVersion } from '@tauri-apps/api/app';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { save, open as openDialog, ask, message } from '@tauri-apps/plugin-dialog';
import { useTauriEvent } from '../composables';
import { DEFAULT_ACCENT } from '../utils/accent';
import ShortcutRecorder from './ShortcutRecorder.vue';
import AccentColorPicker from './AccentColorPicker.vue';

const JSON_FILTERS = [{ name: 'JSON Files', extensions: ['json'] }];

const appVersion = ref('');
const itemCount = ref(0);
const databaseSize = ref(0);
const currentDataDir = ref('');
const shortcut = ref('Control+P');
const accentColor = ref(DEFAULT_ACCENT);
const openAtLogin = ref(false);
/** Whether Clippy may paste into other apps, or null while that is unknown. */
const canPaste = ref(null);
/** The action that is running, for example `export`. */
const busy = ref(null);

async function loadSettings() {
  try {
    const settings = await invoke('get_settings');
    shortcut.value = settings.shortcut;
    accentColor.value = settings.accent_color;
    openAtLogin.value = await invoke('is_open_at_login');
  } catch (error) {
    console.error('Failed to load the settings:', error);
  }
}

async function loadPermission() {
  try {
    canPaste.value = await invoke('is_accessibility_allowed');
  } catch (error) {
    console.error('Failed to check the accessibility permission:', error);
  }
}

async function loadStats() {
  try {
    const [stats, dataDir] = await Promise.all([invoke('get_stats'), invoke('get_data_dir')]);
    itemCount.value = stats.totalItems;
    databaseSize.value = stats.totalSize;
    currentDataDir.value = dataDir;
  } catch (error) {
    console.error('Failed to load the statistics:', error);
  }
}

/** Run one action at a time and show what went wrong. */
async function run(name, failure, action) {
  if (busy.value) return;
  busy.value = name;
  try {
    await action();
  } catch (error) {
    console.error(`${failure}:`, error);
    await message(String(error), { title: failure, kind: 'error' });
  } finally {
    busy.value = null;
  }
}

const changeShortcut = (newShortcut) => run('shortcut', 'The shortcut could not be changed', async () => {
  try {
    await invoke('set_shortcut', { shortcut: newShortcut });
  } finally {
    await loadSettings();
  }
});

const changeOpenAtLogin = (event) => run('login', 'Open at login could not be changed', async () => {
  const checkbox = event.target;
  try {
    openAtLogin.value = await invoke('set_open_at_login', { enabled: checkbox.checked });
  } finally {
    checkbox.checked = openAtLogin.value;
  }
});

const openAccessibilitySettings = () => run('permission', 'System Settings could not be opened', () =>
  invoke('open_accessibility_settings')
);

const openDataDirectory = () => run('open', 'The directory could not be opened', () =>
  invoke('open_data_dir')
);

const changeDataDirectory = () => run('directory', 'The directory could not be changed', async () => {
  const path = await openDialog({ directory: true, title: 'Select Data Directory' });
  if (!path) return;
  const moveItems = await ask(
    `Move your clipboard history to "${path}"?\n\nOtherwise, Clippy uses what is already in that folder and leaves the current history where it is.`,
    { title: 'Move Data?', kind: 'info', okLabel: 'Move Data', cancelLabel: "Don't Move" }
  );
  await invoke('set_data_dir', { path, moveItems });
  await loadStats();
});

const exportItems = () => run('export', 'The export failed', async () => {
  const date = new Date().toLocaleDateString('sv');
  const path = await save({
    title: 'Export Clipboard History',
    defaultPath: `clipboard-export-${date}.json`,
    filters: JSON_FILTERS
  });
  if (!path) return;
  await invoke('export_items', { path });
  await message('Your clipboard history was exported.', { title: 'Export' });
});

const importItems = () => run('import', 'The import failed', async () => {
  const path = await openDialog({ title: 'Import Clipboard History', filters: JSON_FILTERS });
  if (!path) return;
  const { imported, errors } = await invoke('import_items', { path });
  const failed = errors > 0 ? ` ${errors} could not be imported.` : '';
  await message(`Imported ${imported} items.${failed}`, { title: 'Import' });
  await loadStats();
});

const deleteAllItems = () => run('delete', 'The history could not be deleted', async () => {
  const confirmed = await ask(
    `Delete all ${itemCount.value} clipboard items? This cannot be undone.`,
    { title: 'Delete Clipboard History', kind: 'warning', okLabel: 'Delete All', cancelLabel: 'Cancel' }
  );
  if (!confirmed) return;
  await invoke('delete_all_items');
  await loadStats();
});

const closeSettings = () => getCurrentWindow().close();

function formatBytes(bytes) {
  const units = ['B', 'KB', 'MB', 'GB'];
  let size = bytes;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit++;
  }
  return `${unit === 0 ? size : size.toFixed(1)} ${units[unit]}`;
}

/** While a shortcut is recorded, the recorder keeps the Escape key to itself. */
function handleKeyDown(event) {
  if (event.key === 'Escape') closeSettings();
}

onMounted(async () => {
  document.addEventListener('keydown', handleKeyDown);
  // The permission changes in System Settings, so check again on the way back.
  window.addEventListener('focus', loadPermission);
  loadPermission();
  loadSettings();
  loadStats();
  appVersion.value = await getVersion();
});

onUnmounted(() => {
  document.removeEventListener('keydown', handleKeyDown);
  window.removeEventListener('focus', loadPermission);
});

useTauriEvent('clipboard-changed', loadStats);
</script>

<template>
  <div class="settings">
    <div class="settings-header">
      <div class="app-info">
        <img src="/icon.png" alt="App Icon" class="app-icon" />
        <div class="app-details">
          <h1>Clippy Settings</h1>
          <p class="version">Version {{ appVersion }}</p>
        </div>
      </div>
      <div class="header-actions">
        <a href="https://github.com/explosion-scratch/clippy" target="_blank" class="icon-button" title="View on GitHub">
          <svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="currentColor"><path d="M12 0c-6.626 0-12 5.373-12 12 0 5.302 3.438 9.8 8.207 11.387.599.111.793-.261.793-.577v-2.234c-3.338.726-4.033-1.416-4.033-1.416-.546-1.387-1.333-1.756-1.333-1.756-1.089-.745.083-.729.083-.729 1.205.084 1.839 1.237 1.839 1.237 1.07 1.834 2.807 1.304 3.492.997.107-.775.418-1.305.762-1.604-2.665-.305-5.467-1.334-5.467-5.931 0-1.311.469-2.381 1.236-3.221-.124-.303-.535-1.524.117-3.176 0 0 1.008-.322 3.301 1.23.957-.266 1.983-.399 3.003-.404 1.02.005 2.047.138 3.006.404 2.291-1.552 3.297-1.23 3.297-1.23.653 1.653.242 2.874.118 3.176.77.84 1.235 1.911 1.235 3.221 0 4.609-2.807 5.624-5.479 5.921.43.372.823 1.102.823 2.222v3.293c0 .319.192.694.801.576 4.765-1.589 8.199-6.086 8.199-11.386 0-6.627-5.373-12-12-12z"/></svg>
        </a>
        <button @click="closeSettings" class="close-button">×</button>
      </div>
    </div>

    <div class="settings-content">
      <div class="section">
        <h2>Storage</h2>
        <div class="path-container">
          <p class="path-label">Current Data Directory:</p>
          <a 
            href="#" 
            @click.prevent="openDataDirectory" 
            class="path-value clickable" 
            title="Open in Finder"
          >
            {{ currentDataDir || 'Loading...' }}
          </a>
        </div>
        <button @click="changeDataDirectory" :disabled="busy !== null" class="action-button">Change Directory...</button>
      </div>

      <div class="section">
        <h2>Keyboard Shortcut</h2>
        <p class="section-description">Press this shortcut to show the clipboard manager from anywhere.</p>
        
        <ShortcutRecorder 
          v-model="shortcut"
          compact
          @change="changeShortcut"
        />
      </div>

      <div class="section">
        <h2>Appearance</h2>
        <p class="section-description">Choose an accent color for the interface.</p>
        
        <AccentColorPicker v-model="accentColor" />
      </div>

      <div class="section">
        <h2>Startup</h2>
        <div class="setting-row">
          <label class="setting-label">Open at Login</label>
          <label class="toggle">
            <input 
              type="checkbox" 
              :checked="openAtLogin"
              :disabled="busy !== null"
              @change="changeOpenAtLogin"
            />
            <span class="toggle-slider"></span>
          </label>
        </div>
        <p class="setting-hint">Automatically start Clippy when you log in to your computer.</p>
      </div>

      <div class="section">
        <h2>Permissions</h2>
        <div class="setting-row">
          <span class="setting-label">Accessibility</span>
          <span v-if="canPaste !== null" class="permission-status" :class="{ allowed: canPaste }">
            {{ canPaste ? 'Allowed' : 'Not allowed' }}
          </span>
        </div>
        <p class="setting-hint">Lets Clippy paste into other apps.</p>
        <button
          v-if="canPaste === false"
          @click="openAccessibilitySettings"
          :disabled="busy !== null"
          class="action-button permission-button"
        >
          Open System Settings...
        </button>
      </div>

      <div class="section">
        <h2>Clipboard History</h2>
        <div class="stats">
          <p>Items: <strong>{{ itemCount.toLocaleString() }}</strong></p>
          <p>Size: <strong>{{ formatBytes(databaseSize) }}</strong></p>
        </div>
        
        <div class="actions">
          <button 
            @click="exportItems" 
            :disabled="busy !== null || itemCount === 0"
            class="action-button export"
          >
            {{ busy === 'export' ? 'Exporting...' : 'Export History' }}
          </button>
          
          <button 
            @click="importItems" 
            :disabled="busy !== null"
            class="action-button import"
          >
            {{ busy === 'import' ? 'Importing...' : 'Import History' }}
          </button>
          
          <button 
            @click="deleteAllItems" 
            :disabled="busy !== null || itemCount === 0"
            class="action-button delete"
          >
            {{ busy === 'delete' ? 'Deleting...' : 'Delete All Items' }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style lang="less">
.settings {
  font-family: system-ui, sans-serif;
  background: var(--settings-bg-primary);
  height: 100vh;
  display: flex;
  flex-direction: column;
  color: var(--text-primary);
  padding: 8px;
  gap: 8px;
  
  .settings-header {
    background: var(--settings-bg-input);
    border: 1px solid var(--settings-border-color);
    border-radius: 5px;
    padding: 8px 12px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    box-shadow: var(--settings-shadow-light);
    flex-shrink: 0;
    
    .app-info {
      display: flex;
      align-items: center;
      gap: 8px;
      
      .app-icon {
        width: 24px;
        height: 24px;
      }
      
      .app-details {
        h1 {
          margin: 0;
          font-size: 14px;
          font-weight: 600;
          color: var(--text-primary);
        }
        
        .version {
          margin: 1px 0 0 0;
          font-size: 10px;
          color: var(--text-secondary);
        }
      }
    }
    
    .header-actions {
      display: flex;
      align-items: center;
      gap: 6px;
      
      .icon-button {
        display: flex;
        align-items: center;
        justify-content: center;
        width: 24px;
        height: 24px;
        border-radius: 4px;
        color: var(--text-secondary);
        transition: all 0.15s;
        
        &:hover {
          background: var(--settings-bg-primary);
          color: var(--text-primary);
        }
      }
    }
    
    .close-button {
      background: none;
      border: none;
      font-size: 14px;
      cursor: pointer;
      color: var(--text-secondary);
      width: 20px;
      height: 20px;
      border-radius: 50%;
      display: flex;
      align-items: center;
      justify-content: center;
      
      &:hover {
        background: var(--settings-bg-primary);
        color: var(--text-primary);
      }
    }
  }
  
  .settings-content {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow-y: auto;
    
    .section {
      background: var(--settings-bg-input);
      border: 1px solid var(--settings-border-color);
      border-radius: 5px;
      padding: 10px 12px;
      box-shadow: var(--settings-shadow-light);
      flex-shrink: 0;
      
      h2 {
        margin: 0 0 8px 0;
        font-size: 12px;
        font-weight: 600;
        color: var(--text-primary);
      }
      
      .path-container {
        margin-bottom: 8px;
        
        .path-label {
          margin: 0 0 2px 0;
          font-size: 11px;
          color: var(--text-secondary);
        }
        
        .path-value {
          margin: 0;
          font-size: 10px;
          font-family: monospace;
          background: rgba(0,0,0,0.05);
          padding: 4px 6px;
          border-radius: 3px;
          word-break: break-all;
          color: var(--text-primary);
          
          &.clickable {
            display: block;
            text-decoration: none;
            cursor: pointer;
            transition: background-color 0.2s;
            
            &:hover {
              background: rgba(0,0,0,0.1);
            }
          }
        }
      }
      
      .stats {
        margin-bottom: 10px;
        
        p {
          margin: 2px 0;
          font-size: 11px;
          color: var(--text-secondary);
          
          strong {
            color: var(--text-primary);
          }
        }
      }
      
      .actions {
        display: flex;
        flex-direction: column;
        gap: 6px;
      }
      
      .section-description {
        margin: 0 0 8px 0 !important;
        font-size: 10px !important;
        color: var(--text-secondary);
      }
      
      .action-button {
        padding: 6px 12px;
        border: none;
        border-radius: 4px;
        font-size: 11px;
        font-weight: 500;
        cursor: pointer;
        box-shadow: var(--settings-shadow-light);
        background: var(--settings-bg-primary);
        color: var(--text-primary);
        border: 1px solid var(--settings-border-color);
        
        &:hover {
          filter: brightness(0.95);
        }
        
        &:disabled {
          opacity: 0.5;
          cursor: not-allowed;
        }
        
        &.export {
          background: var(--accent);
          color: var(--accent-text);
          border: none;
          
          &:hover:not(:disabled) {
            filter: brightness(1.1);
            box-shadow: var(--settings-shadow-medium);
          }
        }
        
        &.import {
          background: var(--accent-transparent, rgba(32, 178, 170, 0.25));
          color: var(--accent);
          border: 1px solid var(--accent);
          
          &:hover:not(:disabled) {
            background: var(--accent);
            color: var(--accent-text);
            box-shadow: var(--settings-shadow-medium);
          }
        }
        
        &.delete {
          background: #FF3B30;
          color: white;
          border: none;
          
          &:hover:not(:disabled) {
            background: #D70015;
            box-shadow: var(--settings-shadow-medium);
          }
        }
      }
      
      p {
        line-height: 1.3;
        font-size: 11px;
        color: var(--text-secondary);
        margin: 2px 0;
      }
      
      .setting-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        margin-bottom: 6px;
      }
      
      .setting-label {
        font-size: 12px;
        color: var(--text-primary);
      }
      
      .permission-status {
        font-size: 11px;
        font-weight: 600;
        color: var(--text-secondary);

        &.allowed {
          color: var(--accent);
        }
      }

      .permission-button {
        margin-top: 8px;
      }

      .setting-hint {
        margin: 0 !important;
        font-size: 10px !important;
        color: var(--text-secondary);
      }
      
      .toggle {
        position: relative;
        display: inline-block;
        width: 36px;
        height: 20px;
        
        input {
          opacity: 0;
          width: 0;
          height: 0;
          
          &:checked + .toggle-slider {
            background: var(--accent);
          }
          
          &:checked + .toggle-slider:before {
            transform: translateX(16px);
          }
          
          &:disabled + .toggle-slider {
            opacity: 0.5;
            cursor: not-allowed;
          }
        }
        
        .toggle-slider {
          position: absolute;
          cursor: pointer;
          top: 0;
          left: 0;
          right: 0;
          bottom: 0;
          background: rgba(120, 120, 128, 0.36);
          border-radius: 10px;
          transition: 0.2s;
          
          &:before {
            position: absolute;
            content: "";
            height: 16px;
            width: 16px;
            left: 2px;
            bottom: 2px;
            background: white;
            border-radius: 50%;
            transition: 0.2s;
            box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
          }
        }
      }
    }
  }
}
</style>
