import { reactive, watch } from 'vue'
import { copyText } from '../lib/clipboard'
import { isAiEvent, sendAi, hasIpc, sendCommand } from '../lib/ai'
import { parseContextLimitInput } from '../lib/context'
import type {
  AiRequest,
  ChatStatus,
  ContextUsage,
  ImageAttachment,
  ModelListResult,
  Session,
  SessionSummary,
  Source,
  TestResult,
  UiError,
  View,
} from '../lib/ai'

const MAX_MESSAGE_TOOL_TRACES = 8

export type ToastKind = 'success' | 'danger' | 'warn' | 'info'
export interface Toast { kind: ToastKind; text: string }
export type ChatErrorKind = 'send' | 'generate' | null

export interface ImagePreviewState {
  source: 'message' | 'pending'
  loading: boolean
  src: string | null
  error: string | null
}

export interface AiState {
  view: View
  synced: boolean
  configured: boolean
  hasKey: boolean
  baseUrl: string
  model: string
  contextLimit: number | null
  contextUsage: ContextUsage | null
  contextUsageSessionId: string | null
  session: Session | null
  chatState: ChatStatus
  chatError: UiError | null
  chatErrorKind: ChatErrorKind
  retryRemaining: number
  activeSessionId: string | null
  activeState: ChatStatus
  sessions: SessionSummary[]
  historyQuery: string
  historyBusy: boolean
  sessionOpenPending: boolean
  pendingOpenSessionId: string | null
  deletingId: string | null
  pendingDeleteId: string | null
  clearConfirm: boolean
  historyClearing: boolean
  draft: string
  pendingImage: ImageAttachment | null
  imagePreview: ImagePreviewState | null
  webSearch: boolean
  searchStatus: {
    sessionId: string
    phase: 'searching' | 'supplementing' | 'reading' | 'done' | 'failed'
    provider: string
    hits: number
    elapsed_ms: number
    injectionTokens: number
    sources: Source[]
  } | null
  pendingSendText: string | null
  failedSendText: string | null
  sendPending: boolean
  regeneratePending: boolean
  configBase: string
  configModel: string
  configContextLimit: string
  configDirty: boolean
  configError: string
  saving: boolean
  testing: boolean
  testResult: TestResult | null
  configFocusSeq: number
  modelDialogOpen: boolean
  modelOptions: string[]
  modelLoading: boolean
  modelError: string
  modelQuery: string
  modelSelected: string
  modelTruncated: boolean
  modelFetchBase: string
  keyDialogOpen: boolean
  keyDraft: string
  keyOriginal: string
  keyLoading: boolean
  keySaving: boolean
  keyClearing: boolean
  keyClearArmed: boolean
  keyVisible: boolean
  keyError: string
  toast: Toast | null
  focusSeq: number
}

export const state = reactive<AiState>({
  view: 'chat',
  synced: false,
  configured: false,
  hasKey: false,
  baseUrl: '',
  model: '',
  contextLimit: null,
  contextUsage: null,
  contextUsageSessionId: null,
  session: null,
  chatState: 'idle',
  chatError: null,
  chatErrorKind: null,
  retryRemaining: 0,
  activeSessionId: null,
  activeState: 'idle',
  sessions: [],
  historyQuery: '',
  historyBusy: false,
  sessionOpenPending: false,
  pendingOpenSessionId: null,
  deletingId: null,
  pendingDeleteId: null,
  clearConfirm: false,
  historyClearing: false,
  draft: '',
  pendingImage: null,
  imagePreview: null,
  webSearch: false,
  searchStatus: null,
  pendingSendText: null,
  failedSendText: null,
  sendPending: false,
  regeneratePending: false,
  configBase: '',
  configModel: '',
  configContextLimit: '',
  configDirty: false,
  configError: '',
  saving: false,
  testing: false,
  testResult: null,
  configFocusSeq: 0,
  modelDialogOpen: false,
  modelOptions: [],
  modelLoading: false,
  modelError: '',
  modelQuery: '',
  modelSelected: '',
  modelTruncated: false,
  modelFetchBase: '',
  keyDialogOpen: false,
  keyDraft: '',
  keyOriginal: '',
  keyLoading: false,
  keySaving: false,
  keyClearing: false,
  keyClearArmed: false,
  keyVisible: false,
  keyError: '',
  toast: null,
  focusSeq: 0,
})

let toastTimer: number | null = null
let retryTimer: number | null = null
let historyTimer: number | null = null

function clearRetryTimer(): void {
  if (retryTimer !== null) {
    window.clearInterval(retryTimer)
    retryTimer = null
  }
}

