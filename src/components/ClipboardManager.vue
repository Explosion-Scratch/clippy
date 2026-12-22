<script setup>
import { ref, computed, onMounted, onUnmounted, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { emitTo } from "@tauri-apps/api/event";
import { getCurrentWindow, PhysicalPosition, PhysicalSize } from "@tauri-apps/api/window";
import ClipboardItem from "./ClipboardItem.vue";
import PreviewPane from "./PreviewPane.vue";
import { showToast } from "../utils/ui";
import { findMatchingShortcut } from "../utils/itemShortcuts";
import {
    useClipboardItems,
    useListSelection,
    useModifierKeys,
    useTauriEvent,
} from "../composables";

const WINDOW_STATE_KEY = "clipboardManagerWindowState";
const INLINE_PREVIEW_MIN_WIDTH = 500;
const LOADING_INDICATOR_DELAY_MS = 300;
const SEARCH_DELAY_MS = 80;
const LOAD_MORE_DISTANCE = 200;

const listRef = ref(null);
const searchInputRef = ref(null);
const previewPaneRef = ref(null);
const windowWidth = ref(window.innerWidth);
const isShown = ref(false);
const isCycling = ref(false);
const isApiAvailable = ref(true);
const showLoadingStatus = ref(false);
/** Previews are only loaded while the window is visible. */
const previewId = ref(null);

const {
    items,
    totalItems,
    searchQuery,
    hasLoaded,
    isLoading,
    isLoadingMore,
    error,
    load,
    loadMore,
    loadTotal,
} = useClipboardItems();

const {
    selectedIndex,
    selectedItem,
    select,
    selectNext,
    selectPrevious,
    moveTo,
    onPointerMove,
    reset: resetSelection,
} = useListSelection(items, { listRef, onNearEnd: loadMore });

const showInlinePreview = computed(() => windowWidth.value >= INLINE_PREVIEW_MIN_WIDTH);

const keyboardState = useModifierKeys((state) => {
    if (showInlinePreview.value) return;
    emitTo("preview", "keyboard-state-changed", state).catch((e) => {
        console.error("Failed to send the keyboard state:", e);
    });
});

const statusItems = computed(() => {
    if (showLoadingStatus.value) return ["Loading..."];
    const item = selectedItem.value;
    if (!item) return [`${totalItems.value.toLocaleString()} items`];
    const firstCopied = new Date(item.firstCopied).toLocaleString(undefined, {
        dateStyle: "medium",
        timeStyle: "short",
    });
    return [firstCopied, item.copies === 1 ? "1 copy" : `${item.copies} copies`];
});

const emptyMessage = computed(() => {
    if (error.value) return error.value;
    return searchQuery.value.trim() ? "No results" : "Copy something to get started";
});

let searchTimer = null;
/** The refresh that is running, or the last one. */
let refreshing = Promise.resolve();

/**
 * Load the list again. The selected item stays selected, unless `reset` is set
 * or the newest item was selected. `selectId` selects another item.
 */
function refresh({ reset = false, selectId = null } = {}) {
    clearTimeout(searchTimer);
    searchTimer = null;
    refreshing = (async () => {
        if (!(await load({ reset }))) return;
        if (isCycling.value) {
            select(selectedIndex.value);
        } else if (reset) {
            resetSelection();
        } else {
            const id = selectId ?? (selectedIndex.value > 0 ? selectedItemId : null);
            const index = id ? items.value.findIndex((item) => item.id === id) : 0;
            select(index >= 0 ? index : selectedIndex.value);
        }
        fillList();
    })();
    return refreshing;
}

/** Remembered, because the selected item changes as soon as the list does. */
let selectedItemId = null;
watch(selectedIndex, () => (selectedItemId = selectedItem.value?.id ?? null), { flush: "sync" });

/** Wait until the list belongs to what was typed. */
async function settle() {
    if (searchTimer) refresh({ reset: true });
    await refreshing;
}

watch(searchQuery, () => {
    if (!isShown.value) return;
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => refresh({ reset: true }), SEARCH_DELAY_MS);
});

/** A tall window can show more than one page. */
function fillList() {
    requestAnimationFrame(handleScroll);
}

function handleScroll() {
    const list = listRef.value;
    if (!list || !isShown.value) return;
    if (list.scrollTop + list.clientHeight >= list.scrollHeight - LOAD_MORE_DISTANCE) {
        loadMore();
    }
}

watch(isLoading, (loading, _, onCleanup) => {
    showLoadingStatus.value = false;
    if (!loading) return;
    const timer = setTimeout(() => (showLoadingStatus.value = true), LOADING_INDICATOR_DELAY_MS);
    onCleanup(() => clearTimeout(timer));
});

