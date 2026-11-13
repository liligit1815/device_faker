type RecordValue = Record<string, unknown>
const record = (value: unknown): value is RecordValue =>
  typeof value === 'object' && value !== null && !Array.isArray(value)
const requested = (value: unknown): boolean =>
  Array.isArray(value) && value.some((entry) => typeof entry === 'string' && entry.trim() !== '')

/** Count deprecated scopes without exposing configured patterns. */
export function legacyMappingRequests(config: unknown): number {
  if (!record(config)) return 0
  let count = requested(config.default_hide_maps) ? 1 : 0
  for (const app of Array.isArray(config.apps) ? config.apps : []) {
    if (record(app) && requested(app.hide_maps)) count++
  }
  for (const template of record(config.templates) ? Object.values(config.templates) : []) {
    if (record(template) && requested(template.hide_maps)) count++
  }
  return count
}
