// 설정의 원래 값을 사람이 읽는 문구로 바꾼다. 칸 이름은 docs/gnome-settings.md를 따른다.

type Values = Record<string, unknown>

const POSITION: Record<string, string> = { LEFT: '왼쪽', RIGHT: '오른쪽', TOP: '위', BOTTOM: '아래' }

const COLOR: Record<string, string> = {
  bark: '나무색', blue: '파랑', brown: '갈색', green: '초록', magenta: '자홍', olive: '올리브', orange: '주황', pink: '분홍',
  prussiangreen: '청록', purple: '보라', red: '빨강', sage: '세이지', slate: '회색', teal: '청록', viridian: '비리디언', yellow: '노랑',
}

const INPUT: Record<string, string> = {
  'ibus:hangul': '한국어(Hangul)', 'xkb:kr': '한국어', 'xkb:kr+kr104': '한국어(101/104키)', 'xkb:us': '영어(US)', 'xkb:gb': '영어(영국)',
}

const onOff = (on: unknown) => (on ? '켬' : '끔')

/** 21.5 → "21:30" */
function clock(hours: unknown) {
  const minutes = Math.round(Number(hours) * 60) % (24 * 60)
  return `${String(Math.floor(minutes / 60)).padStart(2, '0')}:${String(minutes % 60).padStart(2, '0')}`
}

function speed(value: unknown) {
  const percent = Math.round(Number(value) * 100)
  if (percent === 0) return '보통'
  return percent > 0 ? `보통보다 ${percent}% 빠르게` : `보통보다 ${-percent}% 느리게`
}

/** 강조 색을 따로 갖지 않는 버전은 테마 이름에 넣는다: "Yaru-blue-dark" */
function accent(v: Values) {
  const color = v.accentColor ?? /^Yaru-(?!dark$)([a-z]+)/.exec(String(v.gtkTheme))?.[1]
  return color ? `, 강조 색 ${COLOR[String(color)] ?? color}` : ''
}

function background(v: Values) {
  const uri = String(v.light ?? '')
  if (!uri) return '없음'
  const file = uri.split('/').pop() ?? ''
  let name = file
  try {
    name = decodeURIComponent(file)
  } catch {
    // 주소 형식이 아니면 그대로 보여 준다.
  }
  const personal = [v.light, v.dark].some((x) => x && !String(x).startsWith('file:///usr/share/backgrounds/'))
  return personal ? `${name} (사진 파일은 저장하지 않습니다)` : name
}

/** "org.gnome.Nautilus.desktop" → "Nautilus", "firefox_firefox.desktop" → "firefox" */
const appName = (file: string) => file.replace(/\.desktop$/, '').split(/[._]/).pop() || file

export function settingText(id: string, v: Values): string {
  switch (id) {
    case 'appearance.darkMode':
      return (v.colorScheme === 'prefer-dark' ? '어둡게' : '밝게') + accent(v)
    case 'appearance.background':
      return background(v)
    case 'appearance.textScale':
      return `${Number(Number(v.scale).toFixed(2))}배`
    case 'dock.position':
      return POSITION[String(v.position)] ?? String(v.position)
    case 'dock.iconSize':
      return String(v.size)
    case 'dock.favorites':
      return (v.apps as string[]).map(appName).join(', ') || '없음'
    case 'mouse.speed':
    case 'touchpad.speed':
      return speed(v.speed)
    case 'keyboard.repeat':
      return v.enabled ? `켬, ${v.delay}ms 뒤부터 ${v.interval}ms마다` : '끔'
    case 'input.sources':
      return (v.sources as [string, string][]).map(([kind, name]) => INPUT[`${kind}:${name}`] ?? name).join(', ') || '시스템 기본값'
    case 'display.nightLight':
      if (!v.enabled) return '끔'
      return `켬, ${v.temperature}K, ${v.automatic ? '해 질 때부터 해 뜰 때까지' : `${clock(v.from)}부터 ${clock(v.to)}까지`}`
    default:
      return 'enabled' in v ? onOff(v.enabled) : JSON.stringify(v)
  }
}