export function showToast(kind: ToastKind, text: string): void {
  if (toastTimer !== null) window.clearTimeout(toastTimer)
  state.toast = { kind, text }
  toastTimer = window.setTimeout(() => {
    state.toast = null
    toastTimer = null
  }, 2400)
}

function noticeKind(level: 'info' | 'error' | 'success'): ToastKind {
  if (level === 'error') return 'danger'
  if (level === 'success') return 'success'
  return 'info'
}

function updatePendingImage(next: ImageAttachment | null): void {
  const previousId = state.pendingImage?.id ?? null
  const nextId = next?.id ?? null
  state.pendingImage = next
  if (previousId !== nextId && state.imagePreview?.source === 'pending') closeImagePreview()
}

function setChatError(error: UiError | null, kind: ChatErrorKind): void {
  clearRetryTimer()
  state.chatError = error
  state.chatErrorKind = error ? kind : null
  state.retryRemaining = 0
  if (error?.retry_after_seconds && error.retry_after_seconds > 0 && error.action) {
    let remaining = Math.min(3600, error.retry_after_seconds)
    state.retryRemaining = remaining
    retryTimer = window.setInterval(() => {
      remaining -= 1
      state.retryRemaining = Math.max(0, remaining)
      if (remaining <= 0) clearRetryTimer()
    }, 1000)
  }
}

function mapChatAction(message: string): string {
  if (message.includes('密钥')) return '检查密钥'
  if (message.includes('正在生成') || message.includes('先停止')) return '停止生成'
  if (message.includes('会话不存在')) return '新会话'
  if (message.includes('配置') || message.includes('接口地址') || message.includes('模型')) return '检查配置'
  if (message.includes('网络') || message.includes('超时') || message.includes('连接')) return '检查网络或接口地址'
  return '重试'
}

function lastAssistant() {
  if (!state.session) return null
  for (let index = state.session.messages.length - 1; index >= 0; index -= 1) {
    const message = state.session.messages[index]
    if (message.role === 'assistant') return message
  }
  return null
}

function applySync(event: Extract<import('../lib/ai').AiEvent, { type: 'sync' }>): void {
  const wasSaving = state.saving
  const wasKeySaving = state.keySaving
  const firstSync = !state.synced
  state.synced = true
  state.configured = event.configured
  state.hasKey = event.has_key
  state.baseUrl = event.base_url
  state.model = event.model
  state.contextLimit = event.context_limit ?? null
  updatePendingImage(event.pending_attachment ?? null)
  state.webSearch = event.web_search
  // Only hydrate the empty composer from the shell; later syncs must never overwrite live typing.
  if (firstSync && !state.draft) state.draft = event.draft
  if (!state.configDirty || wasSaving || wasKeySaving) {
    state.configBase = event.base_url
    state.configModel = event.model
    state.configContextLimit = event.context_limit ? String(event.context_limit) : ''
    state.configDirty = false
  }
  const live = event.active_state === 'streaming' || event.active_state === 'stopping'
  if (event.active_session) {
    if (live) {
      state.activeSessionId = event.active_session.id
      state.activeState = event.active_state
    } else {
      state.activeSessionId = null
      state.activeState = 'idle'
    }
    if (!state.session) {
      state.session = event.active_session
      state.chatState = live ? event.active_state : 'idle'
      state.contextUsage = event.context_usage ?? null
      state.contextUsageSessionId = event.context_usage ? event.active_session.id : null
    } else if (state.session.id === event.active_session.id) {
      state.chatState = live ? event.active_state : 'idle'
      if (!live) setChatError(null, null)
      if (event.context_usage) {
        state.contextUsage = event.context_usage
        state.contextUsageSessionId = event.active_session.id
      }
    }
  } else {
    state.activeSessionId = null
    state.activeState = 'idle'
    if (state.session && (state.chatState === 'streaming' || state.chatState === 'stopping')) {
      const message = lastAssistant()
      if (message && message.status === 'streaming') message.status = 'interrupted'
      state.chatState = 'interrupted'
    }
  }
  if (wasSaving) {
    state.saving = false
    state.configError = ''
    showToast('success', '配置已保存')
  }
  if (wasKeySaving) {
    state.keySaving = false
    closeKeyDialog(true)
    showToast('success', '密钥已保存')
  }
}

