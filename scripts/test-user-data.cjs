const assert = require('node:assert/strict')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { after, test } = require('node:test')
const vm = require('node:vm')
const ts = require('typescript')

// Compile this pure Node module without booting Electron or touching a real profile.
const suiteRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'shengyu-user-data-test-'))
const modulePath = path.join(suiteRoot, 'user-data.cjs')
const source = fs.readFileSync(path.join(__dirname, '..', 'src', 'main', 'user-data.ts'), 'utf8')
fs.writeFileSync(
  modulePath,
  ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 }
  }).outputText
)
const { legacyUserDataPaths, prepareUserData, resolveUserDataPath } = require(modulePath)

after(() => {
  // The only recursive removal in this suite is the directory created by mkdtemp above.
  assert.equal(path.dirname(suiteRoot), path.resolve(os.tmpdir()))
  assert.ok(path.basename(suiteRoot).startsWith('shengyu-user-data-test-'))
  fs.rmSync(suiteRoot, { recursive: true, force: true })
})

function fixture(name) {
  return fs.mkdtempSync(path.join(suiteRoot, `${name}-`))
}

function state(label, extra = {}) {
  return {
    version: 1,
    playback: { trackId: null, volume: 0.68, queue: [] },
    imported: [],
    liked: [label],
    playlists: [{ id: label, name: label, trackIds: [label] }],
    settings: { theme: 'dark', searchHistory: [label] },
    ...extra
  }
}

function writeState(directory, value, modifiedAt = '2020-01-01T00:00:00Z') {
  fs.mkdirSync(directory, { recursive: true })
  const file = path.join(directory, 'state.json')
  const raw = typeof value === 'string' ? value : JSON.stringify(value, null, 2)
  fs.writeFileSync(file, raw)
  fs.utimesSync(file, new Date(modifiedAt), new Date(modifiedAt))
  return raw
}

function readState(directory) {
  return JSON.parse(fs.readFileSync(path.join(directory, 'state.json'), 'utf8'))
}

function mediaUrl(file, kind = 'cover') {
  return `shengyu-media://${kind}/?src=${Buffer.from(file, 'utf8').toString('base64url')}`
}

function mediaPath(url) {
  return Buffer.from(new URL(url).searchParams.get('src'), 'base64url').toString('utf8')
}

function withoutWarnings(run) {
  const warnings = []
  const previous = console.warn
  console.warn = (...args) => warnings.push(args.map(String).join(' '))
  try {
    return { value: run(), warnings }
  } finally {
    console.warn = previous
  }
}

function isolatedStateStore(directory, errorLog = []) {
  const filename = path.join(__dirname, '..', 'src', 'main', 'state-store.ts')
  const output = ts.transpileModule(fs.readFileSync(filename, 'utf8'), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 }
  }).outputText
  const loaded = { exports: {} }
  new vm.Script(output, { filename }).runInNewContext({
    module: loaded,
    exports: loaded.exports,
    require: (specifier) =>
      specifier === 'electron'
        ? {
            app: {
              getPath: (name) => {
                assert.equal(name, 'userData')
                return directory
              }
            }
          }
        : require(specifier),
    console: { ...console, error: (...args) => errorLog.push(args) },
    setTimeout,
    clearTimeout
  })
  return loaded.exports
}

test('Windows uses one profile directory outside AppData across project changes', () => {
  const root = fixture('resolve')
  const profile = path.join(root, 'profile')
  const options = {
    platform: 'win32',
    env: {
      USERPROFILE: profile,
      APPDATA: path.join(root, 'mapped', 'Roaming'),
      LOCALAPPDATA: path.join(root, 'mapped', 'Local')
    },
    home: path.join(root, 'unused-home')
  }
  const expected = path.join(profile, '.shengyu-music')
  assert.equal(resolveUserDataPath(path.join(root, 'project-v1'), options), expected)
  assert.equal(resolveUserDataPath(path.join(root, 'project-v2'), options), expected)
  assert.equal(
    resolveUserDataPath(path.join(root, 'default'), {
      platform: 'win32',
      env: {},
      home: profile
    }),
    expected
  )
})

test('an explicit absolute profile wins and other platforms preserve Electron default', () => {
  const root = fixture('override')
  const selected = path.join(root, 'my-profile')
  const defaultDirectory = path.join(root, 'electron-default')
  assert.equal(
    resolveUserDataPath(defaultDirectory, {
      platform: 'win32',
      env: { SHENGYU_USER_DATA_DIR: selected },
      home: path.join(root, 'home')
    }),
    selected
  )
  assert.equal(
    resolveUserDataPath(defaultDirectory, { platform: 'linux', env: {}, home: root }),
    defaultDirectory
  )
  assert.throws(
    () =>
      resolveUserDataPath(defaultDirectory, {
        platform: 'win32',
        env: { SHENGYU_USER_DATA_DIR: path.join('relative', 'profile') },
        home: root
      }),
    /SHENGYU_USER_DATA_DIR/
  )
})

