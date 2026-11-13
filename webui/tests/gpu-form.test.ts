import test from 'node:test'
import assert from 'node:assert/strict'
import { gpuToForm, gpuFromForm, gpuFormError } from '../src/utils/gpuForm.ts'
import { mergeAppConfigWithExisting, sanitizeConfigForSave } from '../src/utils/config.ts'

test('GPU edits preserve other runtime fields and clear only the requested GPU values', () => {
  const before = {
    android_id: '1234567890abcdef',
    cpu_cores: 3,
    gpu_vendor: 'Old',
    gpu_extensions: ['GL_A'],
    gpu_capability_mode: 'filter',
  }
  const form = gpuToForm(before)
  form.vendor = 'New'
  form.renderer = '测试 GPU 🙂'
  form.extensionsText = 'GL_A\nGL_B'
  assert.deepEqual(gpuFromForm(form, before), {
    ...before,
    gpu_vendor: 'New',
    gpu_renderer: '测试 GPU 🙂',
    gpu_extensions: ['GL_A', 'GL_B'],
  })
  assert.equal(before.gpu_vendor, 'Old')
  form.vendor = ''
  form.renderer = ''
  form.mode = 'preserve'
  const next = mergeAppConfigWithExisting(
    { package: 'test.app', runtime: before },
    { package: 'test.app', runtime: gpuFromForm(form, before) }
  )
  assert.deepEqual(sanitizeConfigForSave({ apps: [next] }).apps?.[0]?.runtime, {
    android_id: '1234567890abcdef',
    cpu_cores: 3,
  })
})

test('an explicit empty extension list differs from keeping the real list', () => {
  const form = gpuToForm({ gpu_capability_mode: 'filter', gpu_extensions: [] })
  assert.equal(form.extensionsEnabled, true)
  assert.deepEqual(gpuFromForm(form).gpu_extensions, [])
  form.extensionsEnabled = false
  assert.equal(gpuFromForm(form).gpu_extensions, undefined)
  form.mode = 'preserve'
  assert.deepEqual(gpuFromForm(form), {})
})

test('invalid GPU capability declarations are rejected before serialization', () => {
  const form = gpuToForm({ gpu_capability_mode: 'filter' })
  for (const version of ['OpenGL ES 4.0', 'OpenGL ES 3.20', 'OpenGL ES 3.2.', 'OpenGL ES 2.1']) {
    form.version = version
    assert.equal(gpuFormError(form), 'version_invalid')
    assert.throws(() => gpuFromForm(form))
  }
  form.version = 'OpenGL ES 3.2.123 Test'
  form.extensionsEnabled = true
  for (const value of ['GL_', 'GL_A GL_A', 'GL_BAD-NAME']) {
    form.extensionsText = value
    assert.equal(gpuFormError(form), 'extensions_invalid')
  }
  form.extensionsText = 'GL_A\nGL_B'
  assert.equal(gpuFormError(form), undefined)
  form.vendor = '🙂'.repeat(1025)
  assert.equal(gpuFormError(form), 'text_invalid')
})
