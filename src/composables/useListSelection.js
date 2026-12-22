import { ref, computed, nextTick } from "vue";

const NEAR_END = 5;

/**
 * Selection in a scrollable list, by keyboard and by pointer.
 *
 * @param {Ref<Array>} items - The items of the list
 * @param {Object} options
 * @param {Ref<HTMLElement>} options.listRef - The scrollable element
 * @param {Function} options.onNearEnd - Called when the selection nears the end
 */
export function useListSelection(items, { listRef, onNearEnd }) {
    const selectedIndex = ref(-1);
    const selectedItem = computed(() => items.value[selectedIndex.value] ?? null);
    let pointer = null;

    async function scrollToSelection() {
        await nextTick();
        listRef.value?.querySelector(".is-selected")?.scrollIntoView({ block: "nearest" });
    }

    async function scrollToTop() {
        await nextTick();
        if (listRef.value) listRef.value.scrollTop = 0;
    }

    function select(index) {
        selectedIndex.value = Math.min(index, items.value.length - 1);
    }

    function moveTo(index) {
        if (index < 0 || index >= items.value.length) return;
        select(index);
        scrollToSelection();
        if (index >= items.value.length - NEAR_END) onNearEnd();
    }

    /**
     * Select the item under the pointer, but only when the pointer itself
     * moved. Opening or scrolling the list also puts items under it.
     */
    function onPointerMove(index, event) {
        const previous = pointer;
        pointer = { x: event.screenX, y: event.screenY };
        if (!previous || (previous.x === pointer.x && previous.y === pointer.y)) return;
        if (index !== selectedIndex.value) select(index);
    }

    function reset() {
        pointer = null;
        select(0);
        scrollToTop();
    }

    return {
        selectedIndex,
        selectedItem,
        select,
        selectNext: () => moveTo(selectedIndex.value + 1),
        selectPrevious: () => moveTo(selectedIndex.value - 1),
        moveTo,
        onPointerMove,
        reset,
    };
}