test('legacy discovery includes exact app names and dynamically named Codex MSIX packages', () => {
  const root = fixture('discovery')
  const home = path.join(root, 'profile')
  const roaming = path.join(root, 'redirected-roaming')
  const local = path.join(root, 'redirected-local')
  const normalPackages = path.join(home, 'AppData', 'Local', 'Packages')
  const alternatePackages = path.join(local, 'Packages')
  const packageName = 'OpenAI.Codex_random-version-hash'
  const explicitPackage = 'Development.CustomCodex_12345'
  for (const directory of [
    path.join(normalPackages, packageName),
    path.join(alternatePackages, explicitPackage),
    path.join(normalPackages, 'OtherElectronApp_12345')
  ]) {
    fs.mkdirSync(directory, { recursive: true })
  }
  const defaultDirectory = path.join(root, 'electron-default')
  const candidates = legacyUserDataPaths(defaultDirectory, {
    platform: 'win32',
    env: {
      USERPROFILE: home,
      APPDATA: roaming,
      LOCALAPPDATA: local,
      CODEX_WINDOWS_SANDBOX_PACKAGE_FAMILY: explicitPackage
    },
    home: path.join(root, 'unused-home')
  })
  const expected = [defaultDirectory]
  for (const name of ['shengyu-music', '声屿音乐']) {
    expected.push(path.join(roaming, name), path.join(home, 'AppData', 'Roaming', name))
    for (const [packages, nameOfPackage] of [
      [normalPackages, packageName],
      [alternatePackages, explicitPackage]
    ]) {
      for (const area of [
        path.join('LocalCache', 'Roaming'),
        path.join('LocalCache', 'Local'),
        'RoamingState'
      ]) {
        expected.push(path.join(packages, nameOfPackage, area, name))
      }
    }
  }
  for (const directory of expected) {
    assert.ok(candidates.includes(directory), `missing legacy candidate: ${directory}`)
  }
  assert.equal(candidates.length, new Set(candidates).size)
  assert.ok(candidates.every((directory) => !directory.includes('OtherElectronApp')))
  assert.ok(candidates.every((directory) => !directory.endsWith('shengyu-music-e2e')))
})

test('first launch with no historical state creates an empty fixed directory', () => {
  const root = fixture('new')
  const target = path.join(root, 'fixed')
  assert.deepEqual(prepareUserData(target, [path.join(root, 'missing')]), {
    directory: target,
    status: 'new'
  })
  assert.ok(fs.statSync(target).isDirectory())
  assert.equal(fs.existsSync(path.join(target, 'state.json')), false)
  assert.equal(fs.existsSync(path.join(target, 'migration.json')), false)
})

test('latest valid state is imported once and fixed state wins on subsequent launches', () => {
  const root = fixture('once')
  const older = path.join(root, 'older')
  const newer = path.join(root, 'newer')
  const target = path.join(root, 'fixed')
  writeState(older, state('older'), '2020-01-01T00:00:00Z')
  const newerRaw = writeState(newer, state('newer'), '2021-01-01T00:00:00Z')
  assert.deepEqual(prepareUserData(target, [older, newer, newer, target]), {
    directory: target,
    status: 'migrated',
    source: newer
  })
  assert.equal(readState(target).liked[0], 'newer')
  writeState(target, state('my-current-data'), '2022-01-01T00:00:00Z')
  writeState(older, state('old-copy-recently-touched'), '2025-01-01T00:00:00Z')
  assert.deepEqual(prepareUserData(target, [older, newer]), {
    directory: target,
    status: 'existing'
  })
  assert.equal(readState(target).liked[0], 'my-current-data')
  assert.equal(fs.readFileSync(path.join(newer, 'state.json'), 'utf8'), newerRaw)
  assert.equal(
    fs.readFileSync(path.join(target, 'state.before-path-migration.json'), 'utf8'),
    newerRaw
  )
  const marker = JSON.parse(fs.readFileSync(path.join(target, 'migration.json'), 'utf8'))
  assert.equal(marker.source, newer)
  assert.equal(marker.directory, target)
  assert.equal(marker.backup, 'state.before-path-migration.json')
})

