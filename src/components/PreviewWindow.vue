<script setup>
import { ref } from "vue";
import { emit } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { useTauriEvent } from "../composables";
import PreviewPane from "./PreviewPane.vue";

const itemId = ref(null);
const keyboardState = ref({ currentlyPressed: [], itemShortcuts: [] });
const previewPaneRef = ref(null);

useTauriEvent("preview-item", (id) => {
    itemId.value = id;
});
useTauriEvent("keyboard-state-changed", (state) => {
    keyboardState.value = state;
});
useTauriEvent("window-hidden", () => previewPaneRef.value?.cancelEdit());

function handleRefresh(id) {
    itemId.value = id;
    emit("item-edited", id).catch((e) => console.error("Failed to report the edit:", e));
}
</script>

<template>
    <div v-if="itemId" id="wrapper" tabindex="-1" @keydown.escape="invoke('hide_app')">
        <PreviewPane
            ref="previewPaneRef"
            :item-id="itemId"
            :keyboard-state="keyboardState"
            @refresh="handleRefresh"
        />
    </div>
</template>

<style lang="less">
:root,
body,
#app {
    background: transparent !important;
    font-family: system-ui, sans-serif;
}

#wrapper {
    height: 100vh;
    width: 100vw;
    padding: 10px;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    font-family: system-ui, sans-serif;
}

:root {
    --footer-bg: #f3f4f6;
    --footer-border: #e5e7eb;
    --footer-text: #6b7280;
    --footer-text-hover: #111827;
}

@media (prefers-color-scheme: dark) {
    :root {
        --footer-bg: #00000033;
        --footer-border: #3e3e3e33;
        --footer-text: #9ca3af;
        --footer-text-hover: #f9fafb;
    }
}
</style>
