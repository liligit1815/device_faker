/** Bounded ZIP reader for a single system.prop. Unrelated entries are never inflated. */
export const MAX_ZIP_BYTES = 32 * 1024 * 1024
export const MAX_PROP_BYTES = 1024 * 1024
const MAX_ENTRIES = 4096
export interface ZipEntry {
  name: string
  data: Uint8Array
}
export function checkZipSize(size: number) {
  if (!Number.isSafeInteger(size) || size < 22 || size > MAX_ZIP_BYTES)
    throw new Error('ZIP 大小必须在 22 字节至 32 MiB 之间')
}
function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff
  for (const byte of bytes) {
    crc ^= byte
    for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1))
  }
  return (crc ^ 0xffffffff) >>> 0
}
async function inflate(data: Uint8Array<ArrayBuffer>, expected: number): Promise<Uint8Array> {
  if (typeof DecompressionStream === 'undefined') throw new Error('当前 WebView 不支持 ZIP 解压')
  let offset = 0
  // Small compressed chunks bound decompressor buffering before the output limit is checked.
  const reader = new ReadableStream<Uint8Array<ArrayBuffer>>({
    pull(controller) {
      if (offset >= data.length) {
        controller.close()
        return
      }
      const end = Math.min(offset + 1024, data.length)
      controller.enqueue(data.subarray(offset, end))
      offset = end
    },
  })
    .pipeThrough(new DecompressionStream('deflate-raw'))
    .getReader()
  const chunks: Uint8Array[] = []
  let length = 0
  try {
    for (;;) {
      const { value, done } = await reader.read()
      if (done) break
      length += value.length
      if (length > MAX_PROP_BYTES || length > expected)
        throw new Error('system.prop 解压大小超过限制或与目录不符')
      chunks.push(value)
    }
  } finally {
    await reader.cancel().catch(() => {})
    reader.releaseLock()
  }
  const result = new Uint8Array(length)
  offset = 0
  for (const chunk of chunks) {
    result.set(chunk, offset)
    offset += chunk.length
  }
  return result
}
export async function readZipEntries(buffer: ArrayBuffer): Promise<ZipEntry[]> {
  checkZipSize(buffer.byteLength)
  const view = new DataView(buffer),
    bytes = new Uint8Array(buffer)
  const fail = () => {
    throw new Error('ZIP 目录或文件头损坏')
  }
  const bounds = (offset: number, length: number, end = buffer.byteLength) => {
    if (offset < 0 || length < 0 || offset + length > end) fail()
  }
  let eocd = -1
  for (let offset = bytes.length - 22; offset >= Math.max(0, bytes.length - 22 - 65535); offset--)
    if (
      view.getUint32(offset, true) === 0x06054b50 &&
      offset + 22 + view.getUint16(offset + 20, true) === bytes.length
    ) {
      eocd = offset
      break
    }
  if (eocd < 0) fail()
  const count = view.getUint16(eocd + 10, true),
    size = view.getUint32(eocd + 12, true),
    start = view.getUint32(eocd + 16, true)
  if (
    view.getUint16(eocd + 4, true) ||
    view.getUint16(eocd + 6, true) ||
    view.getUint16(eocd + 8, true) !== count ||
    count > MAX_ENTRIES ||
    size === 0xffffffff ||
    start === 0xffffffff
  )
    throw new Error('不支持多卷、ZIP64 或超过 4096 个条目的 ZIP')
  bounds(start, size, eocd)
  if (start + size !== eocd) fail()
  let cursor = start
  const targets: {
    name: string
    offset: number
    compressed: number
    expanded: number
    method: number
    flags: number
    crc: number
  }[] = []
  const decoder = new TextDecoder('utf-8', { fatal: true })
  for (let index = 0; index < count; index++) {
    bounds(cursor, 46, eocd)
    if (view.getUint32(cursor, true) !== 0x02014b50) fail()
    const nameLength = view.getUint16(cursor + 28, true),
      extra = view.getUint16(cursor + 30, true),
      comment = view.getUint16(cursor + 32, true)
    bounds(cursor, 46 + nameLength + extra + comment, eocd)
    const name = decoder.decode(bytes.subarray(cursor + 46, cursor + 46 + nameLength))
    if (name.includes('\0')) fail()
    if (name.replace(/\\/g, '/').split('/').pop()?.toLowerCase() === 'system.prop') {
      if (targets.length) throw new Error('ZIP 包含多个 system.prop，请只保留一个')
      if (view.getUint16(cursor + 34, true)) fail()
      targets.push({
        name,
        offset: view.getUint32(cursor + 42, true),
        compressed: view.getUint32(cursor + 20, true),
        expanded: view.getUint32(cursor + 24, true),
        method: view.getUint16(cursor + 10, true),
        flags: view.getUint16(cursor + 8, true),
        crc: view.getUint32(cursor + 16, true),
      })
    }
    cursor += 46 + nameLength + extra + comment
  }
  if (cursor !== eocd) fail()
  const entries: ZipEntry[] = []
  for (const target of targets) {
    const { offset, compressed, expanded, method, flags, crc, name } = target
    if (expanded > MAX_PROP_BYTES || compressed > MAX_ZIP_BYTES)
      throw new Error('system.prop 不能超过 1 MiB')
    if (flags & 0x41 || ![0, 8].includes(method)) throw new Error('不支持加密或此压缩格式')
    bounds(offset, 30, start)
    if (
      view.getUint32(offset, true) !== 0x04034b50 ||
      view.getUint16(offset + 6, true) !== flags ||
      view.getUint16(offset + 8, true) !== method
    )
      fail()
    const nameLength = view.getUint16(offset + 26, true),
      extra = view.getUint16(offset + 28, true)
    bounds(offset, 30 + nameLength + extra, start)
    if (decoder.decode(bytes.subarray(offset + 30, offset + 30 + nameLength)) !== name) fail()
    if (
      !(flags & 8) &&
      (view.getUint32(offset + 14, true) !== crc ||
        view.getUint32(offset + 18, true) !== compressed ||
        view.getUint32(offset + 22, true) !== expanded)
    )
      fail()
    const dataOffset = offset + 30 + nameLength + extra
    bounds(dataOffset, compressed, start)
    const raw = bytes.subarray(dataOffset, dataOffset + compressed)
    const data = method === 0 ? raw : await inflate(raw, expanded)
    if (data.length !== expanded || crc32(data) !== crc)
      throw new Error('system.prop 长度或 CRC 校验失败')
    entries.push({ name, data })
  }
  return entries
}
