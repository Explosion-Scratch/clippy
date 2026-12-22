<script setup>
import { computed } from "vue";
import { formatShortcut, ITEM_SHORTCUTS } from "../utils/itemShortcuts";

const props = defineProps({
    keyboardState: {
        type: Object,
        default: () => ({ currentlyPressed: [], itemShortcuts: [] })
    },
    isEditable: {
        type: Boolean,
        default: true
    },
    isInline: {
        type: Boolean,
        default: false
    }
});

defineEmits(["edit"]);

const displayShortcuts = computed(() => {
    return props.keyboardState.itemShortcuts || [];
});

const showDefaultHint = computed(() => {
    return displayShortcuts.value.length === 0;
});
</script>

<template>
    <div class="preview-footer" :class="{ 'inline-footer': isInline }">
        <template v-if="showDefaultHint">
            <button
                v-if="isEditable"
                class="edit-button"
                title="Edit the text (or double-click it)"
                @click="$emit('edit')"
            >
                Edit
            </button>
            <div class="shortcut-group">
                <span class="shortcut-label">{{ ITEM_SHORTCUTS.paste.label }}</span>
                <span class="shortcut-key">{{ formatShortcut(ITEM_SHORTCUTS.paste) }}</span>
            </div>
        </template>
        <template v-else>
            <div 
                v-for="shortcut in displayShortcuts" 
                :key="shortcut.id" 
                class="shortcut-group"
            >
                <span class="shortcut-label">{{ shortcut.label }}</span>
                <span class="shortcut-key">{{ formatShortcut(shortcut) }}</span>
            </div>
        </template>
    </div>
</template>

<style scoped>
.preview-footer {
    height: 24px;
    background-color: var(--footer-bg, #f3f4f6);
    border-top: 1px solid var(--footer-border, #e5e7eb);
    display: flex;
    align-items: center;
    justify-content: space-evenly;
    padding: 0 12px;
    font-size: 10px;
    color: var(--footer-text, #6b7280);
    user-select: none;
    flex-shrink: 0;
    font-family: system-ui, sans-serif;
    border-radius: 6px;
    gap: 8px;
}

.preview-footer.inline-footer {
    --inline-bg: #fff5;
    background-color: var(--inline-bg);
    border-top: none;
}

.shortcut-group {
    display: flex;
    align-items: center;
    gap: 4px;
}

.edit-button {
    padding: 2px 8px;
    border: none;
    border-radius: 4px;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
}

.edit-button:hover {
    background: rgba(127, 127, 127, 0.2);
}

.shortcut-label {
    white-space: nowrap;
}

.shortcut-key {
    font-family: system-ui, sans-serif;
    opacity: 0.7;
}

@media (prefers-color-scheme: dark) {
    .preview-footer {
        --footer-bg: #00000033;
        --footer-border: #3e3e3e33;
        --footer-text: #9ca3af;
    }
    
    .preview-footer.inline-footer {
        --inline-bg: #fff1;
        background-color: var(--inline-bg);
        border-top: none;
    }
}
</style>
