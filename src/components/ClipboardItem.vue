<script setup>
import { computed } from "vue";

const ICONS = {
    folder: "M216,72H130.67L102.93,51.2a16.12,16.12,0,0,0-9.6-3.2H40A16,16,0,0,0,24,64V200a16,16,0,0,0,16,16H216.89A15.13,15.13,0,0,0,232,200.89V88A16,16,0,0,0,216,72Z",
    image: "M216,40H40A16,16,0,0,0,24,56V200a16,16,0,0,0,16,16H216a16,16,0,0,0,16-16V56A16,16,0,0,0,216,40ZM148,108a8,8,0,1,1,8-8A8,8,0,0,1,148,108Zm52,92H56a8,8,0,0,1-5.66-13.66l33-33a8,8,0,0,1,11.32,0L116,174.63l49.17-49.17a8,8,0,0,1,11.32,0L213.66,162.63A8,8,0,0,1,208,176Z",
    link: "M137.54,186.36a8,8,0,0,1,0,11.31l-9.94,10a56,56,0,0,1-79.22-79.27l24.12-24.12a56,56,0,0,1,76.81-2.28,8,8,0,1,1-10.64,12,40,40,0,0,0-54.85,1.63L59.7,139.72a40,40,0,0,0,56.58,56.58l9.94-9.94A8,8,0,0,1,137.54,186.36Zm70.08-138a56.08,56.08,0,0,0-79.22,0l-9.94,9.95a8,8,0,0,0,11.32,11.31l9.94-9.94a40,40,0,0,1,56.58,56.58l-24.11,24.12a40,40,0,0,1-54.85,1.63,8,8,0,1,0-10.64,12,56,56,0,0,0,76.81-2.28l24.12-24.12A56.08,56.08,0,0,0,207.62,48.38Z",
    code: "M69.12,94.15,28.5,128l40.62,33.85a8,8,0,1,1-10.24,12.29l-48-40a8,8,0,0,1,0-12.29l48-40a8,8,0,0,1,10.24,12.3Zm176,27.7-48-40a8,8,0,1,0-10.24,12.3L227.5,128l-40.62,33.85a8,8,0,1,0,10.24,12.29l48-40a8,8,0,0,0,0-12.29ZM162.73,32.48a8,8,0,0,0-10.25,4.79l-64,176a8,8,0,0,0,4.79,10.26A8.14,8.14,0,0,0,96,224a8,8,0,0,0,7.52-5.27l64-176A8,8,0,0,0,162.73,32.48Z",
    text: "M213.66,82.34l-56-56A8,8,0,0,0,152,24H56A16,16,0,0,0,40,40V216a16,16,0,0,0,16,16H200a16,16,0,0,0,16-16V88A8,8,0,0,0,213.66,82.34ZM160,51.31,188.69,80H160ZM200,216H56V40h88V88a8,8,0,0,0,8,8h48V216Z",
};
const MAX_CHARS = 200;
const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const props = defineProps({
    item: { type: Object, required: true },
    index: { type: Number, required: true },
    selected: { type: Boolean, default: false },
});

const text = computed(() => {
    const { files, isImage, text } = props.item;
    if (files.length > 0) {
        const name = files[0].split("/").filter(Boolean).pop() ?? files[0];
        return files.length > 1 ? `${name} +${files.length - 1} more` : name;
    }
    const line = text.slice(0, MAX_CHARS).trim();
    return line || (isImage ? "Image" : "Empty text");
});

const color = computed(() => {
    const value = props.item.text.trim();
    const isColor = value.length < 40 && /^(#|rgb|hsl|oklch)/i.test(value);
    return isColor && CSS.supports("color", value) ? value : null;
});

const icon = computed(() => {
    const { files, isImage, isHtml, text } = props.item;
    if (files.length > 0) return ICONS.folder;
    if (isImage) return ICONS.image;
    if (/^https?:\/\//.test(text.trim())) return ICONS.link;
    return isHtml ? ICONS.code : ICONS.text;
});

function formatAge(timestamp) {
    const date = new Date(timestamp);
    const seconds = Math.max(0, Math.floor((Date.now() - timestamp) / 1000));
    if (seconds < MINUTE) return `${seconds}s`;
    if (seconds < HOUR) return `${Math.floor(seconds / MINUTE)}m`;
    if (seconds < DAY) return `${Math.floor(seconds / HOUR)}h`;
    if (seconds < 7 * DAY) return `${Math.floor(seconds / DAY)}d`;
    if (seconds < 28 * DAY) return `${Math.floor(seconds / DAY / 7)}wk`;
    if (date.getFullYear() !== new Date().getFullYear()) return `${date.getFullYear()}`;
    return date.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

const info = computed(() => {
    if (!props.selected && props.index < 10) return `⌘${(props.index + 1) % 10}`;
    const { lastCopied, copies } = props.item;
    return copies > 1 ? `${formatAge(lastCopied)} (${copies}×)` : formatAge(lastCopied);
});
</script>

<template>
    <div class="clipboard-item" :class="{ 'is-selected': selected, 'has-image': item.thumbnail }">
        <img v-if="item.thumbnail" :src="item.thumbnail" alt="Image" />
        <template v-else>
            <div class="icon">
                <span v-if="color" class="color-swatch" :style="{ backgroundColor: color }"></span>
                <svg v-else xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 256 256">
                    <path fill="currentColor" :d="icon" />
                </svg>
            </div>
            <div class="text">{{ text }}</div>
        </template>
        <div class="info">{{ info }}</div>
    </div>
</template>

<style scoped lang="less">
.clipboard-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-shrink: 0;
    gap: 8px;
    height: 23px;
    padding: 1px 5px;
    overflow: hidden;
    border-radius: 4px;
    font-size: 0.8em;
    color: var(--text-primary);
    cursor: default;
    user-select: none;

    &.has-image {
        height: 80px;
        padding: 4px 5px;
    }

    &.is-selected {
        background: var(--accent);
        color: var(--accent-text);

        .info {
            color: inherit;
            opacity: 0.8;
        }
    }
}

img {
    height: 72px;
    min-width: 0;
    max-width: 80%;
    object-fit: contain;
    border-radius: 2px;
}

.icon {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 16px;
    height: 16px;
    opacity: 0.6;
}

.color-swatch {
    width: 10px;
    height: 10px;
    border: 1px solid rgba(0, 0, 0, 0.2);
    border-radius: 2px;
}

.text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.info {
    flex-shrink: 0;
    font-size: 0.8em;
    color: var(--text-secondary);
    opacity: 0.6;
}
</style>
