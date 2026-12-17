/// <reference types="vite/client" />

declare module '*.vue' {
  import type { DefineComponent } from 'vue'
  const component: DefineComponent<Record<string, unknown>, Record<string, unknown>, unknown>
  export default component
}

interface Window {
  /** wry 注入的 IPC 入口（仅当 WebViewBuilder 设置了 ipc handler 时存在）。 */
  ipc?: { postMessage: (message: string) => void }
  /** Rust 通过 evaluate_script 回调的入口，由 App.vue 注册。 */
  __floatliteReceive?: (message: string) => void
  /** 面板子进程显示窗口后通知页面退出骨架屏，切到空态。 */
  __floatliteShown?: () => void
}
