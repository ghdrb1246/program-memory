import { useState, type ReactNode } from 'react'

export interface Column<T> {
  header: string
  cell: (row: T) => ReactNode
}

export interface TabDef<T> {
  id: string
  label: string
  rows: T[]
  columns: Column<T>[]
  /** 체크박스 없이 보여만 주는 탭 (예: 이미 설치됨) */
  readOnly?: boolean
  footNote?: string
}

interface Props<T extends { id: string; name: string }> {
  tabs: TabDef<T>[]
  selected: Set<string>
  onToggle: (ids: string[], on: boolean) => void
  /** 체크할 수 없는 행과 그 이유 */
  disabledReason?: (row: T) => string | undefined
  verb: string
}

/** 탭 + 검색 + 체크박스 표. 항목 선택(기록)과 미리보기(복원)에서 같이 쓴다. */
export function SelectableTable<T extends { id: string; name: string }>({ tabs, selected, onToggle, disabledReason, verb }: Props<T>) {
  const [tabId, setTabId] = useState(tabs[0].id)
  const [query, setQuery] = useState('')
  const tab = tabs.find((t) => t.id === tabId) ?? tabs[0]
  const q = query.trim().toLowerCase()
  const rows = q ? tab.rows.filter((r) => r.name.toLowerCase().includes(q)) : tab.rows
  const selectable = rows.filter((r) => !disabledReason?.(r)).map((r) => r.id)

  return (
    <>
      <div className="toolbar">
        <div className="tabs" role="group" aria-label="분류">
          {tabs.map((t) => (
            <button key={t.id} type="button" aria-pressed={t.id === tab.id} onClick={() => setTabId(t.id)}>
              {t.label}<span className="n">{t.rows.length}</span>
            </button>
          ))}
        </div>
        <div className="search">
          <label htmlFor="search">검색</label>
          <input id="search" type="search" value={query} onChange={(e) => setQuery(e.target.value)} placeholder="이름으로 찾기" />
        </div>
      </div>
      <div className="table-wrap" style={{ maxHeight: 420, overflowY: 'auto' }}>
        <table className="t">
          <thead>
            <tr>
              {!tab.readOnly && <th style={{ width: 56 }}>선택</th>}
              {tab.columns.map((c) => <th key={c.header}>{c.header}</th>)}
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 && (
              <tr><td colSpan={tab.columns.length + 1} className="muted">{q ? '찾는 항목이 없습니다.' : '해당하는 항목이 없습니다.'}</td></tr>
            )}
            {rows.map((r) => {
              const reason = disabledReason?.(r)
              const on = !reason && selected.has(r.id)
              return (
                <tr key={r.id} className={!tab.readOnly && !on ? 'is-off' : ''}>
                  {!tab.readOnly && (
                    <td>
                      <input
                        type="checkbox"
                        checked={on}
                        disabled={!!reason}
                        aria-label={reason ? `${r.name} 선택 불가` : `${r.name} ${verb}`}
                        onChange={(e) => onToggle([r.id], e.target.checked)}
                      />
                    </td>
                  )}
                  {tab.columns.map((c, i) => (
                    <td key={c.header}>
                      {c.cell(r)}
                      {i === 0 && reason && <span className="sub">{reason}</span>}
                    </td>
                  ))}
                </tr>
              )
            })}
          </tbody>
        </table>
      </div>
      <div className="table-foot">
        {tab.rows.length}개 중 {rows.length}개 표시
        {!tab.readOnly && (
          <>
            {' · '}
            <button type="button" className="linklike" onClick={() => onToggle(selectable, true)}>전체 선택</button>
            {' / '}
            <button type="button" className="linklike" onClick={() => onToggle(selectable, false)}>전체 해제</button>
          </>
        )}
        {tab.footNote && <> · {tab.footNote}</>}
      </div>
    </>
  )
}
