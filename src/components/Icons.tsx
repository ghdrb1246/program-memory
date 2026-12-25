// 화면 설계에 쓴 선 아이콘. 꾸밈용은 aria-hidden.
type P = { size?: number; color?: string; label?: string }

const a11y = (label?: string) => (label ? { role: 'img', 'aria-label': label } : { 'aria-hidden': true as const })

export const LogoIcon = ({ size = 28 }: P) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="var(--primary)" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M3 12a9 9 0 1 0 3-6.7" /><path d="M3 4v5h5" />
  </svg>
)

export const CheckIcon = ({ size = 18, color = 'var(--success)', label }: P) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke={color} strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" {...a11y(label)}>
    <path d="M20 6 9 17l-5-5" />
  </svg>
)

export const ChevronLeft = ({ size = 16 }: P) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M15 18l-6-6 6-6" />
  </svg>
)

export const ListIcon = ({ size = 20 }: P) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M8 6h13M8 12h13M8 18h13" /><path d="M3 6h.01M3 12h.01M3 18h.01" />
  </svg>
)

export const WarningIcon = ({ size = 24, label }: P) => (
  <svg width={size} height={size * 22 / 24} viewBox="0 0 24 22" {...a11y(label)}>
    <path d="M10.3 1.9a2 2 0 0 1 3.4 0l9.4 16.3a2 2 0 0 1-1.7 3H2.6a2 2 0 0 1-1.7-3z" fill="var(--warning-icon)" />
    <path d="M12 7.5v6" stroke="var(--on-warning-icon)" strokeWidth="2.4" strokeLinecap="round" />
    <circle cx="12" cy="17.2" r="1.4" fill="var(--on-warning-icon)" />
  </svg>
)

export const ErrorIcon = ({ size = 24, label }: P) => (
  <svg width={size} height={size} viewBox="0 0 24 24" {...a11y(label)}>
    <circle cx="12" cy="12" r="11" fill="var(--error)" />
    <path d="M8 8l8 8M16 8l-8 8" stroke="var(--on-error)" strokeWidth="2.4" strokeLinecap="round" />
  </svg>
)

export const InfoIcon = ({ size = 18, label }: P) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="var(--primary)" strokeWidth="2" strokeLinecap="round" {...a11y(label)}>
    <circle cx="12" cy="12" r="10" /><path d="M12 11v6" /><path d="M12 7.5h.01" />
  </svg>
)

export const Spinner = ({ size = 16, track = 'var(--spinner-track)', color = 'var(--spinner)' }: P & { track?: string }) => (
  <svg className="spin" width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <circle cx="12" cy="12" r="9" stroke={track} strokeWidth="3" />
    <path d="M12 3a9 9 0 0 1 9 9" stroke={color} strokeWidth="3" strokeLinecap="round" />
  </svg>
)

export const UsbIcon = ({ size = 22 }: P) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <rect x="7" y="9" width="10" height="13" rx="2" /><path d="M9 9V3h6v6" /><path d="M11 5.5h.01M13 5.5h.01" />
  </svg>
)

export const FileIcon = ({ size = 22 }: P) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" /><path d="M14 3v5h5" />
  </svg>
)

export const SlidersIcon = ({ size = 20 }: P) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M4 7h10M18 7h2M4 17h2M10 17h10" /><circle cx="16" cy="7" r="2" /><circle cx="8" cy="17" r="2" />
  </svg>
)
