import {
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  renameSync,
  statSync,
  writeFileSync
} from 'fs'
import { homedir } from 'os'
import { isAbsolute, join, relative, resolve, sep } from 'path'

interface PathOptions {
  platform?: NodeJS.Platform
  env?: NodeJS.ProcessEnv
  home?: string
}

interface LegacyState {
  directory: string
  raw: string
  state: Record<string, unknown>
  modifiedAt: number
}

export interface UserDataResult {
  directory: string
  status: 'existing' | 'migrated' | 'new'
  source?: string
}

const LEGACY_NAMES = ['shengyu-music', '声屿音乐']

/** Windows 的固定目录放在 AppData 之外，避开 MSIX 按包隔离的目录映射。 */
export function resolveUserDataPath(defaultDirectory: string, options: PathOptions = {}): string {
  const env = options.env ?? process.env
  const override = env.SHENGYU_USER_DATA_DIR
  if (override) {
    if (!isAbsolute(override)) throw new Error('SHENGYU_USER_DATA_DIR 必须是绝对路径。')
    return resolve(override)
  }
  if ((options.platform ?? process.platform) !== 'win32') return defaultDirectory
  return join(env.USERPROFILE || options.home || homedir(), '.shengyu-music')
}

/** 只找本应用的历史目录，不把其他 Electron 项目或临时验收账号当成用户存档。 */
export function legacyUserDataPaths(defaultDirectory: string, options: PathOptions = {}): string[] {
  const env = options.env ?? process.env
  const home = env.USERPROFILE || options.home || homedir()
  const paths = [defaultDirectory]
  if ((options.platform ?? process.platform) === 'win32') {
    for (const root of [env.APPDATA, join(home, 'AppData', 'Roaming')]) {
      if (root) paths.push(...LEGACY_NAMES.map((name) => join(root, name)))
    }
    const packageRoots = new Set([
      join(home, 'AppData', 'Local', 'Packages'),
      ...(env.LOCALAPPDATA ? [join(env.LOCALAPPDATA, 'Packages')] : [])
    ])
    for (const root of packageRoots) {
      if (!existsSync(root)) continue
      const packages = readdirSync(root, { withFileTypes: true }).filter(
        (entry) =>
          entry.isDirectory() &&
          (/^OpenAI\.Codex_/i.test(entry.name) ||
            entry.name === env.CODEX_WINDOWS_SANDBOX_PACKAGE_FAMILY)
      )
      for (const entry of packages) {
        for (const area of [
          join('LocalCache', 'Roaming'),
          join('LocalCache', 'Local'),
          'RoamingState'
        ]) {
          paths.push(...LEGACY_NAMES.map((name) => join(root, entry.name, area, name)))
        }
      }
    }
  }
  return [...new Set(paths.map((path) => resolve(path)))].sort()
}

function readState(directory: string): LegacyState {
  const file = join(directory, 'state.json')
  const raw = readFileSync(file, 'utf8')
  const state: unknown = JSON.parse(raw.replace(/^\uFEFF/, ''))
  if (
    !state ||
    typeof state !== 'object' ||
    Array.isArray(state) ||
    !('version' in state) ||
    typeof state.version !== 'number' ||
    !Number.isInteger(state.version) ||
    state.version < 1 ||
    !('playback' in state) ||
    !state.playback ||
    typeof state.playback !== 'object' ||
    Array.isArray(state.playback)
  ) {
    throw new Error(`存档格式无效：${file}`)
  }
  const queue = (state.playback as Record<string, unknown>).queue
  if (queue != null && !Array.isArray(queue)) {
    // state-store 的队列迁移需要数组；不能让这个错误在加载时被当作空账号。
    throw new Error(`存档播放队列格式无效：${file}`)
  }
  return {
    directory,
    raw,
    state: state as Record<string, unknown>,
    modifiedAt: statSync(file).mtimeMs
  }
}

function pathKey(path: string): string {
  const normalized = resolve(path)
  return process.platform === 'win32' ? normalized.toLowerCase() : normalized
}

