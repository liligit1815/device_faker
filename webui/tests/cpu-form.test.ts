import assert from 'node:assert/strict'
import test from 'node:test'
import { cpuToForm, cpuFromForm, cpuFormError } from '../src/utils/cpuForm.ts'
test('CPU edits preserve unrelated runtime fields and clear only managed CPU values', () => {
  const original = { cpu_name: 'Old CPU', cpu_cores: 8, gpu_vendor: 'GPU', imei: '123456789012345' }
  const form = cpuToForm(original)
  form.name = '新型号'
  form.hardware = 'Test SoC'
  form.cores = '3'
  assert.deepEqual(cpuFromForm(form, original), {
    cpu_name: '新型号',
    cpu_hardware: 'Test SoC',
    cpu_cores: 3,
    gpu_vendor: 'GPU',
    imei: '123456789012345',
  })
  assert.deepEqual(cpuFromForm(cpuToForm(), original), {
    gpu_vendor: 'GPU',
    imei: '123456789012345',
  })
  assert.equal(original.cpu_cores, 8)
})
test('CPU input rejects field injection, UTF-8 overflow and invalid core counts', () => {
  for (const name of ['CPU\nFeatures: fake', 'CPU\tname', '型'.repeat(86)]) {
    assert.equal(cpuFormError({ name, hardware: '', cores: '' }), 'text_invalid')
  }
  for (const cores of ['0', '-1', '257', '1.5', '1e2', 'Infinity', ' ']) {
    assert.equal(cpuFormError({ name: '', hardware: '', cores }), 'cores_invalid')
  }
  assert.equal(
    cpuFormError({ name: '型'.repeat(85), hardware: 'Test SoC', cores: '256' }),
    undefined
  )
})
