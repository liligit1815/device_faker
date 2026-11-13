import assert from 'node:assert/strict'
import test from 'node:test'
import {
  bindInstallations,
  installationTarget,
  installationTargets,
  parseInstallationQuery,
  unboundInstallations,
} from '../src/utils/installationIdentity.ts'
import { sanitizeConfigForSave } from '../src/utils/config.ts'
import type { Config } from '../src/types/index.ts'

const revision = '01234567-89ab-4cde-8f01-23456789abcd'
const a = 'a'.repeat(64),
  b = 'b'.repeat(64)
const record = { package: 'io.test.app', user: 0, uid: 10042, signers: [b], history: [a, b] }
const records = { 'io.test.app@0': record }
const config: Config = { apps: [{ package: 'io.test.app', runtime: { imei: '001234567890123' } }] }

test('explicit saves bind only selected user instances; unused pins disappear', () => {
  const saved = bindInstallations(config, records, revision)
  assert.deepEqual(saved.bindings, { 'io.test.app@0': { uid: 10042, signers: [b] } })
  assert.equal(unboundInstallations(config), 1)
  assert.equal(unboundInstallations(saved), 0)
  assert.equal(config.bindings, undefined)
  assert.deepEqual(sanitizeConfigForSave(saved), saved)
  assert.deepEqual(bindInstallations({ ...saved, apps: [] }, {}, revision).bindings, {})
  assert.throws(() =>
    bindInstallations({ ...saved, apps: [{ package: 'io.test.app@999' }] }, records, revision)
  )
  assert.deepEqual(
    installationTargets({
      apps: config.apps,
      templates: { x: { packages: ['io.test.app@0', 'io.test.app@999'] } },
    }),
    ['io.test.app@0', 'io.test.app@999']
  )
})

test('verified single signer rotation preserves the pin but replacements and UID changes fail', () => {
  const pinned = { ...config, bindings: { 'io.test.app@0': { uid: 10042, signers: [a] } } }
  assert.deepEqual(bindInstallations(pinned, records, revision).bindings, pinned.bindings)
  for (const bad of [
    { ...record, history: [b] },
    { ...record, uid: 10043 },
    { ...record, package: 'io.other.app' },
    { ...record, user: 1 },
    { ...record, history: [a] },
  ]) {
    assert.throws(() => bindInstallations(pinned, { 'io.test.app@0': bad }, revision))
  }
})

test('multi-signer APKs require the complete signer set with no rotation history', () => {
  const multi = { ...record, signers: [a, b], history: [] }
  const pinned = { ...config, bindings: { 'io.test.app@0': { uid: 10042, signers: [a, b] } } }
  assert.deepEqual(
    bindInstallations(pinned, { 'io.test.app@0': multi }, revision).bindings,
    pinned.bindings
  )
  for (const bad of [
    { ...multi, history: [a] },
    { ...record, signers: [a], history: [a, b] },
  ]) {
    assert.throws(() => bindInstallations(pinned, { 'io.test.app@0': bad }, revision))
  }
  assert.throws(() =>
    bindInstallations(
      { ...pinned, bindings: { 'io.test.app@0': { uid: 10042, signers: [a] } } },
      { 'io.test.app@0': multi },
      revision
    )
  )
})

test('malformed selectors and pins cannot become a wildcard or a shell argument', () => {
  for (const key of [
    'io.test.app@01',
    'io.test.app@-1',
    'io.test.app@21474',
    'io.test.app@0@0',
    'io.test.app;id',
    "io.test.app'",
    'io..app',
    'io.test.app\n',
  ]) {
    assert.throws(() => installationTarget(key))
  }
  for (const signers of [[], [a, a], [b, a], ['ABC']]) {
    assert.throws(() =>
      sanitizeConfigForSave({ bindings: { 'io.test.app@0': { uid: 10042, signers } } })
    )
  }
  for (const uid of [0, 1000, 99000, 110042, 2147483648, NaN, 10042.5]) {
    assert.throws(() =>
      sanitizeConfigForSave({ bindings: { 'io.test.app@0': { uid, signers: [a] } } })
    )
  }
  assert.throws(() =>
    sanitizeConfigForSave({ bindings: { 'io.test.app': { uid: 10042, signers: [a] } } })
  )
  assert.throws(() => sanitizeConfigForSave({ revision: '' }))
})

test('query publication fails on per-user errors, missing records or malformed helper responses', () => {
  const valid = { version: 1, revision, records, errors: {} }
  assert.equal(parseInstallationQuery(JSON.stringify(valid), ['io.test.app@0']).revision, revision)
  for (const bad of [
    { ...valid, version: 2 },
    { ...valid, revision: 'bad' },
    { ...valid, records: {} },
    { ...valid, errors: { 'io.test.app@0': 'not_installed' } },
    { ...valid, records: { 'io.test.app@0': { ...record, extra: true } } },
  ]) {
    assert.throws(() => parseInstallationQuery(JSON.stringify(bad), ['io.test.app@0']))
  }
  assert.throws(() => parseInstallationQuery('not JSON', ['io.test.app@0']))
})