watch([() => selectedItem.value?.id, showInlinePreview, isShown], ([id, isInline, shown]) => {
    if (!shown) return;
    previewId.value = isInline ? (id ?? null) : null;
    const request =
        id && !isInline ? invoke("preview_item", { id }) : invoke("hide_preview");
    request.catch((e) => console.error("Failed to update the preview:", e));
});

useTauriEvent("window-shown", () => {
    isShown.value = true;
    resetSelection();
    refresh({ reset: true });
    searchInputRef.value?.focus();
});

useTauriEvent("window-hidden", () => {
    isShown.value = false;
    isCycling.value = false;
    searchQuery.value = "";
    previewPaneRef.value?.cancelEdit();
    resetSelection();
    // The next time the window opens, it starts with the current list.
    refresh({ reset: true });
    saveWindowState();
});

useTauriEvent("clipboard-changed", () => {
    isApiAvailable.value = true;
    refresh({ reset: !isShown.value });
    loadTotal();
});

useTauriEvent("api-unavailable", () => {
    isApiAvailable.value = false;
});

useTauriEvent("item-edited", (id) => refresh({ selectId: id }));

useTauriEvent("shortcut-pressed", () => {
    if (!isShown.value || items.value.length === 0) return;
    const next = isCycling.value ? (selectedIndex.value + 1) % items.value.length : 1;
    isCycling.value = true;
    moveTo(Math.min(next, items.value.length - 1));
});

useTauriEvent("shortcut-released", async () => {
    if (!isCycling.value) return;
    // The list may still be from before the last copy.
    await refreshing;
    if (!isCycling.value) return;
    isCycling.value = false;
    pasteItem(selectedItem.value);
});

async function run(command, args, failure) {
    try {
        await invoke(command, args);
    } catch (e) {
        console.error(`${failure}:`, e);
        showToast(failure);
    }
}

function pasteItem(item, plain = false) {
    if (item) run("paste_item", { id: item.id, plain }, "The item could not be pasted");
}

function copyItem(item, plain = false) {
    if (item) run("copy_item", { id: item.id, plain }, "The item could not be copied");
}

const itemActions = {
    paste: (item) => pasteItem(item),
    pastePlain: (item) => pasteItem(item, true),
    copy: (item) => copyItem(item),
    copyPlain: (item) => copyItem(item, true),
    openDashboard: (item) =>
        run("open_in_dashboard", { id: item.id }, "The dashboard could not be opened"),
};

async function useSelection(action) {
    await settle();
    if (selectedItem.value) action(selectedItem.value);
}

async function restartApi() {
    showToast("Restarting...");
    await run("restart_api", {}, "The clipboard service could not be restarted");
}

function handleKeyDown(event) {
    // The text of an item is being edited, or an input method is composing.
    if (event.target.tagName === "TEXTAREA" || event.isComposing) return;

    if (event.key === "Escape") {
        event.preventDefault();
        run("hide_app", {}, "The window could not be hidden");
    } else if (event.key === "ArrowDown") {
        event.preventDefault();
        selectNext();
    } else if (event.key === "ArrowUp") {
        event.preventDefault();
        selectPrevious();
    } else if (!isCycling.value) {
        handleActionKey(event);
    }
}

function handleActionKey(event) {
    if (event.code === "Enter" || event.code === "NumpadEnter") {
        event.preventDefault();
        useSelection(itemActions[findMatchingShortcut(event)?.id] ?? itemActions.paste);
        return;
    }
    if (!event.metaKey || event.shiftKey || event.altKey || event.ctrlKey) return;
    if (event.key === ",") {
        event.preventDefault();
        run("open_settings", {}, "The settings could not be opened");
    } else if (/^[0-9]$/.test(event.key)) {
        event.preventDefault();
        pasteItem(items.value[(Number(event.key) + 9) % 10]);
    }
}

function handlePointer(index, event) {
    if (!isCycling.value) onPointerMove(index, event);
}

function handlePointerLeave() {
    if (isShown.value) invoke("pointer_left").catch(() => {});
}

function handleResize() {
    windowWidth.value = window.innerWidth;
    fillList();
}

async function saveWindowState() {
    try {
        const current = getCurrentWindow();
        const [{ x, y }, { width, height }] = await Promise.all([
            current.outerPosition(),
            current.innerSize(),
        ]);
        localStorage.setItem(WINDOW_STATE_KEY, JSON.stringify({ x, y, width, height }));
    } catch (e) {
        console.error("Failed to save the window position:", e);
    }
}

async function restoreWindowState() {
    try {
        const saved = JSON.parse(localStorage.getItem(WINDOW_STATE_KEY));
        if (!saved) return;
        const current = getCurrentWindow();
        await current.setPosition(new PhysicalPosition(saved.x, saved.y));
        await current.setSize(new PhysicalSize(saved.width, saved.height));
    } catch (e) {
        console.error("Failed to restore the window position:", e);
    }
}

