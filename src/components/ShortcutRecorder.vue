<script setup>
import { computed, onUnmounted, ref } from 'vue';
import { invoke } from '@tauri-apps/api/core';

const shortcut = defineModel({ type: String, required: true });
defineProps({ compact: { type: Boolean, default: false } });

/** Emitted with the new shortcut after it was recorded. */
const emit = defineEmits(['change']);

const isRecording = ref(false);

const modifierMap = {
  Control: '⌃',
  Alt: '⌥',
  Shift: '⇧',
  Meta: '⌘'
};

const keyDisplayMap = {
  ArrowUp: '↑',
  ArrowDown: '↓',
  ArrowLeft: '←',
  ArrowRight: '→',
  Escape: 'Esc',
  Backspace: '⌫',
  Delete: '⌦',
  Enter: '↵',
  Tab: '⇥',
  Space: 'Space'
};

const codeToKeyMap = {
  KeyA: 'A', KeyB: 'B', KeyC: 'C', KeyD: 'D', KeyE: 'E',
  KeyF: 'F', KeyG: 'G', KeyH: 'H', KeyI: 'I', KeyJ: 'J',
  KeyK: 'K', KeyL: 'L', KeyM: 'M', KeyN: 'N', KeyO: 'O',
  KeyP: 'P', KeyQ: 'Q', KeyR: 'R', KeyS: 'S', KeyT: 'T',
  KeyU: 'U', KeyV: 'V', KeyW: 'W', KeyX: 'X', KeyY: 'Y',
  KeyZ: 'Z',
  Digit0: '0', Digit1: '1', Digit2: '2', Digit3: '3', Digit4: '4',
  Digit5: '5', Digit6: '6', Digit7: '7', Digit8: '8', Digit9: '9',
  F1: 'F1', F2: 'F2', F3: 'F3', F4: 'F4', F5: 'F5', F6: 'F6',
  F7: 'F7', F8: 'F8', F9: 'F9', F10: 'F10', F11: 'F11', F12: 'F12',
  Escape: 'Escape', Backspace: 'Backspace', Tab: 'Tab',
  Enter: 'Enter', Space: 'Space',
  ArrowUp: 'ArrowUp', ArrowDown: 'ArrowDown',
  ArrowLeft: 'ArrowLeft', ArrowRight: 'ArrowRight',
  Delete: 'Delete', Home: 'Home', End: 'End',
  PageUp: 'PageUp', PageDown: 'PageDown',
  Period: '.', Comma: ',', Slash: '/', Backslash: '\\',
  BracketLeft: '[', BracketRight: ']',
  Semicolon: ';', Quote: "'", Backquote: '`',
  Minus: '-', Equal: '='
};

const MODIFIER_KEYS = ['Control', 'Alt', 'Shift', 'Meta'];

const displayShortcut = computed(() =>
  shortcut.value.split('+').map(part => modifierMap[part] ?? keyDisplayMap[part] ?? part).join('')
);

/** The current shortcut must not open the clipboard window while recording. */
function setShortcutActive(active) {
  invoke('set_shortcut_active', { active }).catch(error => {
    console.error('Failed to pause or resume the shortcut:', error);
  });
}

function handleKeyDown(e) {
  e.preventDefault();
  e.stopPropagation();
  if (e.repeat) return;

  if (e.code === 'Escape') {
    stopRecording();
    return;
  }

  const pressed = [e.ctrlKey, e.altKey, e.shiftKey, e.metaKey];
  const modifiers = MODIFIER_KEYS.filter((_, index) => pressed[index]);
  const key = codeToKeyMap[e.code];
  // With only Shift, the shortcut would make it impossible to type the key.
  if (!key || modifiers.length === 0 || modifiers.join() === 'Shift') return;

  isRecording.value = false;
  document.removeEventListener('keydown', handleKeyDown, true);
  shortcut.value = [...modifiers, key].join('+');
  emit('change', shortcut.value);
}

function startRecording() {
  if (isRecording.value) return;
  isRecording.value = true;
  setShortcutActive(false);
  document.addEventListener('keydown', handleKeyDown, true);
}

function stopRecording() {
  if (!isRecording.value) return;
  isRecording.value = false;
  document.removeEventListener('keydown', handleKeyDown, true);
  setShortcutActive(true);
}

onUnmounted(stopRecording);
</script>

<template>
  <div class="shortcut-recorder" :class="{ compact }">
    <div class="shortcut-row">
      <div 
        class="shortcut-display" 
        :class="{ recording: isRecording }"
        @click="startRecording"
      >
        <span v-if="!isRecording" class="shortcut-keys">{{ displayShortcut }}</span>
        <span v-else class="recording-hint">Press a key combination...</span>
      </div>
      
      <button 
        v-if="isRecording" 
        class="btn cancel"
        @click="stopRecording"
      >
        Cancel
      </button>
      <button 
        v-else 
        class="btn change"
        @click="startRecording"
      >
        Change
      </button>
    </div>
  </div>
</template>

<style lang="less" scoped>
.shortcut-recorder {
  .shortcut-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  
  .shortcut-display {
    flex: 1;
    background: rgba(0, 0, 0, 0.04);
    border: 1px solid var(--settings-border-color, rgba(0, 0, 0, 0.1));
    border-radius: 6px;
    padding: 8px 14px;
    text-align: center;
    cursor: pointer;
    transition: all 0.2s;
    
    &:hover {
      background: rgba(0, 0, 0, 0.06);
    }
    
    &.recording {
      background: var(--accent-transparent, rgba(32, 178, 170, 0.15));
      border-color: var(--accent);
      box-shadow: 0 0 0 2px var(--accent-transparent, rgba(32, 178, 170, 0.2));
    }
    
    .shortcut-keys {
      font-size: 18px;
      font-weight: 500;
      letter-spacing: 2px;
      color: var(--text-primary);
    }
    
    .recording-hint {
      font-size: 12px;
      color: var(--accent);
    }
  }
  
  .btn {
    padding: 8px 14px;
    border-radius: 6px;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    transition: all 0.15s;
    border: 1px solid rgba(0, 0, 0, 0.1);
    
    &.change {
      background: rgba(0, 0, 0, 0.04);
      color: var(--text-primary);
      
      &:hover {
        background: rgba(0, 0, 0, 0.08);
      }
    }
    
    &.cancel {
      background: rgba(255, 59, 48, 0.1);
      color: #FF3B30;
      border-color: rgba(255, 59, 48, 0.2);
      
      &:hover {
        background: rgba(255, 59, 48, 0.15);
      }
    }
  }
  
  &.compact {
    .shortcut-display {
      padding: 6px 12px;
      border-radius: 4px;
      
      .shortcut-keys {
        font-size: 14px;
        letter-spacing: 1px;
      }
      
      .recording-hint {
        font-size: 10px;
      }
    }
    
    .btn {
      padding: 6px 12px;
      font-size: 11px;
    }
  }
}

@media (prefers-color-scheme: dark) {
  .shortcut-recorder {
    .shortcut-display {
      background: rgba(255, 255, 255, 0.06);
      border-color: rgba(255, 255, 255, 0.15);
      
      &:hover {
        background: rgba(255, 255, 255, 0.1);
      }
    }
    
    .btn.change {
      background: rgba(255, 255, 255, 0.08);
      border-color: rgba(255, 255, 255, 0.15);
      
      &:hover {
        background: rgba(255, 255, 255, 0.12);
      }
    }
  }
}
</style>
