export const gpuMessages = {
  zh: {
    title: 'GPU 信息',
    vendor: 'GPU 厂商',
    renderer: 'GPU 渲染器',
    real: '留空保留真实值',
    mode: '版本与扩展',
    version: 'OpenGL ES 版本（可留空）',
    preserve: '保留真实能力（默认）',
    filter: '仅保留指定的真实能力',
    experimental: '实验性读取值替换',
    override_extensions: '自定义扩展列表',
    extensions: '扩展名称',
    scope: '影响选中应用的 OpenGL ES 读取结果，保存后重启应用生效。WebGL、Vulkan 尚未验收。',
    filter_hint:
      '扩展只保留真实支持的指定项；版本只能在同一主版本内降低。隐藏能力也可能改变应用行为。',
    experimental_hint:
      '只替换读取结果，不会增加驱动能力。声明不存在的版本或扩展，可能导致应用绘图失败或崩溃。',
    extensions_hint:
      '每行一个名称，也可用空格分隔。启用后留空表示不声明任何扩展；关闭则保留真实列表。',
    mode_invalid: '请选择受支持的版本与扩展模式。',
    text_invalid: 'GPU 文本不能含空字符，且每项不能超过 4096 字节。',
    version_invalid: '版本格式应为 OpenGL ES 1.0/1.1、2.0 或 3.0/3.1/3.2，可追加厂商说明。',
    extensions_invalid:
      '扩展名须以 GL_ 开头，仅含字母、数字和下划线，不可重复；最多 512 项，每项 256 字符。',
  },
  en: {
    title: 'GPU information',
    vendor: 'GPU vendor',
    renderer: 'GPU renderer',
    real: 'Leave blank to keep the real value',
    mode: 'Version and extensions',
    version: 'OpenGL ES version (optional)',
    preserve: 'Keep real capabilities (default)',
    filter: 'Keep selected real capabilities',
    experimental: 'Experimental query replacement',
    override_extensions: 'Override extension list',
    extensions: 'Extension names',
    scope:
      'Changes OpenGL ES queries in selected apps. Restart the app after saving. WebGL and Vulkan have not been validated.',
    filter_hint:
      'Only selected extensions supported by the driver are retained. Versions may be lowered within the same major version. Hiding capabilities may still affect apps.',
    experimental_hint:
      'Changes query results only; it adds no driver capabilities. Unsupported versions or extensions may cause rendering failures or crashes.',
    extensions_hint:
      'One name per line or separated by spaces. An enabled empty list declares no extensions. Turn off to keep the real list.',
    mode_invalid: 'Choose a supported version and extension mode.',
    text_invalid: 'GPU text must not contain NUL and must be at most 4096 bytes per field.',
    version_invalid:
      'Use OpenGL ES 1.0/1.1, 2.0 or 3.0/3.1/3.2, optionally followed by vendor text.',
    extensions_invalid:
      'Use unique GL_ names with letters, digits and underscores; at most 512 names of 256 characters each.',
  },
  tr: {
    title: 'GPU bilgileri',
    vendor: 'GPU üreticisi',
    renderer: 'GPU işleyicisi',
    real: 'Gerçek değer için boş bırakın',
    mode: 'Sürüm ve uzantılar',
    version: 'OpenGL ES sürümü (isteğe bağlı)',
    preserve: 'Gerçek yetenekleri koru (varsayılan)',
    filter: 'Seçilen gerçek yetenekleri koru',
    experimental: 'Deneysel sorgu değiştirme',
    override_extensions: 'Uzantı listesini değiştir',
    extensions: 'Uzantı adları',
    scope:
      'Seçili uygulamalardaki OpenGL ES sorgularını değiştirir. Kaydettikten sonra uygulamayı yeniden başlatın. WebGL ve Vulkan doğrulanmadı.',
    filter_hint:
      'Yalnızca sürücünün desteklediği seçili uzantılar korunur. Sürüm aynı ana sürüm içinde düşürülebilir. Yetenekleri gizlemek uygulamayı etkileyebilir.',
    experimental_hint:
      'Yalnızca sorgu sonuçlarını değiştirir; sürücüye yetenek eklemez. Desteklenmeyen sürümler veya uzantılar çizim hatalarına veya çökmeye neden olabilir.',
    extensions_hint:
      'Her satıra bir ad yazın veya boşlukla ayırın. Etkin boş liste hiçbir uzantı bildirmez. Gerçek liste için kapatın.',
    mode_invalid: 'Desteklenen bir sürüm ve uzantı modu seçin.',
    text_invalid: 'GPU metni NUL içeremez; her alan en fazla 4096 bayt olabilir.',
    version_invalid: 'OpenGL ES 1.0/1.1, 2.0 veya 3.0/3.1/3.2 kullanın; üretici metni eklenebilir.',
    extensions_invalid:
      'GL_ ile başlayan benzersiz adlar kullanın; yalnızca harf, rakam ve alt çizgi. En fazla 512 ad, her biri 256 karakter.',
  },
}
