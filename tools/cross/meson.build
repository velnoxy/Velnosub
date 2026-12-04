# velnosub Faz 2 (P2.2/P2.3) — mobil CLI dumanları; velnosub_core_so (kök meson,
# velnosub_mobile kolu) burada bağlanır. GUI hedeflerini etkilemez.

if not windows_rust
velnosub_cli = executable('velnosub-cli', 'velnosub-cli.cpp',
    link_with: velnosub_core_so,
    include_directories: [libaegisub_inc, deps_inc, version_inc, velnosub_src_inc],
    dependencies: [boost_dep],
    cpp_args: ['-DAGI_CORE'],
    install: true)

# P2.3: libass kare render dumanı (ass_add_font + ass_render_frame; PPM çıktı).
velnosub_ass_render = executable('velnosub-ass-render', 'velnosub-ass-render.cpp',
    link_with: velnosub_core_so,
    include_directories: [libaegisub_inc, deps_inc, version_inc, velnosub_src_inc],
    dependencies: [boost_dep, velnosub_libass_dep],
    cpp_args: ['-DAGI_CORE'],
    install: true)

# P5.0: LuaJIT zemin dumanı. Bağlantı yolu derlemesine göre çözülür:
# native (host-check) → luajit-host; cross → deps prefix (arm64-v8a/x86_64).
# pkg-config KULLANILMIYOR: meson 1.1+ harici PKG_CONFIG_PATH'i yutmuyor,
# native-file pkg_config_libdir de bu konakta yeterli olmadı (p41-host3 kaydı);
# baş-üstü yolu burada ele veriyoruz. bulunamazsa hedef bilinçli atlanır.
if not meson.is_cross_build()
    luajit_prefix = '/root/velsub/ndk-deps/luajit-host'
else
    if target_machine.cpu_family() == 'aarch64'
        luajit_prefix = '/root/velsub/ndk-deps/arm64-v8a'
    else
        luajit_prefix = '/root/velsub/ndk-deps/x86_64'
    endif
endif
luajit_inc = luajit_prefix / 'include/luajit-2.1'
luajit_lib = cc.find_library('luajit-5.1',
    dirs: [luajit_prefix / 'lib'], required: false)
if cxx.has_header('lua.hpp', args: ['-I' + luajit_inc]) \
   and luajit_lib.found()
    velnosub_automation = executable('velnosub-automation', 'velnosub-automation.cpp',
        link_with: velnosub_core_so,
        include_directories: [libaegisub_inc, deps_inc, version_inc, velnosub_src_inc,
                              include_directories(luajit_inc)],
        dependencies: [boost_dep, luajit_lib],
        cpp_args: ['-DAGI_CORE'],
        install: true)
endif

endif

# P4.1: C ABI şeridi — Rust/egui (velnosub-ui) tarafının bağlanacağı
# extern "C" yüzey; akış P2.2 CLI'ın koşuma geçmiş tek kanalıdır.
# P4.4: oboe.pc bulunursa ses oynatma kanca hattı da derlenir
# (-DVELNOSUB_ABI_OBOE=1); masa/host-check kollarında oboe yoktur.
# P4.6 dilim 1: libass bağlanır — ABI render kolü (önizleme karesi).
abi_oboe_dep = dependency('oboe', required: false)
# P5.5: kutu-sesi decode hattı — abi, ffmpeg'i DOĞRUDAN bağlar
# (core.so'dan sembol sızmasına dayanmaz: lld, core'un avformat_* nur
# dışa-açık isticaret ettiğinin teyidiyle; statik .a link ettirmede birim
# hata çıktısı çözüldü). build-ffmpeg.sh çıktısındaki .pc hattı besler.
abi_avformat_dep = dependency('libavformat', required: false)
abi_cpp_args = ['-DAGI_CORE']
abi_deps = [boost_dep, velnosub_libass_dep, velnosub_ft2_dep]
if abi_avformat_dep.found()
    abi_deps += [abi_avformat_dep,
                 dependency('libavcodec', required: true),
                 dependency('libswresample', required: true),
                 dependency('libavutil', required: true)]
endif
if abi_oboe_dep.found()
    abi_cpp_args += ['-DVELNOSUB_ABI_OBOE=1']
    abi_deps += [abi_oboe_dep]
