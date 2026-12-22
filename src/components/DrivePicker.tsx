import { useEffect, useRef, useState } from 'react'
import type { Drive } from '../services/types'
import { UsbIcon } from './Icons'

interface Props {
  open: boolean
  drives: Drive[]
  current: string
  onPick: (path: string) => void
  onClose: () => void
}

/** 저장 위치 고르기. 실제 앱에서는 Tauri 폴더 대화상자로 바꾼다. */
export function DrivePicker({ open, drives, current, onPick, onClose }: Props) {
  const ref = useRef<HTMLDialogElement>(null)
  const [choice, setChoice] = useState(current)

  useEffect(() => {
    const d = ref.current
    if (!d) return
    if (open && !d.open) { setChoice(current); d.showModal() }
    if (!open && d.open) d.close()
  }, [open, current])

  return (
    <dialog ref={ref} className="dlg" aria-labelledby="picker-title" onCancel={(e) => { e.preventDefault(); onClose() }}>
      <h2 id="picker-title">저장 위치 고르기</h2>
      <p>포맷할 디스크가 아닌 USB나 다른 드라이브를 고르세요.</p>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
        {drives.map((d) => (
          <label key={d.path} className="choice">
            <input type="radio" name="drive" checked={choice === d.path} onChange={() => setChoice(d.path)} />
            <UsbIcon />
            <span style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
              <span className="name">{d.label}</span>
              <span className="meta">{d.path}{d.onSystemDisk ? ' · 포맷하면 지워짐' : ''}</span>
            </span>
          </label>
        ))}
      </div>
      <div className="actions end" style={{ paddingTop: 4 }}>
        <button type="button" className="btn" onClick={onClose}>취소</button>
        <button type="button" className="btn primary" onClick={() => onPick(choice)}>이 위치 사용</button>
      </div>
    </dialog>
  )
}