onMounted(async () => {
    document.addEventListener("keydown", handleKeyDown);
    document.documentElement.addEventListener("mouseleave", handlePointerLeave);
    window.addEventListener("resize", handleResize);
    await restoreWindowState();
    // The window may have been opened before the page was ready.
    isShown.value = await getCurrentWindow().isVisible();
    refresh({ reset: true });
    loadTotal();
    searchInputRef.value?.focus();
});

onUnmounted(() => {
    document.removeEventListener("keydown", handleKeyDown);
    document.documentElement.removeEventListener("mouseleave", handlePointerLeave);
    window.removeEventListener("resize", handleResize);
    clearTimeout(searchTimer);
});
</script>

<template>
    <div class="clipboard-manager">
        <input
            ref="searchInputRef"
            v-model="searchQuery"
            type="text"
            class="search-input"
            :placeholder="`Search ${totalItems.toLocaleString()} items`"
            autocapitalize="off"
            autocomplete="off"
            autocorrect="off"
            spellcheck="false"
        />

        <div class="content-area" :class="{ 'has-preview': showInlinePreview }">
            <div class="items-container">
                <div v-if="!isApiAvailable" class="api-error-banner">
                    <span>The clipboard service is not responding.</span>
                    <button @click="restartApi">Restart</button>
                </div>
                <div v-if="items.length === 0 && (hasLoaded || error)" class="empty-state">
                    <p>{{ emptyMessage }}</p>
                </div>
                <div v-else ref="listRef" class="clipboard-list" @scroll.passive="handleScroll">
                    <ClipboardItem
                        v-for="(item, index) in items"
                        :key="item.id"
                        :item="item"
                        :index="index"
                        :selected="index === selectedIndex"
                        @mousemove="handlePointer(index, $event)"
                        @click="pasteItem(item)"
                    />
                    <div v-if="isLoadingMore" class="loading-more"><div class="spinner"></div></div>
                </div>
            </div>
            <div v-if="showInlinePreview" class="inline-preview">
                <PreviewPane
                    ref="previewPaneRef"
                    :item-id="previewId"
                    :keyboard-state="keyboardState"
                    is-inline
                    @refresh="(id) => refresh({ selectId: id })"
                />
            </div>
        </div>

        <div class="status-bar">
            <span v-for="status in statusItems" :key="status">{{ status }}</span>
        </div>
    </div>
</template>

<style lang="less">
.clipboard-manager {
    display: flex;
    flex-direction: column;
    gap: 10px;
    height: 100vh;
    padding: 11px 8px 8px;
    overflow: hidden;
    font-family: system-ui, sans-serif;
    color: var(--text-primary);

    .content-area {
        display: flex;
        flex: 1;
        gap: 10px;
        min-height: 0;
        overflow: hidden;

        &.has-preview .items-container {
            flex: 0 0 45%;
            max-width: 45%;
        }
    }

    .items-container {
        display: flex;
        flex: 1;
        flex-direction: column;
        min-width: 0;
        overflow: hidden;
    }

    .inline-preview {
        display: flex;
        flex: 1;
        flex-direction: column;
        min-width: 0;
        overflow: hidden;
        border-radius: 4px;
    }

    .clipboard-list {
        display: flex;
        flex: 1;
        flex-direction: column;
        gap: 1px;
        overflow-y: auto;
        overscroll-behavior: none;
        scrollbar-width: none;

        &::-webkit-scrollbar {
            display: none;
        }
    }

    .loading-more {
        display: flex;
        flex-shrink: 0;
        align-items: center;
        justify-content: center;
        height: 30px;
    }

    .spinner {
        width: 16px;
        height: 16px;
        border: 2px solid var(--border-color);
        border-top-color: var(--accent);
        border-radius: 50%;
        animation: spin 1s linear infinite;
    }

    .search-input {
        width: 100%;
        padding: 5px 8px;
    }

    .empty-state {
        padding: 0 12px;
        font-size: 0.85em;
        text-align: center;
        overflow-wrap: anywhere;
        color: var(--text-secondary);
    }

    .status-bar {
        display: flex;
        flex-shrink: 0;
        align-items: center;
        justify-content: space-evenly;
        height: 20px;
        padding: 4px 12px;
        overflow: hidden;
        border-radius: 4px;
        font-size: 0.75em;
        font-weight: 300;
        white-space: nowrap;
        background: var(--bg-status);
        color: var(--text-secondary);
    }
}

.api-error-banner {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 8px;
    margin-bottom: 6px;
    padding: 6px 10px;
    border: 1px solid rgba(239, 68, 68, 0.4);
    border-radius: 6px;
    font-size: 11px;
    background: rgba(239, 68, 68, 0.15);

    span {
        flex: 1;
    }

    button {
        padding: 3px 8px;
        border: none;
        border-radius: 4px;
        font-size: 10px;
        background: var(--accent);
        color: var(--accent-text);
    }
}

@keyframes spin {
    to {
        transform: rotate(360deg);
    }
}
</style>
