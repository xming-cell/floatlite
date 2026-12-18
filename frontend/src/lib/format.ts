function pad2(value: number): string {
  return value < 10 ? '0' + String(value) : String(value)
}

function sameDay(a: number, b: number): boolean {
  const dateA = new Date(a)
  const dateB = new Date(b)
  return (
    dateA.getFullYear() === dateB.getFullYear() &&
    dateA.getMonth() === dateB.getMonth() &&
    dateA.getDate() === dateB.getDate()
  )
}

function yesterday(now: number): number {
  const date = new Date(now)
  date.setHours(0, 0, 0, 0)
  date.setDate(date.getDate() - 1)
  return date.getTime()
}

export function formatClock(ms: number): string {
  const date = new Date(ms)
  return pad2(date.getHours()) + ':' + pad2(date.getMinutes())
}

export function isToday(ms: number, now = Date.now()): boolean {
  return sameDay(ms, now)
}

export function formatDayLabel(ms: number, now = Date.now()): string {
  if (sameDay(ms, now)) return '今天'
  if (sameDay(ms, yesterday(now))) return '昨天'
  const date = new Date(ms)
  const year =
    date.getFullYear() === new Date(now).getFullYear() ? '' : String(date.getFullYear()) + '-'
  return year + pad2(date.getMonth() + 1) + '-' + pad2(date.getDate())
}

export function formatTrail(ms: number, now = Date.now()): string {
  if (sameDay(ms, now)) return formatClock(ms)
  if (sameDay(ms, yesterday(now))) return '昨天'
  const date = new Date(ms)
  if (date.getFullYear() === new Date(now).getFullYear()) {
    return pad2(date.getMonth() + 1) + '-' + pad2(date.getDate())
  }
  return String(date.getFullYear()) + '-' + pad2(date.getMonth() + 1) + '-' + pad2(date.getDate())
}

export function formatMessageCount(count: number): string {
  return String(Math.max(0, count)) + ' 条消息'
}

export function formatSessionCount(count: number): string {
  return String(Math.max(0, count)) + ' 个会话'
}
