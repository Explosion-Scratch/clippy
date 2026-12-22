<script setup>
import { ref, watch, nextTick, onUnmounted, onMounted, computed } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { usePreviewLoader } from "../composables";
import { showToast } from "../utils/ui";
import PreviewFooter from "./PreviewFooter.vue";

const props = defineProps({
    itemId: { type: String, default: null },
    keyboardState: {
        type: Object,
        default: () => ({ currentlyPressed: [], itemShortcuts: [] }),
    },
    isInline: { type: Boolean, default: false },
});

/** Emitted with the id of the edited item, which replaces the original. */
const emit = defineEmits(["refresh"]);

const { isSlow, loadingText, error: loadError, load, cancel } = usePreviewLoader();

/** The preview on screen: `{ id, html, text, isEditable, richFormats }`. */
const preview = ref(null);
const isEditing = ref(false);
const isSaving = ref(false);
const editedText = ref("");
const originalText = ref("");
const isDiscarding = ref(false);
const saveError = ref(null);
const frameRef = ref(null);
const editTextareaRef = ref(null);

// While the next preview loads, the previous one is still visible.
const canEdit = computed(
    () => !!preview.value?.isEditable && preview.value.id === props.itemId && !loadError.value,
);
const showsPlainText = computed(
    () => props.keyboardState.currentlyPressed.includes("Alt") && !!preview.value?.text,
);

const isChanged = computed(() => editedText.value !== originalText.value);
const editStatus = computed(() => {
    if (isDiscarding.value) return "Discard your changes?";
    const size = `${editedText.value.length.toLocaleString()} characters`;
    return preview.value?.richFormats.length ? `${size} · saves as plain text` : size;
});

/** Add the accent color of the app to the document of a preview. */
function styleFrame(html) {
    const root = getComputedStyle(document.documentElement);
    const variables = ["--accent", "--accent-transparent"]
        .map((name) => `${name}: ${root.getPropertyValue(name)};`)
        .join(" ");
    return html
        .replace("<html", '<html class="compact"')
        .replace("</head>", () => `<style>:root { ${variables} }</style></head>`);
}

async function loadPreview(id) {
    cancelEdit();
    if (!id) {
        cancel();
        preview.value = null;
        return;
    }
    const result = await load(id);
    if (!result) return;
    const formats = result.formatsOrder.map((format) => result.data[format]).filter(Boolean);
    const plainText = result.data.text?.text;
    preview.value = {
        id,
        html: styleFrame(formats.find((format) => format.html)?.html ?? ""),
        text: plainText ?? formats.find((format) => format.text)?.text ?? "",
        isEditable: result.kind !== "file" && result.kind !== "image" && !!plainText,
        richFormats: result.formatsOrder.filter((format) => ["html", "rtf"].includes(format)),
    };
}

watch(() => props.itemId, loadPreview, { immediate: true });

async function setEditing(editing) {
    isEditing.value = editing;
    try {
        await invoke("set_editing", { editing });
    } catch (e) {
        console.error("Failed to change the focus:", e);
    }
}

async function startEdit() {
    if (!canEdit.value || isEditing.value) return;
    const { id } = preview.value;
    // The preview only contains the beginning of long texts.
    const text = await invoke("get_item_text", { id })
        .then((response) => response.text)
        .catch(() => null);
    if (text === null || id !== props.itemId) return;
    saveError.value = null;
    // A text field changes the line breaks, which is not an edit.
    originalText.value = text.replace(/\r\n?/g, "\n");
    editedText.value = originalText.value;
    isDiscarding.value = false;
    await setEditing(true);
    await nextTick();
    editTextareaRef.value?.focus();
    editTextareaRef.value?.setSelectionRange(0, 0);
}

/** Changes are only discarded after asking. */
function requestCancel() {
    if (isChanged.value && !isDiscarding.value) isDiscarding.value = true;
    else cancelEdit();
}

function keepEditing() {
    isDiscarding.value = false;
    editTextareaRef.value?.focus();
}

function insertTab() {
    // Deprecated, but the only way to insert text that can be undone.
    document.execCommand("insertText", false, "\t");
}

function cancelEdit() {
    if (!isEditing.value) return;
    saveError.value = null;
    setEditing(false);
}

async function saveEdit() {
    if (isSaving.value || !isChanged.value) return;
    isSaving.value = true;
    saveError.value = null;
    try {
        // The formatted versions still have the old text, and most apps would
        // paste them instead of the edited one.
        const formats = { text: editedText.value };
        preview.value.richFormats.forEach((format) => (formats[format] = null));
        const edited = await invoke("edit_item", { id: props.itemId, formats });
        await setEditing(false);
        emit("refresh", edited.id);
    } catch (e) {
        console.error("Failed to save the edited item:", e);
        saveError.value = "The changes could not be saved. Please try again.";
    } finally {
        isSaving.value = false;
    }
}

function handleMessage(event) {
    if (!frameRef.value || event.source !== frameRef.value.contentWindow) return;
    const { type, text, toast } = event.data ?? {};
    if (type === "copy" && typeof text === "string") {
        invoke("write_to_clipboard", { text }).catch((e) => {
            console.error("Failed to copy the text:", e);
        });
    } else if (type === "toast") {
        showToast(typeof toast === "string" ? toast : toast?.message, { bottom: "40px" });
    } else if (type === "edit") {
        startEdit();
    } else if (type === "close") {
        invoke("hide_app");
    }
}

onMounted(() => window.addEventListener("message", handleMessage));

onUnmounted(() => {
    window.removeEventListener("message", handleMessage);
    cancel();
});

