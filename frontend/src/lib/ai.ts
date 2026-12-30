export type View = 'chat' | 'history' | 'config'

export type ChatStatus = 'idle' | 'streaming' | 'stopping' | 'done' | 'error' | 'interrupted'
export type MessageStatus = 'streaming' | 'done' | 'error' | 'interrupted'

export interface ImageAttachment {
  id: string
  width: number
  height: number
  thumbnail: string
}

export interface ImageMeta {
  file: string
  width: number
  height: number
  thumbnail: string
}

export interface Source {
  title: string
  url: string
  snippet: string
}

export interface ToolTrace {
  name: string
  status: 'ok' | 'error'
  input: string
  output: string
}

export interface Message {
  role: 'user' | 'assistant'
  content: string
  status: MessageStatus
  created_at: number
  image?: ImageMeta | null
  sources?: Source[] | null
  tools?: ToolTrace[] | null
}

export type SessionOrigin = 'selection_ask'

export interface Session {
  id: string
  title: string
  created_at: number
  updated_at: number
  messages: Message[]
  origin?: SessionOrigin | null
}

export interface SessionSummary {
  id: string
  title: string
  created_at: number
  updated_at: number
  message_count: number
  origin?: SessionOrigin | null
}

export interface UiError {
  message: string
  action: string | null
  retry_after_seconds: number | null
}

export interface TestResult {
  ok: boolean
  model: string | null
  latency_ms: number
  https: boolean
  message: string
  action: string | null
  retry_after_seconds: number | null
}

export interface ModelListResult {
  ok: boolean
  models: string[]
  truncated: boolean
  message: string
}

export interface ContextUsage {
  prompt_tokens: number
  request_message_count: number
}

export type AiRequest =
  | { op: 'status' }
  | { op: 'sync' }
  | { op: 'draft_set'; text: string }
  | { op: 'send'; text: string; session_id?: string; attachment_id?: string; web_search?: boolean }
  | { op: 'ask'; prompt: string; answer: string; question: string }
  | { op: 'attachment_clear' }
  | { op: 'regenerate'; session_id: string }
  | { op: 'stop' }
  | { op: 'history_list'; query?: string }
  | { op: 'history_get'; session_id: string }
  | { op: 'history_delete'; session_id: string }
  | { op: 'history_clear' }
  | { op: 'config_save'; base_url: string; model: string; key?: string; context_limit?: number | null }
  | { op: 'config_test'; base_url: string; model: string; key?: string }
  | { op: 'model_list'; base_url: string }
  | { op: 'new_chat' }
  | { op: 'key_get' }
  | { op: 'key_clear' }
  | { op: 'web_search_set'; enabled: boolean }

export type AiEvent =
  | {
      type: 'sync'
      configured: boolean
      has_key: boolean
      base_url: string
      model: string
      context_limit: number | null
      context_usage: ContextUsage | null
      active_session: Session | null
      active_state: ChatStatus
      pending_attachment: ImageAttachment | null
      web_search: boolean
      draft: string
    }
  | ({ type: 'context_usage'; session_id: string } & ContextUsage)
  | {
      type: 'search_status'
      session_id: string
      phase: 'searching' | 'supplementing' | 'reading' | 'done' | 'failed'
      provider: string
      hits: number
      elapsed_ms: number
      injection_tokens: number
      sources: Source[]
    }
  | { type: 'session'; session: Session; state: ChatStatus }
  | { type: 'sessions'; sessions: SessionSummary[] }
  | { type: 'delta'; session_id: string; index: number; delta: string }
  | { type: 'delta_reset'; session_id: string; index: number }
  | {
      type: 'tool_trace'
      session_id: string
      index: number
      name: string
      status: 'ok' | 'error'
      input: string
      output: string
    }
  | { type: 'chat_state'; session_id: string; state: ChatStatus; error: UiError | null }
  | { type: 'attachment'; attachment: ImageAttachment | null }
  | { type: 'notice'; level: 'info' | 'error' | 'success'; message: string }
  | ({ type: 'test_result' } & TestResult)
  | ({ type: 'model_list_result' } & ModelListResult)
  | { type: 'key'; key: string | null }
  | { type: 'error'; op: string; message: string }

const EVENT_TYPES = [
  'sync',
  'context_usage',
  'search_status',
  'session',
  'sessions',
  'delta',
  'delta_reset',
  'tool_trace',
  'chat_state',
  'attachment',
  'notice',
  'test_result',
  'model_list_result',
  'key',
  'error',
]

export function isAiEvent(value: unknown): value is AiEvent {
  if (!value || typeof value !== 'object') return false
  const type = (value as { type?: unknown }).type
  return typeof type === 'string' && EVENT_TYPES.includes(type)
}

export function hasIpc(): boolean {
  return Boolean(window.ipc)
}

export function sendCommand(payload: Record<string, unknown>): boolean {
  if (!window.ipc) return false
  window.ipc.postMessage(JSON.stringify(payload))
  return true
}

export function sendAi(request: AiRequest): boolean {
  return sendCommand({ cmd: 'ai', request })
}
