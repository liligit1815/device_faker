/* eslint-disable @typescript-eslint/no-require-imports -- Test-only CommonJS transpiler isolates root IO. */
/* global require */
const fs = require('node:fs'),
  Module = require('node:module')
const test = require('node:test'),
  assert = require('node:assert/strict')
const ts = require('typescript')
require.extensions['.ts'] = (mod, filename) => {
  const source = fs.readFileSync(filename, 'utf8').replaceAll('import.meta.env?.DEV', 'true')
  mod._compile(
    ts.transpileModule(source, {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    }).outputText,
    filename
  )
}
const files = new Map(),
  configPath = '/data/adb/device_faker_ext/config/config.toml'
let failWrite = false
const originalLoad = Module._load
Module._load = function (name, parent, ...rest) {
  if (name === 'kernelsu-alt') return { toast() {} }
  if (name.endsWith('/ksu'))
    return {
      readFile: async (p) => files.get(p) || '',
      writeFile: async (p, text) => {
        if (failWrite) throw new Error('injected IO failure')
        files.set(p, text)
      },
      fileExists: async (p) => files.has(p),
      mkdir: async () => {},
      execCommand: async () => '',
    }
  if (name.endsWith('/i18n')) return { useI18n: () => ({ t: (v) => v }) }
  return originalLoad.call(this, name, parent, ...rest)
}
const { setActivePinia, createPinia } = require('pinia')
const { useConfigStore } = require('../src/stores/config.ts')
const converters = require('../src/composables/useDeviceFakerForm.ts')
const { profileFormError } = require('../src/utils/profileEditor.ts')
const { parseTemplatesFromToml } = require('../src/utils/templateTransfer.ts')
const { applyAppSelection } = require('../src/utils/appSelection.ts')
const { sanitizeConfigForSave } = require('../src/utils/config.ts')
async function store() {
  files.clear()
  failWrite = false
  files.set(configPath, "[templates.original]\nmodel='ORIGINAL'")
  setActivePinia(createPinia())
  const s = useConfigStore()
  await s.loadConfig()
  return s
}
test('failed edits never publish to memory or hitchhike on a later save; queue recovers', async () => {
  const s = await store(),
    original = files.get(configPath)
  failWrite = true
  await assert.rejects(
    s.editConfig(() => s.setTemplate('original', { model: 'FAILED' }, { replace: true })),
    /injected/
  )
  assert.equal(s.templates.original.model, 'ORIGINAL')
  assert.equal(files.get(configPath), original)
  failWrite = false
  await s.editConfig((candidate) => {
    candidate.debug = true
  })
  assert.equal(s.templates.original.model, 'ORIGINAL')
  assert.ok(!files.get(configPath).includes('FAILED'))
  await Promise.all([
    s.editConfig(() => s.setTemplate('a', { model: 'A' }, { create: true })),
    s.editConfig(() => s.setTemplate('b', { model: 'B' }, { create: true })),
  ])
  assert.ok(s.templates.a && s.templates.b)
})
test('create collision, stale disk and invalid unused templates reject without side effects', async () => {
  const s = await store(),
    original = files.get(configPath)
  await assert.rejects(
    s.editConfig(() =>
      s.setTemplate('original', { model: 'REPLACED' }, { create: true, replace: true })
    ),
    /已存在/
  )
  await assert.rejects(
    s.editConfig(() => s.setTemplate('bad', { runtime: { imei: 12345 } }, { create: true })),
    /runtime.imei/
  )
  assert.equal(files.get(configPath), original)
  assert.equal(s.templates.original.model, 'ORIGINAL')
  files.set(configPath, 'debug=true')
  await assert.rejects(
    s.editConfig((candidate) => {
      candidate.debug = false
    }),
    /其他窗口/
  )
  assert.equal(files.get(configPath), 'debug=true')
  assert.equal(s.templates.original.model, 'ORIGINAL')
})
test('clone save materializes own selection, leaves parent and other users intact, and binds exactly', async () => {
  const s = await store()
  await s.editConfig((candidate) => {
    candidate.templates.original.packages = ['test.audit']
    candidate.templates.other = { model: 'Other', packages: ['test.audit@11'] }
  })
  assert.equal(s.isPackageConfigured('test.audit@10'), false)
  await s.editConfig((candidate) => applyAppSelection(candidate, 'test.audit@10', 'original', null))
  assert.equal(s.isPackageConfigured('test.audit@10'), true)
  assert.ok(s.config.bindings['test.audit@10'])
  assert.ok(s.templates.original.packages.includes('test.audit'))
  assert.deepEqual(s.templates.other.packages, ['test.audit@11'])
  await s.editConfig((candidate) => applyAppSelection(candidate, 'test.audit@10', null, null))
  assert.equal(s.isPackageConfigured('test.audit@10'), false)
  assert.equal(s.isPackageConfigured('test.audit'), true)
})
test('all numeric editors preserve deletion and reject malformed SDK/DPI with section routing', () => {
  const form = converters.templateToFormData({
    sdk_int: '__DELETE__',
    dpi: 420,
    runtime: { network_type: 0 },
  })
  assert.equal(converters.formDataToTemplate(form).sdk_int, '__DELETE__')
  assert.equal(converters.formDataToAppConfig(form, 'test.app').sdk_int, '__DELETE__')
  assert.equal(converters.formDataToTemplate(form).runtime.network_type, 0)
  for (const input of ['-1', '0', '35.5', '4294967296', 'NaN']) {
    const bad = { ...form, sdk_int: input }
    assert.throws(() => converters.formDataToTemplate(bad))
    assert.equal(profileFormError(bad, (k) => k).section, 'system')
  }
  for (const dpi of ['0', '641', '120.5'])
    assert.throws(() => converters.formDataToAppConfig({ ...form, dpi }, 'test.app'))
  form.simSlots['2'].imei = 'bad'
  assert.equal(profileFormError(form, (k) => k).scope, '2')
  assert.throws(() => converters.formDataToAppConfig(form, 'test.app'))
})
test('single field imports include hardware, board, soc, DPI and flags; mixed invalid import is atomic', () => {
  for (const [key, value] of Object.entries({
    hardware: 'Chip',
    board: 'Board',
    soc_model: 'SoC',
    dpi: 420,
    force_denylist_unmount: true,
    companion_resetprop: false,
  })) {
    const text = `[templates.single]\n${key}=${JSON.stringify(value)}`
    assert.equal(parseTemplatesFromToml(text).single[key], value)
  }
  assert.throws(() =>
    parseTemplatesFromToml('[templates.good]\nmodel="good"\n[templates.bad]\nunknown=true')
  )
  assert.throws(() => sanitizeConfigForSave({ templates: { bad: { runtime: { gpu_vendor: 1 } } } }))
  assert.throws(() => parseTemplatesFromToml('#'.repeat(1024 * 1024 + 1)))
})
test('invalid loaded configuration locks editing and never restores a stale browser backup', async () => {
  const s = await store()
  files.set(configPath, '[templates.bad.runtime]\nimei=12345')
  await s.loadConfig()
  assert.equal(s.writable, false)
  await assert.rejects(
    s.editConfig((candidate) => {
      candidate.debug = true
    }),
    /读取失败/
  )
  assert.equal(files.get(configPath), '[templates.bad.runtime]\nimei=12345')
})
test('special template names remain own data keys without prototype changes', async () => {
  const s = await store()
  await s.editConfig(() =>
    s.setTemplate('__proto__', { model: 'Own key' }, { create: true, replace: true })
  )
  assert.equal(Object.hasOwn(s.templates, '__proto__'), true)
  assert.equal(s.templates.__proto__.model, 'Own key')
})
