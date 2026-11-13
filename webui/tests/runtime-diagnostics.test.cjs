/* eslint-disable @typescript-eslint/no-require-imports -- Exercise Vue lifecycle with controlled root IO. */
/* global require */
const fs = require('node:fs')
const Module = require('node:module')
const test = require('node:test')
const assert = require('node:assert/strict')
const ts = require('typescript')
require.extensions['.ts'] = (mod, filename) => {
  mod._compile(
    ts.transpileModule(fs.readFileSync(filename, 'utf8'), {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    }).outputText,
    filename
  )
}
let requests = []
const originalLoad = Module._load
Module._load = function (name, parent, ...rest) {
  if (name.endsWith('/ksu'))
    return {
      execCommand(command) {
        assert.match(command, /\/system\/bin\/timeout 8 .*df_guardian.*--status$/)
        return new Promise((resolve, reject) => requests.push({ resolve, reject }))
      },
    }
  return originalLoad.call(this, name, parent, ...rest)
}
const { createRenderer, h, reactive, nextTick } = require('vue')
const { useRuntimeDiagnostics } = require('../src/composables/useRuntimeDiagnostics.ts')
const renderer = createRenderer({
  createElement: () => ({}),
  createText: () => ({}),
  createComment: () => ({}),
  insert() {},
  remove() {},
  setText() {},
  setElementText() {},
  patchProp() {},
  parentNode: () => null,
  nextSibling: () => null,
})
class Surface {
  visibilityState = 'visible'
  listeners = new Map()
  addEventListener(name, callback) {
    const listeners = this.listeners.get(name) || new Set()
    listeners.add(callback)
    this.listeners.set(name, listeners)
  }
  removeEventListener(name, callback) {
    this.listeners.get(name)?.delete(callback)
  }
  emit(name) {
    for (const callback of this.listeners.get(name) || []) callback()
  }
  count() {
    return [...this.listeners.values()].reduce((sum, listeners) => sum + listeners.size, 0)
  }
}
function snapshot(pid = 101, revision = 'rev-a') {
  return JSON.stringify({
    version: 1,
    boot: 'boot-current',
    revision,
    summary: { apps: 1, templates: 1 },
    targets: [
      {
        target: 'test.app@0',
        revision,
        state: pid ? 'snapshot_selected' : 'not_running',
        inactive: null,
        processes: pid
          ? [
              {
                pid,
                start_ticks: pid * 10,
                state: 'partial',
                property_failures: 0,
                global_requested: false,
                registration: { hooks: 86, failures: 0, pending: 0, google: 'waiting' },
              },
            ]
          : [],
      },
    ],
  })
}
async function settle() {
  for (let i = 0; i < 8; i++) await Promise.resolve()
  await nextTick()
}
function mount(t, initial = {}) {
  t.mock.timers.enable({ apis: ['setTimeout', 'Date'], now: 100000 })
  const priorDocument = globalThis.document,
    priorWindow = globalThis.window
  globalThis.document = new Surface()
  globalThis.window = new Surface()
  requests = []
  const inputs = reactive({ active: true, revision: 'rev-a', busy: false, ...initial })
  let state
  const app = renderer.createApp({
    setup() {
      state = useRuntimeDiagnostics({
        active: () => inputs.active,
        revision: () => inputs.revision,
        busy: () => inputs.busy,
        preview: initial.preview || false,
      })
      return () => h('div')
    },
  })
  app.mount({})
  t.after(async () => {
    app.unmount()
    await settle()
    t.mock.timers.reset()
    globalThis.document = priorDocument
    globalThis.window = priorWindow
  })
  return { state, inputs, app, document: globalThis.document, window: globalThis.window }
}

test('ordinary mount loads immediately; polling removes exited processes without a click', async (t) => {
  const { state } = mount(t)
  assert.equal(requests.length, 1)
  assert.equal(state.loading.value, true)
  requests[0].resolve(snapshot())
  await settle()
  assert.equal(state.status.value.targets[0].processes[0].pid, 101)
  assert.equal(state.checkedAt.value, 100000)
  t.mock.timers.tick(3000)
  assert.equal(requests.length, 2)
  assert.equal(state.status.value, null)
  requests[1].resolve(snapshot(0))
  await settle()
  assert.deepEqual(state.status.value.targets[0].processes, [])
})

test('inactive mount stays idle; every return drops cached state and fetches again', async (t) => {
  const { state, inputs } = mount(t, { active: false })
  assert.equal(requests.length, 0)
  inputs.active = true
  requests[0].resolve(snapshot())
  await settle()
  inputs.active = false
  assert.equal(state.status.value, null)
  assert.equal(state.checkedAt.value, null)
  t.mock.timers.tick(30000)
  assert.equal(requests.length, 1)
  inputs.active = true
  requests[1].resolve(snapshot(202, 'external-revision'))
  await settle()
  assert.equal(state.status.value.revision, 'external-revision')
})

test('leaving and returning during a read discards that response and queues a fresh read', async (t) => {
  const { state, inputs } = mount(t)
  inputs.active = false
  inputs.active = true
  assert.equal(requests.length, 1)
  requests[0].resolve(snapshot(101))
  await settle()
  assert.equal(state.status.value, null)
  assert.equal(requests.length, 2)
  requests[1].resolve(snapshot(202))
  await settle()
  assert.equal(state.status.value.targets[0].processes[0].pid, 202)
})

