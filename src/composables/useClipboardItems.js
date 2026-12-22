import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

const PAGE_SIZE = 40;
/** A refresh reloads what was already loaded, up to this many items. */
const MAX_REFRESH = 400;

function toItem(item) {
    const isFile = item.type === "file" || item.type === "files";
    return {
        id: item.id,
        text: item.summary ?? "",
        lastCopied: Date.parse(item.date),
        firstCopied: Date.parse(item.firstDate ?? item.date),
        copies: item.copyCount ?? 1,
        files: isFile && Array.isArray(item.data) ? item.data : [],
        isImage: item.type === "image",
        thumbnail: item.type === "image" ? item.data : null,
        isHtml: item.detectedFormats?.includes("html") ?? false,
    };
}

/** The history, or the matches for `searchQuery`, loaded page by page. */
export function useClipboardItems() {
    const items = ref([]);
    const totalItems = ref(0);
    const searchQuery = ref("");
    const hasLoaded = ref(false);
    const hasMore = ref(false);
    const isLoading = ref(false);
    const isLoadingMore = ref(false);
    const error = ref(null);
    let latest = 0;

    const fetchPage = async (offset, limit) =>
        (await invoke("get_history", { limit, offset, query: searchQuery.value })).map(toItem);

    /**
     * Load the list again. With `reset`, only the first page.
     * Resolves to false when the result was not used.
     */
    async function load({ reset = false } = {}) {
        const request = ++latest;
        const limit = reset
            ? PAGE_SIZE
            : Math.min(Math.max(items.value.length, PAGE_SIZE), MAX_REFRESH);
        isLoading.value = true;
        isLoadingMore.value = false;
        try {
            const page = await fetchPage(0, limit);
            if (request !== latest) return false;
            items.value = page;
            hasMore.value = page.length === limit;
            hasLoaded.value = true;
            error.value = null;
            return true;
        } catch (e) {
            if (request === latest) {
                console.error("Failed to load the history:", e);
                error.value = String(e);
            }
            return false;
        } finally {
            if (request === latest) isLoading.value = false;
        }
    }

    async function loadMore() {
        if (!hasMore.value || isLoading.value || isLoadingMore.value) return;
        const request = latest;
        isLoadingMore.value = true;
        try {
            const page = await fetchPage(items.value.length, PAGE_SIZE);
            if (request !== latest) return;
            // Items move when something is copied between two pages.
            const known = new Set(items.value.map((item) => item.id));
            items.value = items.value.concat(page.filter((item) => !known.has(item.id)));
            hasMore.value = page.length === PAGE_SIZE;
        } catch (e) {
            if (request === latest) console.error("Failed to load more items:", e);
        } finally {
            if (request === latest) isLoadingMore.value = false;
        }
    }

    async function loadTotal() {
        try {
            totalItems.value = (await invoke("get_stats")).totalItems;
        } catch (e) {
            console.error("Failed to count the items:", e);
        }
    }

    return {
        items,
        totalItems,
        searchQuery,
        hasLoaded,
        hasMore,
        isLoading,
        isLoadingMore,
        error,
        load,
        loadMore,
        loadTotal,
    };
}
