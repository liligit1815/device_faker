import { ref, type Ref } from 'vue'
import type { PageId } from '../stores/navigation'
import { PAGE_ORDER } from './usePageNavigation'

type SwipeIntent = 'horizontal' | 'vertical' | null

const SWIPE_LOCK_DISTANCE_PX = 8
const SWIPE_LOCK_AXIS_RATIO = 1.2
const SWIPE_DISTANCE_RATIO = 0.12
const SWIPE_VELOCITY_THRESHOLD = 0.5
const EDGE_RESISTANCE = 0.35
const CLICK_SUPPRESS_WINDOW_MS = 320
const SETTLE_DURATION_MS = 280
const SETTLE_EASING = 'cubic-bezier(0.25, 1, 0.5, 1)'

const SWIPE_IGNORE_SELECTOR = [
  '[data-page-swipe-ignore]',
  'a',
  'button',
  'input',
  'textarea',
  'select',
  'label',
  '[role="button"]',
  '.el-button',
  '.el-input',
  '.el-input__wrapper',
  '.el-input__inner',
  '.el-textarea',
  '.el-select',
  '.el-switch',
  '.el-radio',
  '.el-checkbox',
  '.el-slider',
  '.el-dialog',
  '.el-overlay',
  '.el-popper',
  '.el-picker-panel',
  '.el-message-box',
].join(', ')

function normalizeTargetElement(target: globalThis.EventTarget | null) {
  if (target instanceof HTMLElement) return target
  if (target instanceof window.Node) return target.parentElement
  return null
}

function hasHorizontalScrollableAncestor(target: HTMLElement | null, boundary: HTMLElement | null) {
  let current = target
  while (current && current !== boundary) {
    const style = window.getComputedStyle(current)
    const overflowX = style.overflowX
    if (
      (overflowX === 'auto' || overflowX === 'scroll' || overflowX === 'overlay') &&
      current.scrollWidth > current.clientWidth + 4
    ) {
      return true
    }
    current = current.parentElement
  }
  return false
}

export function hasVerticalScrollableAncestor(target: HTMLElement | null, boundary: HTMLElement) {
  let current = target
  while (current && current !== boundary) {
    const style = window.getComputedStyle(current)
    const overflowY = style.overflowY
    if (
      (overflowY === 'auto' || overflowY === 'scroll' || overflowY === 'overlay') &&
      current.scrollHeight > current.clientHeight + 4
    ) {
      return true
    }
    current = current.parentElement
  }
  return false
}