test('migration preserves raw backup, remaps physical and logical cover paths, and skips Chromium caches', () => {
  const root = fixture('covers')
  const profile = path.join(root, 'profile')
  const legacy = path.join(
    profile,
    'AppData',
    'Local',
    'Packages',
    'OpenAI.Codex_test',
    'LocalCache',
    'Roaming',
    'shengyu-music'
  )
  const logical = path.join(profile, 'AppData', 'Roaming', 'shengyu-music')
  const target = path.join(profile, '.shengyu-music')
  const physicalCover = path.join(legacy, 'covers', 'physical.jpg')
  const logicalCover = path.join(logical, 'covers', 'nested', '中文.png')
  const externalCover = path.join(root, 'external', 'outside.jpg')
  const musicPath = path.join(root, 'music', 'song.flac')
  const remoteCover = 'shengyu-media://remote/?src=netease&id=123&kind=cover'
  const original = state('with-covers', {
    imported: [
      { id: 'physical', path: musicPath, coverUrl: mediaUrl(physicalCover) },
      { id: 'logical', path: musicPath, coverUrl: mediaUrl(logicalCover) },
      { id: 'external', path: musicPath, coverUrl: mediaUrl(externalCover) },
      { id: 'remote', path: musicPath, coverUrl: remoteCover }
    ]
  })
  fs.mkdirSync(path.join(legacy, 'covers', 'nested'), { recursive: true })
  fs.writeFileSync(physicalCover, 'physical-image')
  fs.writeFileSync(path.join(legacy, 'covers', 'nested', '中文.png'), 'logical-image')
  fs.mkdirSync(path.join(legacy, 'Cache'), { recursive: true })
  fs.mkdirSync(path.join(legacy, 'Session Storage'), { recursive: true })
  fs.writeFileSync(path.join(legacy, 'Cache', 'data_0'), 'cache-content')
  fs.writeFileSync(path.join(legacy, 'Session Storage', 'LOG'), 'session-content')
  fs.writeFileSync(path.join(legacy, 'SingletonLock'), 'lock-content')
  const raw = writeState(legacy, `\uFEFF${JSON.stringify(original, null, 4)}\n`)
  prepareUserData(target, [legacy])
  const migrated = readState(target)
  assert.equal(
    mediaPath(migrated.imported[0].coverUrl),
    path.join(target, 'covers', 'physical.jpg')
  )
  assert.equal(
    mediaPath(migrated.imported[1].coverUrl),
    path.join(target, 'covers', 'nested', '中文.png')
  )
  assert.equal(migrated.imported[2].coverUrl, mediaUrl(externalCover))
  assert.equal(migrated.imported[3].coverUrl, remoteCover)
  assert.ok(migrated.imported.every((track) => track.path === musicPath))
  assert.equal(
    fs.readFileSync(path.join(target, 'covers', 'physical.jpg'), 'utf8'),
    'physical-image'
  )
  assert.equal(
    fs.readFileSync(path.join(target, 'covers', 'nested', '中文.png'), 'utf8'),
    'logical-image'
  )
  assert.equal(fs.readFileSync(path.join(legacy, 'state.json'), 'utf8'), raw)
  assert.equal(fs.readFileSync(path.join(target, 'state.before-path-migration.json'), 'utf8'), raw)
  for (const name of ['Cache', 'Session Storage', 'SingletonLock']) {
    assert.equal(fs.existsSync(path.join(target, name)), false, `${name} must not be copied`)
  }
})

test('invalid fixed state stops startup and is preserved even when a valid legacy copy exists', () => {
  const root = fixture('invalid-fixed')
  const target = path.join(root, 'fixed')
  const legacy = path.join(root, 'legacy')
  const broken = writeState(target, '{ broken current data')
  writeState(legacy, state('valid-legacy'))
  assert.throws(() => prepareUserData(target, [legacy]))
  assert.equal(fs.readFileSync(path.join(target, 'state.json'), 'utf8'), broken)
  assert.equal(fs.existsSync(path.join(target, 'migration.json')), false)
  assert.equal(fs.existsSync(path.join(target, 'state.before-path-migration.json')), false)
})

test('a corrupt newest legacy state is reported and the newest valid one is imported', () => {
  const root = fixture('invalid-newest')
  const target = path.join(root, 'fixed')
  const valid = path.join(root, 'valid')
  const invalid = path.join(root, 'invalid')
  writeState(valid, state('last-valid'), '2020-01-01T00:00:00Z')
  const raw = writeState(invalid, '{ incomplete newest state', '2025-01-01T00:00:00Z')
  const { value, warnings } = withoutWarnings(() => prepareUserData(target, [valid, invalid]))
  assert.equal(value.source, valid)
  assert.equal(readState(target).liked[0], 'last-valid')
  assert.ok(warnings.some((warning) => warning.includes(invalid)))
  assert.equal(fs.readFileSync(path.join(invalid, 'state.json'), 'utf8'), raw)
  const marker = JSON.parse(fs.readFileSync(path.join(target, 'migration.json'), 'utf8'))
  assert.ok(marker.skippedInvalidSources.some((warning) => warning.includes(invalid)))
})

