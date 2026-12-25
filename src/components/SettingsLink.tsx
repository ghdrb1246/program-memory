import { SlidersIcon } from './Icons'

/** 왼쪽 메뉴 맨 아래의 앱 설정 */
export function SettingsLink({ active, onClick }: { active: boolean; onClick: () => void }) {
  return (
    <button type="button" className={`log-link ${active ? 'is-active' : ''}`} onClick={onClick} aria-current={active ? 'page' : undefined}>
      <SlidersIcon />앱 설정
    </button>
  )
}
