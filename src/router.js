import { createRouter, createWebHistory } from "vue-router";

/** Every window shows one of these pages. */
export default createRouter({
    history: createWebHistory(),
    routes: [
        { path: "/", component: () => import("./components/ClipboardManager.vue") },
        { path: "/preview", component: () => import("./components/PreviewWindow.vue") },
        { path: "/settings", component: () => import("./components/Settings.vue") },
        { path: "/welcome", component: () => import("./components/Welcome.vue") },
    ],
});
