import { useState } from 'react'
import { HomeScreen } from './app/HomeScreen'
import { RecordFlow } from './features/record/RecordFlow'
import { RestoreFlow } from './features/restore/RestoreFlow'

type Mode = 'home' | 'record' | 'restore'

/**
 * 처음 화면에서 기록 또는 복원을 고른다. 두 흐름은 완전히 분리되어 있고,
 * 흐름을 벗어나면 그 흐름의 상태는 모두 버린다(컴포넌트가 내려가면서 사라짐).
 */
export default function App() {
  const [mode, setMode] = useState<Mode>('home')
  const home = () => setMode('home')
  if (mode === 'record') return <RecordFlow onExit={home} />
  if (mode === 'restore') return <RestoreFlow onExit={home} />
  return <HomeScreen onRecord={() => setMode('record')} onRestore={() => setMode('restore')} />
}
