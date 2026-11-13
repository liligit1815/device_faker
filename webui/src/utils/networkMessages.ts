export const networkMessages = {
  zh: {
    title: 'Wi-Fi 与网络',
    wifi_ssid: 'Wi-Fi 名称（SSID）',
    wifi_bssid: '接入点地址（BSSID）',
    wifi_mac: 'Wi-Fi 网卡 MAC',
    local_ipv4: 'Wi-Fi 本地 IPv4',
    network_type: '蜂窝网络制式',
    real: '留空保留真实值',
    scope:
      '修改选中应用读取到的网络信息，保存后重启应用生效。只匹配 wlan 加数字命名的 Wi-Fi 网卡，保留 IPv6、其他网卡和实际连接状态。',
    limits:
      '不会改写真实网卡、接入点或运营商网络，服务器仍能看到真实公网地址。选择蜂窝制式不会把 Wi-Fi 连接变成蜂窝连接。',
    ssid_invalid: 'Wi-Fi 名称最多 32 个 UTF-8 字节，不能包含 NUL。',
    mac_invalid: 'MAC/BSSID 须为六组十六进制字节，例如 02:11:22:33:44:55。',
    ipv4_invalid: 'IPv4 须为四个 0–255 的十进制数，不接受前导零。',
    type_invalid: '请选择支持的蜂窝制式。',
  },
  en: {
    title: 'Wi-Fi and network',
    wifi_ssid: 'Wi-Fi name (SSID)',
    wifi_bssid: 'Access point address (BSSID)',
    wifi_mac: 'Wi-Fi interface MAC',
    local_ipv4: 'Local Wi-Fi IPv4',
    network_type: 'Cellular radio type',
    real: 'Leave blank to keep the real value',
    scope:
      'Changes network queries in selected apps after restart. Matches Wi-Fi interfaces named wlan followed by digits. IPv6, other interfaces and actual connection state stay unchanged.',
    limits:
      'Does not change physical interfaces, access points or the carrier network. Servers still see the real public address. Selecting a radio type does not turn Wi-Fi into cellular connectivity.',
    ssid_invalid: 'SSID must fit within 32 UTF-8 bytes and contain no NUL.',
    mac_invalid: 'Use six hexadecimal bytes, for example 02:11:22:33:44:55.',
    ipv4_invalid: 'Use four decimal octets from 0 to 255, without leading zeros.',
    type_invalid: 'Select a supported cellular radio type.',
  },
  tr: {
    title: 'Wi-Fi ve ağ',
    wifi_ssid: 'Wi-Fi adı (SSID)',
    wifi_bssid: 'Erişim noktası adresi (BSSID)',
    wifi_mac: 'Wi-Fi arayüz MAC adresi',
    local_ipv4: 'Yerel Wi-Fi IPv4',
    network_type: 'Hücresel ağ türü',
    real: 'Gerçek değeri korumak için boş bırakın',
    scope:
      'Uygulama yeniden başlatıldıktan sonra ağ sorgularını değiştirir. Yalnızca wlan ve rakamlarla adlandırılmış arayüzler eşleşir. IPv6, diğer arayüzler ve gerçek bağlantı durumu değişmez.',
    limits:
      'Fiziksel arayüzleri, erişim noktalarını veya operatör ağını değiştirmez. Sunucular gerçek genel adresi görür. Ağ türü seçimi Wi-Fi bağlantısını hücresel bağlantıya dönüştürmez.',
    ssid_invalid: 'SSID en fazla 32 UTF-8 bayt olmalı ve NUL içermemelidir.',
    mac_invalid: 'Altı onaltılık bayt kullanın; örneğin 02:11:22:33:44:55.',
    ipv4_invalid: 'Başında sıfır olmayan, 0–255 arasında dört ondalık sayı kullanın.',
    type_invalid: 'Desteklenen bir hücresel ağ türü seçin.',
  },
}
