// 복원하면서 백엔드가 남긴 코드를 문장으로 바꾼다.
import { dateTime } from '../lib/time'
import { errorMessage, type Message } from './messages'
import type { ErrorCode, LogEntry, RawLogEntry } from './types'

/** nameOf는 항목의 ID를 화면에 보이는 이름으로 바꾼다 */
function message({ code, params = {}, detail }: RawLogEntry, nameOf: (id: string) => string): Message {
  const failed = (message: string): Message => {
    const reason = errorMessage({ code: params.reason as ErrorCode, params, detail })
    return { ...reason, message: `${message}: ${reason.message}` }
  }
  switch (code) {
    case 'RESTORE_STARTED':
      return { message: `항목 ${params.count}개 복원 시작` }
    case 'RESTORE_ENDED':
      return { message: `완료 ${params.done}개, 실패 ${params.failed}개, 하지 않음 ${params.skipped}개` }
    case 'REPOSITORY_ADDED':
      return { message: `${params.repository} 저장소를 추가함`, cause: params.path }
    case 'REPOSITORY_FAILED':
      return failed(`${params.repository} 저장소 추가 실패`)
    case 'REPOSITORY_REPLACED':
      return { message: '프로그램이 스스로 저장소를 등록해, 앱이 추가한 것을 지움', cause: params.path }
    case 'INDEX_FAILED':
      return failed('일부 저장소의 목록을 받지 못함')
    case 'FLATPAK_ADDED':
      return { message: 'flatpak을 설치함' }
    case 'FLATPAK_FAILED':
      return failed('flatpak 설치 실패')
    case 'ITEM_DONE':
      return { message: `${nameOf(params.id)} 완료` }
    case 'ITEM_FAILED':
      return failed(`${nameOf(params.id)} 실패`)
    case 'FAVORITES_DROPPED':
      return { message: `설치되지 않은 앱 ${params.count}개를 즐겨찾기에서 뺌`, cause: detail }
    case 'FAVORITES_ADDED':
      return { message: `이제 설치된 앱 ${params.count}개를 즐겨찾기에 넣음`, cause: detail }
    case 'FAVORITES_FAILED':
      return failed('이제 설치된 앱을 즐겨찾기에 넣지 못함')
    default:
      return { message: code, cause: detail }
  }
}

export function restoreLogEntry(entry: RawLogEntry, step: string, nameOf: (id: string) => string): LogEntry {
  return { time: dateTime(entry.time).slice(-5), step, level: entry.level, ...message(entry, nameOf) }
}