test('save start, successive revisions and save completion invalidate in-flight results', async (t) => {
  const { state, inputs } = mount(t)
  inputs.busy = true
  inputs.revision = 'rev-b'
  inputs.revision = 'rev-c'
  inputs.busy = false
  requests[0].reject(new Error('obsolete failure'))
  await settle()
  assert.equal(state.error.value, '')
  assert.equal(requests.length, 2)
  requests[1].resolve(snapshot(303, 'rev-c'))
  await settle()
  assert.equal(state.status.value.revision, 'rev-c')
  inputs.revision = 'rev-d'
  assert.equal(state.status.value, null)
  assert.equal(requests.length, 3)
})

test('manual requests coalesce while running and never publish the superseded result', async (t) => {
  const { state } = mount(t)
  state.refresh()
  state.refresh()
  assert.equal(requests.length, 1)
  requests[0].resolve(snapshot(101))
  await settle()
  assert.equal(state.status.value, null)
  assert.equal(requests.length, 2)
  requests[1].resolve(snapshot(202))
  await settle()
  assert.equal(state.status.value.targets[0].processes[0].pid, 202)
})

test('visibility, focus and page lifecycle invalidate background data and resume reads', async (t) => {
  const { state, inputs, document, window } = mount(t)
  requests[0].resolve(snapshot())
  await settle()
  document.visibilityState = 'hidden'
  document.emit('visibilitychange')
  assert.equal(state.status.value, null)
  window.emit('focus')
  t.mock.timers.tick(30000)
  assert.equal(requests.length, 1)
  document.visibilityState = 'visible'
  document.emit('visibilitychange')
  requests[1].resolve(snapshot(202))
  await settle()
  window.emit('blur')
  assert.equal(state.status.value, null)
  window.emit('focus')
  requests[2].resolve(snapshot(303))
  await settle()
  window.emit('pagehide')
  assert.equal(state.status.value, null)
  inputs.active = false
  window.emit('pageshow')
  assert.equal(requests.length, 3)
  inputs.active = true
  assert.equal(requests.length, 4)
})

test('failed and malformed reads erase previous success; automatic retry recovers', async (t) => {
  const { state } = mount(t)
  requests[0].resolve(snapshot())
  await settle()
  state.refresh()
  requests[1].reject(new Error('root read failed'))
  await settle()
  assert.equal(state.status.value, null)
  assert.equal(state.checkedAt.value, null)
  assert.equal(state.error.value, 'root read failed')
  t.mock.timers.tick(3000)
  requests[2].resolve('{"version":1,"boot":"boot","revision":null,"targets":[{}]}')
  await settle()
  assert.equal(state.error.value, 'diagnostics.invalid')
  assert.equal(state.status.value, null)
  t.mock.timers.tick(3000)
  requests[3].resolve(snapshot(0, null))
  await settle()
  assert.equal(state.error.value, '')
  assert.equal(state.status.value.revision, null)
})

test('timeout releases the queue and a late bridge response cannot replace newer data', async (t) => {
  const { state } = mount(t)
  t.mock.timers.tick(10000)
  await settle()
  assert.equal(state.error.value, 'diagnostics.timeout')
  assert.equal(state.loading.value, false)
  t.mock.timers.tick(3000)
  requests[1].resolve(snapshot(202))
  await settle()
  requests[0].resolve(snapshot(101))
  await settle()
  assert.equal(state.status.value.targets[0].processes[0].pid, 202)
})

test('unmount removes listeners, stops polling and prevents late writes', async (t) => {
  const { state, app, document, window } = mount(t)
  app.unmount()
  await settle()
  assert.equal(document.count() + window.count(), 0)
  requests[0].resolve(snapshot())
  await settle()
  t.mock.timers.tick(60000)
  assert.equal(requests.length, 1)
  assert.equal(state.status.value, null)
  assert.equal(state.loading.value, false)
})

test('browser preview never requests or displays invented device diagnostics', async (t) => {
  const { state, inputs, window } = mount(t, { preview: true })
  state.refresh()
  inputs.active = false
  inputs.active = true
  window.emit('focus')
  t.mock.timers.tick(30000)
  assert.equal(requests.length, 0)
  assert.equal(state.status.value, null)
})

test('external changes refresh counts even when the saved revision is unchanged', async (t) => {
  const { state, inputs } = mount(t)
  requests[0].resolve(snapshot())
  await settle()
  assert.deepEqual(state.status.value.summary, { apps: 1, templates: 1 })
  const external = JSON.parse(snapshot())
  external.summary = { apps: 0, templates: 2 }
  external.targets = []
  t.mock.timers.tick(3000)
  assert.equal(state.status.value, null)
  requests[1].resolve(JSON.stringify(external))
  await settle()
  assert.deepEqual(state.status.value.summary, { apps: 0, templates: 2 })
  assert.equal(inputs.revision, 'rev-a')
  assert.equal(state.status.value.revision, 'rev-a')
})

test('missing, negative, fractional or inconsistent counts fail closed and retry', async (t) => {
  const { state } = mount(t)
  for (const summary of [
    undefined,
    { apps: -1, templates: 1 },
    { apps: 1, templates: -1 },
    { apps: 1, templates: 1.5 },
    { apps: 0, templates: 1 },
  ]) {
    const malformed = JSON.parse(snapshot())
    malformed.summary = summary
    requests.at(-1).resolve(JSON.stringify(malformed))
    await settle()
    assert.equal(state.status.value, null)
    assert.equal(state.error.value, 'diagnostics.invalid')
    t.mock.timers.tick(3000)
  }
  requests.at(-1).resolve(snapshot())
  await settle()
  assert.equal(state.status.value.summary.apps, 1)
})
