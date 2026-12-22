import { reactive, onMounted, onUnmounted } from "vue";
import { getFilteredShortcuts } from "../utils/itemShortcuts";

const MODIFIERS = {
    Control: "ctrlKey",
    Alt: "altKey",
    Shift: "shiftKey",
    Meta: "metaKey",
};

/**
 * Tracks which modifier keys are held and which item shortcuts they lead to.
 *
 * @param {Function} [onChange] - Called with the new state
 */
export function useModifierKeys(onChange) {
    const state = reactive({ currentlyPressed: [], itemShortcuts: [] });

    function update(event) {
        const pressed = Object.keys(MODIFIERS).filter((name) => event[MODIFIERS[name]]);
        if (pressed.join() === state.currentlyPressed.join()) return;
        state.currentlyPressed = pressed;
        state.itemShortcuts = pressed.length ? getFilteredShortcuts(pressed) : [];
        onChange?.({ ...state });
    }

    // Keys released while another window has the focus are not reported here.
    const clear = () => update({});

    onMounted(() => {
        document.addEventListener("keydown", update);
        document.addEventListener("keyup", update);
        window.addEventListener("blur", clear);
    });

    onUnmounted(() => {
        document.removeEventListener("keydown", update);
        document.removeEventListener("keyup", update);
        window.removeEventListener("blur", clear);
    });

    return state;
}
