import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  // O Tauri abre sempre este endereço durante o desenvolvimento.
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  // A mesma versão mínima do WebView2 que está em tauri.conf.json.
  build: { target: "chrome123" },
});
