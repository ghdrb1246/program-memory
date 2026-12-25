import { useState } from 'react'
import { api } from '../../services/api'
import { errorMessage } from '../../services/messages'
import { useSystemInfo } from '../../services/systemInfo'
import type { ApiError } from '../../services/types'
import { logFileName, logText, type LogFile } from './logText'

export type { LogFile }

export function SaveLogButton({ file, className, disabled, children }: {
  file: LogFile
  className: string
  disabled?: boolean
  children: string
}) {
  const system = useSystemInfo()
  const [saving, setSaving] = useState(false)
  const [message, setMessage] = useState('')

  const save = async () => {
    setSaving(true)
    setMessage('')
    try {
      const path = await api.exportLog(logFileName(file), logText(file, system))
      if (path) setMessage(`저장했습니다: ${path}`)
    } catch (e) {
      const { message, action } = errorMessage(e as ApiError)
      setMessage(`${message}.${action ? ` ${action}.` : ''}`)
    }
    setSaving(false)
  }

  return (
    <>
      <button type="button" className={className} disabled={disabled || saving} onClick={() => void save()}>{children}</button>
      {message && <span className="small muted" role="status" style={{ order: 1, overflowWrap: 'anywhere' }}>{message}</span>}
    </>
  )
}