function applySession(event: Extract<import('../lib/ai').AiEvent, { type: 'session' }>): void {
  if (state.pendingOpenSessionId !== null && state.pendingOpenSessionId !== event.session.id) {
    return
  }
  const changedSession = state.session?.id !== event.session.id
  if (changedSession) closeImagePreview()
  state.session = event.session
  state.chatState = event.state
  if (changedSession) {
    state.contextUsage = null
    state.contextUsageSessionId = null
    state.searchStatus = null
  }
  setChatError(null, null)
  state.sendPending = false
  state.pendingSendText = null
  state.regeneratePending = false
  if (event.state === 'streaming' || event.state === 'stopping') {
    state.activeSessionId = event.session.id
    state.activeState = event.state
  } else if (state.activeSessionId === event.session.id) {
    state.activeSessionId = null
    state.activeState = 'idle'
  }
  if (state.pendingOpenSessionId === event.session.id) {
    state.pendingOpenSessionId = null
    state.sessionOpenPending = false
    state.view = 'chat'
    focusInput()
  }
}

function applyChatState(event: Extract<import('../lib/ai').AiEvent, { type: 'chat_state' }>): void {
  if (event.session_id === state.activeSessionId) {
    state.activeState = event.state
    if (event.state !== 'streaming' && event.state !== 'stopping') {
      state.activeSessionId = null
      state.activeState = 'idle'
    }
  }
  if (!state.session || event.session_id !== state.session.id) return
  state.chatState = event.state
  const message = lastAssistant()
  if (message) {
    if (event.state === 'done') message.status = 'done'
    else if (event.state === 'error') message.status = 'error'
    else if (event.state === 'interrupted') message.status = 'interrupted'
  }
  if (event.state === 'done' || event.state === 'stopping' || event.state === 'streaming') {
    if (event.state !== 'stopping') setChatError(null, null)
    return
  }
  if (event.error) {
    setChatError(event.error, 'generate')
  } else if (event.state === 'interrupted') {
    setChatError({ message: '已停止生成', action: '重新生成', retry_after_seconds: null }, 'generate')
  } else if (event.state === 'error') {
    setChatError({ message: '生成失败', action: '重试', retry_after_seconds: null }, 'generate')
  }
}

function applyTestResult(result: TestResult): void {
  state.testing = false
  state.testResult = result
}

function applyModelList(result: ModelListResult): void {
  if (!state.modelLoading || state.view !== 'config') return
  state.modelLoading = false
  if (!result.ok) {
    state.modelError = result.message
    return
  }
  if (state.configBase.trim() !== state.modelFetchBase) {
    state.modelError = '接口地址已变更，请重新获取模型列表'
    return
  }
  if (result.models.length === 0) {
    state.modelError = '接口未返回可用模型'
    return
  }
  state.modelOptions = result.models
  state.modelTruncated = result.truncated
  state.modelError = ''
  state.modelQuery = ''
  const current = state.configModel.trim()
  state.modelSelected = result.models.includes(current) ? current : ''
  state.modelDialogOpen = true
}

function applyKey(key: string | null): void {
  state.hasKey = key !== null
  if (!state.keyDialogOpen) {
    state.keyOriginal = ''
    state.keyDraft = ''
    return
  }
  const wasClearing = state.keyClearing
  state.keyLoading = false
  state.keyClearing = false
  state.keyOriginal = key ?? ''
  state.keyDraft = key ?? ''
  state.keyVisible = false
  if (wasClearing) {
    state.keyClearArmed = false
    closeKeyDialog(true)
    showToast('success', '已清除密钥')
  }
}

function applyError(op: string, message: string): void {
  switch (op) {
    case 'send': {
      state.sendPending = false
      if (state.pendingSendText !== null) {
        state.failedSendText = state.pendingSendText
        if (!state.draft) state.draft = state.pendingSendText
        state.pendingSendText = null
      }
      setChatError({ message, action: mapChatAction(message), retry_after_seconds: null }, 'send')
      break
    }
    case 'regenerate': {
      state.regeneratePending = false
      setChatError({ message, action: mapChatAction(message), retry_after_seconds: null }, 'generate')
      break
    }
    case 'history_get': {
      state.pendingOpenSessionId = null
      state.sessionOpenPending = false
      showToast('danger', message)
      break
    }
    case 'history_delete': {
      state.pendingDeleteId = null
      state.deletingId = null
      showToast('danger', message)
      break
    }
    case 'history_clear': {
      state.historyClearing = false
      state.clearConfirm = false
      showToast('danger', message)
      break
    }
    case 'history_list': {
      showToast('danger', message)
      break
    }
    case 'config_save': {
      if (state.keySaving) {
        state.keySaving = false
        state.keyError = message
      } else {
        state.saving = false
        state.configError = message
      }
      break
    }
    case 'config_test': {
      state.testing = false
      state.testResult = {
        ok: false,
        model: null,
        latency_ms: 0,
        https: false,
        message,
        action: '重试',
        retry_after_seconds: null,
      }
      break
    }
    case 'model_list': {
      state.modelLoading = false
      if (state.view === 'config') state.modelError = message
      break
    }
    case 'key_get': {
      state.keyLoading = false
      if (state.keyDialogOpen) state.keyError = message
      else showToast('danger', message)
      break
    }
    case 'key_clear': {
      state.keyClearing = false
      state.keyClearArmed = false
      if (state.keyDialogOpen) state.keyError = message
      else showToast('danger', message)
      break
    }
    default:
      showToast('danger', message)
  }
}

