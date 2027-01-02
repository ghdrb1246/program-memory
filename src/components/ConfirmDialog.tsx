import { useEffect, useId, useRef } from 'react'

interface Props {
  open: boolean
  title: string
  body: string
  /** 위험한 쪽 (왼쪽, 흰 버튼) */
  confirmLabel: string
  /** 안전한 쪽 (오른쪽, 파란 버튼, 기본 포커스) */
  cancelLabel: string
  onConfirm: () => void
  onCancel: () => void
  /** Esc로 닫을 때. 없으면 onCancel */
  onDismiss?: () => void
}

/** 네이티브 <dialog> 기반 확인 창. Esc는 취소와 같다. */
export function ConfirmDialog({ open, title, body, confirmLabel, cancelLabel, onConfirm, onCancel, onDismiss }: Props) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()

  useEffect(() => {
    const d = ref.current
    if (!d) return
    if (open && !d.open) d.showModal()
    if (!open && d.open) d.close()
  }, [open])

  return (
    <dialog
      ref={ref}
      className="dlg"
      aria-labelledby={titleId}
      onCancel={(e) => { e.preventDefault(); (onDismiss ?? onCancel)() }}
    >
      <h2 id={titleId}>{title}</h2>
      <p>{body}</p>
      <div className="actions end" style={{ paddingTop: 4 }}>
        <button type="button" className="btn" onClick={onConfirm}>{confirmLabel}</button>
        <button type="button" className="btn primary" autoFocus onClick={onCancel}>{cancelLabel}</button>
      </div>
    </dialog>
  )
}