test('a malformed newest playback queue is skipped while valid older user data is retained', () => {
  const root = fixture('invalid-queue')
  const target = path.join(root, 'fixed')
  const valid = path.join(root, 'valid')
  const invalid = path.join(root, 'invalid')
  writeState(valid, state('preserved-user-data'), '2020-01-01T00:00:00Z')
  const raw = writeState(
    invalid,
    state('malformed-newest', { playback: { queue: {} } }),
    '2025-01-01T00:00:00Z'
  )
  const { value, warnings } = withoutWarnings(() => prepareUserData(target, [invalid, valid]))
  assert.equal(value.source, valid)
  assert.equal(readState(target).liked[0], 'preserved-user-data')
  assert.ok(warnings.some((warning) => warning.includes(invalid)))
  assert.equal(fs.readFileSync(path.join(invalid, 'state.json'), 'utf8'), raw)
})

test('all corrupt historical states stop startup instead of creating a blank account', () => {
  const root = fixture('all-invalid')
  const target = path.join(root, 'fixed')
  const legacy = path.join(root, 'legacy')
  const raw = writeState(legacy, '{ broken data')
  withoutWarnings(() =>
    assert.throws(() => prepareUserData(target, [legacy, path.join(root, 'missing')]), /历史存档/)
  )
  assert.equal(fs.existsSync(path.join(target, 'state.json')), false)
  assert.equal(fs.existsSync(path.join(target, 'migration.json')), false)
  assert.equal(fs.readFileSync(path.join(legacy, 'state.json'), 'utf8'), raw)
})

test('a migration marker without fixed state requires recovery and cannot reimport stale data', () => {
  const root = fixture('marker')
  const target = path.join(root, 'fixed')
  const legacy = path.join(root, 'legacy')
  writeState(legacy, state('stale-legacy'))
  fs.mkdirSync(target, { recursive: true })
  fs.writeFileSync(
    path.join(target, 'migration.json'),
    JSON.stringify({ version: 1, source: legacy })
  )
  assert.throws(() => prepareUserData(target, [legacy]), /state\.json/)
  assert.equal(fs.existsSync(path.join(target, 'state.json')), false)
})

test('JSON that is not an application state never counts as a valid fixed profile', () => {
  const root = fixture('invalid-shape')
  for (const [index, value] of [
    null,
    [],
    {},
    { version: 1 },
    { version: 0, playback: {} },
    { version: 1, playback: [] },
    { version: 1, playback: { queue: {} } },
    { version: 1, playback: { queue: 'not-an-array' } }
  ].entries()) {
    const target = path.join(root, `invalid-${index}`)
    const raw = writeState(target, JSON.stringify(value))
    assert.throws(() => prepareUserData(target, []), /存档.*格式/)
    assert.equal(fs.readFileSync(path.join(target, 'state.json'), 'utf8'), raw)
  }
})

test('the real state loader preserves existing BOM-prefixed user data', async () => {
  const root = fixture('bom-loader')
  const target = path.join(root, 'fixed')
  const original = state('bom-likes-preserved', {
    playback: { trackId: 'local-song', queue: ['local-song'], volume: 0.42 }
  })
  const raw = writeState(target, `\uFEFF${JSON.stringify(original, null, 2)}`)
  assert.equal(prepareUserData(target, []).status, 'existing')
  const store = isolatedStateStore(target)
  const loaded = await store.loadState()
  assert.equal(loaded.liked[0], 'bom-likes-preserved')
  assert.equal(loaded.playlists[0].name, 'bom-likes-preserved')
  assert.equal(loaded.playback.queue[0], 'local-song')
  assert.equal(loaded.playback.volume, 0.42)
  assert.equal(fs.readFileSync(path.join(target, 'state.json'), 'utf8'), raw)
})

test('runtime parse or migration failures reject and block writes that would erase user data', async () => {
  const root = fixture('failed-load')
  for (const [index, invalid] of [
    '{ broken runtime data',
    JSON.stringify(state('my-likes', { playback: { queue: {} } }))
  ].entries()) {
    const target = path.join(root, `fixed-${index}`)
    const raw = writeState(target, invalid)
    const store = isolatedStateStore(target)
    await assert.rejects(store.loadState())
    store.saveState({ liked: ['must-not-replace-original'] })
    await store.flushState()
    assert.equal(fs.readFileSync(path.join(target, 'state.json'), 'utf8'), raw)
  }
})