export function handleAiMessage(value: unknown): boolean {
  if (!isAiEvent(value)) return false
  switch (value.type) {
    case 'sync':
      applySync(value)
      break
    case 'search_status':
      // 只认当前会话的检索状态，切会话后旧注入量不跟着显示。
      if (state.session && value.session_id === state.session.id) {
        state.searchStatus = {
          sessionId: value.session_id,
          phase: value.phase,
          provider: value.provider,
          hits: value.hits,
          elapsed_ms: value.elapsed_ms,
          injectionTokens: value.injection_tokens,
          sources: value.sources,
        }
        if (value.phase === 'done') {
          const message = lastAssistant()
          if (message) message.sources = value.sources
        }
      }
      break
    case 'context_usage':
      if (state.session && value.session_id === state.session.id) {
        state.contextUsage = {
          prompt_tokens: value.prompt_tokens,
          request_message_count: value.request_message_count,
        }
        state.contextUsageSessionId = value.session_id
      }
      break
    case 'session':
      applySession(value)
      break
    case 'sessions': {
      state.sessions = value.sessions
      state.historyBusy = false
      const pendingDelete = state.pendingDeleteId
      if (pendingDelete) {
        state.pendingDeleteId = null
        state.deletingId = null
        if (state.session && state.session.id === pendingDelete && state.activeSessionId !== pendingDelete) {
          state.session = null
          state.contextUsage = null
          state.contextUsageSessionId = null
          state.chatState = 'idle'
          setChatError(null, null)
          closeImagePreview()
        }
        if (state.historyQuery.trim()) fetchHistoryNow()
      }
      if (state.historyClearing) {
        state.historyClearing = false
        state.clearConfirm = false
        if (state.activeSessionId === null) {
          state.session = null
          state.contextUsage = null
          state.contextUsageSessionId = null
          state.chatState = 'idle'
          setChatError(null, null)
          closeImagePreview()
        }
        showToast('success', '历史已清空')
      }
      break
    }
    case 'delta': {
      if (!state.session || value.session_id !== state.session.id) break
      const message = state.session.messages[value.index]
      if (message && message.role === 'assistant') message.content += value.delta
      break
    }
    case 'delta_reset': {
      if (!state.session || value.session_id !== state.session.id) break
      const message = state.session.messages[value.index]
      if (message && message.role === 'assistant') message.content = ''
      break
    }
    case 'tool_trace': {
      if (!state.session || value.session_id !== state.session.id) break
      const message = state.session.messages[value.index]
      if (!message || message.role !== 'assistant') break
      const tools = Array.isArray(message.tools) ? message.tools : []
      if (tools.length >= MAX_MESSAGE_TOOL_TRACES) break
      // Rust 侧同样限制最多 8 条；事件只追加到当前 assistant 消息，不进入正文或上下文。
      message.tools = [
        ...tools,
        {
          name: value.name,
          status: value.status === 'error' ? 'error' : 'ok',
          input: value.input,
          output: value.output,
        },
      ]
      break
    }
    case 'chat_state':
      applyChatState(value)
      break
    case 'attachment':
      updatePendingImage(value.attachment)
      break
    case 'notice':
      showToast(noticeKind(value.level), value.message)
      break
    case 'test_result':
      applyTestResult({
        ok: value.ok,
        model: value.model,
        latency_ms: value.latency_ms,
        https: value.https,
        message: value.message,
        action: value.action,
        retry_after_seconds: value.retry_after_seconds,
      })
      break
    case 'model_list_result':
      applyModelList(value)
      break
    case 'key':
      applyKey(value.key)
      break
    case 'error':
      applyError(value.op, value.message)
      break
  }
  return true
}

export function requestSync(): void {
  if (!hasIpc()) return
  sendAi({ op: 'sync' })
}

// Persist every draft change immediately (including programmatic prompt insertion and clears),
// so closing the panel or the whole app right after typing cannot lose the text.
watch(
  () => state.draft,
  (draft) => {
    if (!hasIpc()) return
    sendAi({ op: 'draft_set', text: draft })
  },
)

