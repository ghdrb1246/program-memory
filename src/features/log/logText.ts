// 로그를 텍스트 파일로 저장할 글로 만든다. 화면에 보이는 문장을 그대로 쓴다.
import { APP_NAME } from '../../app/config'
import type { LogEntry, LogLevel, SystemInfo } from '../../services/types'

export const LEVEL_LABEL: Record<LogLevel, string> = { error: '오류', warning: '경고', info: '정보', done: '완료' }
/** 잘된 일에 붙은 내용을 원인이라고 하지 않는다 */
export const causeLabel = (level: LogLevel) => (level === 'error' || level === 'warning' ? '원인' : '자세히')
export const FLOW = { record: '기록', restore: '복원' }

export interface LogFile {
  kind: keyof typeof FLOW
  entries: LogEntry[]
  startedAt: string
  fileLabel: string
  fileName: string
  /** 복원 결과. 한 줄에 하나 */
  result?: string[]
}

/** 예: "program-memory-복원-2026-12-24-2307.txt" */
export const logFileName = ({ kind, startedAt }: LogFile) =>
  `program-memory-${FLOW[kind]}-${startedAt.replace(' ', '-').replace(':', '')}.txt`

const indent = (label: string, text?: string) => (text ? [`       ${label}: ${text.trim().replace(/\n/g, '\n         ')}`] : [])

export function logText({ kind, entries, startedAt, fileLabel, fileName, result }: LogFile, system: SystemInfo): string {
  return [
    `${APP_NAME} ${system.appVersion} · ${FLOW[kind]}하기`,
    `시작 ${startedAt} · ${system.osName} · ${fileLabel} ${fileName || '아직 없음'}`,
    '',
    ...(result ? ['[결과]', ...result, ''] : []),
    '[로그]',
    ...entries.flatMap((e) => [
      `${e.time}  ${LEVEL_LABEL[e.level]}  ${e.step}  ${e.message}`,
      ...indent(causeLabel(e.level), e.cause),
      ...indent('할 수 있는 일', e.action),
    ]),
    '',
  ].join('\n')
}
