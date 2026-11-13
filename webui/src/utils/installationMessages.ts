export const installationMessages = {
  zh: {
    restart_title: '保存后需完全重启目标应用',
    restart_description:
      '先强行停止目标应用，再重新打开。仅关闭主界面可能仍有后台进程；修改、启用和停用档案均须等全部进程退出后生效。',
    title: '部分应用尚未绑定当前安装',
    description:
      '这些应用的档案暂不生效。保存时会核对所选应用及所属用户；分身和工作资料需单独选择并保存。安装身份发生变化后，新启动的进程将保留原值。',
    save: '绑定当前应用并保存',
    invalid: '应用绑定配置无效，请检查所选应用和用户',
    unavailable: '无法核验应用安装，请确认它已安装且模块服务可用；共享 UID 应用暂不支持',
    changed: '应用安装身份已变化，未保存。若要重新绑定，请先移除该应用并保存，再重新选择',
  },
  en: {
    restart_title: 'Fully restart target apps after saving',
    restart_description:
      'Force stop each target app, then reopen it. Closing its main screen may leave background processes alive. Changes, enabling and disabling apply after all its processes exit.',
    title: 'Some apps are not bound to their current installation',
    description:
      'These profiles stay inactive until saved. Each app and Android user is verified; select clones and work profiles separately. New processes retain original values if the installation identity changes.',
    save: 'Bind current apps and save',
    invalid: 'Invalid installation binding. Check the selected apps and users',
    unavailable:
      'Cannot verify the installation. Check that the app is installed and the module service is available; shared UID apps are not supported',
    changed:
      'Installation identity changed; nothing was saved. To rebind, remove the app and save, then select it again',
  },
  tr: {
    restart_title: 'Kaydettikten sonra hedef uygulamaları tamamen yeniden başlatın',
    restart_description:
      'Hedef uygulamayı zorla durdurup yeniden açın. Ana ekranı kapatmak arka plan süreçlerini sonlandırmayabilir. Değişiklikler, etkinleştirme ve devre dışı bırakma tüm süreçler çıkınca uygulanır.',
    title: 'Bazı uygulamalar mevcut kurulumlarına bağlanmamış',
    description:
      'Bu profiller kaydedilene kadar etkin olmaz. Uygulama ve Android kullanıcısı doğrulanır; klonları ve iş profillerini ayrı seçin. Kurulum kimliği değişirse yeni süreçler özgün değerleri korur.',
    save: 'Mevcut uygulamaları bağla ve kaydet',
    invalid: 'Geçersiz kurulum bağı. Seçili uygulamaları ve kullanıcıları kontrol edin',
    unavailable:
      'Kurulum doğrulanamadı. Uygulamanın kurulu ve modül hizmetinin kullanılabilir olduğunu kontrol edin; paylaşılan UID desteklenmiyor',
    changed:
      'Kurulum kimliği değişti; kaydedilmedi. Yeniden bağlamak için uygulamayı kaldırıp kaydedin, ardından tekrar seçin',
  },
}