endif
abi_sources = files('velnosub-abi.cpp')
if abi_luajit.found()
    abi_cpp_args += ['-DVELNOSUB_ABI_LUAJIT=1']
    abi_deps += [abi_luajit, subproject('lpeg').get_variable('lpeg_dep'),
                 dependency('icu-uc'), dependency('icu-i18n')]
    abi_sources += files(
        '../../libaegisub/lua/modules.cpp',
        '../../libaegisub/lua/script_reader.cpp',
        '../../libaegisub/lua/utils.cpp',
        '../../libaegisub/lua/modules/lfs.cpp',
        '../../libaegisub/lua/modules/re.cpp',
        '../../libaegisub/lua/modules/unicode.cpp',
    )
endif
abi_libraries = abi_luajit.found() ? [libluabins] : []
if windows_rust
    velnosub_abi = shared_library('velnosub-abi', abi_sources,
        name_prefix: '',
        link_whole: [libaegisub, aegisub_core] + abi_libraries,
        include_directories: [libaegisub_inc, deps_inc, version_inc, velnosub_src_inc],
        dependencies: abi_deps + velnosub_core_deps + deps_core + [cc.find_library('winmm'), cc.find_library('ws2_32')],
        cpp_args: abi_cpp_args,
        install: true)
else
    velnosub_abi = shared_library('velnosub-abi', abi_sources,
        link_with: [velnosub_core_so] + abi_libraries,
        include_directories: [libaegisub_inc, deps_inc, version_inc, velnosub_src_inc],
        dependencies: abi_deps,
        cpp_args: abi_cpp_args,
        install: true)
endif

# P3.1: video dumanı. build-ffmpeg.sh çıktısındaki .pc'ler (pkg_config_libdir
# hattıyla) bulunursa hedef tanımlanır; yoksa bilinçli atlanır.
ffmpeg_probe_deps = dependency('libavformat', required: false)
if ffmpeg_probe_deps.found()
    velnosub_video_probe = executable('velnosub-video-probe', 'velnosub-video-probe.cpp',
        include_directories: [deps_inc, version_inc],
        dependencies: [ffmpeg_probe_deps,
                       dependency('libavcodec', required: true),
                       dependency('libavutil', required: true)],
        install: true)
endif

# P3.3: ses dumanı. libavformat + libswresample kapısı; bunların pc'leri
# build-deps/build-ffmpeg çıkışı bulunamıyorsa hedef bilinçli atlanır.
audio_probe_deps = dependency('libavformat', required: false)
audio_swr_deps = dependency('libswresample', required: false)
if audio_probe_deps.found() and audio_swr_deps.found()
    velnosub_audio_probe = executable('velnosub-audio-probe', 'velnosub-audio-probe.cpp',
        include_directories: [deps_inc, version_inc],
        dependencies: [audio_probe_deps, audio_swr_deps,
                       dependency('libavcodec', required: true),
                       dependency('libavutil', required: true)],
        install: true)
endif

# P3.4: oboe oynatma dumanı. oboe.pc meson pkg_config_libdir hattına düşer
# (oboe install çıktısı + elle yanına yazılan oboe.pc); masa kolunda sistem
# oboe yok → hedef bilinçli atlanır.
play_oboe_dep = dependency('oboe', required: false)
if play_oboe_dep.found()
    velnosub_audio_play = executable('velnosub-audio-play', 'velnosub-audio-play.cpp',
        include_directories: [deps_inc, version_inc],
        dependencies: [play_oboe_dep],
        install: true)
endif

# P3.1 destek: test-varlık üreticisi (sentetik mp4, mpeg4 kodlayıcı).
# Statik FFmpeg'in kendi kodlayıcısını kullanır; masa kolunda libavformat
# yoksa hedef bilinçli atlanır.
mkmpg_avf = dependency('libavformat', required: false)
mkmpg_avc = dependency('libavcodec', required: false)
if mkmpg_avf.found() and mkmpg_avc.found()
    velnosub_mkmpeg = executable('velnosub-mkmpeg', 'velnosub-mkmpeg.cpp',
        include_directories: [deps_inc, version_inc],
        dependencies: [mkmpg_avf, mkmpg_avc,
                       dependency('libavutil', required: true)],
        install: true)
endif