/** 存档里的封面地址含旧绝对路径；只搬文件会导致协议白名单拒绝这些地址。 */
function relocateCoverUrls(state: Record<string, unknown>, source: string, target: string): void {
  if (!Array.isArray(state.imported)) return
  const roots = [join(source, 'covers')]
  // MSIX 内的存档常仍写着逻辑上的 AppData 路径，而文件实际位于 LocalCache。
  const mapped =
    /^(.*)[\\/]AppData[\\/]Local[\\/]Packages[\\/][^\\/]+[\\/]LocalCache[\\/](Roaming|Local)[\\/](.+)$/i.exec(
      source
    )
  if (mapped) roots.push(join(mapped[1], 'AppData', mapped[2], mapped[3], 'covers'))
  for (const track of state.imported) {
    if (!track || typeof track.coverUrl !== 'string') continue
    let url: URL
    try {
      url = new URL(track.coverUrl)
    } catch {
      continue
    }
    if (url.protocol !== 'shengyu-media:') continue
    const token = url.searchParams.get('src')
    if (!token) continue
    const oldPath = Buffer.from(token, 'base64url').toString('utf8')
    for (const root of roots) {
      const suffix = relative(root, oldPath)
      if (!suffix || suffix === '..' || suffix.startsWith(`..${sep}`) || isAbsolute(suffix))
        continue
      const newPath = join(target, 'covers', suffix)
      url.searchParams.set('src', Buffer.from(newPath).toString('base64url'))
      track.coverUrl = url.toString()
      break
    }
  }
}

/** 必须在获得固定 userData 的单实例锁后调用，避免并发启动争抢迁移和写盘。 */
export function prepareUserData(directory: string, legacyPaths: string[]): UserDataResult {
  const target = join(directory, 'state.json')
  if (existsSync(target)) {
    // 固定存档存在后就成为唯一来源，旧目录即使时间更新也不能反向覆盖用户操作。
    readState(directory)
    return { directory, status: 'existing' }
  }
  if (existsSync(join(directory, 'migration.json'))) {
    throw new Error(`迁移记录存在但 state.json 缺失，请先恢复存档：${directory}`)
  }

  const candidates: LegacyState[] = []
  const failures: string[] = []
  const seen = new Set([pathKey(directory)])
  for (const path of legacyPaths) {
    const key = pathKey(path)
    if (seen.has(key)) continue
    seen.add(key)
    if (!existsSync(join(path, 'state.json'))) continue
    try {
      candidates.push(readState(path))
    } catch (error) {
      const message = `${join(path, 'state.json')}: ${String(error)}`
      failures.push(message)
      console.warn('[user-data] 跳过无法读取的历史存档', message)
    }
  }
  candidates.sort((a, b) => b.modifiedAt - a.modifiedAt || a.directory.localeCompare(b.directory))
  const latest = candidates[0]
  if (!latest) {
    if (failures.length)
      throw new Error(`历史存档均无法读取，已停止启动以保留数据。\n${failures.join('\n')}`)
    mkdirSync(directory, { recursive: true })
    return { directory, status: 'new' }
  }

  mkdirSync(directory, { recursive: true })
  // 先保留原始 JSON，再复制封面；不复制 Chromium 锁文件、缓存或会话数据库。
  writeFileSync(join(directory, 'state.before-path-migration.json'), latest.raw, 'utf8')
  const covers = join(latest.directory, 'covers')
  if (existsSync(covers)) cpSync(covers, join(directory, 'covers'), { recursive: true })
  relocateCoverUrls(latest.state, latest.directory, directory)
  const stateTemp = join(directory, 'state.path-migration.tmp')
  writeFileSync(stateTemp, JSON.stringify(latest.state, null, 2), 'utf8')
  const recordTemp = join(directory, 'migration.json.tmp')
  writeFileSync(
    recordTemp,
    JSON.stringify(
      {
        version: 1,
        source: latest.directory,
        directory,
        sourceModifiedAt: new Date(latest.modifiedAt).toISOString(),
        migratedAt: new Date().toISOString(),
        backup: 'state.before-path-migration.json',
        skippedInvalidSources: failures
      },
      null,
      2
    ),
    'utf8'
  )
  // 所有副本准备完毕才提交。失败时原目录保持可用，下次可重试。
  renameSync(stateTemp, target)
  renameSync(recordTemp, join(directory, 'migration.json'))
  console.info(`[user-data] 已迁移 ${latest.directory} -> ${directory}`)
  return { directory, status: 'migrated', source: latest.directory }
}
