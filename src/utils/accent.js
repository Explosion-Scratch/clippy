export const DEFAULT_ACCENT = "#20b2aa";

/** Use a `#rrggbb` color as the accent color of this window. */
export function applyAccentColor(hex) {
    if (!/^#[0-9a-f]{6}$/i.test(hex)) return;
    const [r, g, b] = [1, 3, 5].map((start) => parseInt(hex.slice(start, start + 2), 16));
    const { style } = document.documentElement;
    style.setProperty("--accent", hex);
    style.setProperty("--accent-transparent", `rgba(${r}, ${g}, ${b}, 0.25)`);
}
