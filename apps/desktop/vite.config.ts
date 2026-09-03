import { defineConfig } from "vite";
import { resolve } from "path";
import vue from "@vitejs/plugin-vue";
import tsconfigPaths from "vite-tsconfig-paths";
import Components from "unplugin-vue-components/vite";
import { ElementPlusResolver } from "unplugin-vue-components/resolvers";

export default defineConfig({
  plugins: [
    vue(),
    tsconfigPaths(),
    Components({
      resolvers: [ElementPlusResolver({ importStyle: false })],
    }),
  ],
  resolve: {
    alias: {
      "frappe-gantt/dist/frappe-gantt.css": resolve(
        __dirname,
        "node_modules/frappe-gantt/dist/frappe-gantt.css",
      ),
    },
  },
  server: {
    port: 5173,
    strictPort: true,
  },
  build: {
    outDir: "dist-renderer",
    rollupOptions: {
      input: {
        main: resolve(__dirname, "index.html"),
        spotlight: resolve(__dirname, "spotlight.html"),
      },
      output: {
        // Rolldown（vite 8）不再支持对象形式的 manualChunks，仅接受函数
        manualChunks: (id) => {
          if (/[\\/]node_modules[\\/]element-plus[\\/]/.test(id)) {
            return "element-plus";
          }
          return undefined;
        },
      },
    },
  },
});