/** 切换联网搜索开关：本地立即生效，并通知 Rust 落配置以便重启保持。 */
export function toggleWebSearch(): void {
  const next = !state.webSearch
  state.webSearch = next
  state.searchStatus = null
  if (!hasIpc()) return
  sendAi({ op: 'web_search_set', enabled: next })
}

function focusInput(): void {
  state.focusSeq += 1
}

function clearSensitive(): void {
  state.keyDraft = ''
  state.keyOriginal = ''
  state.keyVisible = false
  state.keyError = ''
  state.keyClearArmed = false
}

function resetModelPicker(): void {
  state.modelDialogOpen = false
  state.modelOptions = []
  state.modelLoading = false
  state.modelError = ''
  state.modelQuery = ''
  state.modelSelected = ''
  state.modelTruncated = false
  state.modelFetchBase = ''
}

export function openConfig(errorMessage = ''): void {
  closeImagePreview()
  if (state.keyDialogOpen) closeKeyDialog(true)
  clearSensitive()
  resetModelPicker()
  state.view = 'config'
  state.configBase = state.baseUrl
  state.configModel = state.model
  state.configContextLimit = state.contextLimit ? String(state.contextLimit) : ''
  state.configDirty = false
  state.configError = errorMessage
  state.testResult = null
  state.saving = false
}

export function backToChat(): void {
  closeImagePreview()
  if (state.keyDialogOpen) closeKeyDialog(true)
  clearSensitive()
  resetModelPicker()
  state.view = 'chat'
  state.clearConfirm = false
  state.configError = ''
  focusInput()
}

export function clearHistoryQuery(): void {
  if (historyTimer !== null) {
    window.clearTimeout(historyTimer)
    historyTimer = null
  }
  state.historyQuery = ''
}

export function openHistory(): void {
  closeImagePreview()
  if (state.keyDialogOpen) closeKeyDialog(true)
  clearSensitive()
  resetModelPicker()
  state.view = 'history'
  state.clearConfirm = false
  state.historyQuery = ''
  state.configError = ''
  if (historyTimer !== null) {
    window.clearTimeout(historyTimer)
    historyTimer = null
  }
  fetchHistoryNow()
}

export function newChat(): void {
  if (state.activeSessionId !== null) return
  closeImagePreview()
  if (state.keyDialogOpen) closeKeyDialog(true)
  clearSensitive()
  resetModelPicker()
  state.view = 'chat'
  state.session = null
  state.contextUsage = null
  state.contextUsageSessionId = null
  state.searchStatus = null
  state.chatState = 'idle'
  setChatError(null, null)
  state.pendingSendText = null
  state.failedSendText = null
  state.sendPending = false
  state.regeneratePending = false
  state.draft = ''
  updatePendingImage(null)
  state.pendingOpenSessionId = null
  state.sessionOpenPending = false
  if (hasIpc()) sendAi({ op: 'new_chat' })
  focusInput()
}

export function sendMessage(text: string): void {
  const content = text.trim()
  const attachment = state.pendingImage
  if ((!content && !attachment) || state.sendPending || state.regeneratePending) return
  if (state.activeSessionId !== null) return
  if (!hasIpc()) {
    showToast('danger', '面板通信不可用')
    return
  }
  if (!state.configured) {
    openConfig('请先完成 AI 配置（接口地址、模型和密钥）')
    return
  }
  const messageText = content || '解释图片'
  state.pendingSendText = messageText
  state.failedSendText = null
  state.sendPending = true
  state.draft = ''
  // 上一次的检索注入量属于上一次请求，发新消息前清掉，等 Rust 回本次状态。
  state.searchStatus = null
  setChatError(null, null)
  const request: AiRequest = {
    op: 'send',
    text: messageText,
    ...(state.session ? { session_id: state.session.id } : {}),
    ...(attachment ? { attachment_id: attachment.id } : {}),
    ...(state.webSearch ? { web_search: true } : {}),
  }
  sendAi(request)
}

