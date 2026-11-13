export const locationMessages = {
  zh: {
    title: '位置',
    latitude: '纬度（WGS84）',
    longitude: '经度（WGS84）',
    altitude: '海拔（米，可选）',
    accuracy: '水平精度（米，可选）',
    real: '留空保留真实值',
    scope:
      '替换系统定位和兼容 Google 融合定位接口的查询及监听结果。保存后强行停止目标应用再打开；需要原接口成功返回位置，空结果仍为空。',
    limits:
      '输入 WGS84 坐标，不自动转换 GCJ-02 或 BD-09。时间、速度、方向和定位权限保持原行为；暂不覆盖 PendingIntent、旧版 Google 融合定位接口和地图厂商独立接口。',
    pair_required: '经纬度须同时填写；海拔和精度需要先填写经纬度。',
    coordinates_invalid: '纬度应在 −90 至 90，经度应在 −180 至 180，须为有效数字。',
    altitude_invalid: '海拔须为有限数值，可为负数。',
    accuracy_invalid: '水平精度须为大于 0 的有效数值。',
  },
  en: {
    title: 'Location',
    latitude: 'Latitude (WGS84)',
    longitude: 'Longitude (WGS84)',
    altitude: 'Altitude (metres, optional)',
    accuracy: 'Horizontal accuracy (metres, optional)',
    real: 'Leave blank to keep the real value',
    scope:
      'Changes query and listener results from framework location and compatible Google fused-location clients. Force stop and reopen the target app after saving. Requires a successful original result; missing fixes remain null.',
    limits:
      'Use WGS84. No automatic GCJ-02 or BD-09 conversion. Time, speed, bearing and permission behavior remain unchanged. PendingIntent, legacy Google fused-location APIs and separate map SDK APIs are not covered yet.',
    pair_required: 'Enter latitude and longitude together, before setting altitude or accuracy.',
    coordinates_invalid: 'Use finite latitude from −90 to 90 and longitude from −180 to 180.',
    altitude_invalid: 'Altitude must be a finite number; negative values are allowed.',
    accuracy_invalid: 'Horizontal accuracy must be a finite number greater than 0.',
  },
  tr: {
    title: 'Konum',
    latitude: 'Enlem (WGS84)',
    longitude: 'Boylam (WGS84)',
    altitude: 'Rakım (metre, isteğe bağlı)',
    accuracy: 'Yatay doğruluk (metre, isteğe bağlı)',
    real: 'Gerçek değeri korumak için boş bırakın',
    scope:
      'Sistem konumu ve uyumlu Google birleşik konum istemcilerinin sorgu ve dinleyici sonuçlarını değiştirir. Kaydettikten sonra hedef uygulamayı zorla durdurup yeniden açın. Başarılı bir sonuç gerekir; boş sonuçlar boş kalır.',
    limits:
      'WGS84 kullanın. GCJ-02 veya BD-09 otomatik dönüştürülmez. Zaman, hız, yön ve izin davranışı değişmez. PendingIntent, eski Google birleşik konum API’leri ve ayrı harita SDK arayüzleri henüz desteklenmez.',
    pair_required: 'Enlem ve boylamı birlikte girin; rakım ve doğruluk için ikisi de gereklidir.',
    coordinates_invalid: 'Enlem −90 ile 90, boylam −180 ile 180 arasında sonlu sayılar olmalıdır.',
    altitude_invalid: 'Rakım sonlu bir sayı olmalıdır; negatif değerler kabul edilir.',
    accuracy_invalid: 'Yatay doğruluk 0’dan büyük sonlu bir sayı olmalıdır.',
  },
}
