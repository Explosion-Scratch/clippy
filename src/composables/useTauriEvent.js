import { onMounted, onUnmounted } from "vue";
import { listen } from "@tauri-apps/api/event";

/** Handle a Tauri event for as long as the component is mounted. */
export function useTauriEvent(name, handler) {
    let listener = null;

    onMounted(() => {
        listener = listen(name, (event) => handler(event.payload));
        listener.catch((e) => console.error(`Failed to listen to ${name}:`, e));
    });

    onUnmounted(() => {
        listener?.then((stop) => stop()).catch(() => {});
    });
}