export function startSelectionAsk(prompt: string, answer: string, question: string): void {
  const questionText = question.trim()
  if (!prompt || !answer || !questionText) return
  if (!hasIpc()) {
    showToast('danger', '面板通信不可用')
    return
  }
  if (!state.configured) {
    openConfig('请先完成 AI 配置（接口地址、模型和密钥）')
    return
  }
  if (state.activeSessionId !== null) {
    showToast('warn', '正在生成中，请先停止当前回复')
    return
  }
  if (state.sendPending || state.regeneratePending) {
    showToast('warn', '请稍候，正在处理上一条请求')
    return
  }
  closeImagePreview()
  if (state.keyDialogOpen) closeKeyDialog(true)
  clearSensitive()
  resetModelPicker()
  state.view = 'chat'
  state.session = null
  state.contextUsage = null
  state.contextUsageSessionId = null
  state.searchStatus = null
  state.chatState = 'idle'
  setChatError(null, null)
  state.pendingSendText = null
  state.failedSendText = null
  state.sendPending = true
  state.regeneratePending = false
  state.draft = ''
  state.pendingOpenSessionId = null
  state.sessionOpenPending = false
  sendAi({ op: 'ask', prompt, answer, question: questionText })
}

export function sendExplainImage(): void {
  if (!state.pendingImage) return
  sendMessage('解释图片')
}

function sendShellCommand(payload: Record<string, unknown>): boolean {
  if (!hasIpc()) {
    showToast('danger', '面板通信不可用')
    return false
  }
  return sendCommand(payload)
}

export function requestUpload(): void {
  if (state.sendPending || state.regeneratePending || state.activeSessionId !== null) return
  sendShellCommand({ cmd: 'upload' })
}

export function requestCapture(): void {
  if (state.sendPending || state.regeneratePending || state.activeSessionId !== null) return
  sendShellCommand({ cmd: 'capture' })
}

export function requestShareScreen(): void {
  if (state.sendPending || state.regeneratePending || state.activeSessionId !== null) return
  sendShellCommand({ cmd: 'share_screen' })
}

export function saveMessageImage(sessionId: string, index: number): void {
  if (!sessionId) return
  sendShellCommand({ cmd: 'save_image', session_id: sessionId, index })
}

export function openMessageImagePreview(sessionId: string, index: number): void {
  if (!sessionId || !Number.isInteger(index) || index < 0) return
  state.imagePreview = { source: 'message', loading: true, src: null, error: null }
  if (!sendShellCommand({ cmd: 'image_preview', source: 'message', session_id: sessionId, index })) {
    if (state.imagePreview?.source === 'message') state.imagePreview = null
  }
}

export function openPendingImagePreview(): void {
  const attachmentId = state.pendingImage?.id
  if (!attachmentId) return
  state.imagePreview = { source: 'pending', loading: true, src: null, error: null }
  if (!sendShellCommand({ cmd: 'image_preview', source: 'pending', attachment_id: attachmentId })) {
    if (state.imagePreview?.source === 'pending') state.imagePreview = null
  }
}

export function closeImagePreview(): void {
  if (!state.imagePreview) return
  state.imagePreview = null
  if (hasIpc()) sendCommand({ cmd: 'close_image_preview' })
}

export function handleImagePreview(value: unknown): void {
  const preview = state.imagePreview
  if (!preview || !preview.loading) return
  if (!value || typeof value !== 'object') {
    preview.loading = false
    preview.error = '图片数据无效'
    return
  }
  const result = value as { ok?: unknown; src?: unknown; error?: unknown }
  preview.loading = false
  const validSrc =
    typeof result.src === 'string' &&
    (result.src.startsWith('http://floatlite.localhost/image/') || result.src.startsWith('data:image/png;base64,'))
  if (result.ok === true && validSrc) {
    preview.src = result.src as string
    preview.error = null
    return
  }
  preview.src = null
  preview.error =
    typeof result.error === 'string' && result.error ? result.error.slice(0, 200) : '图片加载失败'
}

export function copyPreviewImage(): void {
  if (!state.imagePreview?.src || state.imagePreview.loading) return
  sendShellCommand({ cmd: 'copy_preview_image' })
}

export function savePreviewImage(): void {
  if (!state.imagePreview?.src || state.imagePreview.loading) return
  sendShellCommand({ cmd: 'save_preview_image' })
}

export function clearAttachment(): void {
  if (state.sendPending || state.regeneratePending || state.activeSessionId !== null) return
  if (!hasIpc()) {
    showToast('danger', '面板通信不可用')
    return
  }
  updatePendingImage(null)
  sendAi({ op: 'attachment_clear' })
}

export function stopGeneration(): void {
  if (state.activeSessionId === null || state.activeState !== 'streaming') return
  state.activeState = 'stopping'
  if (state.session && state.session.id === state.activeSessionId) state.chatState = 'stopping'
  sendAi({ op: 'stop' })
}

