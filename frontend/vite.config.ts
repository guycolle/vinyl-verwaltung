import react from "@vitejs/plugin-react";
import { VitePWA } from "vite-plugin-pwa";
import { defineConfig } from "vitest/config";

import packageJson from "./package.json" with { type: "json" };

const backend = "http://localhost:8080";

export default defineConfig({
  define: {
    __VERSION__: JSON.stringify(packageJson.version),
    // The commit, only known in the build of the image.
    __REVISION__: JSON.stringify((process.env["REVISION"] ?? "").slice(0, 7)),
  },
  plugins: [
    react(),
    VitePWA({
      registerType: "autoUpdate",
      // Registered in main.tsx. An injected inline script would violate the CSP.
      injectRegister: false,
      includeAssets: ["icon.svg", "apple-touch-icon.png"],
      manifest: {
        id: "/",
        name: "Vinyl-Verwaltung",
        short_name: "Vinyl",
        description: "Deine Plattensammlung",
        lang: "de-CH",
        start_url: "/",
        display: "standalone",
        background_color: "#15181b",
        theme_color: "#15181b",
        icons: [
          { src: "/icon-192.png", sizes: "192x192", type: "image/png" },
          { src: "/icon-512.png", sizes: "512x512", type: "image/png" },
          { src: "/icon-maskable-512.png", sizes: "512x512", type: "image/png", purpose: "maskable" },
        ],
      },
      workbox: {
        // App shell only. API responses are personal data and never go into the cache.
        globPatterns: ["**/*.{js,css,html}", "assets/archivo-latin-standard-*.woff2"],
        runtimeCaching: [],
        navigateFallback: "/index.html",
        navigateFallbackDenylist: [/^\/api\//, /^\/auth\//, /^\/healthz$/],
        cleanupOutdatedCaches: true,
        // The plugin sets these two only if it registers the service worker itself. Without them, a
        // new version would wait until every tab is closed.
        skipWaiting: true,
        clientsClaim: true,
      },
    }),
  ],
  build: {
    // The CSP forbids inline scripts, and data URLs for fonts.
    assetsInlineLimit: 0,
  },
  server: {
    proxy: {
      "/api": backend,
      "/auth": backend,
      "/healthz": backend,
    },
  },
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./src/test/setup.ts"],
    restoreMocks: true,
  },
});
