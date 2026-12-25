import { useSystemInfo } from '../services/systemInfo'

export function SystemFoot() {
  const info = useSystemInfo()
  return <div className="side-foot">{info.osName}{info.appVersion && ` · 앱 ${info.appVersion}`}</div>
}