export function regenerate(): void {
  if (!state.session || state.activeSessionId !== null || state.regeneratePending || state.sendPending) return
  if (!hasIpc()) {
    showToast('danger', '面板通信不可用')
    return
  }
  if (!state.configured) {
    openConfig('请先完成 AI 配置（接口地址、模型和密钥）')
    return
  }
  state.regeneratePending = true
  // 重生成会按当前开关重新检索，旧注入量先清掉。
  state.searchStatus = null
  setChatError(null, null)
  sendAi({ op: 'regenerate', session_id: state.session.id })
}

export function runChatErrorAction(): void {
  if (!state.chatError || !state.chatError.action) return
  if (state.retryRemaining > 0) return
  const action = state.chatError.action
  if (action.includes('停止')) {
    stopGeneration()
    return
  }
  if (action.includes('新会话')) {
    newChat()
    return
  }
  if (action.includes('检查密钥')) {
    openConfig()
    openKeyDialog()
    return
  }
  if (action.includes('检查配置') || action.includes('检查网络')) {
    openConfig()
    state.configFocusSeq += 1
    return
  }
  if (action.includes('重新生成')) {
    regenerate()
    return
  }
  if (action.includes('重试')) {
    if (state.chatErrorKind === 'send') {
      const content = state.draft.trim() || state.failedSendText || ''
      if (content || state.pendingImage) sendMessage(content)
    } else {
      regenerate()
    }
  }
}

function historyQueryParam(): string | null {
  const trimmed = state.historyQuery.trim()
  return trimmed ? trimmed : null
}

export function fetchHistoryNow(): void {
  if (!hasIpc()) return
  const query = historyQueryParam()
  state.historyBusy = true
  const request: AiRequest = query === null ? { op: 'history_list' } : { op: 'history_list', query }
  sendAi(request)
}

export function setHistoryQuery(query: string): void {
  state.historyQuery = query
  if (historyTimer !== null) window.clearTimeout(historyTimer)
  historyTimer = window.setTimeout(() => {
    historyTimer = null
    if (state.view === 'history') fetchHistoryNow()
  }, 350)
}

export function loadSession(sessionId: string): void {
  if (state.sessionOpenPending) return
  if (state.session && state.session.id === sessionId) {
    state.view = 'chat'
    focusInput()
    return
  }
  if (!hasIpc()) {
    showToast('danger', '面板通信不可用')
    return
  }
  state.pendingOpenSessionId = sessionId
  state.sessionOpenPending = true
  sendAi({ op: 'history_get', session_id: sessionId })
}

export function deleteSession(sessionId: string): void {
  if (sessionId === state.activeSessionId || state.deletingId !== null || state.historyClearing) return
  if (!hasIpc()) {
    showToast('danger', '面板通信不可用')
    return
  }
  state.deletingId = sessionId
  state.pendingDeleteId = sessionId
  sendAi({ op: 'history_delete', session_id: sessionId })
}

export function askClearHistory(): void {
  if (state.activeSessionId !== null || state.historyClearing) return
  state.clearConfirm = true
}

export function cancelClearHistory(): void {
  state.clearConfirm = false
}

export function confirmClearHistory(): void {
  if (state.activeSessionId !== null || state.historyClearing) return
  if (!hasIpc()) {
    showToast('danger', '面板通信不可用')
    return
  }
  state.clearConfirm = false
  state.historyClearing = true
  state.historyQuery = ''
  sendAi({ op: 'history_clear' })
}

function isConfigDirty(): boolean {
  const savedLimit = state.contextLimit ? String(state.contextLimit) : ''
  return (
    state.configBase !== state.baseUrl ||
    state.configModel !== state.model ||
    state.configContextLimit.trim() !== savedLimit
  )
}

export function setConfigBase(value: string): void {
  if (value !== state.configBase) {
    closeModelDialog()
    state.modelOptions = []
    state.modelTruncated = false
    if (!state.modelLoading) state.modelError = ''
  }
  state.configBase = value
  state.configDirty = isConfigDirty()
  state.configError = ''
  state.testResult = null
}

export function setConfigModel(value: string): void {
  state.configModel = value
  state.configDirty = isConfigDirty()
  state.configError = ''
  state.testResult = null
}

export function setConfigContextLimit(value: string): void {
  state.configContextLimit = value
  state.configDirty = isConfigDirty()
  state.configError = ''
}

export function saveConfig(): void {
  if (state.saving || state.testing || state.keyDialogOpen || state.modelDialogOpen || state.modelLoading) return
  const base = state.configBase.trim()
  const model = state.configModel.trim()
  if (!base || !model) {
    state.configError = '请填写接口地址和模型'
    return
  }
  const parsedLimit = parseContextLimitInput(state.configContextLimit)
  if (!parsedLimit.ok) {
    state.configError = parsedLimit.error
    return
  }
  if (!hasIpc()) {
    state.configError = '面板通信不可用'
    return
  }
  state.configError = ''
  state.saving = true
  sendAi({
    op: 'config_save',
    base_url: base,
    model,
    context_limit: parsedLimit.value,
  })
}

