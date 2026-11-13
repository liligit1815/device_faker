import test from 'node:test'
import assert from 'node:assert/strict'
import { deflateRawSync } from 'node:zlib'
import { readZipEntries, checkZipSize, MAX_PROP_BYTES } from '../src/utils/zipReader.ts'
function crc32(bytes: Uint8Array) {
  let crc = 0xffffffff
  for (const byte of bytes) {
    crc ^= byte
    for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1))
  }
  return (crc ^ 0xffffffff) >>> 0
}
function zip(entries: Array<{ name: string; data: Buffer; declared?: number; method?: number }>) {
  const files: Buffer[] = [],
    central: Buffer[] = []
  let offset = 0
  for (const entry of entries) {
    const name = Buffer.from(entry.name),
      method = entry.method ?? 8,
      raw = method === 0 ? entry.data : deflateRawSync(entry.data),
      crc = crc32(entry.data),
      size = entry.declared ?? entry.data.length
    const header = Buffer.alloc(30)
    header.writeUInt32LE(0x04034b50)
    header.writeUInt16LE(20, 4)
    header.writeUInt16LE(method, 8)
    header.writeUInt32LE(crc, 14)
    header.writeUInt32LE(raw.length, 18)
    header.writeUInt32LE(size, 22)
    header.writeUInt16LE(name.length, 26)
    const dir = Buffer.alloc(46)
    dir.writeUInt32LE(0x02014b50)
    dir.writeUInt16LE(20, 6)
    dir.writeUInt16LE(method, 10)
    dir.writeUInt32LE(crc, 16)
    dir.writeUInt32LE(raw.length, 20)
    dir.writeUInt32LE(size, 24)
    dir.writeUInt16LE(name.length, 28)
    dir.writeUInt32LE(offset, 42)
    files.push(header, name, raw)
    central.push(dir, name)
    offset += header.length + name.length + raw.length
  }
  const directory = Buffer.concat(central),
    end = Buffer.alloc(22)
  end.writeUInt32LE(0x06054b50)
  end.writeUInt16LE(entries.length, 8)
  end.writeUInt16LE(entries.length, 10)
  end.writeUInt32LE(directory.length, 12)
  end.writeUInt32LE(offset, 16)
  const buffer = Buffer.concat([...files, directory, end])
  return buffer.buffer.slice(
    buffer.byteOffset,
    buffer.byteOffset + buffer.byteLength
  ) as ArrayBuffer
}
test('ZIP inflates only system.prop and skips an 8 MiB unrelated entry', async () => {
  const bytes = zip([
    { name: 'unused.bin', data: Buffer.alloc(8 * 1024 * 1024, 65) },
    { name: 'system.prop', data: Buffer.from('ro.product.model=Test\n') },
  ])
  const entries = await readZipEntries(bytes)
  assert.equal(entries.length, 1)
  assert.equal(new TextDecoder().decode(entries[0].data), 'ro.product.model=Test\n')
})
test('ZIP enforces input, declared and actual expanded limits, duplicate and CRC checks', async () => {
  assert.throws(() => checkZipSize(32 * 1024 * 1024 + 1))
  assert.throws(() => checkZipSize(1))
  await assert.rejects(
    readZipEntries(zip([{ name: 'system.prop', data: Buffer.alloc(MAX_PROP_BYTES + 1) }])),
    /1 MiB/
  )
  await assert.rejects(
    readZipEntries(
      zip([{ name: 'system.prop', data: Buffer.alloc(MAX_PROP_BYTES + 1), declared: 10 }])
    ),
    /大小/
  )
  await assert.rejects(
    readZipEntries(
      zip([
        { name: 'system.prop', data: Buffer.from('x') },
        { name: 'nested/system.prop', data: Buffer.from('y') },
      ])
    ),
    /多个/
  )
  const bad = zip([{ name: 'system.prop', data: Buffer.from('foo'), method: 0 }])
  new Uint8Array(bad)[30 + 'system.prop'.length] ^= 1
  await assert.rejects(readZipEntries(bad), /CRC/)
  await assert.rejects(readZipEntries(bad.slice(0, -1)), /ZIP/)
})
