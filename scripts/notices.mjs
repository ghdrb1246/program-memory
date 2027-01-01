// 설치 파일에 넣을 저작권과 라이선스 고지문을 만든다: src-tauri/target/copyright, 서버용은 copyright-cli
import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

const TARGET = 'x86_64-unknown-linux-gnu'
const manifest = ['--locked', '--manifest-path', 'src-tauri/Cargo.toml']
const cargo = (...args) => execFileSync('cargo', args, { encoding: 'utf8', maxBuffer: 1 << 28 })
const LICENSE_FILE = /^(licen[cs]e|copying|notice|unlicense|copyright)/i
// 라이선스 파일을 빼고 배포한 라이브러리. 같은 저장소의 다른 라이브러리나 원본 저장소에서 가져온 글을 쓴다.
const MISSING = {
  'alloc-stdlib': (dirOf) => join(dirOf('alloc-no-stdlib'), 'LICENSE'),
  dlopen2: () => 'scripts/licenses/dlopen2.txt',
  dlopen2_derive: () => 'scripts/licenses/dlopen2.txt',
  selectors: (dirOf) => join(dirOf('cssparser'), 'LICENSE'), // MPL-2.0 전문
}

// 실제로 앱에 들어가는 것만 고른다. 빌드나 시험에만 쓰는 것은 뺀다.
const known = JSON.parse(cargo('metadata', ...manifest, '--format-version', '1', '--filter-platform', TARGET)).packages
const cratesOf = (...members) => {
  const args = ['tree', ...manifest, ...members, '-e', 'normal', '--target', TARGET, '--prefix', 'none', '-f', '{p}']
  const used = new Set(cargo(...args).split('\n').map((line) => line.split(' ').slice(0, 2).join(' ')))
  return known
    .filter((p) => p.source && used.has(`${p.name} v${p.version}`))
    .map((p) => ({ name: p.name, version: p.version, license: p.license, dir: dirname(p.manifest_path), url: `https://crates.io/crates/${p.name}` }))
}

const modules = new Map()
const addModule = (name) => {
  if (modules.has(name)) return
  const dir = join('node_modules', name)
  const pkg = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'))
  modules.set(name, { name, version: pkg.version, license: pkg.license, dir, url: `https://www.npmjs.com/package/${name}` })
  Object.keys(pkg.dependencies ?? {}).forEach(addModule)
}
Object.keys(JSON.parse(readFileSync('package.json', 'utf8')).dependencies).forEach(addModule)

const write = (name, packages) => {
  packages.sort((a, b) => a.name.localeCompare(b.name))
  const unknown = packages.filter((p) => !p.license)
  if (unknown.length) throw new Error(`라이선스를 알 수 없음: ${unknown.map((p) => p.name).join(', ')}`)

  // 글이 같은 라이선스는 한 번만 싣는다.
  const texts = new Map()
  const dirOf = (name) => packages.find((p) => p.name === name).dir
  for (const p of packages) {
    const files = readdirSync(p.dir, { withFileTypes: true })
      .filter((f) => f.isFile() && LICENSE_FILE.test(f.name)).map((f) => join(p.dir, f.name))
    if (!files.length && MISSING[p.name]) files.push(MISSING[p.name](dirOf))
    if (!files.length) throw new Error(`라이선스 파일이 없음: ${p.name} (${p.license}). scripts/notices.mjs의 MISSING에 더한다`)
    for (const file of files) {
      const text = readFileSync(file, 'utf8').replaceAll('\r\n', '\n').trim()
      texts.set(text, [...(texts.get(text) ?? []), `${p.name} ${p.version}`])
    }
  }

  const rule = '-'.repeat(78)
  const out = [
    readFileSync('LICENSE', 'utf8').trim(),
    rule,
    'This application includes the third-party software listed below.\nSource code for each package is available at the given address.',
    packages.map((p) => `${p.name} ${p.version} (${p.license})\n  ${p.url}`).join('\n'),
    ...[...texts].map(([text, names]) => `${rule}\n${names.join(', ')}\n\n${text}`),
  ]
  mkdirSync('src-tauri/target', { recursive: true })
  writeFileSync(`src-tauri/target/${name}`, `${out.join('\n\n')}\n`)
  console.log(`고지문 ${name}: 라이브러리 ${packages.length}개, 라이선스 글 ${texts.size}개`)
}

write('copyright', [...cratesOf('--workspace'), ...modules.values()])
write('copyright-cli', cratesOf('-p', 'program-memory-cli', '-p', 'program-memory-helper'))
