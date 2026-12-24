// 프로필에 코드로 담긴 기록 로그를 문장으로 바꾼다 (docs/profile-schema.md의 recordLog).
import { dateTime } from '../lib/time'
import { errorMessage, type Message } from './messages'
import type { ErrorCode, LogEntry, LogLevel } from './types'

export interface RawLogEntry {
  time: string
  step: 'scan' | 'select' | 'save'
  level: LogLevel
  code: string
  params?: Record<string, string>
  detail?: string
}

const STEP = { scan: '1. 스캔', select: '2. 항목 선택', save: '3. 프로필 저장' }

function message({ code, params = {}, detail }: RawLogEntry): Message {
  switch (code) {
    case 'SCAN_DONE':
      return { message: `프로그램 ${params.programs}개, 설정 ${params.settings}개 찾음` }
    case 'ITEMS_SELECTED':
      return { message: `프로그램 ${params.programs}개, 설정 ${params.settings}개, 수동 설치 ${params.manual}개를 고름` }
    case 'SAVE_DIR_ON_SYSTEM_DISK':
      return { message: '포맷할 디스크 안에 저장함' }
    case 'SAVE_DIR_IN_MEMORY':
      return { message: '끄면 지워지는 메모리에 저장함' }
    case 'SAVE_DIR_UNKNOWN':
      return { message: '포맷할 디스크인지 확인하지 못한 곳에 저장함' }
    default:
      // 더 새로운 앱이 남긴 코드는 그대로 보여 준다.
      return errorMessage({ code: code as ErrorCode, params, detail }) ?? { message: code, cause: detail }
  }
}

export function recordLogEntry(entry: RawLogEntry): LogEntry {
  // 할 수 있는 일은 기록하던 때의 이야기라 보여 주지 않는다.
  const { message: text, cause } = message(entry)
  return { time: dateTime(entry.time).slice(-5), step: STEP[entry.step], level: entry.level, message: text, cause }
}
