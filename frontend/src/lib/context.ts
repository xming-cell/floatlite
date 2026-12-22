import type { ContextUsage, Message } from './ai'

export const MIN_CONTEXT_LIMIT = 1024
export const MAX_CONTEXT_LIMIT = 2_000_000
export const IMAGE_ESTIMATE_TOKENS = 256
export const WARN_RATIO = 0.7
export const DANGER_RATIO = 0.9

export type ContextLevel = 'normal' | 'warn' | 'danger'

export interface ContextStats {
  totalTokens: number
  estimated: boolean
  limit: number | null
  percent: number | null
  level: ContextLevel
  systemTokens: number
  toolTokens: number
  messageTokens: number
  searchTokens: number
  draftTokens: number
  serverPromptTokens: number | null
}

/** 与 Rust `src/ai/context.rs` 一致的透明粗估：非 ASCII ≈ 1 token，ASCII 每 4 字符 ≈ 1 token。 */
export function estimateTextTokens(text: string): number {
  if (!text) return 0
  let nonAscii = 0
  let ascii = 0
  for (const ch of text) {
    if (ch.codePointAt(0)! <= 0x7f) ascii += 1
    else nonAscii += 1
  }
  return nonAscii + Math.ceil(ascii / 4)
}

export function estimateMessageTokens(message: Message): number {
  let tokens = estimateTextTokens(message.content)
  if (message.image) tokens += IMAGE_ESTIMATE_TOKENS
  return tokens
}

export function computeContextStats(
  messages: Message[],
  draft: string,
  limit: number | null,
  usage: ContextUsage | null,
  searchTokens = 0,
): ContextStats {
  const messageTokens = messages.reduce((sum, msg) => sum + estimateMessageTokens(msg), 0)
  const draftTokens = estimateTextTokens(draft.trim())
  const systemTokens = 0
  const toolTokens = 0

  let totalTokens = systemTokens + toolTokens + messageTokens + searchTokens
  let estimated = true
  let serverPromptTokens: number | null = null

  if (usage && usage.prompt_tokens > 0 && usage.request_message_count <= messages.length) {
    // 服务端实测已包含当次注入块，这里不再叠加 searchTokens，只在明细里单列。
    serverPromptTokens = usage.prompt_tokens
    const tail = messages.slice(usage.request_message_count)
    const tailTokens = tail.reduce((sum, msg) => sum + estimateMessageTokens(msg), 0)
    totalTokens = usage.prompt_tokens + tailTokens
    estimated = tailTokens > 0
  }

  let percent: number | null = null
  let level: ContextLevel = 'normal'
  if (limit !== null && limit > 0) {
    const ratio = totalTokens / limit
    percent = Math.min(999, Math.round(ratio * 100))
    if (ratio >= DANGER_RATIO) level = 'danger'
    else if (ratio >= WARN_RATIO) level = 'warn'
  }

  return {
    totalTokens,
    estimated,
    limit,
    percent,
    level,
    systemTokens,
    toolTokens,
    messageTokens,
    searchTokens,
    draftTokens,
    serverPromptTokens,
  }
}

export function formatTokenCount(tokens: number): string {
  if (tokens >= 1000) {
    const k = tokens / 1000
    return (k >= 10 ? Math.round(k).toString() : k.toFixed(1).replace(/\.0$/, '')) + 'K'
  }
  return tokens.toLocaleString('en-US')
}

export function parseContextLimitInput(raw: string): { ok: true; value: number | null } | { ok: false; error: string } {
  const text = raw.trim()
  if (!text) return { ok: true, value: null }
  if (!/^\d+$/.test(text)) {
    return { ok: false, error: '上下文上限请填写正整数（或留空）' }
  }
  const value = Number(text)
  if (!Number.isSafeInteger(value) || value < MIN_CONTEXT_LIMIT || value > MAX_CONTEXT_LIMIT) {
    return {
      ok: false,
      error: `上下文上限需在 ${MIN_CONTEXT_LIMIT} 到 ${MAX_CONTEXT_LIMIT} 之间`,
    }
  }
  return { ok: true, value }
}
