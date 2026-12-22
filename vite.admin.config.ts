import { defineConfig } from "vite";
import { svelte, vitePreprocess } from "@sveltejs/vite-plugin-svelte";

// The relay's admin page (src/admin), built into crates/brigantine-relay,
// whose build embeds it: npm run build:admin
export default defineConfig({
  root: "src/admin",
  base: "/admin/",
  publicDir: false,
  plugins: [svelte({ configFile: false, preprocess: vitePreprocess() })],
  build: {
    outDir: "../../crates/brigantine-relay/admin-dist",
    emptyOutDir: true,
    // The relay serves the fonts itself.
    rollupOptions: { external: [/^\/fonts\//], output: { entryFileNames: "admin.js", assetFileNames: "admin.[ext]" } },
  },
});
