/**
 * Shortcuts for the selected item. They all use the Enter key and differ in
 * the modifier keys. They can't be configured.
 */

const NO_MODIFIERS = { metaKey: false, altKey: false, shiftKey: false, ctrlKey: false };

export const ITEM_SHORTCUTS = {
    paste: { id: "paste", label: "Paste", modifiers: NO_MODIFIERS },
    copy: { id: "copy", label: "Copy", modifiers: { ...NO_MODIFIERS, metaKey: true } },
    openDashboard: {
        id: "openDashboard",
        label: "Open in dashboard",
        modifiers: { ...NO_MODIFIERS, shiftKey: true },
    },
    pastePlain: {
        id: "pastePlain",
        label: "Paste as plain text",
        modifiers: { ...NO_MODIFIERS, altKey: true },
    },
    copyPlain: {
        id: "copyPlain",
        label: "Copy as plain text",
        modifiers: { ...NO_MODIFIERS, altKey: true, shiftKey: true },
    },
};

/** The shortcut for a keyboard event with the Enter key, if there is one. */
export function findMatchingShortcut(event) {
    if (event.code !== "Enter" && event.code !== "NumpadEnter") return null;
    return (
        Object.values(ITEM_SHORTCUTS).find(({ modifiers }) =>
            Object.entries(modifiers).every(([key, isDown]) => event[key] === isDown),
        ) ?? null
    );
}

/** Shortcuts that use exactly the pressed modifier keys. */
export function getFilteredShortcuts(pressed) {
    const isPressed = {
        ctrlKey: pressed.includes("Control"),
        altKey: pressed.includes("Alt"),
        shiftKey: pressed.includes("Shift"),
        metaKey: pressed.includes("Meta"),
    };
    return Object.values(ITEM_SHORTCUTS).filter(({ modifiers }) =>
        Object.entries(isPressed).every(([key, isDown]) => modifiers[key] === isDown),
    );
}

/** For example `⌥⇧Enter`. */
export function formatShortcut({ modifiers }) {
    return [
        modifiers.ctrlKey && "⌃",
        modifiers.altKey && "⌥",
        modifiers.shiftKey && "⇧",
        modifiers.metaKey && "⌘",
        "Enter",
    ]
        .filter(Boolean)
        .join("");
}
