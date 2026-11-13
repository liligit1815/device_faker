import { execCommand, readFile, writeFile } from './ksu'
import { checkConfigSize, MAX_CONFIG_BYTES } from './configValidation'

const DIRECTORY = '/data/adb/device_faker_ext/config'
export const CONFIG_PATH = `${DIRECTORY}/config.toml`

/** A root-owned helper validates, locks, compares and commits before publishing to Pinia. */
export async function commitConfigFile(expected: string | null, content: string): Promise<void> {
  checkConfigSize(content)
  if (import.meta.env?.DEV) {
    const current = await readFile(CONFIG_PATH)
    if (current.trim() !== (expected ?? '').trim())
      throw new Error('配置已被其他窗口修改，请重新加载')
    await writeFile(CONFIG_PATH, content)
    return
  }
  const token = Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) =>
    byte.toString(16).padStart(2, '0')
  ).join('')
  const path = `${DIRECTORY}/editor-request-${token}.json`
  try {
    await writeFile(path, JSON.stringify({ expected, content }))
    const response = JSON.parse(
      await execCommand(
        `'/data/adb/modules/device_faker_ext/bin/df_guardian' --config-commit '${path}'`
      )
    )
    if (response.version !== 1 || response.committed !== true)
      throw new Error(response.message || '配置提交失败，原配置未更改')
  } catch (error) {
    // A lost response can follow a successful atomic commit. Reconcile before reporting failure.
    try {
      if ((await readFile(CONFIG_PATH, MAX_CONFIG_BYTES)).trim() === content.trim()) return
    } catch {
      /* keep error */
    }
    throw error
  } finally {
    try {
      await execCommand(`rm -f '${path}'`)
    } catch {
      /* root helper also removes consumed requests */
    }
  }
}