export function usePageSwipe(opts: {
  activePage: Ref<PageId>
  pageStageWidth: Ref<number>
  pageStageRef: Ref<HTMLElement | null>
  primeNeighborPages: (index: number) => void
  setActivePageSilent: (pageId: PageId) => void
}) {
  const { activePage, pageStageWidth, pageStageRef, primeNeighborPages, setActivePageSilent } = opts

  const isSwipeDragging = ref(false)
  const activePointerId = ref<number | null>(null)

  let targetIndex = 0
  let pendingSettleCleanup: (() => void) | null = null
  let pointerStartX = 0
  let pointerStartY = 0
  let pointerStartTime = 0
  let pointerIntent: SwipeIntent = null
  let suppressClickUntil = 0
  let dragOriginX = 0

  // .page-track 是 App.vue 模板中的静态节点，缓存引用避免 pointermove 等高频路径
  // 每帧执行 querySelector；仅在缓存节点脱离文档（HMR/重挂载）时重新查询。
  let trackCache: HTMLElement | null = null

  function getActiveIndex() {
    return PAGE_ORDER.indexOf(activePage.value)
  }

  function getTrack(): HTMLElement | null {
    if (trackCache && trackCache.isConnected) return trackCache
    const stage = pageStageRef.value
    if (!stage) return null
    trackCache = stage.querySelector('.page-track') as HTMLElement | null
    return trackCache
  }

  function applyDragTransform(offsetPx: number) {
    const track = getTrack()
    if (!track) return
    const translateX = dragOriginX + offsetPx
    track.style.transform = `translate3d(${translateX}px, 0, 0)`
  }

  function shouldIgnoreSwipeTarget(target: globalThis.EventTarget | null) {
    const element = normalizeTargetElement(target)
    if (!element) return false
    if (element.closest(SWIPE_IGNORE_SELECTOR)) return true
    return hasHorizontalScrollableAncestor(element, pageStageRef.value)
  }

  function clampSwipeOffset(offsetPx: number) {
    const maxOffset = pageStageWidth.value
    let nextOffset = Math.max(Math.min(offsetPx, maxOffset), -maxOffset)
    if (targetIndex === 0 && nextOffset > 0) nextOffset *= EDGE_RESISTANCE
    if (targetIndex === PAGE_ORDER.length - 1 && nextOffset < 0) nextOffset *= EDGE_RESISTANCE
    return nextOffset
  }

  function releaseSwipeCapture(pointerId: number | null) {
    const el = pageStageRef.value
    if (pointerId !== null && el?.hasPointerCapture?.(pointerId)) {
      el.releasePointerCapture(pointerId)
    }
  }

  function resetSwipeTracking(pointerId: number | null = activePointerId.value) {
    activePointerId.value = null
    isSwipeDragging.value = false
    pointerIntent = null
    releaseSwipeCapture(pointerId)
  }

  function cancelPendingSettle() {
    pendingSettleCleanup?.()
  }

  function settleTo(newIndex: number) {
    resetSwipeTracking()
    const track = getTrack()
    if (!track) return

    cancelPendingSettle()

    track.style.transition = `transform ${SETTLE_DURATION_MS}ms ${SETTLE_EASING}`
    track.style.transform = `translate3d(${-(newIndex * pageStageWidth.value)}px, 0, 0)`

    const detach = () => {
      clearTimeout(timer)
      track.removeEventListener('transitionend', onEnd)
      pendingSettleCleanup = null
    }
    const finish = () => {
      detach()
      track.style.transition = ''
    }
    const onEnd = (e: TransitionEvent) => {
      if (e.target === track && e.propertyName === 'transform') finish()
    }
    // A zero-distance transition, cancellation or hidden WebView may emit no end event.
    const timer = setTimeout(finish, SETTLE_DURATION_MS + 80)
    track.addEventListener('transitionend', onEnd)
    pendingSettleCleanup = detach

    // Sync state immediately — don't wait for transitionend
    const targetPage = PAGE_ORDER[newIndex]
    if (targetPage && targetPage !== activePage.value) {
      setActivePageSilent(targetPage)
    }
  }

  function handlePointerDown(event: globalThis.PointerEvent) {
    if (event.button !== 0 || activePointerId.value !== null) return
    if (shouldIgnoreSwipeTarget(event.target)) return

    // Do not interrupt settling until horizontal intent is known. A vertical
    // scroll or tap must never freeze the track between two pages.
    targetIndex = getActiveIndex()
    activePointerId.value = event.pointerId
    pointerStartX = event.clientX
    pointerStartY = event.clientY
    pointerStartTime = event.timeStamp
    pointerIntent = null
    isSwipeDragging.value = false
    primeNeighborPages(targetIndex)
  }

  function handlePointerMove(event: globalThis.PointerEvent) {
    if (activePointerId.value !== event.pointerId) return

    const deltaX = event.clientX - pointerStartX
    const deltaY = event.clientY - pointerStartY

    if (pointerIntent === null) {
      const absX = Math.abs(deltaX)
      const absY = Math.abs(deltaY)
      if (absX < SWIPE_LOCK_DISTANCE_PX && absY < SWIPE_LOCK_DISTANCE_PX) return

      if (absX > absY * SWIPE_LOCK_AXIS_RATIO) {
        const track = getTrack()
        if (!track) {
          resetSwipeTracking()
          return
        }
        const transform = window.getComputedStyle(track).transform
        dragOriginX =
          transform && transform !== 'none'
            ? new DOMMatrixReadOnly(transform).m41
            : -(targetIndex * pageStageWidth.value)
        cancelPendingSettle()
        track.style.transition = ''
        pointerIntent = 'horizontal'
        isSwipeDragging.value = true
        pageStageRef.value?.setPointerCapture?.(event.pointerId)
      } else {
        pointerIntent = 'vertical'
        resetSwipeTracking(event.pointerId)
        return
      }
    }

    if (pointerIntent !== 'horizontal') return

    applyDragTransform(clampSwipeOffset(deltaX))
    event.preventDefault()
  }

  function handlePointerEnd(event: globalThis.PointerEvent) {
    if (activePointerId.value !== event.pointerId) return

    const totalDeltaX = event.clientX - pointerStartX
    const elapsedMs = Math.max(event.timeStamp - pointerStartTime, 1)
    const velocityX = totalDeltaX / elapsedMs
    const swipeThresholdPx = pageStageWidth.value * SWIPE_DISTANCE_RATIO
    const currentIndex = getActiveIndex()
    let newIndex = currentIndex

    if (pointerIntent === 'horizontal') {
      if (
        (totalDeltaX <= -swipeThresholdPx || velocityX <= -SWIPE_VELOCITY_THRESHOLD) &&
        currentIndex < PAGE_ORDER.length - 1
      ) {
        newIndex = currentIndex + 1
      } else if (
        (totalDeltaX >= swipeThresholdPx || velocityX >= SWIPE_VELOCITY_THRESHOLD) &&
        currentIndex > 0
      ) {
        newIndex = currentIndex - 1
      }
      if (Math.abs(totalDeltaX) > 8) {
        suppressClickUntil = window.performance.now() + CLICK_SUPPRESS_WINDOW_MS
      }
    }

    const wasDragging = pointerIntent === 'horizontal'
    resetSwipeTracking(event.pointerId)
    if (wasDragging) settleTo(newIndex)
  }

  function handlePointerCancel(event: globalThis.PointerEvent) {
    if (activePointerId.value !== event.pointerId) return
    const wasDragging = pointerIntent === 'horizontal'
    resetSwipeTracking(event.pointerId)
    if (wasDragging) settleTo(getActiveIndex())
  }

  function handleLostPointerCapture(event: globalThis.PointerEvent) {
    const stage = pageStageRef.value
    // Touch has implicit capture on the child. Moving it to the stage emits a
    // bubbled loss for that child, which must not cancel the new stage capture.
    if (event.target === stage && !stage?.hasPointerCapture(event.pointerId)) {
      handlePointerCancel(event)
    }
  }

  function handleClickCapture(event: globalThis.MouseEvent) {
    if (window.performance.now() >= suppressClickUntil) return
    event.preventDefault()
    event.stopPropagation()
  }

  function snapToCurrentPage() {
    resetSwipeTracking()
    cancelPendingSettle()
    const track = getTrack()
    if (!track) return
    track.style.transition = ''
    track.style.transform = `translate3d(${-(getActiveIndex() * pageStageWidth.value)}px, 0, 0)`
  }

  function cleanup() {
    resetSwipeTracking()
    cancelPendingSettle()
    const track = getTrack()
    if (track) track.style.transition = ''
    trackCache = null
  }

  return {
    isSwipeDragging,
    handlePointerDown,
    handlePointerMove,
    handlePointerEnd,
    handlePointerCancel,
    handleLostPointerCapture,
    handleClickCapture,
    settleTo,
    snapToCurrentPage,
    cleanup,
  }
}
