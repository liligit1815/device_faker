/* eslint-disable @typescript-eslint/no-require-imports -- Controlled pointer/transition regression tests. */
/* global require */
const fs = require('node:fs')
const Module = require('node:module')
const test = require('node:test')
const assert = require('node:assert/strict')
const ts = require('typescript')
require.extensions['.ts'] = (mod, filename) =>
  mod._compile(
    ts.transpileModule(fs.readFileSync(filename, 'utf8'), {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    }).outputText,
    filename
  )
const order = ['home', 'templates', 'apps', 'settings']
const originalLoad = Module._load
Module._load = function (name, parent, ...rest) {
  if (name === './usePageNavigation') return { PAGE_ORDER: order }
  return originalLoad.call(this, name, parent, ...rest)
}
const { ref, shallowRef } = require('vue')
const { usePageSwipe } = require('../src/composables/usePageSwipe.ts')
class Element extends globalThis.EventTarget {
  style = { transform: 'translate3d(0px, 0, 0)', transition: '' }
  isConnected = true
  ignored = false
  closest() {
    return this.ignored
  }
  querySelector() {
    return this.track
  }
  setPointerCapture(id) {
    this.capture = id
  }
  hasPointerCapture(id) {
    return this.capture === id
  }
  releasePointerCapture() {
    this.capture = null
  }
  end(property = 'transform', target = this) {
    const e = new Event('transitionend')
    Object.defineProperties(e, { propertyName: { value: property }, target: { value: target } })
    this.dispatchEvent(e)
  }
}
function setup(t) {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const globals = ['window', 'HTMLElement', 'DOMMatrixReadOnly'].map((k) => [k, globalThis[k]])
  globalThis.HTMLElement = Element
  globalThis.DOMMatrixReadOnly = class {
    constructor(value) {
      this.m41 = value.startsWith('matrix(')
        ? Number(value.slice(7, -1).split(',')[4])
        : Number(value.match(/translate3d\(([-\d.]+)/)[1])
    }
  }
  globalThis.window = {
    Node: Element,
    performance: globalThis.performance,
    getComputedStyle: (el) => ({ transform: el.visual ?? el.style.transform }),
  }
  const track = new Element(),
    stage = new Element(),
    active = ref('home'),
    width = ref(400)
  stage.track = track
  const swipe = usePageSwipe({
    activePage: active,
    pageStageWidth: width,
    pageStageRef: shallowRef(stage),
    primeNeighborPages() {},
    setActivePageSilent: (page) => {
      active.value = page
    },
  })
  t.after(() => {
    swipe.cleanup()
    t.mock.timers.reset()
    for (const [key, value] of globals) globalThis[key] = value
  })
  const pointer = (x = 200, y = 200, time = 0, id = 1) => ({
    target: stage,
    button: 0,
    pointerId: id,
    clientX: x,
    clientY: y,
    timeStamp: time,
    preventDefault() {},
  })
  return { swipe, track, stage, active, width, pointer }
}
test('vertical scroll during a navigation animation never freezes the track halfway', (t) => {
  const { swipe, track, pointer } = setup(t)
  swipe.settleTo(1)
  track.visual = 'matrix(1, 0, 0, 1, -170, 0)'
  swipe.handlePointerDown(pointer())
  swipe.handlePointerMove(pointer(202, 100, 30))
  swipe.handlePointerEnd(pointer(202, 50, 100))
  assert.equal(track.style.transform, 'translate3d(-400px, 0, 0)')
  assert.match(track.style.transition, /280ms/)
  t.mock.timers.tick(360)
  assert.equal(track.style.transition, '')
})
test('tap or native cancellation before horizontal intent preserves settling', (t) => {
  const { swipe, track, pointer } = setup(t)
  swipe.settleTo(2)
  track.visual = 'matrix(1, 0, 0, 1, -250, 0)'
  swipe.handlePointerDown(pointer())
  swipe.handlePointerEnd(pointer())
  swipe.handlePointerDown(pointer())
  swipe.handlePointerCancel(pointer())
  assert.equal(track.style.transform, 'translate3d(-800px, 0, 0)')
  assert.match(track.style.transition, /280ms/)
})
test('horizontal interruption starts from the visible position and cancellation returns to a full page', (t) => {
  const { swipe, track, pointer } = setup(t)
  swipe.settleTo(1)
  track.visual = 'matrix(1, 0, 0, 1, -170, 0)'
  swipe.handlePointerDown(pointer())
  swipe.handlePointerMove(pointer(180, 200, 30))
  assert.equal(track.style.transform, 'translate3d(-190px, 0, 0)')
  assert.equal(track.style.transition, '')
  swipe.handlePointerCancel(pointer())
  assert.equal(track.style.transform, 'translate3d(-400px, 0, 0)')
  assert.equal(swipe.isSwipeDragging.value, false)
})
test('rapid navigation invalidates an older pointer and only the newest settle owns cleanup', (t) => {
  const { swipe, track, active, pointer } = setup(t)
  swipe.handlePointerDown(pointer())
  swipe.handlePointerMove(pointer(100, 200, 20))
  swipe.settleTo(1)
  t.mock.timers.tick(200)
  swipe.settleTo(3)
  swipe.handlePointerMove(pointer(50, 200, 40))
  swipe.handlePointerEnd(pointer(0, 200, 60))
  t.mock.timers.tick(160)
  assert.equal(active.value, 'settings')
  assert.equal(track.style.transform, 'translate3d(-1200px, 0, 0)')
  assert.match(track.style.transition, /280ms/)
  t.mock.timers.tick(200)
  assert.equal(track.style.transition, '')
})

test('implicit child capture transfer does not cancel dragging; actual stage capture loss settles', (t) => {
  const { swipe, track, stage, pointer } = setup(t)
  swipe.handlePointerDown(pointer())
  swipe.handlePointerMove(pointer(100, 200, 20))
  swipe.handleLostPointerCapture({ ...pointer(), target: new Element() })
  assert.equal(swipe.isSwipeDragging.value, true)
  swipe.handleLostPointerCapture(pointer())
  assert.equal(swipe.isSwipeDragging.value, true)
  stage.releasePointerCapture()
  swipe.handleLostPointerCapture(pointer())
  assert.equal(swipe.isSwipeDragging.value, false)
  assert.equal(track.style.transform, 'translate3d(0px, 0, 0)')
})
test('bubbled and unrelated transition events cannot consume track completion', (t) => {
  const { swipe, track, stage } = setup(t)
  swipe.settleTo(1)
  track.end('opacity')
  track.end('transform', stage)
  assert.match(track.style.transition, /280ms/)
  track.end()
  assert.equal(track.style.transition, '')
})
test('resize aborts dragging and settling and aligns to the new page width', (t) => {
  const { swipe, track, width, pointer } = setup(t)
  swipe.settleTo(2)
  swipe.handlePointerDown(pointer())
  swipe.handlePointerMove(pointer(100, 200, 20))
  width.value = 500
  swipe.snapToCurrentPage()
  swipe.handlePointerMove(pointer(50, 200, 40))
  swipe.handlePointerEnd(pointer(0, 200, 60))
  assert.equal(track.style.transform, 'translate3d(-1000px, 0, 0)')
  assert.equal(track.style.transition, '')
})
test('horizontal swipe selects the neighbor and edge gestures settle on the first/last page', (t) => {
  const { swipe, track, active, pointer } = setup(t)
  swipe.handlePointerDown(pointer())
  swipe.handlePointerMove(pointer(100, 200, 100))
  swipe.handlePointerEnd(pointer(100, 200, 200))
  assert.equal(active.value, 'templates')
  swipe.settleTo(3)
  swipe.handlePointerDown(pointer())
  swipe.handlePointerMove(pointer(100, 200, 100))
  swipe.handlePointerEnd(pointer(100, 200, 200))
  assert.equal(active.value, 'settings')
  assert.equal(track.style.transform, 'translate3d(-1200px, 0, 0)')
  swipe.settleTo(0)
  swipe.handlePointerDown(pointer())
  swipe.handlePointerMove(pointer(300, 200, 100))
  swipe.handlePointerEnd(pointer(300, 200, 200))
  assert.equal(active.value, 'home')
  assert.equal(track.style.transform, 'translate3d(0px, 0, 0)')
})
test('ignored controls, other pointers and disposal cannot alter the final page', (t) => {
  const { swipe, track, stage, pointer } = setup(t)
  swipe.settleTo(1)
  stage.ignored = true
  swipe.handlePointerDown(pointer())
  swipe.handlePointerMove(pointer(100, 200, 20))
  stage.ignored = false
  swipe.handlePointerDown(pointer())
  swipe.handlePointerMove(pointer(0, 200, 20, 2))
  swipe.cleanup()
  track.style.transition = 'new-owner'
  t.mock.timers.tick(1000)
  track.end()
  assert.equal(track.style.transition, 'new-owner')
  assert.equal(track.style.transform, 'translate3d(-400px, 0, 0)')
})