export function runTest(): void {
  if (state.testing || state.saving || state.keyDialogOpen || state.modelDialogOpen || state.modelLoading) return
  const base = state.configBase.trim()
  const model = state.configModel.trim()
  if (!base || !model) {
    state.configError = '请填写接口地址和模型'
    return
  }
  if (!hasIpc()) {
    state.configError = '面板通信不可用'
    return
  }
  state.configError = ''
  state.testResult = null
  state.testing = true
  sendAi({ op: 'config_test', base_url: base, model })
}

export function runTestAction(): void {
  if (!state.testResult || !state.testResult.action || state.testing) return
  const action = state.testResult.action
  if (action.includes('密钥')) {
    openKeyDialog()
    return
  }
  if (action.includes('重试')) {
    runTest()
    return
  }
  if (action.includes('配置') || action.includes('网络') || action.includes('接口')) {
    state.configFocusSeq += 1
  }
}

export function runModelFetch(): void {
  if (state.modelLoading || state.saving || state.testing || state.keyDialogOpen || state.modelDialogOpen) return
  const base = state.configBase.trim()
  if (!base) {
    state.modelError = '请先填写接口地址'
    return
  }
  if (!state.hasKey) {
    state.modelError = '请先设置 API 密钥'
    return
  }
  if (!hasIpc()) {
    state.modelError = '面板通信不可用'
    return
  }
  state.modelError = ''
  state.modelOptions = []
  state.modelTruncated = false
  state.modelFetchBase = base
  state.modelLoading = true
  sendAi({ op: 'model_list', base_url: base })
}

export function closeModelDialog(): void {
  state.modelDialogOpen = false
  state.modelQuery = ''
  state.modelSelected = ''
}

export function applyModelSelection(): void {
  if (!state.modelDialogOpen || !state.modelSelected) return
  const model = state.modelSelected
  closeModelDialog()
  setConfigModel(model)
}

export function openKeyDialog(): void {
  if (state.modelLoading || state.modelDialogOpen) return
  if (!hasIpc()) {
    showToast('danger', '面板通信不可用')
    return
  }
  clearSensitive()
  state.keyDialogOpen = true
  state.keyLoading = true
  state.keySaving = false
  state.keyClearing = false
  state.keyDraft = ''
  state.keyOriginal = ''
  sendAi({ op: 'key_get' })
}

export function closeKeyDialog(force = false): void {
  if (!force && (state.keySaving || state.keyClearing)) return
  state.keyDialogOpen = false
  clearSensitive()
  state.keyLoading = false
  state.keySaving = false
  state.keyClearing = false
}

export function applyKeyDialog(): void {
  if (state.keySaving || state.keyLoading) return
  const key = state.keyDraft.trim()
  if (!key) {
    state.keyError = '请输入密钥'
    return
  }
  const base = state.configBase.trim()
  const model = state.configModel.trim()
  if (!base || !model) {
    state.keyError = '请先填写接口地址和模型'
    return
  }
  if (!hasIpc()) {
    state.keyError = '面板通信不可用'
    return
  }
  state.keyError = ''
  state.keySaving = true
  const parsedLimit = parseContextLimitInput(state.configContextLimit)
  const contextLimit = parsedLimit.ok ? parsedLimit.value : state.contextLimit
  sendAi({ op: 'config_save', base_url: base, model, key, context_limit: contextLimit })
}

export function armKeyClear(): void {
  if (!state.hasKey || state.keyClearing || state.keySaving) return
  state.keyClearArmed = true
}

export function clearStoredKey(): void {
  if (!state.hasKey || state.keyClearing || state.keySaving) return
  if (!state.keyClearArmed) {
    state.keyClearArmed = true
    return
  }
  if (!hasIpc()) {
    state.keyError = '面板通信不可用'
    return
  }
  state.keyError = ''
  state.keyClearArmed = false
  state.keyClearing = true
  sendAi({ op: 'key_clear' })
}

export function toggleKeyVisible(): void {
  if (state.keyLoading) return
  state.keyVisible = !state.keyVisible
}

export async function copyKey(): Promise<void> {
  const text = state.keyDraft
  if (!text) return
  const ok = await copyText(text)
  if (ok) showToast('success', '已复制密钥')
  else showToast('danger', '复制失败，请手动选择文本')
}

export function focusChatInput(): void {
  focusInput()
}
