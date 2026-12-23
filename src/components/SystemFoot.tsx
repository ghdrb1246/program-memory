import { useSystemInfo } from '../services/systemInfo'

export function SystemFoot() {
  const info = useSystemInfo()
  return <div className="side-foot">{info.osName} · 프로필 형식 v{info.schemaVersion}</div>
}
