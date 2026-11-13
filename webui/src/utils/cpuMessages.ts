export const cpuMessages = {
  zh: {
    title: 'CPU 信息',
    name: 'CPU 型号描述',
    hardware: 'CPU 硬件描述',
    cores: '显示核心数',
    real: '留空保留真实值',
    scope:
      '修改选中应用读取到的 CPU 描述和核心数，保存后重启应用生效。实际核心、频率、指令能力和性能保持原样，部分底层读取仍可得到真实信息。',
    cores_hint: '可填写 1–256。修改读取值可能改变应用的线程池大小，不会增加或禁用物理核心。',
    text_invalid: 'CPU 描述须为单行文字，不含控制字符，每项最多 256 个 UTF-8 字节。',
    cores_invalid: '核心数应为 1–256 的整数，或留空保留真实值。',
  },
  en: {
    title: 'CPU information',
    name: 'CPU model description',
    hardware: 'CPU hardware description',
    cores: 'Reported core count',
    real: 'Leave blank to keep the real value',
    scope:
      'Changes CPU descriptions and core-count queries in selected apps after restart. Physical cores, frequencies, instruction capabilities and performance stay unchanged. Some low-level queries still return real information.',
    cores_hint:
      'Use 1–256. A changed count may affect app thread pools; it does not add or disable physical cores.',
    text_invalid:
      'CPU descriptions must be single-line text without control characters, at most 256 UTF-8 bytes each.',
    cores_invalid: 'Enter a whole number from 1 to 256, or leave blank to keep the real count.',
  },
  tr: {
    title: 'CPU bilgileri',
    name: 'CPU model açıklaması',
    hardware: 'CPU donanım açıklaması',
    cores: 'Bildirilen çekirdek sayısı',
    real: 'Gerçek değeri korumak için boş bırakın',
    scope:
      'Seçili uygulamalardaki CPU açıklamalarını ve çekirdek sayısı sorgularını yeniden başlatmadan sonra değiştirir. Gerçek çekirdekler, frekanslar, komut yetenekleri ve performans değişmez. Bazı alt seviye sorgular gerçek bilgiyi döndürür.',
    cores_hint:
      '1–256 kullanın. Değişen sayı uygulamanın iş parçacığı havuzunu etkileyebilir; fiziksel çekirdek eklemez veya devre dışı bırakmaz.',
    text_invalid:
      'CPU açıklamaları kontrol karakteri içermeyen tek satırlık metin olmalı, her biri en fazla 256 UTF-8 bayt olmalıdır.',
    cores_invalid:
      '1 ile 256 arasında bir tam sayı girin veya gerçek sayıyı korumak için boş bırakın.',
  },
}
