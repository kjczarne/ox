import { defineConfig } from "vite";
import { oxPlugins } from "./plugins.mjs";
import solid from "vite-plugin-solid";

// `npm run dev` serves the UI with hot reload; run `ox serve --port 7700 --token dev <vault>`
// alongside it and open http://localhost:5173/#token=dev
export default defineConfig({
  plugins: [oxPlugins(), solid()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    proxy: { "/ws": { target: "ws://127.0.0.1:7700", ws: true } },
  },
  build: { target: "es2022", chunkSizeWarningLimit: 4000, sourcemap: !!process.env.OX_SOURCEMAP, minify: !process.env.OX_SOURCEMAP },
});
