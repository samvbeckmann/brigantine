import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
// @ts-expect-error type error without @types/node package
import { readdirSync } from "node:fs";

// The interface's tests (tests/), built as the app itself is, then run by
// Node: npm test
export default defineConfig({
  publicDir: false,
  plugins: [svelte({ configFile: false })],
  build: {
    outDir: ".svelte-kit/tests",
    emptyOutDir: true,
    minify: false,
    target: "esnext",
    lib: { entry: readdirSync("tests").filter((f: string) => /\.test\.(svelte\.)?ts$/.test(f)).map((f: string) => `tests/${f}`), formats: ["es"] },
    rollupOptions: { external: [/^node:/] },
  },
});
