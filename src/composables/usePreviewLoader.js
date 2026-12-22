import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

/** Most previews arrive faster than this, so the old one stays until then. */
const SLOW_AFTER_MS = 120;
const MAX_TEXT_CHARS = 20000;

/**
 * Loads previews. Only the latest one counts: starting another load, or
 * cancelling, also stops the work in the backend.
 */
export function usePreviewLoader() {
    const isSlow = ref(false);
    const loadingText = ref("");
    const error = ref(null);
    let latest = 0;
    let slowTimer = null;

    function finish() {
        clearTimeout(slowTimer);
        isSlow.value = false;
        loadingText.value = "";
    }

    function cancel() {
        latest++;
        finish();
        error.value = null;
        invoke("cancel_preview").catch(() => {});
    }

    /** Show the plain text while the formatted preview takes long. */
    async function showText(id, request) {
        isSlow.value = true;
        try {
            const { text } = await invoke("get_item_text", { id });
            if (request === latest && isSlow.value) {
                loadingText.value = (text ?? "").slice(0, MAX_TEXT_CHARS);
            }
        } catch {
            // The formatted preview reports what went wrong.
        }
    }

    /** Resolves to null when the preview failed or is no longer needed. */
    async function load(id) {
        const request = ++latest;
        finish();
        error.value = null;
        slowTimer = setTimeout(() => showText(id, request), SLOW_AFTER_MS);
        try {
            const preview = await invoke("get_preview_content", { id });
            return request === latest ? preview : null;
        } catch (e) {
            if (request === latest) {
                console.error("Failed to load the preview:", e);
                error.value = "This item can't be previewed.";
            }
            return null;
        } finally {
            if (request === latest) finish();
        }
    }

    return { isSlow, loadingText, error, load, cancel };
}
