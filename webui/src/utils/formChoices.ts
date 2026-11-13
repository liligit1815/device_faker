export interface FormChoice {
  value: string
  labelKey?: string
}

const values = (items: (string | number)[]): FormChoice[] =>
  items.map((value) => ({ value: String(value) }))
const named = (items: [string, string][]): FormChoice[] =>
  items.map(([value, key]) => ({ value, labelKey: `choices.${key}` }))

// Suggestions only: selecting a label never changes the stored protocol value.
export const brands = named([
  ['Xiaomi', 'xiaomi'],
  ['Redmi', 'redmi'],
  ['POCO', 'poco'],
  ['nubia', 'nubia'],
  ['REDMAGIC', 'redmagic'],
  ['ZTE', 'zte'],
  ['OPPO', 'oppo'],
  ['OnePlus', 'oneplus'],
  ['realme', 'realme'],
  ['vivo', 'vivo'],
  ['iQOO', 'iqoo'],
  ['HONOR', 'honor'],
  ['HUAWEI', 'huawei'],
  ['samsung', 'samsung'],
  ['google', 'google'],
  ['motorola', 'motorola'],
  ['Sony', 'sony'],
  ['asus', 'asus'],
  ['Meizu', 'meizu'],
])
export const manufacturers = named([
  ['Xiaomi', 'xiaomi'],
  ['nubia', 'nubia'],
  ['ZTE', 'zte'],
  ['OPPO', 'oppo'],
  ['OnePlus', 'oneplus'],
  ['realme', 'realme'],
  ['vivo', 'vivo'],
  ['HONOR', 'honor'],
  ['HUAWEI', 'huawei'],
  ['samsung', 'samsung'],
  ['Google', 'google'],
  ['motorola', 'motorola'],
  ['Sony', 'sony'],
  ['asus', 'asus'],
  ['Meizu', 'meizu'],
])
export const androidVersions = values([
  '8.0',
  '8.1',
  '9',
  '10',
  '11',
  '12',
  '12.1',
  '13',
  '14',
  '15',
  '16',
  '17',
])
export const characteristics = named([
  ['default', 'default_device'],
  ['phone', 'phone'],
  ['tablet', 'tablet'],
  ['tv', 'tv'],
  ['watch', 'watch'],
  ['automotive', 'automotive'],
])
export const gpuVendors = named([
  ['Qualcomm', 'qualcomm'],
  ['ARM', 'arm'],
  ['Imagination Technologies', 'imagination'],
  ['NVIDIA', 'nvidia'],
  ['Intel', 'intel'],
  ['AMD', 'amd'],
  ['Samsung', 'samsung'],
])
export const gpuVersions = values([
  'OpenGL ES 1.0',
  'OpenGL ES 1.1',
  'OpenGL ES 2.0',
  'OpenGL ES 3.0',
  'OpenGL ES 3.1',
  'OpenGL ES 3.2',
])
export const cpuCores = values([1, 2, 4, 6, 8, 10, 12, 16, 24, 32])
export const countries = named([
  ['cn', 'cn'],
  ['hk', 'hk'],
  ['mo', 'mo'],
  ['tw', 'tw'],
  ['us', 'us'],
  ['gb', 'gb'],
  ['jp', 'jp'],
  ['kr', 'kr'],
  ['sg', 'sg'],
  ['in', 'in'],
  ['de', 'de'],
  ['fr', 'fr'],
  ['au', 'au'],
  ['ca', 'ca'],
  ['tr', 'tr'],
])

export function choiceLabel(option: FormChoice, t: (key: string) => string): string {
  const label = option.labelKey ? t(option.labelKey) : option.value
  return label.toLowerCase() === option.value.toLowerCase()
    ? option.value
    : `${label} · ${option.value}`
}

export function brandLabel(value: string | undefined, t: (key: string) => string): string {
  if (!value) return ''
  const option = brands.find((item) => item.value.toLowerCase() === value.toLowerCase())
  return option ? choiceLabel({ ...option, value }, t) : value
}
