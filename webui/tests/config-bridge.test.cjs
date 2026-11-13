/* eslint-disable @typescript-eslint/no-require-imports -- Test-only loader exercises the production bridge with isolated IO. */
/* global require */
const fs = require('node:fs'),
  Module = require('node:module')
const test = require('node:test'),
  assert = require('node:assert/strict'),
  ts = require('typescript')
require.extensions['.ts'] = (mod, filename) =>
  mod._compile(
    ts.transpileModule(
      fs.readFileSync(filename, 'utf8').replaceAll('import.meta.env?.DEV', 'false'),
      { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }
    ).outputText,
    filename
  )
const files = new Map(),
  live = '/data/adb/device_faker_ext/config/config.toml'
let mode = 'success'
const originalLoad = Module._load
Module._load = function (name, parent, ...rest) {
  if (name.endsWith('/ksu'))
    return {
      readFile: async (p) => files.get(p) || '',
      writeFile: async (p, text) => files.set(p, text),
      execCommand: async (command) => {
        const match = command.match(
          /'(\/data\/adb\/device_faker_ext\/config\/editor-request-[a-f0-9]{32}\.json)'$/
        )
        assert.ok(match, 'only a generated path is passed to the root helper')
        const path = match[1]
        if (command.startsWith('rm -f')) {
          files.delete(path)
          return ''
        }
        const request = JSON.parse(files.get(path))
        if (mode === 'reject')
          return JSON.stringify({
            version: 1,
            committed: false,
            message: 'root validation rejected',
          })
        if (mode === 'lost-before') throw new Error('lost connection')
        assert.equal(request.expected, files.get(live))
        files.set(live, request.content)
        if (mode === 'lost-after') throw new Error('lost connection')
        return JSON.stringify({ version: 1, committed: true })
      },
    }
  return originalLoad.call(this, name, parent, ...rest)
}
const { commitConfigFile } = require('../src/utils/configCommit.ts')
test('root rejection leaves current bytes and clears staged requests', async () => {
  files.clear()
  files.set(live, 'debug=false')
  mode = 'reject'
  await assert.rejects(commitConfigFile('debug=false', 'debug=true'), /root validation/)
  assert.deepEqual([...files.entries()], [[live, 'debug=false']])
})
test('lost commit response reconciles actual disk state; loss before commit remains a failure', async () => {
  files.clear()
  files.set(live, 'debug=false')
  mode = 'lost-before'
  await assert.rejects(commitConfigFile('debug=false', 'debug=true'), /lost connection/)
  assert.equal(files.get(live), 'debug=false')
  mode = 'lost-after'
  await commitConfigFile('debug=false', 'debug=true')
  assert.deepEqual([...files.entries()], [[live, 'debug=true']])
})
