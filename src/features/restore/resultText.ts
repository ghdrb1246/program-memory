import { SOURCE_LABEL } from '../../services/api'
import { errorMessage, unavailableText } from '../../services/messages'
import { platform } from '../../services/platform'
import type { ApiError, RestorePlan, RestoreTask } from '../../services/types'

/** 항목의 이름과 설치 출처 */
export function describe(plan: RestorePlan, id: string) {
  const program = plan.programs.find((p) => p.id === id)
  if (program) return { label: program.name, detail: program.repositoryLabel ?? (program.source ? SOURCE_LABEL[program.source] : '') }
  return { label: plan.settings.find((x) => x.id === id)?.name ?? id, detail: platform.settingsLabel }
}

/** 저장할 결과. 되지 않은 것은 하나도 빠뜨리지 않고 이유와 함께 적는다 */
export function resultText(plan: RestorePlan, tasks: RestoreTask[]): string[] {
  const items = [...plan.programs, ...plan.settings]
  const name = (id: string) => {
    const { label, detail } = describe(plan, id)
    return detail ? `${label} (${detail})` : label
  }
  const of = (status: RestoreTask['status']) => tasks.filter((t) => t.status === status)
  const waiting = [...of('waiting'), ...of('running')]
  const chosen = new Set(tasks.map((t) => t.id))
  const present = items.filter((x) => x.verdict === 'present')
  const unavailable = items.filter((x) => x.verdict === 'unavailable')
  const removed = items.filter((x) => (x.verdict === 'ready' || x.verdict === 'check-later') && !chosen.has(x.id))
  return [
    `완료 ${of('done').length} · 실패 ${of('failed').length} · 그만둠 ${of('skipped').length} · 이미 있음 ${present.length}`
      + ` · 복원 불가 ${unavailable.length} · 고르지 않음 ${removed.length}${waiting.length ? ` · 아직 안 끝남 ${waiting.length}` : ''}`,
    ...of('failed').map((t) => `실패         ${name(t.id)}${t.error ? `: ${errorMessage(t.error).message}` : ''}`),
    ...unavailable.map((x) => `복원 불가    ${name(x.id)}${x.reason ? `: ${unavailableText(x.reason)}` : ''}`),
    ...of('skipped').map((t) => `그만둠       ${name(t.id)}`),
    ...waiting.map((t) => `안 끝남      ${name(t.id)}`),
    ...removed.map((x) => `고르지 않음  ${name(x.id)}`),
    ...plan.manual.map((m) => `직접 설치    ${m.name}${m.url ? `: ${m.url}` : ''}`),
  ]
}

/** 미리보기의 경고. 다른 경고는 설치할 때 다시 확인하지만, 바뀐 프로필은 사용자가 정해야 한다 */
export function planWarning(warning: ApiError) {
  const text = errorMessage(warning)
  return warning.code === 'PROFILE_CHANGED' ? text : { ...text, action: '설치할 때 다시 확인합니다' }
}
