import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import { viteSingleFile } from 'vite-plugin-singlefile'

// 面板以单个 HTML 字符串嵌入 Rust 二进制（include_str!），因此必须单文件产物。
export default defineConfig({
  plugins: [vue(), viteSingleFile()],
  build: {
    target: 'chrome110',
    outDir: 'dist',
    cssCodeSplit: false,
    assetsInlineLimit: 100_000_000,
  },
})
