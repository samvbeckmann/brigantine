import { defineConfig } from "vite";
import { svelte, vitePreprocess } from "@sveltejs/vite-plugin-svelte";

// The relay's page for players without Brigantine (src/room), which its room
// links open. Built like the admin page, next to it: npm run build:admin
export default defineConfig({
  root: "src/room",
  base: "/room/",
  publicDir: false,
  plugins: [svelte({ configFile: false, preprocess: vitePreprocess() })],
  build: {
    outDir: "../../crates/brigantine-relay/admin-dist/room",
    emptyOutDir: true,
    // The relay serves the fonts itself.
    rollupOptions: { external: [/^\/fonts\//], output: { entryFileNames: "room.js", assetFileNames: "room.[ext]", codeSplitting: false } },
  },
});