defineExpose({ cancelEdit });
</script>

<template>
    <div class="preview-pane">
        <div v-if="isEditing" class="frame-shell">
            <div v-if="saveError" class="edit-error">{{ saveError }}</div>
            <textarea
                ref="editTextareaRef"
                v-model="editedText"
                class="edit-textarea"
                :disabled="isSaving"
                spellcheck="false"
                @input="isDiscarding = false"
                @keydown.escape.stop="requestCancel"
                @keydown.tab.exact.prevent="insertTab"
                @keydown.meta.enter.stop.prevent="saveEdit"
                @keydown.meta.s.stop.prevent="saveEdit"
            ></textarea>
            <div class="edit-actions">
                <span class="edit-status">{{ editStatus }}</span>
                <template v-if="isDiscarding">
                    <button class="cancel-btn" @click="keepEditing">Keep editing</button>
                    <button class="discard-btn" @click="cancelEdit">Discard</button>
                </template>
                <template v-else>
                    <button class="cancel-btn" :disabled="isSaving" @click="requestCancel">
                        Cancel
                    </button>
                    <button class="save-btn" :disabled="isSaving || !isChanged" @click="saveEdit">
                        {{ isSaving ? "Saving…" : "Save ⌘S" }}
                    </button>
                </template>
            </div>
        </div>
        <div v-else-if="loadError" class="error-state">{{ loadError }}</div>
        <div v-else-if="isSlow" class="loading-state">
            <pre v-if="loadingText" class="plain-text-preview">{{ loadingText }}</pre>
            <div v-else class="loading-placeholder">
                <div class="spinner"></div>
                <span>Loading preview...</span>
            </div>
        </div>
        <div v-else-if="preview" class="frame-shell">
            <pre v-if="showsPlainText" class="plain-text-preview">{{ preview.text }}</pre>
            <!-- Copied HTML must not get access to the app, so no allow-same-origin. -->
            <iframe
                v-show="!showsPlainText"
                ref="frameRef"
                class="content-frame"
                :srcdoc="preview.html"
                sandbox="allow-scripts"
            ></iframe>
        </div>
        <div v-else-if="isInline" class="frame-shell placeholder-shell">
            <div class="placeholder-content">Select an item to preview</div>
        </div>
        <PreviewFooter
            v-if="!isEditing"
            :keyboard-state="keyboardState"
            :is-editable="canEdit"
            :is-inline="isInline"
            @edit="startEdit"
        />
    </div>
</template>

<style scoped>
.preview-pane {
    height: 100%;
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 6px;
    overflow: hidden;
}

.frame-shell {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-height: 0;
}

.content-frame {
    flex: 1;
    width: 100%;
    border: none;
    border-radius: 4px;
    background: transparent;
}

.loading-state,
.error-state {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    color: var(--text-secondary, #6b7280);
    gap: 10px;
    font-size: 12px;
}

.loading-state {
    align-items: stretch;
    justify-content: flex-start;
    overflow: hidden;
}

.loading-placeholder {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
}

.plain-text-preview {
    flex: 1;
    margin: 0;
    padding: 8px;
    font-family: ui-monospace, monospace;
    font-size: 0.8em;
    line-height: 1.4;
    white-space: pre-wrap;
    word-break: break-word;
    overflow-y: auto;
    background: var(--bg-input, #ffffff);
    color: var(--text-primary, #111827);
    border-radius: 4px;
}

.error-state {
    color: var(--error-color, #ef4444);
}

.spinner {
    width: 20px;
    height: 20px;
    border: 2px solid var(--border-color, #e0e0e0);
    border-radius: 50%;
    border-top-color: var(--accent, #3b82f6);
    animation: spin 1s linear infinite;
}

@keyframes spin {
    to { transform: rotate(360deg); }
}

.edit-textarea {
    flex: 1;
    resize: none;
    padding: 8px;
    font-size: 0.8em;
    line-height: 1.4;
    border: none;
    background: var(--bg-input, #ffffff);
    color: var(--text-primary, #111827);
    font-family: ui-monospace, monospace;
    border-radius: 4px;
}

.edit-textarea:disabled {
    opacity: 0.6;
    cursor: not-allowed;
}

.edit-textarea:focus { outline: none; }

.edit-error {
    padding: 6px 8px;
    background: var(--error-bg, #fef2f2);
    color: var(--error-color, #ef4444);
    border-radius: 4px;
    font-size: 0.75em;
    text-align: center;
}

.edit-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 0;
}

.edit-status {
    margin-right: auto;
    padding-left: 4px;
    font-size: 0.7em;
    color: var(--text-secondary, #6b7280);
}

.cancel-btn,
.discard-btn,
.save-btn {
    padding: 4px 10px;
    border: none;
    border-radius: 4px;
    font-size: 0.75em;
    cursor: pointer;
}

.cancel-btn:disabled,
.save-btn:disabled {
    opacity: 0.6;
    cursor: not-allowed;
}

.cancel-btn {
    background: var(--bg-secondary, #e5e7eb);
    color: var(--text-primary, #111827);
}

.save-btn {
    background: var(--accent, #3b82f6);
    color: var(--accent-text, #ffffff);
}

.discard-btn {
    background: var(--error-color, #ef4444);
    color: #ffffff;
}

.placeholder-shell {
    align-items: center;
    justify-content: center;
    background: var(--bg-secondary, #f3f4f6);
    border-radius: 4px;
}

.placeholder-content {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    color: var(--text-secondary, #6b7280);
    font-size: 12px;
    opacity: 0.6;
}
</style>
