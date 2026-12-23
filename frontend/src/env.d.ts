/// <reference types="vite/client" />

declare module '*.vue' {
  import type { DefineComponent } from 'vue'
  const component: DefineComponent<Record<string, unknown>, Record<string, unknown>, unknown>
  export default component
}

interface Window {
  /** wry 注入的 IPC 入口（仅当 WebViewBuilder 设置了 ipc handler 时存在）。 */
  ipc?: { postMessage: (message: string) => void }
  /** Rust 通过 evaluate_script 回调的入口，由 App.vue 注册；AI 事件为对象，ping 回包为字符串。 */
  __floatliteReceive?: (message: unknown) => void
  /** Rust 通过 evaluate_script 触发的轻量提示，由 App.vue 注册。 */
  __floatliteToast?: (message: string, level?: 'info' | 'error' | 'success') => void
  /** 面板子进程显示窗口后通知页面退出骨架屏，切到界面。 */
  __floatliteShown?: () => void
  /** 划词结果中的“去配置”：壳请求面板直接切到 AI 配置页。 */
  __floatliteOpenConfig?: () => void
  /** 划词追问：壳请求面板新建“划词追问”会话并发送（首次任务 + 沿用回答 + 追问）。 */
  __floatliteAsk?: (prompt: string, answer: string, question: string) => void
  /** 预览原图加载结果：成功给 src（custom protocol 或开发模式 data URL），失败给 error。 */
  __floatliteImagePreview?: (result: { ok: boolean; src?: string; error?: string }) => void
}
