// Aegisub Project http://www.aegisub.org/
//
// velnosub Faz 4 (P4.1/P4.2) — C ABI şeridi: Rust/egui (velnosub-ui) tarafının
// bağlanacağı extern "C" yüzey. Akış, koşuma geçmiş P2.2 CLI kanalının
// fonksiyonlaştırılmış kopyasıdır: config hazırlığı tek kereliğine,
// açık/edit/save/reload işlevseldir. P4.2 ekleri: grid için satır
// metin/zaman okuma + satır düzenleme (edit_first ile aynı Commit hattı).
// libvelnosub-abi.so libvelnosub-core.so'ya bağlanır
// (Android'de libc++_shared zinciri CLI ile aynıdır).
//
// Rust tarafı (P4.1): velnosub-ui/abi-smoke crate'i bu yüzeyi çağırır.

#include "ass_dialogue.h"
#include "core/compat/ui_abi.h"
#include "ass_file.h"
#include "ass_attachment.h"
#include "ass_info.h"
#include "ass_karaoke.h"
#include "ass_style.h"
#include "ass_style_storage.h"
#include <ass/ass.h>
#include <cstdio>
#ifdef _WIN32
#include <io.h>
#include <windows.h>
#include <mmsystem.h>
#undef GetMessage
#else
#include <unistd.h>
#endif
#ifdef VELNOSUB_ABI_LUAJIT
#include <lua.hpp>
#include <libaegisub/lua/modules.h>
#include <libaegisub/lua/script_reader.h>
#endif
#ifdef __ANDROID__
#include <jni.h>
#endif
#include "include/aegisub/video_provider.h"
#include "options.h"
#include "resolution_resampler.h"
#include "subtitle_format.h"
#include "video_frame.h"
#include "video_provider_manager.h"

#include <libaegisub/ass/uuencode.h>
#include <libaegisub/background_runner.h>
#include <libaegisub/dispatch.h>
#include <libaegisub/exception.h>
#include <libaegisub/fs.h>
#include <libaegisub/log.h>
#include <libaegisub/karaoke_matcher.h>
#include <libaegisub/option.h>
#include <libaegisub/path.h>
#include <libaegisub/vfr.h>

#include <algorithm>
#include <boost/locale/generator.hpp>
#include <boost/algorithm/string/case_conv.hpp>

// P5.5: kutu-sesi — ffmpeg linki STATİK .a hattıdır (build-apk.sh 8. adım
// sembol-kapanış denetimi build-time yakalar). DİKKAT: vendored ffmpeg
// başlıkları extern "C" sarmalı İÇERMİYOR — sarmayı biz açıyoruz; yoksa
// her av*/swr* referansı C++-mangle UND düşer (lld kanıtı:
// 'undefined symbol: avformat_open_input(...)' biçimli çıktı)
extern "C" {
#include <libavformat/avformat.h>
#include <libavcodec/avcodec.h>
#include <libavutil/channel_layout.h>
#include <libavutil/samplefmt.h>
#include <libswresample/swresample.h>
}

#ifdef VELNOSUB_ABI_OBOE
#include <oboe/Oboe.h>
#endif

#include <algorithm>
#include <atomic>
#include <cmath>
#include <memory>
#include <mutex>
#include <thread>
#include <utility>
#include <vector>

#include <cstring>
#include <cstdio>

// P5.2 dilim C: aegisub.text_extents — FreeType ölçüm kolu (upstream auto4
// wx tabanlı ölçümün mobil hattı: 26.6 sabit nokta, aynı scalex/scaley/100
// telafisi ve ölçek normallemesi; fontname eşleşmesi cihaz font-servis
// fazına kalmakta — tek paket fontuyla ölçüm; italik sentetik 0.2 eğme,
// kalin ~%4 ilerletme yaklaşması)
#include <ft2build.h>
#include FT_FREETYPE_H
#include FT_SYSTEM_H
#include FT_SFNT_NAMES_H
#include <cstdint>
#include <cstdlib>
#include <fstream>
#include <filesystem>
#include <set>
#include <tuple>
#include <iostream>
#include <iterator>
#include <map>
#include <memory>
#include <new>
#include <string>

// P5.3: flyweight Text mutasyon vekilleri (src/core/velnosub_core_edit.cpp,
// core.so'da derlenir — fabrika tekili DSO'ya göre bölündüğünden abi.so'dan
// doğrudan atama yığını bozuyor; ayrıntı TU'nun baş notunda)
extern "C" int velnosub_core_edit_line_text(AssFile &file, int idx, const char *text);
extern "C" int velnosub_core_edit_first_text(AssFile &file, const char *text);
extern "C" int velnosub_core_insert_line(AssFile &file, int idx, const char *metin,
                                         const char *bas_zaman, const char *son_zaman,
                                         const char *stil);
extern "C" int velnosub_core_duplicate_line(AssFile &file, int idx);
extern "C" int velnosub_core_delete_line(AssFile &file, int idx);
extern "C" int velnosub_core_set_line_times(AssFile &file, int idx,
                                            long long ms_bas, long long ms_son);
extern "C" int velnosub_core_set_line_meta(AssFile &file, int idx,
                                           const char *stil, const char *aktor,
                                           const char *etki, int yorum,
                                           int katman);

namespace {

struct Ctx {
	AssFile file;
	const SubtitleFormat *reader = nullptr;
};

bool g_ready = false;
bool g_kullanici_ayari = false;
int g_next = 1;
std::map<int, std::unique_ptr<Ctx>> g_ctx;
thread_local std::string g_last_error;

agi::fs::path utf8_path(const char *path) {
	return agi::fs::path(std::filesystem::u8path(path).native());
}

std::FILE *open_file(const char *path, bool write = false) {
#ifdef _WIN32
	return _wfopen(utf8_path(path).c_str(), write ? L"wb" : L"rb");
#else
	return std::fopen(path, write ? "wb" : "rb");
#endif
}

int64_t seek_file(std::FILE *file, int64_t offset, int origin) {
#ifdef _WIN32
	return _fseeki64(file, offset, origin);
#else
	return fseeko(file, offset, origin);
#endif
}

int64_t tell_file(std::FILE *file) {
#ifdef _WIN32
	return _ftelli64(file);
#else
	return ftello(file);
#endif
}

void delete_file(const char *path) {
#ifdef _WIN32
	try { _wremove(utf8_path(path).c_str()); } catch (...) {}
#else
	std::remove(path);
#endif
}

std::FILE *open_audio_cache(std::string &path) {
#ifdef _WIN32
	wchar_t target[MAX_PATH];
	auto directory = utf8_path(path.c_str()).parent_path();
	if (directory.empty()) directory = L".";
	if (!GetTempFileNameW(directory.c_str(), L"vls", 0, target)) return nullptr;
	path = std::filesystem::path(target).u8string();
	return open_file(path.c_str(), true);
#else
	int fd = mkstemp(path.data());
	if (fd < 0) return nullptr;
	auto file = fdopen(fd, "wb");
	if (!file) close(fd);
	return file;
#endif
}

std::string read_all(std::string const& p) {
	std::ifstream in(std::filesystem::u8path(p), std::ios::binary);
	return std::string(std::istreambuf_iterator<char>{in},
	                   std::istreambuf_iterator<char>{});
}

void set_err(std::string s) { g_last_error = std::move(s); }

std::mutex g_video_mutex;
std::map<int, std::unique_ptr<VideoProvider>> g_video;
int g_vnext = 0;

// ---- P4.4/P3.5 omurgası: ses kanalı (s16 PCM + peak haritası + Oboe) --

struct AudioWave {
	std::string yol;                      // ham s16 PCM yolu (oynatma yeniden açar)
	bool gecici = false;
	~AudioWave() { if (gecici) delete_file(yol.c_str()); }
	int rate = 48000, ch = 2;
	int64_t toplam_ornek = 0;             // kare sayısı (her kare ch örnek)
	int64_t kova_ornekleme = 256;         // harita parçacığı (kare)
	std::vector<int16_t> kova_min, kova_max;
};

std::mutex g_audio_mutex;
std::map<int, std::shared_ptr<AudioWave>> g_audio;
int g_anext = 0;

// ---- P7.1: spektrogram FFT'si — Aegisub src/fft.cpp'nin bağımsız, 256
// örnekli radix-2 (iteratif Cooley–Tukey) sadeleştirmesi. Dışa açılmayan
// çekirdek sembollerine dokunmaz; tablolar ilk çağrıda bir kez kurulur. ----
constexpr int kFftN = 256;
constexpr double kPi = 3.14159265358979323846;

struct Fft256Tablari {
	int ters[kFftN];
	double cosn[kFftN / 2];
	double sinn[kFftN / 2];
	double hann[kFftN];

	Fft256Tablari() {
		for (int i = 0; i < kFftN; ++i) {
			int x = i, r = 0;
			for (int b = 0; b < 8; ++b) {
				r = (r << 1) | (x & 1);
				x >>= 1;
			}
			ters[i] = r;
		}
		for (int i = 0; i < kFftN / 2; ++i) {
			double const aci = -2.0 * kPi * i / kFftN;
			cosn[i] = std::cos(aci);
			sinn[i] = std::sin(aci);
		}
		for (int i = 0; i < kFftN; ++i)
			hann[i] = 0.5 * (1.0 - std::cos(2.0 * kPi * i / (kFftN - 1)));
	}
};

// yerinde 256'lık FFT; ger/sanal tamponları sütun döngüsü DIŞINDA ayrılır
void fft256(double *ger, double *sanal, Fft256Tablari const &t) {
	for (int i = 0; i < kFftN; ++i) {
		int const j = t.ters[i];
		if (i < j) {
			std::swap(ger[i], ger[j]);
			std::swap(sanal[i], sanal[j]);
		}
	}
	for (int uzunluk = 2; uzunluk <= kFftN; uzunluk <<= 1) {
		int const yarim = uzunluk / 2;
		int const adim = kFftN / uzunluk;
		for (int i = 0; i < kFftN; i += uzunluk) {
			for (int j = 0; j < yarim; ++j) {
				int const tw = j * adim;
				double const cr = t.cosn[tw], ci = t.sinn[tw];
				int const a = i + j, b = a + yarim;
				double const tr = ger[b] * cr - sanal[b] * ci;
				double const ti = ger[b] * ci + sanal[b] * cr;
				ger[b] = ger[a] - tr;
				sanal[b] = sanal[a] - ti;
				ger[a] += tr;
				sanal[a] += ti;
			}
		}
	}
}

#ifdef VELNOSUB_ABI_OBOE
// Oboe oynatma: dosya imlecinden akan geri çağrım; kurulum ARKA İPLİKTE —
// kısıtlı ortamlarda (proot binder) açım engellenebilir, çağıran iplik
// asla bloke olmamalı.
struct AudioPlayer final : oboe::AudioStreamDataCallback, oboe::AudioStreamErrorCallback {
	std::FILE *f = nullptr;
	std::string yol;              // kurulum ipliği bu yoldan açar
	int rate = 48000, ch_c = 2;
	int64_t d0 = 0, adet = 0;     // oynatma aralığı (kare)
	std::atomic<int> kurulma{-1}; // -1 hazırlanıyor, 0 tamam, 2 hata
	int64_t kalan = 0;            // kalan kare
	std::atomic<int> durum{0};    // 0 oynatılıyor, 1 boşalma, 2 hata
	std::atomic<int64_t> ilerleme{0}; // geri çağrımda tüketilen kare (d0'a göre)
	std::atomic<bool> kes{false};
	std::shared_ptr<oboe::AudioStream> akis; // kurulum ipliği doldurur

	~AudioPlayer() { // emniyet: stop geçmediyse akışı ve dosyayı kapat
		if (akis) { akis->stop(); akis->close(); }
		if (f) std::fclose(f);
	}

	oboe::DataCallbackResult onAudioReady(oboe::AudioStream *akis, void *veri, int32_t kare) override {
		(void)akis;
		if (kes.load() || kalan <= 0) {
			if (durum.load() == 0)
				durum.store(1);
			return oboe::DataCallbackResult::Stop;
		}
		auto *cik = static_cast<int16_t *>(veri);
		int32_t istenen = kare < kalan ? (int32_t)kare : (int32_t)kalan;
		size_t okunan = std::fread(cik, sizeof(int16_t), (size_t)istenen * ch_c, f);
		int64_t goten = (int64_t)okunan / ch_c;
		kalan -= goten;
		ilerleme.fetch_add(goten, std::memory_order_relaxed);
		for (int64_t i = goten; i < istenen; ++i)
			for (int c = 0; c < ch_c; ++c)
				cik[i * ch_c + c] = 0; // boşalma duruşu
		if (kalan <= 0 && durum.load() == 0)
			durum.store(1);
		return oboe::DataCallbackResult::Continue;
	}
	void onErrorAfterClose(oboe::AudioStream *, oboe::Result hata) override {
		(void)hata;
		kurulma.store(2);
		durum.store(2);
	}
};
#endif

} // namespace

extern "C" {

#ifdef _WIN32
int velnosub_abi_set_environment(const char *name, const char *value) {
	try {
		return _wputenv_s(utf8_path(name).c_str(), utf8_path(value).c_str());
	} catch (...) { return -1; }
}
#endif

int velnosub_abi_init(const char *config_json_path) {
	if (g_ready) return 0;
	try {
#ifdef _WIN32
		// DLL process detach happens after other threads have been terminated.
		// Do not create an ASIO pool whose destructor waits for those threads.
		agi::dispatch::InitInline();
#else
		agi::dispatch::Init([](agi::dispatch::Thunk f) { f(); });
#endif
		agi::log::log = new agi::log::LogSink;
		std::string const cfg_text = read_all(
			config_json_path && *config_json_path ? config_json_path : "default_config.json");
		if (cfg_text.empty()) {
			set_err("config boş (yol cihazda geçersiz?): " +
			        std::string(config_json_path ? config_json_path : "default_config.json"));
			return -1;
		}
		// Kullanıcı ayarları (config.json) Aegisub ile aynı anahtarları kullanır.
		agi::fs::path ayar_klasoru;
#ifdef _WIN32
		if (auto klasor = _wgetenv(L"VELNOSUB_USER_DIR")) ayar_klasoru = klasor;
#else
		if (auto klasor = std::getenv("VELNOSUB_USER_DIR")) ayar_klasoru = klasor;
#endif
		g_kullanici_ayari = !ayar_klasoru.empty();
		config::opt = new agi::Options(
			g_kullanici_ayari ? ayar_klasoru / "config.json" : agi::fs::path(),
			{cfg_text.data(), cfg_text.size()}, agi::Options::FLUSH_SKIP);
		config::path = new agi::Path;
		// Kare tabanlı biçimler (MicroDVD, Encore, TranStation) FPS sorar. Yanıt
		// verilmezse çekirdek hiçbir şey yazmadan başarılı döner; videonun hızı,
		// yoksa 23.976 seçilir.
		agi::compat::set_single_choice_handler([](std::string const&, std::string const& baslik,
		                                          std::vector<std::string> const& secenekler) {
			if (baslik != "FPS") return -1;
			for (size_t i = 0; i < secenekler.size(); ++i)
				if (secenekler[i].rfind("From video", 0) == 0 || secenekler[i].rfind("23.976", 0) == 0)
					return static_cast<int>(i);
			return -1;
		});
		if (g_kullanici_ayari) {
			// Bozuk ya da okunamayan kullanıcı dosyası açılışı engellemesin.
			try { config::opt->ConfigUser(); }
			catch (agi::Exception const&) {}
			if (ayar_klasoru.is_absolute()) config::path->SetToken("?user", ayar_klasoru);
		}
#ifdef __ANDROID__
		auto user_dir = agi::fs::path(config_json_path ? config_json_path : "").parent_path();
		if (user_dir.is_absolute())
			config::path->SetToken("?user", user_dir);
#endif
		g_ready = true;
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_open_encoding(const char *in_path, const char *encoding) {
	if (!g_ready) { set_err("init çağrılmadı"); return -1; }
	if (!in_path || !encoding || !*encoding) { set_err("dosya veya kodlama belirtilmedi"); return -1; }
	try {
		auto ctx = std::make_unique<Ctx>();
		auto const in = utf8_path(in_path);
		ctx->reader = SubtitleFormat::GetReader(in, encoding);
		if (!ctx->reader) { set_err("okuyucu bulunamadı: " + std::string(in_path)); return -1; }
		ctx->reader->ReadFile(&ctx->file, in, agi::vfr::Framerate(), encoding);
		int h = ++g_next;
		g_ctx.emplace(h, std::move(ctx));
		return h;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_open(const char *in_path) {
	return velnosub_abi_open_encoding(in_path, "utf-8");
}

int velnosub_abi_new_document() {
	if (!g_ready) { set_err("init çağrılmadı"); return -1; }
	try {
		auto doc = std::make_unique<Ctx>();
		doc->file.LoadDefault(true, OPT_GET("Subtitle Format/ASS/Default Style Catalog")->GetString());
		int handle = ++g_next;
		g_ctx.emplace(handle, std::move(doc));
		return handle;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_snapshot(int h) {
	try {
		auto const &source = *g_ctx.at(h);
		auto snapshot = std::make_unique<Ctx>(source);
		snapshot->file.Properties = source.file.Properties;
		int id = ++g_next;
		g_ctx.emplace(id, std::move(snapshot));
		return id;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

#ifdef VELNOSUB_ABI_LUAJIT
static void set_script_video(lua_State *lua, int handle) {
	std::vector<int> times;
	std::vector<int> keys;
	int width = 0, height = 0;
	{
		std::lock_guard<std::mutex> lock(g_video_mutex);
		auto found = g_video.find(handle);
		if (found == g_video.end())
			return;
		auto const &video = *found->second;
		width = video.GetWidth();
		height = video.GetHeight();
		keys = video.GetKeyFrames();
		auto fps = video.GetFPS();
		for (int i = 0; i < video.GetFrameCount(); ++i)
			times.push_back(fps.TimeAtFrame(i));
	}
	lua_getglobal(lua, "aegisub");
	lua_createtable(lua, 0, 4);
	lua_pushinteger(lua, width);
	lua_setfield(lua, -2, "width");
	lua_pushinteger(lua, height);
	lua_setfield(lua, -2, "height");
	auto set_array = [&](const char *name, const std::vector<int> &values) {
		lua_createtable(lua, static_cast<int>(values.size()), 0);
		for (size_t i = 0; i < values.size(); ++i) {
			lua_pushinteger(lua, values[i]);
			lua_rawseti(lua, -2, static_cast<int>(i + 1));
		}
		lua_setfield(lua, -2, name);
	};
	set_array("times", times);
	set_array("keyframes", keys);
	lua_setfield(lua, -2, "__video");
	lua_pop(lua, 1);
}

static bool load_macro(lua_State *lua, const char *shim, const char *script, int video = -1) {
	agi::lua::preload_modules(lua);
	luaL_dostring(lua, "os.execute = nil; io.popen = nil");
	std::vector<agi::fs::path> includes;
	if (auto *include_dir = std::getenv("VELNOSUB_AEGIINC"))
		includes.emplace_back(utf8_path(include_dir));
	if (auto *modules = std::getenv("VELNOSUB_MODULE_DIR"))
		includes.emplace_back(utf8_path(modules));
	if (auto *user_dir = std::getenv("VELNOSUB_SCRIPT_DIR"))
		includes.emplace_back(utf8_path(user_dir));
	for (auto candidate : {"automation/include", "../automation/include"}) {
		if (agi::fs::FileExists(agi::fs::path(candidate) / "moonscript.lua"))
			includes.emplace_back(candidate);
	}
	bool has_compiler = std::any_of(includes.begin(), includes.end(), [](auto const& directory) {
		return agi::fs::FileExists(directory / "moonscript.lua");
	});
	if (has_compiler && !agi::lua::Install(lua, includes)) {
		set_err(lua_tostring(lua, -1) ? lua_tostring(lua, -1) : "Lua modülleri yüklenemedi");
		return false;
	}
	lua_newtable(lua);
	lua_pushboolean(lua, has_compiler);
	lua_setfield(lua, -2, "__native_modules");
	lua_getglobal(lua, "print");
	lua_setfield(lua, -2, "log");
	lua_setglobal(lua, "aegisub");
	set_script_video(lua, video);
	if (luaL_dostring(lua, shim) || luaL_dostring(lua, script)) {
		set_err(lua_tostring(lua, -1) ? lua_tostring(lua, -1) : "Lua betiği yüklenemedi");
		return false;
	}
	return true;
}
#endif

static int list_script_actions(const char *shim, const char *script, char *out, int size, bool filters) {
#ifdef VELNOSUB_ABI_LUAJIT
	std::unique_ptr<lua_State, decltype(&lua_close)> state(luaL_newstate(), lua_close);
	if (!state) { set_err("Lua durumu oluşturulamadı"); return -1; }
	auto *lua = state.get();
	if (!load_macro(lua, shim, script))
		return -1;
	lua_getglobal(lua, "aegisub");
	lua_getfield(lua, -1, "__macro_names");
	lua_pushboolean(lua, filters);
	if (lua_pcall(lua, 1, 1, 0) != 0) {
		set_err(lua_tostring(lua, -1) ? lua_tostring(lua, -1) : "makro listesi okunamadı");
		return -1;
	}
	size_t length = 0;
	auto *names = lua_tolstring(lua, -1, &length);
	if (!names || !out || size <= 0 || length >= static_cast<size_t>(size)) {
		set_err("makro listesi çıktı tamponuna sığmadı");
		return -1;
	}
	std::memcpy(out, names, length);
	return static_cast<int>(length);
#else
	(void)shim; (void)script; (void)out; (void)size; (void)filters;
	set_err("LuaJIT bu derlemede bulunmuyor");
	return -1;
#endif
}

int velnosub_abi_list_macros(const char *shim, const char *script, char *out, int size) {
	return list_script_actions(shim, script, out, size, false);
}

int velnosub_abi_list_filters(const char *shim, const char *script, char *out, int size) {
	return list_script_actions(shim, script, out, size, true);
}

// Makronun kısmi yazımları yalnızca geçici kopyaya uygulanır.
static int run_script_action(int h, int row, const char *shim, const char *script,
                             const char *name, const char *path, bool filter, int video = -1) {
#ifdef VELNOSUB_ABI_LUAJIT
	if (!g_ctx.count(h) || (!filter && (row < 0 || row >= static_cast<int>(g_ctx.at(h)->file.Events.size())))) {
		set_err("makro için geçerli bir altyazı satırı seç");
		return -1;
	}
	std::unique_ptr<lua_State, decltype(&lua_close)> state(luaL_newstate(), lua_close);
	if (!state) { set_err("Lua durumu oluşturulamadı"); return -1; }
	auto *lua = state.get();
	if (!load_macro(lua, shim, script, video))
		return -1;
	int copy = velnosub_abi_snapshot(h);
	if (copy < 0)
		return -1;
	lua_getglobal(lua, "aegisub");
	lua_getfield(lua, -1, filter ? "__run_filter" : "__run_on_handle");
	lua_pushinteger(lua, copy);
	lua_pushstring(lua, path);
	lua_pushstring(lua, name);
	if (!filter) lua_pushinteger(lua, row + 1);
	if (lua_pcall(lua, filter ? 3 : 4, 0, 0) != 0) {
		set_err(lua_tostring(lua, -1) ? lua_tostring(lua, -1) : "makro başarısız");
		g_ctx.erase(copy);
		return -1;
	}
	return copy;
#else
	(void)h; (void)row; (void)shim; (void)script; (void)name; (void)path; (void)filter; (void)video;
	set_err("LuaJIT bu derlemede bulunmuyor");
	return -1;
#endif
}

int velnosub_abi_run_macro(int h, int row, const char *shim, const char *script,
                          const char *name, const char *path) {
	return run_script_action(h, row, shim, script, name, path, false);
}

int velnosub_abi_run_filter(int h, const char *shim, const char *script,
                           const char *name, const char *path) {
	return run_script_action(h, -1, shim, script, name, path, true);
}

int velnosub_abi_run_script(int h, int row, const char *shim, const char *script,
                           const char *name, const char *path, int video, int filter) {
	return run_script_action(h, row, shim, script, name, path, filter != 0, video);
}

int velnosub_abi_dialog_count(int h);
int velnosub_abi_dialog_close(int h);

#ifdef VELNOSUB_ABI_LUAJIT
struct InteractiveScript {
	std::unique_ptr<lua_State, decltype(&lua_close)> state{luaL_newstate(), lua_close};
	lua_State *thread = nullptr;
	int document = -1;
	int dialog = -1;

	~InteractiveScript() {
		if (dialog >= 0)
			velnosub_abi_dialog_close(dialog);
		if (document >= 0)
			g_ctx.erase(document);
	}
};

static auto &interactive_scripts() {
	static std::map<int, std::unique_ptr<InteractiveScript>> sessions;
	return sessions;
}

// Returns 0 with a committed snapshot, 1 with a live dialog, or -1 on error.
static int resume_interactive(InteractiveScript &run, int args, int *result) {
	int status = lua_resume(run.thread, args);
	if (status == 0) {
		*result = std::exchange(run.document, -1);
		return 0;
	}
	if (status == LUA_YIELD && lua_gettop(run.thread) == 1 && lua_type(run.thread, 1) == LUA_TNUMBER) {
		int dialog = static_cast<int>(lua_tointeger(run.thread, 1));
		if (velnosub_abi_dialog_count(dialog) > 0) {
			run.dialog = dialog;
			*result = dialog;
			return 1;
		}
	}
	set_err(status == LUA_YIELD ? "Lua geçerli bir form döndürmedi"
		: lua_tostring(run.thread, -1) ? lua_tostring(run.thread, -1) : "makro başarısız");
	return -1;
}
#endif

int velnosub_abi_macro_start(int h, int row, const char *shim, const char *script,
                            const char *name, const char *path, int video, int *token, int *result) {
#ifdef VELNOSUB_ABI_LUAJIT
	if (!token || !result || !g_ctx.count(h) || row < 0 ||
	    row >= static_cast<int>(g_ctx.at(h)->file.Events.size())) {
		set_err("makro için geçerli bir altyazı satırı seç");
		return -1;
	}
	auto run = std::make_unique<InteractiveScript>();
	auto *state = run->state.get();
	if (!state || !load_macro(state, shim, script, video)) {
		if (!state) set_err("Lua durumu oluşturulamadı");
		return -1;
	}
	run->document = velnosub_abi_snapshot(h);
	if (run->document < 0)
		return -1;
	run->thread = lua_newthread(state);
	auto *lua = run->thread;
	lua_getglobal(lua, "aegisub");
	lua_pushboolean(lua, 1);
	lua_setfield(lua, -2, "__interactive");
	lua_getfield(lua, -1, "__run_on_handle");
	lua_remove(lua, -2);
	lua_pushinteger(lua, run->document);
	lua_pushstring(lua, path);
	lua_pushstring(lua, name);
	lua_pushinteger(lua, row + 1);
	int status = resume_interactive(*run, 4, result);
	if (status == 1) {
		*token = run->document;
		interactive_scripts().emplace(*token, std::move(run));
	}
	return status;
#else
	(void)h; (void)row; (void)shim; (void)script; (void)name; (void)path; (void)video;
	(void)token; (void)result;
	set_err("LuaJIT bu derlemede bulunmuyor");
	return -1;
#endif
}

int velnosub_abi_macro_continue(int token, int button, int *result) {
#ifdef VELNOSUB_ABI_LUAJIT
	auto found = interactive_scripts().find(token);
	if (found == interactive_scripts().end() || !result) {
		set_err("bekleyen makro bulunamadı");
		return -1;
	}
	auto &run = *found->second;
	int old_dialog = std::exchange(run.dialog, -1);
	lua_settop(run.thread, 0);
	lua_pushinteger(run.thread, button + 1);
	int status = resume_interactive(run, 1, result);
	velnosub_abi_dialog_close(old_dialog);
	if (status != 1)
		interactive_scripts().erase(found);
	return status;
#else
	(void)token; (void)button; (void)result;
	set_err("LuaJIT bu derlemede bulunmuyor");
	return -1;
#endif
}

void velnosub_abi_macro_abort(int token) {
#ifdef VELNOSUB_ABI_LUAJIT
	interactive_scripts().erase(token);
#else
	(void)token;
#endif
}

int velnosub_abi_duplicate_line(int h, int idx) {
	try {
		if (velnosub_core_duplicate_line(g_ctx.at(h)->file, idx) == 0)
			return 0;
		set_err("satır dışında indeks: " + std::to_string(idx));
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_event_count(int h) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	return static_cast<int>(g_ctx.at(h)->file.Events.size());
}

int velnosub_abi_style_count(int h) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	return static_cast<int>(
		std::distance(g_ctx.at(h)->file.Styles.begin(), g_ctx.at(h)->file.Styles.end()));
}

int velnosub_abi_edit_first(int h, const char *text) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	Ctx &c = *g_ctx.at(h);
	if (c.file.Events.empty()) { set_err("event boş"); return -1; }
	try {
		// P5.3: flyweight yazımı core.so vekilinden (bkz. velnosub_core_edit.cpp)
		if (velnosub_core_edit_first_text(c.file, text) != 0) {
			set_err("event boş");
			return -1;
		}
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_save(int h, const char *out_path) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	try {
		auto const out = utf8_path(out_path);
		const SubtitleFormat *writer = SubtitleFormat::GetWriter(out);
		if (!writer) { set_err("yazıcı bulunamadı: " + std::string(out_path)); return -1; }
		// Aegisub gibi: art arda kayıtlarda kullanılmayan ek veriler dosyadan düşer.
		g_ctx.at(h)->file.CleanExtradata();
		writer->WriteFile(&g_ctx.at(h)->file, out, agi::vfr::Framerate(), "utf-8");
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_reload_count(int h, const char *out_path) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	try {
		AssFile reloaded;
		g_ctx.at(h)->reader->ReadFile(&reloaded, utf8_path(out_path),
		                              agi::vfr::Framerate(), "utf-8");
		return static_cast<int>(reloaded.Events.size());
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

using ReadRow = void (*)(void *, const char *, const char *, const char *,
                         const char *, const char *, const char *, int, int, int, int, int, int);
int velnosub_abi_read_rows(int h, void *data, ReadRow callback) {
	try {
		auto const &events = g_ctx.at(h)->file.Events;
		for (auto const &row : events) {
			auto start = row.Start.GetAssFormatted();
			auto end = row.End.GetAssFormatted();
			callback(data, start.c_str(), end.c_str(), row.Text.get().c_str(),
			         row.Style.get().c_str(), row.Actor.get().c_str(), row.Effect.get().c_str(),
			         row.Comment, row.Layer, row.Margin[0], row.Margin[1], row.Margin[2], row.Id);
		}
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_line_text(int h, int idx, char *buf, int buflen) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!buf || buflen <= 0) { set_err("boş tampon"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx >= static_cast<int>(c.file.Events.size())) {
			set_err("satır dışında indeks: " + std::to_string(idx));
			return -1;
		}
		std::string const t = std::next(c.file.Events.begin(), idx)->Text;
		int const n = static_cast<int>(t.size());
		int const m = (buflen - 1) < n ? (buflen - 1) : n;
		std::memcpy(buf, t.data(), static_cast<size_t>(m));
		buf[m] = '\0';
		return n; // tam uzunluk; kısa tamponla işi tekrar çağırabilirsin
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_line_meta(int h, int idx, char *buf, int buflen) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!buf || buflen <= 0) { set_err("boş tampon"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx >= static_cast<int>(c.file.Events.size())) {
			set_err("satır dışında indeks: " + std::to_string(idx));
			return -1;
		}
		AssDialogue const& d = *std::next(c.file.Events.begin(), idx);
		// P5.3: aegisub satır sınıfı + yorum bayrağı — "class|comment"
		// (upstream scriptler class=="dialogue" + comment alanına bakar;
		// ABI olay kolları yalnız Dialogue satırı tuttukları için sınıf
		// hep "dialogue" döner; Comment olayı comment=1)
		// P5 dilim 4: karaskel hattı alanları — upstream LuaDialogueToLua
		// kardeşliği (auto4_lua_assfile.cpp 164-182): layer/style/actor/
		// effect/margin_l/r/t(b=t tek slot Margin[2]) kanalları eklendi
		std::string const t =
			"dialogue|" + std::string(d.Comment ? "1" : "0")
			+ "|" + std::to_string(d.Layer)
			+ "|" + d.Style.get() + "|" + d.Actor.get() + "|" + d.Effect.get()
			+ "|" + std::to_string(d.Margin[0])
			+ "|" + std::to_string(d.Margin[1])
			+ "|" + std::to_string(d.Margin[2]);
		int const n = static_cast<int>(t.size());
		int const m = (buflen - 1) < n ? (buflen - 1) : n;
		std::memcpy(buf, t.data(), static_cast<size_t>(m));
		buf[m] = '\0';
		return n;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_line_times(int h, int idx, char *buf, int buflen) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!buf || buflen <= 0) { set_err("boş tampon"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx >= static_cast<int>(c.file.Events.size())) {
			set_err("satır dışında indeks: " + std::to_string(idx));
			return -1;
		}
		AssDialogue const& d = *std::next(c.file.Events.begin(), idx);
		std::string const t = d.Start.GetAssFormatted() + " / " + d.End.GetAssFormatted();
		int const n = static_cast<int>(t.size());
		int const m = (buflen - 1) < n ? (buflen - 1) : n;
		std::memcpy(buf, t.data(), static_cast<size_t>(m));
		buf[m] = '\0';
		return n;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// P5.2 dilim: satır zaman yazımı (ms) — aegisub satır alanı yazısı
// (start_time/end_time). idx 0-taban; ms_bas/ms_son tamsayı.
int velnosub_abi_line_times_set(int h, int idx, long long ms_bas, long long ms_son) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx >= static_cast<int>(c.file.Events.size())) {
			set_err("satır dışında indeks: " + std::to_string(idx));
			return -1;
		}
		if (velnosub_core_set_line_times(c.file, idx, ms_bas, ms_son) != 0) {
			set_err("satır dışında indeks: " + std::to_string(idx));
			return -1;
		}
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_edit_line(int h, int idx, const char *text) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!text) { set_err("boş metin"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx >= static_cast<int>(c.file.Events.size())) {
			set_err("satır dışında indeks: " + std::to_string(idx));
			return -1;
		}
		// P5.3: flyweight Text yazımı core.so vekilinden (fabrika tekili
		// DSO'ya göre bölünüyor; abi.so'dan doğrudan atama yığını bozuyor)
		if (velnosub_core_edit_line_text(c.file, idx, text) != 0) {
			set_err("satır dışında indeks: " + std::to_string(idx));
			return -1;
		}
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

static AssDialogue const& karaoke_line(AssFile const& file, int row) {
	if (row < 0 || static_cast<size_t>(row) >= file.Events.size())
		throw std::runtime_error("karaoke satırı bulunamadı");
	auto const& line = *std::next(file.Events.begin(), row);
	if (line.Comment || line.End <= line.Start)
		throw std::runtime_error("karaoke için pozitif süreli bir diyalog satırı seç");
	return line;
}

int velnosub_abi_karaoke_read(int h, int row, char *out, int capacity) {
	try {
		AssKaraoke karaoke(&karaoke_line(g_ctx.at(h)->file, row));
		std::string data;
		for (auto const& syllable : karaoke) {
			data += std::to_string(syllable.start_time) + '\t';
			data += std::to_string(syllable.duration) + '\t';
			auto text = syllable.text;
			std::replace(text.begin(), text.end(), '\n', ' ');
			std::replace(text.begin(), text.end(), '\r', ' ');
			data += text + '\n';
		}
		if (out && capacity > 0) {
			auto copied = std::min(data.size(), static_cast<size_t>(capacity - 1));
			std::memcpy(out, data.data(), copied);
			out[copied] = '\0';
		}
		return static_cast<int>(data.size());
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_karaoke_edit(int h, int row, int operation, int index, int value) {
	try {
		auto &file = g_ctx.at(h)->file;
		AssKaraoke karaoke(&karaoke_line(file, row), operation == 0);
		if (operation != 0) {
			if (index < 0 || static_cast<size_t>(index) >= karaoke.size())
				throw std::runtime_error("hece bulunamadı");
			auto selected = karaoke.begin() + index;
			switch (operation) {
				case 1:
					if (value <= 0 || static_cast<size_t>(value) >= selected->text.size() ||
					    (static_cast<unsigned char>(selected->text[value]) & 0xc0) == 0x80)
						throw std::runtime_error("hece ayırma konumu geçersiz");
					karaoke.AddSplit(index, value);
					break;
				case 2:
					if (index == 0) throw std::runtime_error("ilk hece birleştirilemez");
					karaoke.RemoveSplit(index);
					break;
				case 3:
					if (index == 0 || value < (selected - 1)->start_time ||
					    value > selected->start_time + selected->duration)
						throw std::runtime_error("hece sınırı geçersiz");
					karaoke.SetStartTime(index, value);
					break;
				default:
					throw std::runtime_error("karaoke işlemi geçersiz");
			}
		}
		return velnosub_core_edit_line_text(file, row, karaoke.GetText().c_str());
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_kanji_match(int h, int row, int offset, const char *destination,
                            int *source_length, int *destination_length) {
	try {
		if (offset < 0 || !destination || !source_length || !destination_length)
			throw std::runtime_error("eşleştirme girdisi geçersiz");
		AssKaraoke karaoke(&karaoke_line(g_ctx.at(h)->file, row));
		if (static_cast<size_t>(offset) > karaoke.size())
			throw std::runtime_error("eşleştirilecek hece bulunamadı");
		std::vector<std::string> source;
		for (auto it = karaoke.begin() + offset; it != karaoke.end(); ++it)
			source.push_back(it->text);
		static auto const locale = boost::locale::generator().generate("ja_JP.UTF-8");
		auto match = agi::auto_match_karaoke(source, destination, locale);
		*source_length = static_cast<int>(match.source_length);
		*destination_length = static_cast<int>(match.destination_length);
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// ---- P4.5 omurgası: stil kolu (alan dizgesi + ölçü/ad düzenleme) -------

// alan dizgesi ('|' ile ayrılmış 13 hane):
// 0 ad, 1 font, 2 boyut, 3-6 renkler ana/ikincil/kontur/gölge (ASS biçimi),
// 7 biçim baytları "kalın,italik,altçizgi,üstçizgi", 8 hiza,
// 9 kenarlar "B,G,D", 10 kodlama, 11 "ölçekx,ölçeks,haraba,açı",
// 12 "kenarstili,konturgenis, gölgegenis"
static std::string stil_dizgesi(AssStyle const& s) {
	auto ik = [](bool b) { return b ? "1" : "0"; };
	return s.name + "|" + s.font + "|" + std::to_string(s.fontsize)
	     + "|" + s.primary.GetAssStyleFormatted()
	     + "|" + s.secondary.GetAssStyleFormatted()
	     + "|" + s.outline.GetAssStyleFormatted()
	     + "|" + s.shadow.GetAssStyleFormatted()
	     + "|" + ik(s.bold) + "," + ik(s.italic) + "," + ik(s.underline)
	     + "," + ik(s.strikeout)
	     + "|" + std::to_string(s.alignment)
	     + "|" + std::to_string(s.Margin[0]) + "," + std::to_string(s.Margin[1])
	     + "," + std::to_string(s.Margin[2])
	     + "|" + std::to_string(s.encoding)
	     + "|" + std::to_string(s.scalex) + "," + std::to_string(s.scaley)
	     + "," + std::to_string(s.spacing) + "," + std::to_string(s.angle)
	     + "|" + std::to_string(s.borderstyle) + ","
	     + std::to_string(s.outline_w) + "," + std::to_string(s.shadow_w);
}

// P5.2 devam: satır ekleme/silme — aegisub macro pump'ının insert_line/
// delete_line çağrıları için. idx ABI kolunda 0-taban; insert düğümü idx
// konumunun önüne koyar (idx == adet ise sona). Zamanlar ASS dizgesi.
// (flyweight mutasyonları core.so vekilinde — bkz. velnosub_core_edit.cpp)
int velnosub_abi_line_insert(int h, int idx, const char *metin, const char *bas,
                             const char *son, const char *stil) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!metin) { set_err("boş metin"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx > static_cast<int>(c.file.Events.size())) {
			set_err("ekleme indeksi dışarıda: " + std::to_string(idx));
			return -1;
		}
		if (velnosub_core_insert_line(c.file, idx, metin, bas, son, stil) != 0) {
			set_err("ekleme indeksi dışarıda: " + std::to_string(idx));
			return -1;
		}
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_line_delete(int h, int idx) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx >= static_cast<int>(c.file.Events.size())) {
			set_err("satır dışında indeks: " + std::to_string(idx));
			return -1;
		}
		if (velnosub_core_delete_line(c.file, idx) != 0) {
			set_err("satır dışında indeks: " + std::to_string(idx));
			return -1;
		}
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// P5.4 gece dilimi: satır meta yazımı — stil/oyuncu/etki/yorum/katman.
// NULL dizge = alan dokunulmaz; yorum/katman -1 = dokunulmaz.
int velnosub_abi_line_meta_set(int h, int idx, const char *stil,
                               const char *aktor, const char *etki,
                               int yorum, int katman) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx >= static_cast<int>(c.file.Events.size())) {
			set_err("satır dışında indeks: " + std::to_string(idx));
			return -1;
		}
		if (velnosub_core_set_line_meta(c.file, idx, stil, aktor, etki,
		                                yorum, katman) != 0) {
			set_err("satır dışında indeks: " + std::to_string(idx));
			return -1;
		}
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_line_margins(int h, int idx, int left, int right, int vertical) {
	try {
		auto &events = g_ctx.at(h)->file.Events;
		if (idx < 0 || idx >= static_cast<int>(events.size()))
			return -1;
		auto &line = *std::next(events.begin(), idx);
		if (left >= 0) line.Margin[0] = left;
		if (right >= 0) line.Margin[1] = right;
		if (vertical >= 0) line.Margin[2] = vertical;
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// P4.6 dilim 1: libass önizleme kolü — tutamaç başına şarıtlı ASS_Renderer.
// AssStyle::GetEntryData/AssDialogue::GetEntryData okuma-kolu (fabrika
// dokunmuyor) — abi.so'dan çağrılabilir. Font: pkg'taki blob (ask..., fontconfig
// cihazda yok: ASS_FONTPROVIDER_NONE + ass_add_font; P2.3 düzendır).
struct RCtx {
	ASS_Library *lib = nullptr;
	ASS_Renderer *ren = nullptr;
	ASS_Track *track = nullptr;
	int gen = 0;
	int yuk = 0;
};

static std::map<int, RCtx> g_r;

static void r_close(RCtx &r) {
	if (r.track) ass_free_track(r.track);
	if (r.ren) ::ass_renderer_done(r.ren);
	if (r.lib) ::ass_library_done(r.lib);
	r = RCtx{};
}

// ASS serileştirme: script info (PlayRes dahil), stiller ve istenirse yalnız
// tek olay. Önizleme ile satır render'ı aynı başlığı kullanır; PlayRes yoksa
// libass 384x288 varsayar (Aegisub GetResolution ile aynı).
static std::string ass_seri(Ctx const& c, int sadece_idx) {
	std::string ser = "[Script Info]\n";
	for (auto const& info : c.file.Info)
		ser += info.GetEntryData() + "\n";
	if (c.file.GetScriptInfo("ScriptType").empty())
		ser += "ScriptType: v4.00+\n";
	ser += "\n[V4+ Styles]\n";
	for (auto const& st : c.file.Styles)
		ser += st.GetEntryData() + "\n";
	ser += "\n[Events]\n";
	int i = 0;
	for (auto const& ev : c.file.Events) {
		if (sadece_idx < 0 || i == sadece_idx)
			ser += ev.GetEntryData() + "\n";
		++i;
	}
	return ser;
}

static int kare_yaz(RCtx &r, ASS_Track *track, int ms,
                    unsigned char *buf, int n);

// Geçici typeset önizlemesi: yalnız bir olay, metin alanı değiştirilmiş.
// `GetEntryData` öneki 9. virgülden sonra biter (Layer..Effect); metin
// alanındaki virgüller korunur.
static std::string satir_metin_verisi(AssDialogue const& ev, std::string metin) {
	std::string s = ev.GetEntryData();
	size_t p = 0;
	int virgul = 0;
	for (size_t i = 0; i < s.size(); ++i) {
		if (s[i] == ',' && ++virgul == 9) {
			p = i + 1;
			break;
		}
	}
	metin.erase(std::remove(metin.begin(), metin.end(), '\n'), metin.end());
	metin.erase(std::remove(metin.begin(), metin.end(), '\r'), metin.end());
	if (!p) return s;
	return s.substr(0, p) + metin;
}

static std::string ass_seri_metin(Ctx const& c, int idx, std::string const& metin) {
	std::string ser = "[Script Info]\n";
	for (auto const& info : c.file.Info)
		ser += info.GetEntryData() + "\n";
	if (c.file.GetScriptInfo("ScriptType").empty())
		ser += "ScriptType: v4.00+\n";
	ser += "\n[V4+ Styles]\n";
	for (auto const& st : c.file.Styles)
		ser += st.GetEntryData() + "\n";
	ser += "\n[Events]\n";
	int i = 0;
	for (auto const& ev : c.file.Events) {
		if (i == idx)
			ser += satir_metin_verisi(ev, metin) + "\n";
		++i;
	}
	return ser;
}

// Hazır olay serisini geçici bir libass track'ine verip kareye yaz.
static int seri_kare_yaz(RCtx &r, std::string const& ser, int ms,
                         unsigned char *buf, int n) {
	ASS_Track *t = ::ass_new_track(r.lib);
	if (!t) {
		set_err("ass_new_track bitti boş");
		return -1;
	}
	::ass_process_data(t, ser.data(), static_cast<int>(ser.size()));
	if (t->n_events <= 0) {
		::ass_free_track(t);
		set_err("libass geçici olay listesi boş");
		return -1;
	}
	int son = kare_yaz(r, t, ms, buf, n);
	::ass_free_track(t);
	return son;
}


int velnosub_abi_render_open(int h, int gen, int yuk, const char *yol_font,
                             const char *aile_font) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (g_r.count(h)) r_close(g_r.at(h)); // yeniden açık: önceki şartı yumlat
	if (gen <= 0 || gen > 4096 || yuk <= 0 || yuk > 4096) {
		set_err("render çerçeve ölçüleri aralık dışı");
		return -1;
	}
	try {
		RCtx &r = g_r[h];
		r.gen = gen;
		r.yuk = yuk;
		r.lib = ::ass_library_init();
		if (!r.lib) {
			r_close(r);
			set_err("ass_library_init bitti boş");
			return -1;
		}
		if (yol_font && *yol_font) {
			std::string fdata = read_all(yol_font);
			if (fdata.empty()) {
				r_close(r);
				set_err("font dosyası okunamadı: " + std::string(yol_font));
				return -1;
			}
			::ass_add_font(r.lib, aile_font && *aile_font ? aile_font : "Default",
			               fdata.data(), static_cast<int>(fdata.size()));
		}
		// bellekten seri: durum (düzenlemeler) birebir taşınır; PlayRes dahil
		Ctx &c = *g_ctx.at(h);
#ifdef __ANDROID__
		::ass_set_fonts_dir(r.lib, "/system/fonts");
#endif
		for (auto const &attachment : c.file.Attachments) {
			if (attachment.Group() != AssEntryGroup::FONT)
				continue;
			auto const &raw = attachment.GetEntryData();
			auto header = raw.find('\n');
			if (header == std::string::npos || header + 1 == raw.size())
				continue;
			auto bytes = agi::ass::UUDecode(raw.data() + header + 1, raw.data() + raw.size());
			if (!bytes.empty() && bytes.size() <= static_cast<size_t>(INT32_MAX))
				::ass_add_font(r.lib, attachment.GetFileName().c_str(), bytes.data(), static_cast<int>(bytes.size()));
		}
		std::string ser = ass_seri(c, -1);
		r.track = ::ass_new_track(r.lib);
		::ass_process_data(r.track, ser.data(), static_cast<int>(ser.size()));
		if (r.track->n_events <= 0) {
			r_close(r);
			set_err("libass olay listesi boş");
			return -1;
		}
		r.ren = ::ass_renderer_init(r.lib);
		if (!r.ren) {
			r_close(r);
			set_err("ass_renderer_init bitti boş");
			return -1;
		}
		::ass_set_frame_size(r.ren, r.gen, r.yuk);
#ifdef _WIN32
		// Windows: sistemde kurulu yazı tipleri (DirectWrite/fontconfig) kullanılır;
		// yol_font yalnızca bulunamayan aileler için yedek. Sağlayıcı yokken tüm
		// aileler tek bir yedek yazı tipine düşüyor, altyazı yanlış görünüyordu.
		::ass_set_fonts(r.ren, yol_font && *yol_font ? yol_font : nullptr,
		                nullptr, ASS_FONTPROVIDER_AUTODETECT, nullptr, 1);
#else
		// Android ve CI/Linux: sistem yazı tipi sağlayıcısı yok; çıktı belirleyici kalsın.
		::ass_set_fonts(r.ren, yol_font && *yol_font ? yol_font : nullptr,
		                nullptr, ASS_FONTPROVIDER_NONE, nullptr, 1);
#endif
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// Kare deposine dizgi alfa kompoziti yaz; glyph etki sayısını döndürür.
static int kare_yaz(RCtx &r, ASS_Track *track, int ms, unsigned char *buf, int n) {
	if (!buf) { set_err("boş kare depositi"); return -1; }
	if (n != r.gen * r.yuk * 4) {
		set_err("kare depositi boyu " + std::to_string(n) + " != "
		        + std::to_string(r.gen * r.yuk * 4));
		return -1;
	}
	int change = 0;
	ASS_Image *imgs = ::ass_render_frame(r.ren, track, ms, &change);
	// P4.6 dilim 2: kare DİZGİ alfa tutar (bayt sırası R,G,B,A; zemin
	// alfa 0) — egui video üstüne gerçek saydamlayış işlemiyle biner.
	// over kompozit (dizgi alfa): out_a = sa + da*(255-sa)/255,
	// out_rgb = (src*sa + dst*da*(255-sa)/255)/out_a. [AB9] glyph sayacı
	// etki koşuluna bağlı olduğu için sayı birebir kalır.
	std::memset(buf, 0, static_cast<size_t>(n));
	unsigned long glyphs = 0;
	for (ASS_Image *img = imgs; img; img = img->next) {
		if (!img->bitmap || img->w <= 0 || img->h <= 0) continue;
		// libass: ASS_Image.color = 0xRRGGBBAA; AA = 0 tam opak, 255 tam saydam.
		// (Önceden 0xAARRGGBB sanılıyordu: beyaz dolgu görünmez, yeşil kırmızı çıkıyordu.)
		uint32_t color = img->color;
		unsigned kr = (color >> 24) & 0xFF;
		unsigned kg = (color >> 16) & 0xFF;
		unsigned kb = (color >> 8) & 0xFF;
		unsigned alfa = color & 0xFF;
		for (int yy = 0; yy < img->h; ++yy) {
			int py = img->dst_y + yy;
			if (py < 0 || py >= r.yuk) continue;
			unsigned char const *row = img->bitmap + yy * img->stride;
			for (int xx = 0; xx < img->w; ++xx) {
				int px = img->dst_x + xx;
				if (px < 0 || px >= r.gen) continue;
				unsigned etki = row[xx] * (255u - alfa) / 255u;
				if (!etki) continue;
				++glyphs;
				unsigned char *dst = buf + (static_cast<size_t>(py) * r.gen + px) * 4;
				unsigned dr = dst[0], dg = dst[1], db = dst[2], da = dst[3];
				unsigned w1 = da * (255u - etki) / 255u;
				unsigned oa = etki + w1;
				dr = (kr * etki + dr * w1) / oa;
				dg = (kg * etki + dg * w1) / oa;
				db = (kb * etki + db * w1) / oa;
				dst[0] = static_cast<unsigned char>(dr);
				dst[1] = static_cast<unsigned char>(dg);
				dst[2] = static_cast<unsigned char>(db);
				dst[3] = static_cast<unsigned char>(oa);
			}
		}
	}
	return static_cast<int>(glyphs);
}

// ms içinde tüm olayları çiz; RGBA sekizli (r,g,b,ALFA), zemin alfa 0.
int velnosub_abi_render_frame(int h, int ms, unsigned char *buf, int n) {
	if (!g_r.count(h)) { set_err("tanımsız render tutamaç"); return -1; }
	RCtx &r = g_r.at(h);
	return kare_yaz(r, r.track, ms, buf, n);
}

// Yalnız idx olayını çiz — typesetting önizlemesi. Aynı renderer/font/ölçü
// ve aynı başlık serileştirmesi kullanılır; tam kare önizlemesiyle hizalıdır.
int velnosub_abi_render_line(int h, int idx, int ms, unsigned char *buf, int n) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!g_r.count(h)) { set_err("tanımsız render tutamaç"); return -1; }
	Ctx &c = *g_ctx.at(h);
	RCtx &r = g_r.at(h);
	if (idx < 0 || idx >= static_cast<int>(c.file.Events.size())) {
		set_err("satır dışında indeks: " + std::to_string(idx));
		return -1;
	}
	if (ms < 0) { set_err("negatif zaman"); return -1; }
	try {
		return seri_kare_yaz(r, ass_seri(c, idx), ms, buf, n);
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// Metin alanı geçici olarak değiştirilmiş tek olayı çiz — clip/vektör/XY
// önizlemesi. Kalıcı dosya metni değişmez; commit UI'da bırakınca yapılır.
int velnosub_abi_render_line_metin(int h, int idx, const char *metin, int ms,
                                   unsigned char *buf, int n) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!g_r.count(h)) { set_err("tanımsız render tutamaç"); return -1; }
	Ctx &c = *g_ctx.at(h);
	RCtx &r = g_r.at(h);
	if (idx < 0 || idx >= static_cast<int>(c.file.Events.size())) {
		set_err("satır dışında indeks: " + std::to_string(idx));
		return -1;
	}
	if (ms < 0) { set_err("negatif zaman"); return -1; }
	if (!metin) { set_err("boş geçici metin"); return -1; }
	try {
		std::string ser = ass_seri_metin(c, idx, metin);
		return seri_kare_yaz(r, ser, ms, buf, n);
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_render_close(int h) {
	if (!g_r.count(h)) { set_err("tanımsız render tutamaç"); return -1; }
	r_close(g_r.at(h));
	g_r.erase(h);
	return 0;
}

// ASS koordinat uzayı: PlayResX/Y; eksikse Aegisub/libass uyumlu
// 384x288 (veya tek eksenden türetilen) varsayım. UI video yoksa 640x480
// kullanabilir; render hattı bu boyutu izler.
int velnosub_abi_script_size(int h, int *out_w, int *out_h) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!out_w || !out_h) { set_err("boş boyut çıktısı"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		int w = 0, hh = 0;
		c.file.GetResolution(w, hh);
		*out_w = w;
		*out_h = hh;
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_resample(int h, int width, int height, int aspect_mode) {
	if (!g_ctx.count(h) || width < 1 || height < 1 || width > 16384 ||
	    height > 16384 || aspect_mode < 0 || aspect_mode > 2) {
		set_err("geçersiz çözünürlük veya en-boy oranı kipi");
		return -1;
	}
	try {
		auto &file = g_ctx.at(h)->file;
		ResampleSettings settings{};
		file.GetResolution(settings.source_x, settings.source_y);
		if (settings.source_x < 1 || settings.source_y < 1) {
			set_err("kaynak çözünürlüğü geçersiz");
			return -1;
		}
		settings.dest_x = width;
		settings.dest_y = height;
		settings.ar_mode = static_cast<ResampleARMode>(aspect_mode);
		settings.source_matrix = settings.dest_matrix = MatrixFromString(file.GetScriptInfo("YCbCr Matrix"));
		ResampleResolution(&file, settings);
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_catalog_store(int h, int index, const char *path) {
	if (!path || !*path) { set_err("stil deposu yolu yok"); return -1; }
	try {
		auto const& styles = g_ctx.at(h)->file.Styles;
		if (index < 0 || static_cast<size_t>(index) >= styles.size())
			throw std::runtime_error("kaydedilecek stil bulunamadı");
		auto const& source = *std::next(styles.begin(), index);
		AssStyleStorage catalog;
		catalog.Load(utf8_path(path));
		if (auto existing = catalog.GetStyle(source.name))
			*existing = source;
		else
			catalog.push_back(std::make_unique<AssStyle>(source));
		catalog.Save();
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_catalog_import(int h, const char *path) {
	if (!path || !*path) { set_err("stil deposu yolu yok"); return -1; }
	try {
		auto &file = g_ctx.at(h)->file;
		AssStyleStorage catalog;
		catalog.Load(utf8_path(path));
		if (catalog.size() == 0)
			throw std::runtime_error("depoda okunabilir stil bulunamadı");
		catalog.ReplaceIntoFile(file);
		file.Commit("import styles", AssFile::COMMIT_STYLES);
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_style_of(int h, int idx, char *buf, int buflen) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!buf || buflen <= 0) { set_err("boş tampon"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx >= static_cast<int>(c.file.Styles.size())) {
			set_err("stil dışında indeks: " + std::to_string(idx));
			return -1;
		}
		std::string const t = stil_dizgesi(*std::next(c.file.Styles.begin(), idx));
		int const n = static_cast<int>(t.size());
		int const m = (buflen - 1) < n ? (buflen - 1) : n;
		std::memcpy(buf, t.data(), static_cast<size_t>(m));
		buf[m] = '\0';
		return n;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_style_edit_size(int h, int idx, double size) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (size < 2.0 || size > 9999.0) { set_err("stil boyutu dışında"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx >= static_cast<int>(c.file.Styles.size())) {
			set_err("stil dışında indeks: " + std::to_string(idx));
			return -1;
		}
		AssStyle &s = *std::next(c.file.Styles.begin(), idx);
		s.fontsize = size;
		s.UpdateData();
		c.file.Commit("velnosub abi", AssFile::COMMIT_STYLES);
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_style_edit_name(int h, int idx, const char *name) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!name || !*name) { set_err("stil adı boş"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx >= static_cast<int>(c.file.Styles.size())) {
			set_err("stil dışında indeks: " + std::to_string(idx));
			return -1;
		}
		AssStyle &s = *std::next(c.file.Styles.begin(), idx);
		s.name = name;
		s.UpdateData();
		c.file.Commit("velnosub abi", AssFile::COMMIT_STYLES);
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// ---- P4.5 devam: tam stil yazma (style_of dizgesinin geri döngüsü) -----

// "&HAABBGGRR&" | "&HAABBGGRR" | "aabbggrr" → agi::Color (public alan dolu)
static bool ass_renk_ayikla(std::string metin, agi::Color &renk) {
	if (!metin.empty() && (metin.front() == '&')) metin.erase(0, 1);
	if (!metin.empty() && (metin.back() == '&')) metin.pop_back();
	if (!metin.empty() && (metin.front() == 'H' || metin.front() == 'h'))
		metin.erase(0, 1);
	if (metin.size() != 8) return false;
	unsigned long deger;
	try {
		deger = std::stoul(metin, nullptr, 16);
	} catch (std::exception const&) {
		return false;
	}
	renk.a = (unsigned char)((deger >> 24) & 0xFF);
	renk.b = (unsigned char)((deger >> 16) & 0xFF);
	renk.g = (unsigned char)((deger >> 8) & 0xFF);
	renk.r = (unsigned char)(deger & 0xFF);
	return true;
}

// "0,0,0,0" → dört bool (kalın, italik, altçizgi, üstçizgi)
static bool bi_coz(std::string const& metin, bool &b, bool &i, bool &u, bool &s) {
	size_t p1 = metin.find(',');
	if (p1 == std::string::npos) return false;
	size_t p2 = metin.find(',', p1 + 1);
	if (p2 == std::string::npos) return false;
	size_t p3 = metin.find(',', p2 + 1);
	if (p3 == std::string::npos) return false;
	auto bir = [](std::string k) { return k == "1"; };
	b = bir(metin.substr(0, p1));
	i = bir(metin.substr(p1 + 1, p2 - p1 - 1));
	u = bir(metin.substr(p2 + 1, p3 - p2 - 1));
	s = bir(metin.substr(p3 + 1));
	return true;
}

int velnosub_abi_style_write(int h, int idx, const char *dizge) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!dizge || !*dizge) { set_err("boş stil dizgesi"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		if (idx < 0 || idx >= static_cast<int>(c.file.Styles.size())) {
			set_err("stil dışında indeks: " + std::to_string(idx));
			return -1;
		}
		std::string const metin(dizge);
		std::vector<std::string> hucre;
		size_t bas = 0;
		while (true) {
			size_t son = metin.find('|', bas);
			hucre.push_back(metin.substr(
				bas, son == std::string::npos ? std::string::npos : son - bas));
			if (son == std::string::npos) break;
			bas = son + 1;
		}
		if (hucre.size() != 13) {
			set_err("stil dizgesi 13 hanede değil: " + std::to_string(hucre.size()));
			return -1;
		}
		// TÜM alanlar çözülmeden hiçbir alan yazılmaz (yarım durum yok)
		if (hucre[0].empty() || hucre[1].empty()) {
			set_err("stil adı/font boş");
			return -1;
		}
		double boyut;
		try {
			boyut = std::stod(hucre[2]);
		} catch (std::exception const&) {
			set_err("stil boyut sayısı değil: " + hucre[2]);
			return -1;
		}
		if (boyut < 2.0 || boyut > 9999.0) {
			set_err("stil boyutu dışında");
			return -1;
		}
		agi::Color ana, ikincil, kontur, golge;
		if (!ass_renk_ayikla(hucre[3], ana) || !ass_renk_ayikla(hucre[4], ikincil)
		    || !ass_renk_ayikla(hucre[5], kontur) || !ass_renk_ayikla(hucre[6], golge)) {
			set_err("renk dizgesi çözülemedi (ASS &HAABBGGRR)");
			return -1;
		}
		bool kb, ki, ku, ks;
		if (!bi_coz(hucre[7], kb, ki, ku, ks)) {
			set_err("biçim baytları hatalı (kalın,italik,altçizgi,üstçizgi)");
			return -1;
		}
		auto sayi_okuma = [](std::string const& metin, double &deger) {
			try {
				size_t ultani;
				deger = std::stod(metin, &ultani);
				return ultani == metin.size();
			} catch (std::exception const&) {
				return false;
			}
		};
		double hiza_d, kb_d, kg_d, kd_d, kod_d, ox_d, oy_d, hr_d, ac_d, kst_d, kg2_d, gg_d;
		std::vector<std::string> kenar, olcek; // hücre 9 / 11 parçaları
		{
			std::string &k = hucre[9];
			size_t bas = 0;
			while (true) {
				size_t son = k.find(',', bas);
				kenar.push_back(k.substr(
					bas, son == std::string::npos ? std::string::npos : son - bas));
				if (son == std::string::npos) break;
				bas = son + 1;
			}
			std::string &m = hucre[11];
			bas = 0;
			while (true) {
				size_t son = m.find(',', bas);
				olcek.push_back(m.substr(
					bas, son == std::string::npos ? std::string::npos : son - bas));
				if (son == std::string::npos) break;
				bas = son + 1;
			}
			std::string &u = hucre[12];
			size_t v1 = u.find(','); size_t v2 = u.find(',', v1 + 1);
			if (v1 == std::string::npos || v2 == std::string::npos) {
				set_err("kenar stili üçlüsü hatalı");
				return -1;
			}
			if (!sayi_okuma(hucre[8], hiza_d) || !sayi_okuma(kenar[0], kb_d)
			    || !sayi_okuma(kenar[1], kg_d) || !sayi_okuma(kenar[2], kd_d)
			    || !sayi_okuma(hucre[10], kod_d) || !sayi_okuma(olcek[0], ox_d)
			    || !sayi_okuma(olcek[1], oy_d) || !sayi_okuma(olcek[2], hr_d)
			    || !sayi_okuma(olcek[3], ac_d) || !sayi_okuma(u.substr(0, v1), kst_d)
			    || !sayi_okuma(u.substr(v1 + 1, v2 - v1 - 1), kg2_d)
			    || !sayi_okuma(u.substr(v2 + 1), gg_d)) {
				set_err("sayısal alan çözülemedi");
				return -1;
			}
		}
		if (kenar.size() < 3 || olcek.size() < 4) {
			set_err("kenar/ölçek hücreleri eksik");
			return -1;
		}
		int hiza = (int)hiza_d, kod = (int)kod_d, kst = (int)kst_d;
		if (hiza < 1 || hiza > 9) {
			set_err("hiza 1..9 olmalı");
			return -1;
		}
		if (kst != 1 && kst != 3) {
			set_err("kenar stili 1 veya 3 olmalı");
			return -1;
		}
		AssStyle &s = *std::next(c.file.Styles.begin(), idx);
		s.name = hucre[0];
		s.font = hucre[1];
		s.fontsize = boyut;
		s.primary = ana;
		s.secondary = ikincil;
		s.outline = kontur;
		s.shadow = golge;
		s.bold = kb;
		s.italic = ki;
		s.underline = ku;
		s.strikeout = ks;
		s.alignment = hiza;
		s.Margin[0] = (int)kb_d;
		s.Margin[1] = (int)kg_d;
		s.Margin[2] = (int)kd_d;
		s.encoding = kod;
		s.scalex = ox_d;
		s.scaley = oy_d;
		s.spacing = hr_d;
		s.angle = ac_d;
		s.borderstyle = kst;
		s.outline_w = kg2_d;
		s.shadow_w = gg_d;
		s.UpdateData();
		c.file.Commit("velnosub abi", AssFile::COMMIT_STYLES);
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// ---- P8.1: tam stil yöneticisi — yeni stil / kopya / sil ----
// style_write (13 hücre) tek başına alan yazımını yapar; liste büyümesi için
// ekle/sil burada. Yeni stil ilk stilin alanlarını taban alır (renk/imza
// varsayılanları böylece dosyayla uyumlu); ad boş ya da çakışık olamaz.
extern "C" int velnosub_abi_style_add(int h, const char *ad) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	if (!ad || !*ad) { set_err("stil adı boş"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		for (auto const &s : c.file.Styles)
			if (s.name == ad) {
				set_err("stil adı zaten var: " + std::string(ad));
				return -1;
			}
		AssStyle s;
		if (!c.file.Styles.empty()) s = *c.file.Styles.begin();
		s.name = ad;
		if (s.font.empty()) s.font = "Arial";
		if (s.fontsize <= 0.0) s.fontsize = 20.0;
		s.alignment = 2;
		s.Margin[0] = s.Margin[1] = s.Margin[2] = 10;
		s.scalex = s.scaley = 100.0;
		s.borderstyle = s.borderstyle == 3 ? 3 : 1;
		s.UpdateData();
		auto style = std::make_unique<AssStyle>(s);
		c.file.Styles.push_back(*style.release());
		c.file.Commit("velnosub abi", AssFile::COMMIT_STYLES);
		return static_cast<int>(c.file.Styles.size()) - 1;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_move_last_style(int h, int position) {
	try {
		auto &styles = g_ctx.at(h)->file.Styles;
		auto count = static_cast<int>(std::distance(styles.begin(), styles.end()));
		if (position < 0 || position >= count) {
			set_err("stil ekleme konumu geçersiz");
			return -1;
		}
		auto last = std::prev(styles.end());
		auto target = std::next(styles.begin(), position);
		if (target != last) styles.splice(target, styles, last);
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

extern "C" int velnosub_abi_style_delete(int h, int idx) {
	if (!g_ctx.count(h)) { set_err("tanımsız tutamaç"); return -1; }
	try {
		Ctx &c = *g_ctx.at(h);
		int const n = static_cast<int>(c.file.Styles.size());
		if (idx < 0 || idx >= n) {
			set_err("stil dışında indeks: " + std::to_string(idx));
			return -1;
		}
		if (n <= 1) { set_err("son stil silinemez"); return -1; }
		auto it = std::next(c.file.Styles.begin(), idx);
		// silinen stili kullanan satırlar ilk kalan stile taşınır
		std::string kalan;
		for (auto const &s : c.file.Styles)
			if (&s != &*it) { kalan = s.name; break; }
		int row = 0;
		for (auto const &event : c.file.Events) {
			if (event.Style == it->name)
				velnosub_core_set_line_meta(c.file, row, kalan.c_str(), nullptr, nullptr, -1, -1);
			++row;
		}
		auto *removed = &*it;
		c.file.Styles.erase(it);
		delete removed;
		c.file.Commit("velnosub abi", AssFile::COMMIT_STYLES);
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// ---- P4.5 III / Faz 5 D:dialog formları omurgası (dinamik tanımlar) ----
// mini tanım DSL: her satır "ctl|<sınıf>|<ad>|<başlık>|<değer>[|<ek>]" ya da
// "buton|<metin>", '#' yorum. sınıflar: label edit intedit floatedit
// checkbox dropdown textbox color coloralpha (aegisub.dialog sınıfları adaysı)

struct Alan {
	std::string sinif, ad, baslik, deger;
	double alt = 0.0, ust = 0.0; // intedit/floatedit sınırları
	std::vector<std::string> ogeler;
};
struct DialogDef {
	std::vector<Alan> alanlar;
	std::vector<std::string> dugmeler;
	int son_dugme = -1;
};
std::map<int, std::unique_ptr<DialogDef>> g_dialog;
int g_dnext = 0;

static std::vector<std::string> boru_ayikla(std::string const& metin) {
	std::vector<std::string> parca;
	size_t bas = 0;
	while (true) {
		size_t son = metin.find('|', bas);
		parca.push_back(metin.substr(
			bas, son == std::string::npos ? std::string::npos : son - bas));
		if (son == std::string::npos) break;
		bas = son + 1;
	}
	return parca;
}

static bool belge_sayi(std::string const& metin, double &deger) {
	if (metin.empty()) return false;
	try {
		size_t kalan;
		deger = std::stod(metin, &kalan);
		return kalan == metin.size();
	} catch (std::exception const&) {
		return false;
	}
}

int velnosub_abi_dialog_open(const char *spec) {
	if (!g_ready) { set_err("init çağrılmadı"); return -1; }
	if (!spec || !*spec) { set_err("boş dialog tanımı"); return -1; }
	try {
		auto dd = std::make_unique<DialogDef>();
		std::string metin(spec);
		size_t bas = 0;
		bool dosya_sonu = false;
		while (!dosya_sonu) {
			size_t son = metin.find('\n', bas);
			std::string satir = metin.substr(
				bas, son == std::string::npos ? std::string::npos : son - bas);
			if (son == std::string::npos) dosya_sonu = true;
			else bas = son + 1;
			while (!satir.empty() && (satir.back() == '\r' || satir.back() == ' '))
				satir.pop_back();
			if (satir.empty() || satir[0] == '#') continue;
			auto parca = boru_ayikla(satir);
			if (parca[0] == "buton") {
				if (parca.size() < 2 || parca[1].empty()) {
					set_err("buton metni eksik");
					return -1;
				}
				dd->dugmeler.push_back(parca[1]);
				continue;
			}
			if (parca[0] != "ctl") {
				set_err("satır ctl/buton değil: " + satir);
				return -1;
			}
			if (parca.size() < 4) {
				set_err("ctl hücre eksik (4 min): " + satir);
				return -1;
			}
			Alan a;
			a.sinif = parca[1];
			a.ad = parca[2];
			a.baslik = parca[3];
			a.deger = parca.size() > 4 ? parca[4] : std::string();
			if (a.ad.empty() && a.sinif != "label") {
				set_err("ctl adı boş: " + a.sinif);
				return -1;
			}
			if (a.sinif != "label" && a.sinif != "edit" && a.sinif != "textbox" && a.deger.empty()) {
				set_err("ctl değeri boş (label hariç): " + a.ad);
				return -1;
			}
			std::string ek = parca.size() > 5 ? parca[5] : std::string();
			auto sinir = [&](std::string const& met, double &alt, double &ust) {
				size_t v = met.find(',');
				if (v == std::string::npos) return false;
				return belge_sayi(met.substr(0, v), alt) &&
				       belge_sayi(met.substr(v + 1), ust);
			};
			auto oge_ayikla = [&](std::string const& met) {
				std::vector<std::string> dizi;
				size_t b = 0;
				while (true) {
					size_t s = met.find(';', b);
					dizi.push_back(met.substr(
						b, s == std::string::npos ? std::string::npos : s - b));
					if (s == std::string::npos) break;
					b = s + 1;
				}
				return dizi;
			};
			if (a.sinif == "intedit" || a.sinif == "floatedit") {
				if (ek.empty() || !sinir(ek, a.alt, a.ust)) {
					set_err(a.sinif + " için sınır hücresi alt,ust");
					return -1;
				}
				double y;
				if (!belge_sayi(a.deger, y)) {
					set_err(a.sinif + " değeri sayı değil: " + a.deger);
					return -1;
				}
			} else if (a.sinif == "checkbox") {
				if (a.deger != "0" && a.deger != "1") {
					set_err("checkbox değeri 0/1 olmalı");
					return -1;
				}
			} else if (a.sinif == "dropdown") {
				a.ogeler = oge_ayikla(ek);
				bool var = false;
				for (auto const& o : a.ogeler) if (o == a.deger) var = true;
				if (a.ogeler.empty() || !var) {
					set_err("dropdown değeri öğeler arasında değil");
					return -1;
				}
			} else if (a.sinif == "label" || a.sinif == "edit" || a.sinif == "textbox"
			           || a.sinif == "color" || a.sinif == "coloralpha") {
				// ek sütunu arında yok
			} else {
				set_err("bilinmeyen ctl sınıfı: " + a.sinif);
				return -1;
			}
			dd->alanlar.push_back(std::move(a));
		}
		if (dd->alanlar.empty()) { set_err("dialog alanı boş"); return -1; }
		if (dd->dugmeler.empty()) dd->dugmeler = {"Uygula"};
		int h = ++g_dnext;
		g_dialog.emplace(h, std::move(dd));
		return h;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_dialog_count(int h) {
	if (!g_dialog.count(h)) { set_err("tanımsız dialog tutamacı"); return -1; }
	return static_cast<int>(g_dialog.at(h)->alanlar.size());
}

int velnosub_abi_dialog_btncount(int h) {
	if (!g_dialog.count(h)) { set_err("tanımsız dialog tutamacı"); return -1; }
	return static_cast<int>(g_dialog.at(h)->dugmeler.size());
}

int velnosub_abi_dialog_ctl(int h, int idx, char *buf, int buflen) {
	if (!g_dialog.count(h)) { set_err("tanımsız dialog tutamacı"); return -1; }
	if (!buf || buflen <= 0) { set_err("boş tampon"); return -1; }
	try {
		DialogDef &d = *g_dialog.at(h);
		if (idx < 0 || idx >= static_cast<int>(d.alanlar.size())) {
			set_err("alan dışında indeks: " + std::to_string(idx));
			return -1;
		}
		Alan const& a = d.alanlar[idx];
		std::string t = a.sinif + "|" + a.ad + "|" + a.baslik + "|" + a.deger;
		if (a.sinif == "intedit" || a.sinif == "floatedit") {
			t += "|" + std::to_string(a.alt) + "," + std::to_string(a.ust);
		} else if (!a.ogeler.empty()) {
			t += "|";
			for (size_t i = 0; i < a.ogeler.size(); ++i) {
				if (i) t += ";";
				t += a.ogeler[i];
			}
		}
		int const n = static_cast<int>(t.size());
		int const m = (buflen - 1) < n ? (buflen - 1) : n;
		std::memcpy(buf, t.data(), static_cast<size_t>(m));
		buf[m] = '\0';
		return n;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_dialog_button(int h, int idx, char *buf, int buflen) {
	if (!g_dialog.count(h)) { set_err("tanımsız dialog tutamacı"); return -1; }
	if (!buf || buflen <= 0) { set_err("boş tampon"); return -1; }
	try {
		DialogDef &d = *g_dialog.at(h);
		if (idx < 0 || idx >= static_cast<int>(d.dugmeler.size())) {
			set_err("düğme dışında indeks: " + std::to_string(idx));
			return -1;
		}
		std::string const& t = d.dugmeler[idx];
		int const n = static_cast<int>(t.size());
		int const m = (buflen - 1) < n ? (buflen - 1) : n;
		std::memcpy(buf, t.data(), static_cast<size_t>(m));
		buf[m] = '\0';
		return n;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_dialog_set(int h, int idx, const char *deger) {
	if (!g_dialog.count(h)) { set_err("tanımsız dialog tutamacı"); return -1; }
	if (!deger) { set_err("boş değer"); return -1; }
	try {
		DialogDef &d = *g_dialog.at(h);
		if (idx < 0 || idx >= static_cast<int>(d.alanlar.size())) {
			set_err("alan dışında indeks: " + std::to_string(idx));
			return -1;
		}
		Alan &a = d.alanlar[idx];
		std::string metin(deger);
		auto aradi = [](std::vector<std::string> const& dizi, std::string const& m) {
			for (auto const& o : dizi) if (o == m) return true;
			return false;
		};
		if (a.sinif == "intedit") {
			double y;
			if (!belge_sayi(metin, y) || y != std::floor(y)) {
				set_err("intedit değeri tam sayı değil: " + metin);
				return -1;
			}
		} else if (a.sinif == "floatedit") {
			double y;
			if (!belge_sayi(metin, y)) {
				set_err("floatedit değeri sayı değil: " + metin);
				return -1;
			}
		} else if (a.sinif == "checkbox") {
			if (metin != "0" && metin != "1") {
				set_err("checkbox değeri 0/1 olmalı");
				return -1;
			}
		} else if (a.sinif == "dropdown") {
			if (!aradi(a.ogeler, metin)) {
				set_err("dropdown değeri öğeler arasında değil: " + metin);
				return -1;
			}
		}
		a.deger = metin;
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_dialog_show(int h, int dugme) {
	if (!g_dialog.count(h)) { set_err("tanımsız dialog tutamacı"); return -1; }
	DialogDef &d = *g_dialog.at(h);
	if (dugme < 0 || dugme >= static_cast<int>(d.dugmeler.size())) {
		set_err("düğme dışında indeks: " + std::to_string(dugme));
		return -1;
	}
	d.son_dugme = dugme;
	return dugme;
}

int velnosub_abi_dialog_showid(int h) {
	if (!g_dialog.count(h)) { set_err("tanımsız dialog tutamacı"); return -1; }
	return g_dialog.at(h)->son_dugme;
}

int velnosub_abi_dialog_close(int h) {
	if (!g_dialog.count(h)) return 0;
	g_dialog.erase(h);
	return 0;
}

// ---- P4.3 omurgası: video kolu (BGRA kare teslimi) -------------------

using VideoCancel = int (*)(const void *);

// Video dizinleme ilerlemesi: dizinleyici iş parçacığı yazar, arayüz iş
// parçacığı `velnosub_abi_video_progress` ile okur. Kilit gerekmez.
static std::atomic<int64_t> g_video_progress_cur{0};
static std::atomic<int64_t> g_video_progress_total{0};

class VideoIndexRunner final : public agi::BackgroundRunner, private agi::ProgressSink {
	VideoCancel cancel;
	const void *state;

	void SetIndeterminate() override { g_video_progress_total.store(0); }
	void SetTitle(std::string const&) override {}
	void SetMessage(std::string const&) override {}
	void SetProgress(int64_t cur, int64_t max) override {
		g_video_progress_cur.store(cur);
		g_video_progress_total.store(max);
	}
	void Log(std::string const&) override {}
	void SetStayOpen(bool) override {}
	bool IsCancelled() override { return cancel && cancel(state); }

public:
	VideoIndexRunner(VideoCancel cancel, const void *state) : cancel(cancel), state(state) {}
	void Run(std::function<void(agi::ProgressSink *)> task) override { task(this); }
};

int velnosub_abi_video_open_cancel(const char *path, VideoCancel cancel, const void *state) {
	if (!g_ready) { set_err("init çağrılmadı"); return -1; }
	if (!path || !*path) { set_err("video yolu boş"); return -1; }
	g_video_progress_cur.store(0);
	g_video_progress_total.store(0);
	try {
		VideoIndexRunner runner(cancel, state);
		auto prov = VideoProviderFactory::GetProvider(utf8_path(path), std::string(), &runner);
		if (!prov) { set_err("video okuyucu bulunamadı: " + std::string(path)); return -1; }
		std::lock_guard<std::mutex> lock(g_video_mutex);
		int h = ++g_vnext;
		g_video.emplace(h, std::move(prov));
		return h;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	catch (...) { set_err("Video dosyası açılamadı: " + std::string(path)); }
	return -1;
}

int velnosub_abi_video_open(const char *path) {
	return velnosub_abi_video_open_cancel(path, nullptr, nullptr);
}

// Süren video dizinlemesinin ilerlemesi, binde (0..1000). Süre bilinmiyorsa
// ya da henüz bildirim yoksa -1. `reset` sıfırdan farklıysa önce sayacı
// sıfırlar (yeni açılıştan önce bayat değerin görünmesini önler).
int velnosub_abi_video_progress(int reset) {
	if (reset) {
		g_video_progress_cur.store(0);
		g_video_progress_total.store(0);
		return -1;
	}
	int64_t const total = g_video_progress_total.load();
	if (total <= 0) return -1;
	int64_t const cur = g_video_progress_cur.load();
	int64_t const permille = cur * 1000 / total;
	return static_cast<int>(permille < 0 ? 0 : (permille > 1000 ? 1000 : permille));
}

int velnosub_abi_video_info(int h, char *buf, int buflen) {
	std::lock_guard<std::mutex> lock(g_video_mutex);
	if (!g_video.count(h)) { set_err("tanımsız video tutamacı"); return -1; }
	if (!buf || buflen <= 0) { set_err("boş tampon"); return -1; }
	try {
		VideoProvider &v = *g_video.at(h);
		char fmt[160];
		std::snprintf(fmt, sizeof fmt, "%dx%d fps:%.3f kare:%d %s",
		              v.GetWidth(), v.GetHeight(), v.GetFPS().FPS(),
		              v.GetFrameCount(), v.GetDecoderName().c_str());
		int const n = static_cast<int>(std::strlen(fmt));
		int const m = (buflen - 1) < n ? (buflen - 1) : n;
		std::memcpy(buf, fmt, static_cast<size_t>(m));
		buf[m] = '\0';
		return n;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_video_frame(int h, int n_kare, unsigned char *buf, int buflen) {
	std::lock_guard<std::mutex> lock(g_video_mutex);
	if (!g_video.count(h)) { set_err("tanımsız video tutamacı"); return -1; }
	if (!buf || buflen <= 0) { set_err("boş tampon"); return -1; }
	try {
		VideoFrame f;
		g_video.at(h)->GetFrame(n_kare, f);
		size_t const needed = f.width * f.height * 4; // BGRA, pitch=w*4
		if (buflen < 0 || (size_t)buflen < needed)
			return static_cast<int>(needed); // daha büyük tampon çağır
		size_t const lines = f.height;
		for (size_t y = 0; y < lines; ++y)
			std::memcpy(buf + y * f.pitch, f.data.data() + y * f.pitch, f.pitch);
		return static_cast<int>(needed);
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_video_geom(int h, int *out_w, int *out_h, double *out_fps, int *out_kare) {
	std::lock_guard<std::mutex> lock(g_video_mutex);
	if (!g_video.count(h)) { set_err("tanımsız video tutamacı"); return -1; }
	try {
		VideoProvider &v = *g_video.at(h);
		if (out_w) *out_w = v.GetWidth();
		if (out_h) *out_h = v.GetHeight();
		if (out_fps) *out_fps = v.GetFPS().FPS();
		if (out_kare) *out_kare = v.GetFrameCount();
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// ---- Yazı tipi dizini ------------------------------------------------------
// FreeType'in yol alan FT_New_Face'i Windows'ta dar (ANSI) yol okur; UTF-8 yollar
// (ör. "Acıd Label.ttf") bulunamaz ve yazı tipi "yok" sayılırdı. Dosya Unicode
// güvenli open_file ile açılıp FreeType'a akış olarak verilir.
struct FtDosyaAkisi {
	std::FILE *file = nullptr;
	FT_StreamRec rec{};
};

static unsigned long ft_akis_oku(FT_Stream akis, unsigned long konum, unsigned char *tampon, unsigned long adet) {
	auto *d = static_cast<FtDosyaAkisi *>(akis->descriptor.pointer);
	if (!d->file || seek_file(d->file, static_cast<int64_t>(konum), SEEK_SET) != 0) return 0;
	return adet ? static_cast<unsigned long>(std::fread(tampon, 1, adet, d->file)) : 0;
}

static void ft_akis_kapat(FT_Stream akis) {
	auto *d = static_cast<FtDosyaAkisi *>(akis->descriptor.pointer);
	if (d->file) {
		std::fclose(d->file);
		d->file = nullptr;
	}
}

// Yüz açılamazsa sıfırdan farklı hata kodu döner. Başarıda dosya, yüz
// kapatılınca (FT_Done_Face → ft_akis_kapat) ya da `ft_yuzu_kapat` ile kapanır.
static FT_Error ft_dosyadan_ac(FT_Library ft, const char *yol, FT_Long index, FT_Face *yuz, FtDosyaAkisi &d) {
	d.file = open_file(yol);
	if (!d.file) return static_cast<FT_Error>(1);
	if (seek_file(d.file, 0, SEEK_END) != 0) {
		std::fclose(d.file);
		d.file = nullptr;
		return static_cast<FT_Error>(1);
	}
	d.rec = FT_StreamRec{};
	d.rec.size = static_cast<unsigned long>(tell_file(d.file));
	d.rec.descriptor.pointer = &d;
	d.rec.read = ft_akis_oku;
	d.rec.close = ft_akis_kapat;
	FT_Open_Args args{};
	args.flags = FT_OPEN_STREAM;
	args.stream = &d.rec;
	FT_Error hata = FT_Open_Face(ft, &args, index, yuz);
	if (hata && d.file) {
		std::fclose(d.file);
		d.file = nullptr;
	}
	return hata;
}

// FT_Done_Face akışı kapatmazsa (sürüm farkı) dosya tutamacı sızmasın.
static void ft_yuzu_kapat(FT_Face yuz, FtDosyaAkisi &d) {
	if (yuz) FT_Done_Face(yuz);
	if (d.file) {
		std::fclose(d.file);
		d.file = nullptr;
	}
}

// Sistem yazı tipleri oturumda bir kez taranır: (küçük harf aile adı, kalın, italik) → yol.
// Önceden her toplayıcı açılışında yüzlerce dosya arayüz iş parçacığında yeniden
// taranıyordu (1500+ yazı tipinde pencere donardı).
static std::mutex g_font_dizin_kilidi;
using FontAnahtari = std::tuple<std::string, bool, bool>;
struct FontYeri {
	std::string yol;
	FT_Long index = 0;
	bool gomulu = false;
	std::shared_ptr<std::vector<char>> veri; // yalnız gömülü yazı tipleri
};
static std::map<FontAnahtari, FontYeri> g_font_dizini;
static bool g_font_dizini_hazir = false;

static std::string utf16be_utf8(const FT_Byte *veri, unsigned uzunluk) {
	std::string cikti;
	for (unsigned i = 0; i + 1 < uzunluk; i += 2) {
		uint32_t kod = (veri[i] << 8) | veri[i + 1];
		if (kod >= 0xD800 && kod < 0xDC00 && i + 3 < uzunluk) {
			uint32_t alt = (veri[i + 2] << 8) | veri[i + 3];
			if (alt >= 0xDC00 && alt < 0xE000) {
				kod = 0x10000 + ((kod - 0xD800) << 10) + (alt - 0xDC00);
				i += 2;
			}
		}
		if (!kod) continue;
		if (kod < 0x80) cikti += static_cast<char>(kod);
		else if (kod < 0x800) {
			cikti += static_cast<char>(0xC0 | (kod >> 6));
			cikti += static_cast<char>(0x80 | (kod & 0x3F));
		}
		else if (kod < 0x10000) {
			cikti += static_cast<char>(0xE0 | (kod >> 12));
			cikti += static_cast<char>(0x80 | ((kod >> 6) & 0x3F));
			cikti += static_cast<char>(0x80 | (kod & 0x3F));
		}
		else {
			cikti += static_cast<char>(0xF0 | (kod >> 18));
			cikti += static_cast<char>(0x80 | ((kod >> 12) & 0x3F));
			cikti += static_cast<char>(0x80 | ((kod >> 6) & 0x3F));
			cikti += static_cast<char>(0x80 | (kod & 0x3F));
		}
	}
	return cikti;
}

// Tam ad aile adıyla aynı olabilir ("Arial"); ayrı anahtarda durmazsa aynı
// ailenin kalın/italik dosyasının yerini kapar.
static FontAnahtari tam_ad_anahtari(std::string const& kucuk_ad) {
	return {std::string(1, '\x01') + kucuk_ad, false, false};
}

// Yüzü bütün adlarıyla dizine ekler. `family_name` ASCII dışı harfleri '?'
// yaptığından asıl adlar `name` tablosundan okunur. Tam ad ve PostScript adı
// tek bir yüzü gösterir; bu yüzden kalın/italik isteği ne olursa olsun eşleşir.
static void yuz_adlarini_ekle(FT_Face yuz, FontYeri const& yer, std::map<FontAnahtari, FontYeri> &dizin) {
	bool kalin = yuz->style_flags & FT_STYLE_FLAG_BOLD;
	bool italik = yuz->style_flags & FT_STYLE_FLAG_ITALIC;
	auto aile = [&](std::string const& ad) {
		if (!ad.empty()) dizin.emplace(FontAnahtari{boost::to_lower_copy(ad), kalin, italik}, yer);
	};
	auto tam_ad = [&](std::string const& ad) {
		if (ad.empty()) return;
		dizin.emplace(tam_ad_anahtari(boost::to_lower_copy(ad)), yer);
	};
	std::vector<std::string> tam_adlar;
	if (yuz->family_name) aile(yuz->family_name);
	for (FT_UInt i = 0, adet = FT_Get_Sfnt_Name_Count(yuz); i < adet; ++i) {
		FT_SfntName ad;
		if (FT_Get_Sfnt_Name(yuz, i, &ad)) continue;
		if ((ad.platform_id != 3 && ad.platform_id != 0) || (ad.name_id != 1 && ad.name_id != 4)) continue;
		auto metin = utf16be_utf8(ad.string, ad.string_len);
		if (ad.name_id == 1) aile(metin);
		else tam_adlar.push_back(std::move(metin));
	}
	for (auto const& ad : tam_adlar) tam_ad(ad);
	if (auto ps = FT_Get_Postscript_Name(yuz)) tam_ad(ps);
}

// Çağıran `g_font_dizin_kilidi`ni tutmalı.
static void font_dizinini_hazirla(FT_Library ft) {
	if (g_font_dizini_hazir) return;
	auto dosya_tara = [&](std::filesystem::path const &yol) {
		auto uzanti = boost::to_lower_copy(yol.extension().string());
		if (uzanti != ".ttf" && uzanti != ".otf" && uzanti != ".ttc" && uzanti != ".otc") return;
		const auto yol_u8 = yol.u8string();
		for (FT_Long index = 0;; ++index) {
			FT_Face yuz = nullptr;
			FtDosyaAkisi akis;
			if (ft_dosyadan_ac(ft, yol_u8.c_str(), index, &yuz, akis)) break;
			yuz_adlarini_ekle(yuz, FontYeri{yol_u8, index, false, nullptr}, g_font_dizini);
			auto adet = yuz->num_faces;
			ft_yuzu_kapat(yuz, akis);
			if (index + 1 >= adet) break;
		}
	};
	if (auto varsayilan = std::getenv("VELNOSUB_FONT")) dosya_tara(varsayilan);
	std::vector<std::filesystem::path> koklar;
#ifdef __ANDROID__
	koklar = {"/system/fonts", "/product/fonts", "/system_ext/fonts"};
#elif defined(_WIN32)
	if (auto windir = _wgetenv(L"WINDIR")) koklar.emplace_back(std::filesystem::path(windir) / "Fonts");
	// Windows 10+ kullanıcıya özel kurulumlar (sistem klasörüne girmez).
	if (auto yerel = _wgetenv(L"LOCALAPPDATA"))
		koklar.emplace_back(std::filesystem::path(yerel) / "Microsoft" / "Windows" / "Fonts");
#else
	koklar = {"/usr/share/fonts", "/usr/local/share/fonts"};
	if (auto home = std::getenv("HOME")) koklar.emplace_back(std::filesystem::path(home) / ".local/share/fonts");
#endif
	for (auto const &kok : koklar) {
		std::error_code hata;
		std::filesystem::recursive_directory_iterator it(
			kok, std::filesystem::directory_options::skip_permission_denied, hata), son;
		for (; it != son && !hata; it.increment(hata)) {
			if (it->is_regular_file(hata)) dosya_tara(it->path());
			hata.clear();
		}
	}
	g_font_dizini_hazir = true;
}

// Dizini arka planda önceden doldurur; toplayıcı ilk açılışta beklemesin.
int velnosub_abi_fonts_prewarm() {
	try {
		FT_Library ft = nullptr;
		if (FT_Init_FreeType(&ft)) return -1;
		std::unique_ptr<std::remove_pointer_t<FT_Library>, decltype(&FT_Done_FreeType)> kutuphane(ft, &FT_Done_FreeType);
		std::lock_guard<std::mutex> kilit(g_font_dizin_kilidi);
		font_dizinini_hazirla(ft);
		return 0;
	}
	catch (...) { return -1; }
}

static unsigned long ft_utf8_oku(const unsigned char *z, int &at);

// Durum: 0 yok, 1 sistemde, 2 dosyaya gömülü, 3 aile var ama istenen
// kalın/italik kesim yok (oynatıcı kesimi yapay üretir). Son alan, yazı
// tipinde bulunmayan karakterlerdir.
using ReportFont = void (*)(void *, const char *, const char *, int, int, int, const char *);

int velnosub_abi_collect_fonts(int h, void *data, ReportFont report) {
	try {
		auto const &file = g_ctx.at(h)->file;
		using Font = std::tuple<std::string, bool, bool>;
		std::map<std::string, Font> styles;
		std::map<Font, std::set<unsigned long>> used;
		for (auto const &style : file.Styles)
			styles.emplace(style.name, Font{style.font, style.bold, style.italic});

		for (auto const &line : file.Events) {
			if (line.Comment) continue;
			auto const found = styles.find(line.Style.get());
			Font initial = found != styles.end() ? found->second : Font{"Arial", false, false};
			Font current = initial;
			for (auto const &block : line.ParseTags()) {
				switch (block->GetType()) {
					case AssBlockType::PLAIN:
						if (!block->GetText().empty()) {
							auto &harfler = used[current];
							auto metin = block->GetText();
							auto z = reinterpret_cast<const unsigned char *>(metin.c_str());
							for (int at = 0; at < static_cast<int>(metin.size());) {
								if (z[at] == '\\' && (z[at + 1] == 'N' || z[at + 1] == 'n' || z[at + 1] == 'h')) {
									at += 2;
									continue;
								}
								auto kod = ft_utf8_oku(z, at);
								if (kod > 32 && kod != 0xA0 && kod != 0xFEFF) harfler.insert(kod);
							}
						}
						break;
					case AssBlockType::OVERRIDE:
						for (auto const &tag : static_cast<AssDialogueBlockOverride&>(*block).Tags) {
							if (tag.Name == "\\r") {
								auto reset = styles.find(tag.Params[0].Get<std::string>(""));
								current = reset == styles.end() ? initial : reset->second;
							}
							else if (tag.Name == "\\fn") std::get<0>(current) = tag.Params[0].Get(std::get<0>(initial));
							else if (tag.Name == "\\b") std::get<1>(current) = tag.Params[0].Get(std::get<1>(initial));
							else if (tag.Name == "\\i") std::get<2>(current) = tag.Params[0].Get(std::get<2>(initial));
						}
						break;
					default: break;
				}
			}
		}

		if (used.empty()) return 0;
		FT_Library ft = nullptr;
		if (FT_Init_FreeType(&ft)) throw std::runtime_error("FreeType açılamadı");
		std::unique_ptr<std::remove_pointer_t<FT_Library>, decltype(&FT_Done_FreeType)> library(ft, &FT_Done_FreeType);

		std::map<Font, FontYeri> available;
		for (auto const &attachment : file.Attachments) {
			if (attachment.Group() != AssEntryGroup::FONT) continue;
			auto const &raw = attachment.GetEntryData();
			auto header = raw.find('\n');
			if (header == std::string::npos) continue;
			auto veri = std::make_shared<std::vector<char>>(
				agi::ass::UUDecode(raw.data() + header + 1, raw.data() + raw.size()));
			auto const &bytes = *veri;
			for (FT_Long index = 0; !bytes.empty(); ++index) {
				FT_Face face = nullptr;
				if (FT_New_Memory_Face(ft, reinterpret_cast<const FT_Byte *>(bytes.data()), bytes.size(), index, &face)) break;
				yuz_adlarini_ekle(face, FontYeri{attachment.GetFileName(), index, true, veri}, available);
				auto count = face->num_faces;
				FT_Done_Face(face);
				if (index + 1 >= count) break;
			}
		}

		// Sistem yazı tipleri: oturum dizininden (ilk kullanımda taranır, sonra önbellekte).
		{
			std::lock_guard<std::mutex> kilit(g_font_dizin_kilidi);
			font_dizinini_hazirla(ft);
			for (auto const &[anahtar, yol] : g_font_dizini)
				available.emplace(anahtar, yol);
		}

		for (auto const &[istek, harfler] : used) {
			auto const &[family, bold, italic] = istek;
			auto name = family;
			if (!name.empty() && name.front() == '@') name.erase(0, 1);
			name = boost::to_lower_copy(name);
			auto match = available.find(Font{name, bold, italic});
			if (match == available.end()) match = available.find(tam_ad_anahtari(name));
			int status = match == available.end() ? 0 : (match->second.gomulu ? 2 : 1);
			if (!status) {
				// Aynı ailenin en yakın kesimi: önce italik, sonra kalın farkı göz ardı edilir.
				for (auto const &aday : {Font{name, bold, false}, Font{name, false, italic},
				                         Font{name, false, false}, Font{name, true, italic},
				                         Font{name, true, false}, Font{name, true, true}}) {
					match = available.find(aday);
					if (match != available.end()) { status = 3; break; }
				}
			}
			std::string eksik;
			if (status) {
				auto const &yer = match->second;
				FT_Face yuz = nullptr;
				FtDosyaAkisi akis;
				auto hata = yer.gomulu
					? FT_New_Memory_Face(ft, reinterpret_cast<const FT_Byte *>(yer.veri->data()), yer.veri->size(), yer.index, &yuz)
					: ft_dosyadan_ac(ft, yer.yol.c_str(), yer.index, &yuz, akis);
				if (!hata && yuz->charmap && yuz->charmap->encoding == FT_ENCODING_UNICODE) {
					for (auto kod : harfler) {
						if (FT_Get_Char_Index(yuz, kod)) continue;
						FT_Byte ikili[4] = {static_cast<FT_Byte>(kod >> 8), static_cast<FT_Byte>(kod)};
						unsigned uzunluk = 2;
						if (kod >= 0x10000) {
							auto yuksek = 0xD800 + ((kod - 0x10000) >> 10), alcak = 0xDC00 + ((kod - 0x10000) & 0x3FF);
							ikili[0] = yuksek >> 8; ikili[1] = yuksek & 0xFF;
							ikili[2] = alcak >> 8; ikili[3] = alcak & 0xFF;
							uzunluk = 4;
						}
						eksik += utf16be_utf8(ikili, uzunluk);
					}
				}
				if (!hata) ft_yuzu_kapat(yuz, akis);
			}
			report(data, family.c_str(), status ? match->second.yol.c_str() : "", bold, italic, status, eksik.c_str());
		}
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_attach_font(int h, const char *filename) {
	try {
		if (!filename || !*filename) {
			set_err("font yolu boş");
			return -1;
		}
		auto &file = g_ctx.at(h)->file;
		FT_Library library = nullptr;
		if (FT_Init_FreeType(&library)) {
			set_err("FreeType açılamadı");
			return -1;
		}
		FT_Face face = nullptr;
		FtDosyaAkisi akis;
		auto error = ft_dosyadan_ac(library, filename, 0, &face, akis);
		ft_yuzu_kapat(face, akis);
		FT_Done_FreeType(library);
		if (error) {
			set_err("font dosyası okunamadı");
			return -1;
		}
		file.Attachments.emplace_back(utf8_path(filename), AssEntryGroup::FONT);
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_video_timeline(int h, int *times, int count) {
	std::lock_guard<std::mutex> lock(g_video_mutex);
	try {
		auto const &video = *g_video.at(h);
		if (!times || count != video.GetFrameCount()) {
			set_err("video zaman tablosu boyutu geçersiz");
			return -1;
		}
		auto timeline = video.GetFPS();
		for (int i = 0; i < count; ++i) times[i] = timeline.TimeAtFrame(i);
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_video_keyframes(int h, int *keys, int count) {
	std::lock_guard<std::mutex> lock(g_video_mutex);
	try {
		auto frames = g_video.at(h)->GetKeyFrames();
		if (keys && count >= static_cast<int>(frames.size()))
			std::copy(frames.begin(), frames.end(), keys);
		return static_cast<int>(frames.size());
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

void velnosub_abi_video_close(int h) {
	std::lock_guard<std::mutex> lock(g_video_mutex);
	g_video.erase(h);
}

// ---- P4.4/P3.5: ses kolu --------------------------------------------

// ---- P5.5: ham s16 PCM'i AudioWave olarak kaydet (peak haritası taranır;
// audio_open ham-PCM hem kutu-decode hattı da SONUNDA BURADAN geçer) ----
using CancelAudio = int (*)(const void *);
static int ses_pcm_kayit_ekle(const char *path, int rate, int ch,
                              bool gecici = false, CancelAudio cancel = nullptr,
                              const void *cancel_state = nullptr) {
	std::FILE *f = open_file(path);
	if (!f) { set_err("ses dosyası açılamadı: " + std::string(path)); return -1; }
	seek_file(f, 0, SEEK_END);
	int64_t baytlar = tell_file(f);
	seek_file(f, 0, SEEK_SET);
	int64_t toplam = (int64_t)baytlar / (2LL * ch);
	if (toplam <= 0) {
		std::fclose(f);
		set_err("ses verisi yok: " + std::string(path));
		return -1;
	}
	auto aw = std::make_unique<AudioWave>();
	aw->rate = rate;
	aw->ch = ch;
	aw->toplam_ornek = toplam;
	aw->yol = path;
	aw->gecici = gecici;
	// peak haritası: 256 karelik kovalar, akış-tarayıcı
	int64_t kovalar = (toplam + aw->kova_ornekleme - 1) / aw->kova_ornekleme;
	aw->kova_min.assign((size_t)kovalar, 32767);
	aw->kova_max.assign((size_t)kovalar, -32768);
	std::vector<int16_t> cane(4096);
	int64_t reset = 0;  // imleç (kare)
	int64_t kova_id = 0;
	int16_t dmin = 32767, dmax = -32768;
	size_t okunan;
	while ((okunan = std::fread(cane.data(), sizeof(int16_t) * ch, cane.size() / ch, f)) > 0) {
		if (cancel && cancel(cancel_state))
			break;
		for (size_t i = 0; i < okunan; ++i) {
			int16_t hedef = cane[i * ch]; // tek kanal örneklemesi
			if (hedef < dmin) dmin = hedef;
			if (hedef > dmax) dmax = hedef;
			++reset;
			if (reset == aw->kova_ornekleme * (kova_id + 1)) {
				if (kova_id < kovalar) {
					aw->kova_min[(size_t)kova_id] = dmin;
					aw->kova_max[(size_t)kova_id] = dmax;
				}
				++kova_id;
				dmin = 32767;
				dmax = -32768;
			}
		}
	}
	bool okuma_hatasi = std::ferror(f) || reset != toplam;
	std::fclose(f);
	if (okuma_hatasi) {
		set_err("ses önbelleği okunamadı");
		return -1;
	}
	if (reset % aw->kova_ornekleme) {
		aw->kova_min.back() = dmin;
		aw->kova_max.back() = dmax;
	}
	// dosya imleci kapatıldı; oynatma yol'dan yeniden açar
	std::lock_guard<std::mutex> lock(g_audio_mutex);
	int h = ++g_anext;
	g_audio.emplace(h, std::move(aw));
	return h;
}

int velnosub_abi_audio_open(const char *path, int rate, int ch) {
	if (!g_ready) { set_err("init çağrılmadı"); return -1; }
	if (!path || !*path) { set_err("ses yolu boş"); return -1; }
	if (rate <= 0 || ch <= 0 || ch > 8) { set_err("geçersiz rate/kanal"); return -1; }
	return ses_pcm_kayit_ekle(path, rate, ch);
}

// P5.5: kutu-sesi (mp3/m4a/flac/mkv/mp4 …) — çekirdek ffmpeg hattıyla İLK ses
// akışını s16 stereo 48000'e çözer, önbellek dosyasına (VELNOSUB_CACHE altı)
// yazar; AudioWave kaydı o önbellekten kurulur → peak/oynatma hattı aynen
// kalır (Oboe dosyadan akar). Çok kanallı girişler kanonik stereo'ya düşer.
static int ses_dosya_ac(const char *in_path, CancelAudio cancel, const void *cancel_state) {
	if (!g_ready) { set_err("init çağrılmadı"); return -1; }
	if (!in_path || !*in_path) { set_err("ses yolu boş"); return -1; }
	const int hedef_rate = 48000, hedef_ch = 2;
	std::string onbellek;
	if (const char *cb = std::getenv("VELNOSUB_CACHE"); cb && *cb)
		onbellek = std::string(cb) + "/velnosub-ses-XXXXXX";
	else if (const char *ex = std::getenv("VELNOSUB_EXTDIR"); ex && *ex)
		onbellek = std::string(ex) + "/velnosub-ses-XXXXXX";
	else
		onbellek = "velnosub-ses-XXXXXX";
	AVFormatContext *fmt = nullptr;
	AVCodecContext *cc = nullptr;
	SwrContext *swr = nullptr;
	AVPacket *pkt = nullptr;
	AVFrame *frm = nullptr;
	std::FILE *cik = nullptr;
	bool tamam = false;
	do {
		if (avformat_open_input(&fmt, in_path, nullptr, nullptr) < 0 || !fmt) {
			avformat_free_context(fmt);
			set_err("kutu açılamadı (ffmpeg): " + std::string(in_path));
			break;
		}
		if (avformat_find_stream_info(fmt, nullptr) < 0) {
			set_err("akış bilgisi çıkarılamadı: " + std::string(in_path));
			break;
		}
		int si = -1;
		for (unsigned i = 0; i < fmt->nb_streams && si < 0; ++i)
			if (fmt->streams[i]->codecpar->codec_type == AVMEDIA_TYPE_AUDIO) si = (int)i;
		if (si < 0) { set_err("ses akışı yok: " + std::string(in_path)); break; }
		AVStream *st = fmt->streams[si];
		const AVCodec *co = avcodec_find_decoder(st->codecpar->codec_id);
		if (!co) {
			set_err("ses çözücüsü yok: codec " +
			        std::to_string((int)st->codecpar->codec_id));
			break;
		}
		cc = avcodec_alloc_context3(co);
		if (!cc || avcodec_parameters_to_context(cc, st->codecpar) < 0) {
			set_err("çözücü bağlamı kurulamadı");
			break;
		}
		if (avcodec_open2(cc, co, nullptr) < 0) {
			set_err(std::string("çözücü açılamadı: ") + co->name);
			break;
		}
		AVChannelLayout in_layout = {};
		AVChannelLayout out_layout = AV_CHANNEL_LAYOUT_STEREO;
		int rc;
		if (cc->ch_layout.order == AV_CHANNEL_ORDER_UNSPEC) {
			av_channel_layout_default(&in_layout, cc->ch_layout.nb_channels);
			rc = 0;
		} else {
			rc = av_channel_layout_copy(&in_layout, &cc->ch_layout);
		}
		if (rc >= 0)
			rc = swr_alloc_set_opts2(&swr, &out_layout, AV_SAMPLE_FMT_S16, hedef_rate,
			                        &in_layout, cc->sample_fmt, cc->sample_rate, 0, nullptr);
		av_channel_layout_uninit(&in_layout);
		if (rc < 0 || !swr || swr_init(swr) < 0) {
			set_err("resamplama kurulumu başarısız");
			break;
		}
		cik = open_audio_cache(onbellek);
		if (!cik) { set_err("ses önbelleği oluşturulamadı"); break; }
		pkt = av_packet_alloc();
		frm = av_frame_alloc();
		if (!pkt || !frm) { set_err("ffmpeg tamponları kurulamadı"); break; }
		std::vector<uint8_t> tampon(1 << 16);
		const int kare_bayt = hedef_ch * 2;
		auto yaz = [&](int adet) {
			return adet >= 0 && std::fwrite(tampon.data(), kare_bayt, adet, cik)
				== static_cast<size_t>(adet);
		};
		auto cozumle = [&](const AVPacket *packet) {
			if (avcodec_send_packet(cc, packet) < 0)
				return false;
			int sonuc;
			while ((sonuc = avcodec_receive_frame(cc, frm)) == 0) {
				uint8_t *cikis[] = {tampon.data()};
				int duzlem = av_sample_fmt_is_planar(static_cast<AVSampleFormat>(frm->format))
					? frm->ch_layout.nb_channels : 1;
				std::vector<const uint8_t *> giris(frm->extended_data, frm->extended_data + duzlem);
				int adet = swr_convert(swr, cikis, tampon.size() / kare_bayt,
				                       giris.data(), frm->nb_samples);
				av_frame_unref(frm);
				if (!yaz(adet))
					return false;
			}
			return sonuc == AVERROR(EAGAIN) || sonuc == AVERROR_EOF;
		};
		bool saglam = true;
		int okuma;
		while ((okuma = av_read_frame(fmt, pkt)) >= 0) {
			if (cancel && cancel(cancel_state)) {
				saglam = false;
				break;
			}
			if (pkt->stream_index == si)
				saglam = cozumle(pkt);
			av_packet_unref(pkt);
			if (!saglam)
				break;
		}
		saglam = saglam && okuma == AVERROR_EOF && cozumle(nullptr);
		while (saglam) {
			uint8_t *cikis[] = {tampon.data()};
			int adet = swr_convert(swr, cikis, tampon.size() / kare_bayt, nullptr, 0);
			if (adet == 0)
				break;
			saglam = yaz(adet);
		}
		tamam = std::fclose(cik) == 0 && saglam;
		cik = nullptr;
		if (!tamam) set_err("ses çözülemedi veya önbelleğe yazılamadı");
	} while (false);
	av_frame_free(&frm);
	av_packet_free(&pkt);
	swr_free(&swr);
	if (cc) avcodec_free_context(&cc);
	avformat_close_input(&fmt);
	if (cik) std::fclose(cik);
	if (!tamam) {
		delete_file(onbellek.c_str());
		return -1;
	}
	int h = ses_pcm_kayit_ekle(onbellek.c_str(), hedef_rate, hedef_ch,
	                           true, cancel, cancel_state);
	if (h < 0)
		delete_file(onbellek.c_str());
	return h;
}

int velnosub_abi_audio_file_open_cancel(const char *path, CancelAudio cancel,
                                        const void *cancel_state) {
	try {
		return ses_dosya_ac(path, cancel, cancel_state);
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_audio_file_open(const char *path) {
	return velnosub_abi_audio_file_open_cancel(path, nullptr, nullptr);
}

// ---- P6.4: kutu-İÇİ metin altyazı (MKV S_TEXT/*, MP4 mov_text …) ------
// (1) examine: medyadaki METİN altyazı akışlarını listeler ve
//     <VELNOSUB_CACHE>/vs-subtracks.tsv'ye yazar (uidx\tcodec\tlang\tad);
//     bitmap/PGS vb. resimli akışlar listede YOK (metinçevrilmez).
// (2) extract: seçilen akışı çözer; olay hızları pkt.pts + display
//     ofsetlerinden SRT satırlarına döşer; ass rect'lerin {…} imleri
//     yumuşar. Dönen değer: yazılan olay sayısı.
// NOT: ass/ssa/mov_text/webvtt decoder'ları (P6.4) build-ffmpeg.sh'a
// eklendi — ffmpeg yeniden derlemesi sonrası tam kapsamçok.

static bool alt_metin_kodek(int id) {
	switch (id) {
	case AV_CODEC_ID_SUBRIP:
	case AV_CODEC_ID_SSA:
	case AV_CODEC_ID_ASS:
	case AV_CODEC_ID_MOV_TEXT:
	case AV_CODEC_ID_WEBVTT:
		return true;
	default:
		return false;
	}
}

static std::string srt_saati(int64_t ms) {
	if (ms < 0) ms = 0;
	int64_t saniye = ms / 1000;
	char buf[24];
	std::snprintf(buf, sizeof buf, "%02lld:%02lld:%02lld,%03lld",
	              (long long)(saniye / 3600), (long long)((saniye / 60) % 60),
	              (long long)(saniye % 60), (long long)(ms % 1000));
	return buf;
}

// ass satırından {…} bloklarını atar; \N|\n satır-bitişine döşer
static std::string ass_pack(const char *kaynak) {
	std::string cik;
	if (!kaynak) return cik;
	bool goz = true;
	for (const char *p = kaynak; *p; ++p) {
		if (*p == '{') {
			goz = false;
			continue;
		}
		if (*p == '}') {
			goz = true;
			continue;
		}
		if (!goz) continue;
		if (p[0] == '\\' && (p[1] == 'N' || p[1] == 'n')) {
			cik += '\n';
			++p;
			continue;
		}
		cik += *p;
	}
	while (!cik.empty() && (cik.front() == ' ' || cik.front() == '\t'))
		cik.erase(cik.begin());
	while (!cik.empty() && (cik.back() == ' ' || cik.back() == '\t'))
		cik.pop_back();
	return cik;
}

extern "C" int velnosub_abi_subtitle_examine(const char *in_path) {
	if (!g_ready) { set_err("init çağrılmadı"); return -1; }
	if (!in_path || !*in_path) { set_err("medya yolu boş"); return -1; }
	std::string tsv;
	if (const char *cb = std::getenv("VELNOSUB_CACHE"); cb && *cb)
		tsv = std::string(cb) + "/vs-subtracks.tsv";
	else if (const char *ex = std::getenv("VELNOSUB_EXTDIR"); ex && *ex)
		tsv = std::string(ex) + "/vs-subtracks.tsv";
	else
		tsv = "vs-subtracks.tsv";
	AVFormatContext *fmt = nullptr;
	std::FILE *cik = nullptr;
	int sayi = 0;
	do {
		if (avformat_open_input(&fmt, in_path, nullptr, nullptr) < 0 || !fmt) {
			avformat_free_context(fmt);
			set_err("kutu açılamadı (ffmpeg): " + std::string(in_path));
			break;
		}
		cik = open_file(tsv.c_str(), true);
		if (!cik) {
			set_err("akış listesi yazılamaz: " + tsv);
			break;
		}
		for (unsigned i = 0; i < fmt->nb_streams; ++i) {
			AVStream *st = fmt->streams[i];
			if (st->codecpar->codec_type != AVMEDIA_TYPE_SUBTITLE) continue;
			if (!alt_metin_kodek((int)st->codecpar->codec_id)) continue;
			const AVCodecDescriptor *des =
			    avcodec_descriptor_get(st->codecpar->codec_id);
			const char *ko = des && des->name ? des->name : "metin";
			const AVDictionaryEntry *dil =
			    av_dict_get(st->metadata, "language", nullptr, 0);
			const AVDictionaryEntry *baslik =
			    av_dict_get(st->metadata, "title", nullptr, 0);
			std::string ad = baslik && baslik->value ? baslik->value : "";
			for (char &c : ad)
				if (c == '\t' || c == '\r' || c == '\n') c = ' ';
			std::fprintf(cik, "%u\t%s\t%s\t%s\n", i, ko,
			             dil && dil->value ? dil->value : "-", ad.c_str());
			++sayi;
		}
		std::fclose(cik);
		cik = nullptr;
	} while (false);
	avformat_close_input(&fmt);
	if (cik) std::fclose(cik);
	return sayi; // 0 = metin akışı yok; <0 = hata (set_err)
}

// ASS paketlerini yeniden kodlamadan yaz. Muxer başlık, stil tablosu ve
// olay zamanlarını kapsayıcıdaki codec bilgisi ve zaman tabanından alır.
static int ass_akisini_yaz(AVFormatContext *input, AVStream *source, const char *dest) {
	AVFormatContext *output = nullptr;
	AVPacket *packet = av_packet_alloc();
	int count = 0;
	int rc = AVERROR(ENOMEM);
	do {
		if (!packet)
			break;
		rc = avformat_alloc_output_context2(&output, nullptr, "ass", dest);
		if (rc < 0)
			break;
		auto stream = avformat_new_stream(output, nullptr);
		if (!stream) { rc = AVERROR(ENOMEM); break; }
		rc = avcodec_parameters_copy(stream->codecpar, source->codecpar);
		if (rc < 0)
			break;
		stream->codecpar->codec_tag = 0;
		stream->time_base = source->time_base;
		rc = avio_open(&output->pb, dest, AVIO_FLAG_WRITE);
		if (rc < 0)
			break;
		rc = avformat_write_header(output, nullptr);
		if (rc < 0)
			break;
		while ((rc = av_read_frame(input, packet)) >= 0) {
			if (packet->stream_index == source->index) {
				packet->stream_index = stream->index;
				av_packet_rescale_ts(packet, source->time_base, stream->time_base);
				rc = av_interleaved_write_frame(output, packet);
				if (rc < 0)
					break;
				++count;
			}
			av_packet_unref(packet);
		}
		if (rc == AVERROR_EOF)
			rc = av_write_trailer(output);
	} while (false);
	av_packet_free(&packet);
	if (output && output->pb) {
		int close_result = avio_closep(&output->pb);
		if (rc >= 0)
			rc = close_result;
	}
	avformat_free_context(output);
	if (rc < 0 || count == 0) {
		set_err("ASS akışı yazılamadı");
		return -1;
	}
	return count;
}

extern "C" int velnosub_abi_subtitle_extract(
    const char *in_path, int rock_idx, const char *dest) {
	if (!g_ready) { set_err("init çağrılmadı"); return -1; }
	if (!in_path || !*in_path || !dest || !*dest) {
		set_err("yol boş");
		return -1;
	}
	AVFormatContext *fmt = nullptr;
	AVCodecContext *cc = nullptr;
	AVPacket *pkt = nullptr;
	std::FILE *cik = nullptr;
	bool tamam = false;
	int olay = 0;
	do {
		if (avformat_open_input(&fmt, in_path, nullptr, nullptr) < 0 || !fmt) {
			avformat_free_context(fmt);
			set_err("kutu açılamadı (ffmpeg): " + std::string(in_path));
			break;
		}
		if (rock_idx < 0 || (unsigned)rock_idx >= fmt->nb_streams) {
			set_err("akış numarası dışı");
			break;
		}
		AVStream *st = fmt->streams[rock_idx];
		if (st->codecpar->codec_type != AVMEDIA_TYPE_SUBTITLE ||
		    !alt_metin_kodek((int)st->codecpar->codec_id)) {
			set_err("akış metin altyazı değil");
			break;
		}
		if (st->codecpar->codec_id == AV_CODEC_ID_ASS &&
		    utf8_path(dest).extension() == ".ass") {
			int rc = ass_akisini_yaz(fmt, st, dest);
			avformat_close_input(&fmt);
			if (rc < 0) delete_file(dest);
			return rc;
		}
		const AVCodec *co = avcodec_find_decoder(st->codecpar->codec_id);
		if (!co) {
			set_err(std::string("altyazı çözücüsü yok: ") +
			        (co ? co->name : "bilinmeyen"));
			break;
		}
		cc = avcodec_alloc_context3(co);
		if (!cc || avcodec_parameters_to_context(cc, st->codecpar) < 0 ||
		    avcodec_open2(cc, co, nullptr) < 0) {
			set_err(std::string("altyazı çözücüsü açılamadı: ") + co->name);
			break;
		}
		cik = open_file(dest, true);
		if (!cik) {
			set_err("srt yazılamaz: " + std::string(dest));
			break;
		}
		pkt = av_packet_alloc();
		if (!pkt) { set_err("paket tamponu kurulamadı"); break; }
		AVRational ms_q;
		ms_q.num = 1;
		ms_q.den = 1000;
		while (av_read_frame(fmt, pkt) >= 0) {
			if (pkt->stream_index != rock_idx) {
				av_packet_unref(pkt);
				continue;
			}
			AVSubtitle sub;
			std::memset(&sub, 0, sizeof sub);
			int got = 0;
			int rc =
			    avcodec_decode_subtitle2(cc, &sub, &got, pkt);
			if (rc >= 0 && got && sub.num_rects > 0) {
				int64_t taban = pkt->pts != AV_NOPTS_VALUE ? pkt->pts
				                                           : pkt->dts;
				if (taban == AV_NOPTS_VALUE) taban = 0;
				int64_t pkt_ms =
				    av_rescale_q(taban, st->time_base, ms_q);
				std::string metin;
				for (unsigned r = 0; r < sub.num_rects; ++r) {
					const AVSubtitleRect *d = sub.rects[r];
					if (r > 0) metin += '\n';
					if (d->type == SUBTITLE_TEXT && d->text)
						metin += d->text;
					else if (d->type == SUBTITLE_ASS && d->ass)
						metin += ass_pack(d->ass);
				}
				if (!metin.empty()) {
					int64_t bas = pkt_ms + sub.start_display_time;
					int64_t son = pkt_ms + sub.end_display_time;
					if (son <= bas && pkt->duration > 0)
					son = pkt_ms + av_rescale_q(pkt->duration, st->time_base, ms_q);
				if (son <= bas) son = bas + 500;
					++olay;
					std::fprintf(cik, "%d\n%s --> %s\n%s\n\n", olay,
					             srt_saati(bas).c_str(),
					             srt_saati(son).c_str(), metin.c_str());
				}
			}
			if (rc >= 0) avsubtitle_free(&sub);
			av_packet_unref(pkt);
		}
		std::fclose(cik);
		cik = nullptr;
		if (olay > 0) {
			tamam = true;
		} else {
			set_err("altyazı olayı çıkarılamadı (akış boş mu?)");
		}
	} while (false);
	av_packet_free(&pkt);
	if (cc) avcodec_free_context(&cc);
	avformat_close_input(&fmt);
	if (cik) std::fclose(cik);
	if (!tamam) {
		delete_file(dest);
		return -1;
	}
	return olay;
}

int velnosub_abi_audio_len(int h) {
	std::lock_guard<std::mutex> lock(g_audio_mutex);
	if (!g_audio.count(h)) { set_err("tanımsız ses tutamacı"); return -1; }
	int64_t t = g_audio.at(h)->toplam_ornek;
	if (t > INT32_MAX) return INT32_MAX; // kare sayısı int/64 ayrımı için üst kırpma
	return (int)t;
}

int64_t velnosub_abi_audio_len64(int h) {
	std::lock_guard<std::mutex> lock(g_audio_mutex);
	if (!g_audio.count(h)) { set_err("tanımsız ses tutamacı"); return -1; }
	return g_audio.at(h)->toplam_ornek;
}

int velnosub_abi_audio_info(int h, char *buf, int buflen) {
	std::lock_guard<std::mutex> lock(g_audio_mutex);
	if (!g_audio.count(h)) { set_err("tanımsız ses tutamacı"); return -1; }
	if (!buf || buflen <= 0) { set_err("boş tampon"); return -1; }
	AudioWave &a = *g_audio.at(h);
	char fmt[128];
	std::snprintf(fmt, sizeof fmt, "s16 %dHz %dk %lld örnek (%.2f sn)",
	              a.rate, a.ch, (long long)a.toplam_ornek,
	              a.toplam_ornek / (double)a.rate);
	int const n = static_cast<int>(std::strlen(fmt));
	int const m = (buflen - 1) < n ? (buflen - 1) : n;
	std::memcpy(buf, fmt, (size_t)m);
	buf[m] = '\0';
	return n;
}

int velnosub_abi_audio_peaks(int h, int64_t d0, int64_t adet, int kovalar,
	                         int16_t *minv, int16_t *maxv) {
	std::lock_guard<std::mutex> lock(g_audio_mutex);
	if (!g_audio.count(h)) { set_err("tanımsız ses tutamacı"); return -1; }
	if (kovalar <= 0 || !minv || !maxv) { set_err("boş kova işaretçisi"); return -1; }
	AudioWave &a = *g_audio.at(h);
	int64_t kovalar_map = (int64_t)a.kova_min.size();
	for (int k = 0; k < kovalar; ++k) {
		int64_t b0 = (d0 + k * adet / kovalar) / a.kova_ornekleme;
		int64_t b1 = (d0 + (k + 1) * adet / kovalar) / a.kova_ornekleme;
		if (b0 < 0) b0 = 0;
		if (b0 >= kovalar_map) b0 = kovalar_map - 1;
		if (b1 < b0) b1 = b0;
		if (b1 >= kovalar_map) b1 = kovalar_map - 1;
		int16_t dmin = 32767, dmax = -32768;
		for (int64_t b = b0; b <= b1; ++b) {
			if (a.kova_min[(size_t)b] < dmin) dmin = a.kova_min[(size_t)b];
			if (a.kova_max[(size_t)b] > dmax) dmax = a.kova_max[(size_t)b];
		}
		if (dmax < dmin) { dmin = 0; dmax = 0; }
		minv[k] = dmin;
		maxv[k] = dmax;
	}
	return 0;
}

// spektrogram: d0..d0+adet aralığı cols sütuna bölünür; her sütun 256 karelik
// pencere (soldan hizalı) okur. Satır 0 en düşük, rows-1 en yüksek frekans;
// bin eşlemesi doğrusal: bin = row * (kFftN/2) / rows. Eksik/kısa okumalar
// sıfır doldurulur. d0+adet ses sınırını aşarsa aralık reddedilir; böylece
// sütun konumu hesabı taşmaz ve görünür aralık dışına veri okunmaz.
int velnosub_abi_audio_spectrum(int h, int64_t d0, int64_t adet,
                                int cols, int rows, unsigned char *out) {
	std::lock_guard<std::mutex> lock(g_audio_mutex);
	if (!g_audio.count(h)) { set_err("tanımsız ses tutamacı"); return -1; }
	if (cols < 1 || cols > 256 || rows < 1 || rows > 256 || !out) {
		set_err("spektrogram boyutu geçersiz");
		return -1;
	}
	if (d0 < 0 || adet <= 0) { set_err("spektrogram aralığı geçersiz"); return -1; }
	AudioWave &a = *g_audio.at(h);
	if (adet > a.toplam_ornek || d0 > a.toplam_ornek - adet) {
		set_err("spektrogram aralığı ses sınırları dışında");
		return -1;
	}
	if (a.yol.empty()) { set_err("ses yolu boş (kolu kapat-aç)"); return -1; }
	std::FILE *f = open_file(a.yol.c_str());
	if (!f) { set_err("ses dosyası açılamadı: " + a.yol); return -1; }

	static Fft256Tablari const tablo;
	std::vector<int16_t> ham((size_t)kFftN * (size_t)a.ch);
	std::vector<double> ger(kFftN), sanal(kFftN);
	for (int col = 0; col < cols; ++col) {
		int64_t const bas = d0 + (int64_t)col * adet / cols;
		std::fill(ham.begin(), ham.end(), (int16_t)0);
		if (bas < a.toplam_ornek) {
			if (seek_file(f, bas * 2LL * a.ch, SEEK_SET) == 0)
				std::fread(ham.data(), sizeof(int16_t),
				           (size_t)kFftN * (size_t)a.ch, f);
		}
		for (int n = 0; n < kFftN; ++n) {
			double mono = 0.0;
			for (int c = 0; c < a.ch; ++c)
				mono += ham[(size_t)n * a.ch + c];
			mono /= a.ch;
			ger[n] = mono * tablo.hann[n] / 32768.0;
			sanal[n] = 0.0;
		}
		fft256(ger.data(), sanal.data(), tablo);
		for (int row = 0; row < rows; ++row) {
			int const bin = row * (kFftN / 2) / rows;
			double const mag =
			    std::sqrt(ger[bin] * ger[bin] + sanal[bin] * sanal[bin]);
			// tek taraflı genlik (2/N); -80..0 dB → 0..255
			double const db = 20.0 * std::log10(2.0 * mag / kFftN + 1e-9);
			int v = (int)std::lround((db + 80.0) * (255.0 / 80.0));
			if (v < 0) v = 0;
			if (v > 255) v = 255;
			out[(size_t)col * rows + row] = (unsigned char)v;
		}
	}
	std::fclose(f);
	return 0;
}

#ifdef VELNOSUB_ABI_OBOE
std::map<int, std::shared_ptr<AudioPlayer>> g_oynatici;
std::mutex g_oynatma_kilit;

// kilit alinmisken cagrilir: akisi kapat, oynaticiyi haritadan dus
// (yikici, halen acik olan dosyayi kapatir)
static void ses_kes_kilitli(int h) {
	auto it = g_oynatici.find(h);
	if (it == g_oynatici.end()) return;
	auto pb = it->second;
	pb->kes.store(true);
	if (pb->akis) {
		pb->akis->stop();
		pb->akis->close();
		pb->akis.reset();
	}
	g_oynatici.erase(it);
}

// kurulum ipliği: dosya aç → konumlan → akış aç → başlat. Kısıtlı ortamlarda
// (proot binder) openStream süresiz bloke olabilir — çağıran iplik asla
// beklemez; kilidi yalnızca kısa kritik kesitte tutar.
static void ses_kurulum_ipligi(int h, std::shared_ptr<AudioPlayer> pbc) {
	pbc->f = std::fopen(pbc->yol.c_str(), "rb");
	if (!pbc->f) { pbc->kurulma.store(2); pbc->durum.store(2); return; }
	if (std::fseek(pbc->f, (long)(pbc->d0 * 2LL * pbc->ch_c), SEEK_SET) != 0) {
		std::fclose(pbc->f);
		pbc->f = nullptr;
		pbc->kurulma.store(2);
		pbc->durum.store(2);
		return;
	}
	pbc->kalan = pbc->adet;

	oboe::AudioStreamBuilder kurgu;
	kurgu.setDirection(oboe::Direction::Output)
	    ->setPerformanceMode(oboe::PerformanceMode::LowLatency)
	    ->setSharingMode(oboe::SharingMode::Shared)
	    ->setFormat(oboe::AudioFormat::I16)
	    ->setChannelCount(pbc->ch_c)
	    ->setSampleRate(pbc->rate)
	    ->setDataCallback(pbc.get())
	    ->setErrorCallback(pbc.get());
	std::shared_ptr<oboe::AudioStream> akis;
	oboe::Result rc = kurgu.openStream(akis);
	if (rc != oboe::Result::OK) {
		std::fclose(pbc->f);
		pbc->f = nullptr;
		pbc->kurulma.store(2);
		pbc->durum.store(2);
		return;
	}
	if (pbc->kes.load()) {
		akis->stop();
		akis->close();
		std::fclose(pbc->f);
		pbc->f = nullptr;
		return;
	}
	rc = akis->start();
	if (rc != oboe::Result::OK) {
		akis->close();
		std::fclose(pbc->f);
		pbc->f = nullptr;
		pbc->kurulma.store(2);
		pbc->durum.store(2);
		return;
	}
	{
		std::lock_guard<std::mutex> kilit(g_oynatma_kilit);
		if (pbc->kes.load()) { // stop tam buraya denk geldiyse
			akis->stop();
			akis->close();
			std::fclose(pbc->f);
			pbc->f = nullptr;
			return;
		}
		pbc->akis = akis;
		pbc->kurulma.store(0);
	}
}

int velnosub_abi_audio_play(int h, int64_t d0, int64_t adet) {
	std::lock_guard<std::mutex> lock(g_audio_mutex);
	if (!g_audio.count(h)) { set_err("tanımsız ses tutamacı"); return -1; }
	AudioWave &a = *g_audio.at(h);
	if (d0 < 0 || adet <= 0 || d0 + adet > a.toplam_ornek) {
		set_err("oynatma aralığı dışında");
		return -1;
	}
	if (a.yol.empty()) { set_err("ses yolu boş (kolu kapat-aç)"); return -1; }
	auto pbc = std::make_shared<AudioPlayer>();
	pbc->ilerleme.store(0); // yeni oynatıcı: sayaç sıfırdan başlar
	pbc->yol = a.yol;
	pbc->rate = a.rate;
	pbc->ch_c = a.ch;
	pbc->d0 = d0;
	pbc->adet = adet;
	std::lock_guard<std::mutex> kilit(g_oynatma_kilit);
	ses_kes_kilitli(h); // varsa eski akışı kes
	g_oynatici[h] = pbc;
	std::thread(ses_kurulum_ipligi, h, pbc).detach();
	return 0; // hemen döner; durum sorgusuyla izlenir
}

// durum: -1 oynatma yok, 4 hazırlanıyor, 0 oynatılıyor, 1 boşalma, 2 hata
int velnosub_abi_audio_state(int h) {
	std::lock_guard<std::mutex> kilit(g_oynatma_kilit);
	auto it = g_oynatici.find(h);
	if (it == g_oynatici.end()) return -1;
	if (it->second->kurulma.load() == -1) return 4;
	return it->second->durum.load();
}

// oynatma konumu (kare): yok/hata -1, boşalma d0+adet, aksi d0+ilerleme
int64_t velnosub_abi_audio_position(int h) {
	std::lock_guard<std::mutex> kilit(g_oynatma_kilit);
	auto it = g_oynatici.find(h);
	if (it == g_oynatici.end()) return -1;
	AudioPlayer &p = *it->second;
	if (p.kurulma.load() == 2 || p.durum.load() == 2) return -1;
	if (p.durum.load() == 1) return p.d0 + p.adet;
	return p.d0 + p.ilerleme.load(std::memory_order_relaxed);
}

int velnosub_abi_audio_stop(int h) {
	std::lock_guard<std::mutex> kilit(g_oynatma_kilit);
	ses_kes_kilitli(h);
	return 0;
}
#elif defined(_WIN32)
struct WindowsPlayback {
	std::shared_ptr<AudioWave> audio;
	int64_t start;
	int64_t count;
	std::atomic<int64_t> position;
	std::atomic<int> state{4};
	std::atomic<bool> cancelled{false};
};

static std::map<int, std::shared_ptr<WindowsPlayback>> g_windows_audio;
static std::mutex g_windows_audio_mutex;

static bool play_pcm(WindowsPlayback &playback) {
	auto &audio = *playback.audio;
	std::unique_ptr<std::FILE, decltype(&std::fclose)> stream(open_file(audio.yol.c_str()), &std::fclose);
	if (!stream || seek_file(stream.get(), playback.start * audio.ch * 2, SEEK_SET)) return false;

	struct Buffer {
		WAVEHDR header{};
		std::vector<char> bytes;
	};
	Buffer buffers[3];
	const auto chunk = std::max(audio.rate / 25, 1);
	for (auto &buffer : buffers) {
		buffer.bytes.resize(static_cast<size_t>(chunk) * audio.ch * 2);
		buffer.header.lpData = buffer.bytes.data();
	}

	auto event = CreateEventW(nullptr, FALSE, FALSE, nullptr);
	if (!event) return false;
	WAVEFORMATEX format{};
	format.wFormatTag = WAVE_FORMAT_PCM;
	format.nChannels = static_cast<WORD>(audio.ch);
	format.nSamplesPerSec = audio.rate;
	format.wBitsPerSample = 16;
	format.nBlockAlign = format.nChannels * 2;
	format.nAvgBytesPerSec = format.nSamplesPerSec * format.nBlockAlign;
	HWAVEOUT device = nullptr;
	if (waveOutOpen(&device, WAVE_MAPPER, &format, reinterpret_cast<DWORD_PTR>(event), 0, CALLBACK_EVENT) != MMSYSERR_NOERROR) {
		CloseHandle(event);
		return false;
	}

	int64_t remaining = playback.count;
	bool good = true;
	playback.state.store(0);
	while (good && !playback.cancelled.load()) {
		bool pending = false;
		for (auto &buffer : buffers) {
			auto &header = buffer.header;
			if (header.dwFlags & WHDR_INQUEUE) {
				pending = true;
				continue;
			}
			if (header.dwFlags & WHDR_PREPARED)
				waveOutUnprepareHeader(device, &header, sizeof(header));
			if (!remaining) continue;
			auto frames = static_cast<size_t>(std::min<int64_t>(remaining, chunk));
			if (std::fread(buffer.bytes.data(), format.nBlockAlign, frames, stream.get()) != frames) {
				good = false;
				break;
			}
			header.dwBufferLength = static_cast<DWORD>(frames * format.nBlockAlign);
			if (waveOutPrepareHeader(device, &header, sizeof(header)) != MMSYSERR_NOERROR ||
			    waveOutWrite(device, &header, sizeof(header)) != MMSYSERR_NOERROR) {
				good = false;
				break;
			}
			remaining -= frames;
			pending = true;
		}
		MMTIME position{};
		position.wType = TIME_SAMPLES;
		if (waveOutGetPosition(device, &position, sizeof(position)) == MMSYSERR_NOERROR) {
			if (position.wType == TIME_SAMPLES)
				playback.position.store(playback.start + position.u.sample);
			else if (position.wType == TIME_BYTES)
				playback.position.store(playback.start + position.u.cb / format.nBlockAlign);
		}
		if (!pending) break;
		WaitForSingleObject(event, 20);
	}
	waveOutReset(device);
	for (auto &buffer : buffers)
		if (buffer.header.dwFlags & WHDR_PREPARED)
			waveOutUnprepareHeader(device, &buffer.header, sizeof(buffer.header));
	waveOutClose(device);
	CloseHandle(event);
	return good;
}

int velnosub_abi_audio_stop(int handle) {
	std::lock_guard<std::mutex> lock(g_windows_audio_mutex);
	auto entry = g_windows_audio.find(handle);
	if (entry != g_windows_audio.end()) {
		entry->second->cancelled.store(true);
		g_windows_audio.erase(entry);
	}
	return 0;
}

int velnosub_abi_audio_play(int handle, int64_t start, int64_t count) {
	std::lock_guard<std::mutex> lock(g_audio_mutex);
	auto audio = g_audio.find(handle);
	if (audio == g_audio.end() || start < 0 || count <= 0 || start > audio->second->toplam_ornek ||
	    count > audio->second->toplam_ornek - start) {
		set_err("Oynatma aralığı geçersiz");
		return -1;
	}
	velnosub_abi_audio_stop(handle);
	try {
		auto playback = std::make_shared<WindowsPlayback>();
		playback->audio = audio->second;
		playback->start = start;
		playback->count = count;
		playback->position.store(start);
		{
			std::lock_guard<std::mutex> playing_lock(g_windows_audio_mutex);
			g_windows_audio.emplace(handle, playback);
		}
		std::thread([playback] {
			bool ok = false;
			try { ok = play_pcm(*playback); } catch (...) {}
			if (ok && !playback->cancelled.load())
				playback->position.store(playback->start + playback->count);
			playback->state.store(ok ? 1 : 2);
		}).detach();
		return 0;
	} catch (std::exception const& error) {
		velnosub_abi_audio_stop(handle);
		set_err(error.what());
		return -1;
	}
}

int velnosub_abi_audio_state(int handle) {
	std::lock_guard<std::mutex> lock(g_windows_audio_mutex);
	auto entry = g_windows_audio.find(handle);
	return entry == g_windows_audio.end() ? -1 : entry->second->state.load();
}

int64_t velnosub_abi_audio_position(int handle) {
	std::lock_guard<std::mutex> lock(g_windows_audio_mutex);
	auto entry = g_windows_audio.find(handle);
	return entry == g_windows_audio.end() || entry->second->state.load() == 2
		? -1 : entry->second->position.load();
}
#else
int velnosub_abi_audio_play(int, int64_t, int64_t) {
	set_err("oboe bu derlemede yok (masa kolu)");
	return -1;
}
int velnosub_abi_audio_state(int) { return 0; }
int64_t velnosub_abi_audio_position(int) { return -1; }
int velnosub_abi_audio_stop(int) { return 0; }
#endif

void velnosub_abi_audio_close(int h) {
	std::lock_guard<std::mutex> lock(g_audio_mutex);
#if defined(VELNOSUB_ABI_OBOE) || defined(_WIN32)
	velnosub_abi_audio_stop(h);
#endif
	g_audio.erase(h);
}

void velnosub_abi_close(int h) {
	// P4.6 dilim 2: altyazı kapanınca render şartı da kapanır (sızıntı yolu)
	if (g_r.count(h)) {
		r_close(g_r.at(h));
		g_r.erase(h);
	}
	g_ctx.erase(h);
}

const char *velnosub_abi_last_error() {
	return g_last_error.c_str();
}

// P5.2 dilim C: UTF-8 kod noktası okuyucu (basit deçici; kötü bayt '?')
static unsigned long ft_utf8_oku(const unsigned char *z, int &at) {
	unsigned char c = z[at];
	if ((c & 0x80) == 0) {
		at += 1;
		return c;
	}
	int ek = 0;
	unsigned long cp = 0;
	if ((c & 0xE0) == 0xC0) {
		ek = 1;
		cp = c & 0x1F;
	} else if ((c & 0xF0) == 0xE0) {
		ek = 2;
		cp = c & 0x0F;
	} else if ((c & 0xF8) == 0xF0) {
		ek = 3;
		cp = c & 0x07;
	} else {
		at += 1;
		return '?';
	}
	for (int i = 0; i < ek; ++i) {
		unsigned char d = z[at + 1 + i];
		if ((d & 0xC0) != 0x80) {
			at += ek + 1;
			return '?';
		}
		cp = (cp << 6) | (d & 0x3F);
	}
	at += ek + 1;
	return cp ? cp : '?';
}

// P5.2 dilim C: aegisub.text_extents — upstream auto4 ölçüm kolunun
// mobil hattı. Giriş: font yolu (pkg blob), boyut (piksel, 72dpi), kalin/
// italik/harf aralığı (harf_bos), olcek_x/olcek_y (%100); çıkış out4:
// genişlik, yükseklik, descent, external leading (piksel).
// Formül upstream auto4_base.cpp CalculateTextExtents'un non-WIN32 dalıyla
// aynı yapıdadır: spacing≠0 → harf harf (kerning yok), spacing=0 → tek
// geçiş kerning'li; ölçek normallemesi fontsize/ink-yükseklik; son telafi
// scalex/scaley/100 — büyük ölçüler FreeType 26.6 sabit noktasında.
int velnosub_abi_text_extents(const char *yol_font, double boyut,
                              int kalin, int italik, double harf_bos,
                              double olcek_x, double olcek_y,
                              const char *metin, double *out4) {
	if (!out4 || !metin) {
		set_err("boş çıktı tamponu");
		return -1;
	}
	// upstream kolu girişte sıfırlar: hata bitse bile çıktı tamponu
	// sıfır kalır (arka arkaya çağrıların sayıllarını bozmaz)
	out4[0] = out4[1] = out4[2] = out4[3] = 0;
	if (!yol_font || !*yol_font) {
		set_err("boş font yolu");
		return -1;
	}
	if (boyut <= 0 || boyut > 500) {
		set_err("font boyutu aralık dışı");
		return -1;
	}
	FT_Library ft = nullptr;
	FT_Face face = nullptr;
	if (FT_Init_FreeType(&ft)) {
		set_err("freetype kurulamadı");
		return -1;
	}
	if (FT_New_Face(ft, yol_font, 0, &face)) {
		FT_Done_FreeType(ft);
		set_err(std::string("font yüzü açılamadı: ") + yol_font);
		return -1;
	}
	double size26 = boyut * 64.0;
	if (FT_Set_Char_Size(face, 0,
	                     static_cast<FT_F26Dot6>(size26 + 0.5), 72,
	                     72) != 0) {
		FT_Done_Face(face);
		FT_Done_FreeType(ft);
		set_err("font boyutu kurulamadı");
		return -1;
	}
	if (italik) {
		// sentetik italik: 0.2 eğme (libass koluyla aynı katsayı)
		FT_Matrix mat = {0x10000, 0x3333, 0, 0x10000};
		FT_Set_Transform(face, &mat, nullptr);
	}
	FT_Long yuksek26 = face->size->metrics.height;
	FT_Long asc26 = face->size->metrics.ascender;
	FT_Long desc26 = face->size->metrics.descender;
	double lead26 = static_cast<double>(yuksek26 - (asc26 - desc26));
	const double ek26 = harf_bos * 64.0;
	const bool bosluk_ekli = std::abs(ek26) > 0.5;
	const double kalin_art26 = kalin ? size26 * 0.04 : 0.0;
	double gen26 = 0.0, yuk26 = 0.0, des26 = 0.0, lea26 = 0.0;
	FT_UInt prev_gi = 0;
	int at = 0;
	const unsigned char *z = reinterpret_cast<unsigned char const*>(metin);
		// zero-ink karakter (boşluk gibi): wx kolu font metrik yüksekliği
		// verir; FreeType ink'i 0 geldiği için ascender−descender'a düş
		double b26_zemin =
			static_cast<double>(asc26 - desc26) > 0.0
				? static_cast<double>(asc26 - desc26)
				: size26;
		while (z[at]) {
			unsigned long cp = ft_utf8_oku(z, at);
			FT_UInt gi = cp ? FT_Get_Char_Index(face, cp) : 0;
			if (FT_Load_Glyph(face, gi, FT_LOAD_NO_BITMAP) != 0)
				continue;
			FT_Glyph_Metrics const& m = face->glyph->metrics;
			double a26 = static_cast<double>(face->glyph->advance.x) +
			             kalin_art26;
			if (bosluk_ekli) {
				// upstream spacing dalı: harf harf; kerning devre dışı
				double b26 = m.height > 0
				                 ? static_cast<double>(m.height)
				                 : b26_zemin;
				double scaling = size26 / b26;
				gen26 += (a26 + ek26) * scaling;
				double b_y = b26 * scaling;
				if (b26 > 0.0 && m.height > 0 && b_y > yuk26)
					yuk26 = b_y;
				FT_Long c26 = m.height > m.horiBearingY
				                  ? m.height - m.horiBearingY
				                  : 0;
				double cd =
					static_cast<double>(c26) * scaling;
				if (b26 > 0.0 && cd > des26) des26 = cd;
				double ld = lead26 * scaling;
				if (ld > lea26) lea26 = ld;
			} else {
				// upstream spacing=0 dalı: tek geçiş (kerning dahil)
				gen26 += a26;
				if (FT_HAS_KERNING(face) && prev_gi && gi) {
					FT_Vector kern;
					if (FT_Get_Kerning(face, prev_gi, gi,
					                   FT_KERNING_DEFAULT,
					                   &kern) == 0)
						gen26 += static_cast<double>(kern.x);
				}
				prev_gi = gi;
				if (m.height > 0 &&
				    static_cast<double>(m.height) > yuk26)
					yuk26 = static_cast<double>(m.height);
				FT_Long c26 = m.height > m.horiBearingY
				                  ? m.height - m.horiBearingY
				                  : 0;
				double cd = static_cast<double>(c26);
				if (cd > des26) des26 = cd;
				if (lead26 > lea26) lea26 = lead26;
			}
		}
	// scalex/scaley (%) telafisi + 26.6 → piksel bölmesi (upstream /64)
	out4[0] = olcek_x / 100.0 * gen26 / 64.0;
	out4[1] = olcek_y / 100.0 * yuk26 / 64.0;
	out4[2] = olcek_y / 100.0 * des26 / 64.0;
	out4[3] = olcek_y / 100.0 * lea26 / 64.0;
	FT_Done_Face(face);
	FT_Done_FreeType(ft);
	return 0;
}


// ---- Aegisub paritesi: ayar deposu, betik bilgisi, ekler, sıralama, katlama ----

using MetinAl = void (*)(void *, const char *);

// Liste ayarları satır sonuyla birleştirilir; mantıksal değerler 0/1 yazılır.
extern "C++" {
template<typename T, typename Yaz>
static std::string liste_metni(std::vector<T> const& liste, Yaz&& yaz) {
	std::string cikti;
	bool ilk = true;
	for (auto const& oge : liste) {
		if (!ilk) cikti += '\n';
		ilk = false;
		cikti += yaz(oge);
	}
	return cikti;
}
} // extern "C++"

static std::string sayi_metni(double deger) {
	std::string metin;
	char tampon[64];
	std::snprintf(tampon, sizeof tampon, "%.10g", deger);
	metin = tampon;
	std::replace(metin.begin(), metin.end(), ',', '.');
	return metin;
}

static std::string ayar_metni(agi::OptionValue const& ayar, bool varsayilan) {
	auto metin = [](std::string const& s) { return s; };
	auto tam = [](int64_t n) { return std::to_string(n); };
	auto mantik = [](bool b) { return std::string(b ? "1" : "0"); };
	auto renk = [](agi::Color const& c) { return c.GetHexFormatted(); };
	switch (ayar.GetType()) {
		case agi::OptionType::String: return varsayilan ? ayar.GetDefaultString() : ayar.GetString();
		case agi::OptionType::Int: return tam(varsayilan ? ayar.GetDefaultInt() : ayar.GetInt());
		case agi::OptionType::Double: return sayi_metni(varsayilan ? ayar.GetDefaultDouble() : ayar.GetDouble());
		case agi::OptionType::Color: return renk(varsayilan ? ayar.GetDefaultColor() : ayar.GetColor());
		case agi::OptionType::Bool: return mantik(varsayilan ? ayar.GetDefaultBool() : ayar.GetBool());
		case agi::OptionType::ListString: return liste_metni(varsayilan ? ayar.GetDefaultListString() : ayar.GetListString(), metin);
		case agi::OptionType::ListInt: return liste_metni(varsayilan ? ayar.GetDefaultListInt() : ayar.GetListInt(), tam);
		case agi::OptionType::ListDouble: return liste_metni(varsayilan ? ayar.GetDefaultListDouble() : ayar.GetListDouble(), sayi_metni);
		case agi::OptionType::ListColor: return liste_metni(varsayilan ? ayar.GetDefaultListColor() : ayar.GetListColor(), renk);
		case agi::OptionType::ListBool: return liste_metni(varsayilan ? ayar.GetDefaultListBool() : ayar.GetListBool(), mantik);
	}
	return {};
}

// Dönüş: ayarın türü (agi::OptionType) ya da bilinmeyen ad için -1.
int velnosub_abi_option_get(const char *name, int varsayilan, void *data, MetinAl al) {
	if (!g_ready || !name) { set_err("init çağrılmadı"); return -1; }
	try {
		auto const& ayar = *config::opt->Get(name);
		al(data, ayar_metni(ayar, varsayilan != 0).c_str());
		return static_cast<int>(ayar.GetType());
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_option_set(const char *name, const char *value) {
	if (!g_ready || !name || !value) { set_err("init çağrılmadı"); return -1; }
	try {
		auto &ayar = *config::opt->Get(name);
		std::string const metin(value);
		auto satirlar = [&] {
			std::vector<std::string> parcalar;
			size_t bas = 0;
			while (!metin.empty()) {
				auto son = metin.find('\n', bas);
				parcalar.push_back(metin.substr(bas, son == std::string::npos ? son : son - bas));
				if (son == std::string::npos) break;
				bas = son + 1;
			}
			return parcalar;
		};
		switch (ayar.GetType()) {
			case agi::OptionType::String: ayar.SetString(metin); break;
			case agi::OptionType::Int: ayar.SetInt(std::stoll(metin)); break;
			case agi::OptionType::Double: ayar.SetDouble(std::stod(metin)); break;
			case agi::OptionType::Color: ayar.SetColor(agi::Color(metin)); break;
			case agi::OptionType::Bool: ayar.SetBool(metin == "1"); break;
			case agi::OptionType::ListString: ayar.SetListString(satirlar()); break;
			case agi::OptionType::ListInt: {
				std::vector<int64_t> liste;
				for (auto const& s : satirlar()) liste.push_back(std::stoll(s));
				ayar.SetListInt(std::move(liste));
				break;
			}
			case agi::OptionType::ListBool: {
				std::vector<bool> liste;
				for (auto const& s : satirlar()) liste.push_back(s == "1");
				ayar.SetListBool(std::move(liste));
				break;
			}
			default: set_err("bu ayar türü yazılamıyor"); return -1;
		}
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_options_flush() {
	if (!g_ready) { set_err("init çağrılmadı"); return -1; }
	if (!g_kullanici_ayari) return 0; // kullanıcı klasörü yok: yalnız oturumluk
	try {
		config::opt->Flush();
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_info_get(int h, const char *key, void *data, MetinAl al) {
	try {
		al(data, g_ctx.at(h)->file.GetScriptInfo(key).c_str());
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_info_set(int h, const char *key, const char *value) {
	try {
		auto &file = g_ctx.at(h)->file;
		file.SetScriptInfo(key, value);
		file.Commit("properties", AssFile::COMMIT_SCRIPTINFO);
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

static std::string ProjectProperties::*proje_metni(std::string const& ad) {
	if (ad == "video") return &ProjectProperties::video_file;
	if (ad == "audio") return &ProjectProperties::audio_file;
	if (ad == "timecodes") return &ProjectProperties::timecodes_file;
	if (ad == "keyframes") return &ProjectProperties::keyframes_file;
	if (ad == "scripts") return &ProjectProperties::automation_scripts;
	if (ad == "encoding") return &ProjectProperties::export_encoding;
	return nullptr;
}

static int ProjectProperties::*proje_sayisi(std::string const& ad) {
	if (ad == "active_row") return &ProjectProperties::active_row;
	if (ad == "video_position") return &ProjectProperties::video_position;
	if (ad == "ar_mode") return &ProjectProperties::ar_mode;
	return nullptr;
}

int velnosub_abi_project_get(int h, const char *key, void *data, MetinAl al) {
	try {
		auto const &proje = g_ctx.at(h)->file.Properties;
		if (auto alan = proje_metni(key)) al(data, (proje.*alan).c_str());
		else if (auto sayi = proje_sayisi(key)) al(data, std::to_string(proje.*sayi).c_str());
		else if (std::string(key) == "video_zoom") al(data, sayi_metni(proje.video_zoom).c_str());
		else if (std::string(key) == "ar_value") al(data, sayi_metni(proje.ar_value).c_str());
		else { set_err("bilinmeyen proje alanı"); return -1; }
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_project_set(int h, const char *key, const char *value) {
	try {
		auto &proje = g_ctx.at(h)->file.Properties;
		if (auto alan = proje_metni(key)) proje.*alan = value;
		else if (auto sayi = proje_sayisi(key)) proje.*sayi = std::stoi(value);
		else if (std::string(key) == "video_zoom") proje.video_zoom = std::stod(value);
		else if (std::string(key) == "ar_value") proje.ar_value = std::stod(value);
		else { set_err("bilinmeyen proje alanı"); return -1; }
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// `sira[i]`: yeni i. konuma gelecek eski sıra. Tam bir permütasyon olmalı.
extern "C++" {
template<typename Liste>
static bool listeyi_sirala(Liste &liste, const int *sira, int adet) {
	using Oge = typename Liste::value_type;
	std::vector<Oge *> ogeler;
	for (auto &oge : liste) ogeler.push_back(&oge);
	if (!sira || adet < 0 || static_cast<size_t>(adet) != ogeler.size()) return false;
	std::vector<bool> goruldu(ogeler.size());
	for (int i = 0; i < adet; ++i) {
		if (sira[i] < 0 || sira[i] >= adet || goruldu[sira[i]]) return false;
		goruldu[sira[i]] = true;
	}
	liste.clear(); // intrusive: öğeler silinmez, yalnız bağları çözülür
	for (int i = 0; i < adet; ++i) liste.push_back(*ogeler[sira[i]]);
	return true;
}
} // extern "C++"

int velnosub_abi_events_reorder(int h, const int *sira, int adet) {
	try {
		auto &file = g_ctx.at(h)->file;
		if (!listeyi_sirala(file.Events, sira, adet)) { set_err("satır sırası geçersiz"); return -1; }
		file.Commit("reorder", AssFile::COMMIT_ORDER);
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_styles_reorder(int h, const int *sira, int adet) {
	try {
		auto &file = g_ctx.at(h)->file;
		if (!listeyi_sirala(file.Styles, sira, adet)) { set_err("stil sırası geçersiz"); return -1; }
		file.Commit("style move", AssFile::COMMIT_STYLES);
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// Başka bir altyazı dosyasındaki stilleri al; aynı adlılar güncellenir.
int velnosub_abi_styles_import_script(int h, const char *path) {
	try {
		auto &file = g_ctx.at(h)->file;
		auto const yol = utf8_path(path);
		AssFile kaynak;
		auto okuyucu = SubtitleFormat::GetReader(yol, "utf-8");
		if (!okuyucu) { set_err("okuyucu bulunamadı"); return -1; }
		okuyucu->ReadFile(&kaynak, yol, agi::vfr::Framerate(), "utf-8");
		int adet = 0;
		for (auto const& stil : kaynak.Styles) {
			if (auto mevcut = file.GetStyle(stil.name)) *mevcut = stil;
			else file.Styles.push_back(*new AssStyle(stil));
			++adet;
		}
		file.Commit("style import", AssFile::COMMIT_STYLES);
		return adet;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

using EkAl = void (*)(void *, const char *, int64_t, int);

int velnosub_abi_attachments(int h, void *data, EkAl al) {
	try {
		for (auto const& ek : g_ctx.at(h)->file.Attachments)
			// UU kodlaması 3 baytı 4 karaktere yazar; satır sonları kaba payda kalır.
			al(data, ek.GetFileName().c_str(), static_cast<int64_t>(ek.GetSize()) * 3 / 4,
			   ek.Group() == AssEntryGroup::FONT);
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_attachment_delete(int h, int idx) {
	try {
		auto &file = g_ctx.at(h)->file;
		if (idx < 0 || static_cast<size_t>(idx) >= file.Attachments.size()) { set_err("ek bulunamadı"); return -1; }
		file.Attachments.erase(file.Attachments.begin() + idx);
		file.Commit("attachment", AssFile::COMMIT_ATTACHMENT);
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_attachment_extract(int h, int idx, const char *path) {
	try {
		g_ctx.at(h)->file.Attachments.at(idx).Extract(utf8_path(path));
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_attach_file(int h, const char *path) {
	try {
		auto &file = g_ctx.at(h)->file;
		file.InsertAttachment(utf8_path(path));
		file.Commit("attachment", AssFile::COMMIT_ATTACHMENT);
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// `fps <= 0`: kare hızı gerektirmeyen biçimler için varsayılan.
int velnosub_abi_save_as(int h, const char *path, const char *encoding, double fps) {
	try {
		auto const yol = utf8_path(path);
		auto yazici = SubtitleFormat::GetWriter(yol);
		if (!yazici) { set_err("yazıcı bulunamadı: " + std::string(path)); return -1; }
		g_ctx.at(h)->file.CleanExtradata();
		yazici->WriteFile(&g_ctx.at(h)->file, yol,
		                  fps > 0 ? agi::vfr::Framerate(fps) : agi::vfr::Framerate(), encoding);
		return 0;
	}
	catch (agi::Exception const& e) { set_err(e.GetMessage()); }
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

using KatAl = void (*)(void *, int, int, int, int);

// Aegisub'ın katlama kaydı: "taraf;kapalı;kimlik" (0 = başlangıç, 1 = bitiş).
int velnosub_abi_folds(int h, void *data, KatAl al) {
	try {
		auto const &file = g_ctx.at(h)->file;
		int satir = 0;
		for (auto const& olay : file.Events) {
			for (auto const& kayit : file.GetExtradata(olay.ExtradataIds.get())) {
				int taraf, kapali, kimlik;
				if (kayit.key == "_aegi_folddata" &&
				    std::sscanf(kayit.value.c_str(), "%d;%d;%d", &taraf, &kapali, &kimlik) == 3)
					al(data, satir, taraf, kapali, kimlik);
			}
			++satir;
		}
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

int velnosub_abi_fold_set(int h, int satir, const char *deger) {
	try {
		auto &file = g_ctx.at(h)->file;
		if (satir < 0 || satir >= static_cast<int>(file.Events.size())) { set_err("satır bulunamadı"); return -1; }
		auto &olay = *std::next(file.Events.begin(), satir);
		if (deger && *deger) file.SetExtradataValue(olay, "_aegi_folddata", deger);
		else file.DeleteExtradataValue(olay, "_aegi_folddata");
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// Satırın `key` adlı ek verisi; kayıt yoksa geri çağrı hiç çalışmaz.
int velnosub_abi_extradata_get(int h, int satir, const char *key, void *data, MetinAl al) {
	try {
		auto const &file = g_ctx.at(h)->file;
		if (satir < 0 || satir >= static_cast<int>(file.Events.size())) { set_err("satır bulunamadı"); return -1; }
		auto const &olay = *std::next(file.Events.begin(), satir);
		for (auto const& kayit : file.GetExtradata(olay.ExtradataIds.get()))
			if (kayit.key == key) al(data, kayit.value.c_str());
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// Satırın ek verisini yazar; boş değer kaydı siler.
int velnosub_abi_extradata_set(int h, int satir, const char *key, const char *deger) {
	try {
		auto &file = g_ctx.at(h)->file;
		if (satir < 0 || satir >= static_cast<int>(file.Events.size())) { set_err("satır bulunamadı"); return -1; }
		auto &olay = *std::next(file.Events.begin(), satir);
		if (deger && *deger) file.SetExtradataValue(olay, key, deger);
		else file.DeleteExtradataValue(olay, key);
		return 0;
	}
	catch (std::exception const& e) { set_err(e.what()); }
	return -1;
}

// Seçili ses aralığını PCM WAV olarak yaz.
int velnosub_abi_audio_clip(int h, int64_t bas, int64_t adet, const char *path) {
	std::shared_ptr<AudioWave> ses;
	{
		std::lock_guard<std::mutex> lock(g_audio_mutex);
		auto bulunan = g_audio.find(h);
		if (bulunan == g_audio.end()) { set_err("tanımsız ses tutamacı"); return -1; }
		ses = bulunan->second;
	}
	int64_t const kare = ses->ch * 2LL;
	if (bas < 0 || adet <= 0 || bas > ses->toplam_ornek - adet || adet > (0xFFFFFFFFLL - 36) / kare) {
		set_err("ses aralığı geçersiz");
		return -1;
	}
	std::unique_ptr<std::FILE, int (*)(std::FILE *)> giris(open_file(ses->yol.c_str()), &std::fclose);
	std::unique_ptr<std::FILE, int (*)(std::FILE *)> cikis(open_file(path, true), &std::fclose);
	if (!giris || !cikis || seek_file(giris.get(), bas * kare, SEEK_SET) != 0) {
		set_err("ses klibi dosyası açılamadı");
		return -1;
	}
	unsigned char baslik[44] = {'R','I','F','F',0,0,0,0,'W','A','V','E','f','m','t',' ',16,0,0,0,1,0};
	auto yaz32 = [&](int konum, uint32_t n) { for (int i = 0; i < 4; ++i) baslik[konum + i] = (n >> (8 * i)) & 0xFF; };
	auto yaz16 = [&](int konum, uint32_t n) { for (int i = 0; i < 2; ++i) baslik[konum + i] = (n >> (8 * i)) & 0xFF; };
	yaz32(4, static_cast<uint32_t>(36 + adet * kare));
	yaz16(22, ses->ch);
	yaz32(24, ses->rate);
	yaz32(28, static_cast<uint32_t>(ses->rate * kare));
	yaz16(32, static_cast<uint32_t>(kare));
	yaz16(34, 16);
	std::memcpy(baslik + 36, "data", 4);
	yaz32(40, static_cast<uint32_t>(adet * kare));
	bool tamam = std::fwrite(baslik, 1, sizeof baslik, cikis.get()) == sizeof baslik;
	std::vector<char> tampon(1 << 16);
	for (int64_t kalan = adet * kare; tamam && kalan > 0;) {
		auto n = static_cast<size_t>(std::min<int64_t>(kalan, tampon.size()));
		tamam = std::fread(tampon.data(), 1, n, giris.get()) == n &&
		        std::fwrite(tampon.data(), 1, n, cikis.get()) == n;
		kalan -= n;
	}
	if (std::fclose(cikis.release()) != 0) tamam = false;
	if (!tamam) {
		delete_file(path);
		set_err("ses klibi yazılamadı");
		return -1;
	}
	return 0;
}

// Medya kapsayıcısına gömülü yazı tiplerini `klasor` altına çıkarır. Dosya
// adları güvenilmezdir: yalnız son bileşen ve bilinen uzantılar kabul edilir.
int velnosub_abi_media_fonts(const char *path, const char *klasor, void *data, MetinAl al) {
	if (!g_ready || !path || !klasor) { set_err("medya yolu boş"); return -1; }
	AVFormatContext *fmt = nullptr;
	if (avformat_open_input(&fmt, path, nullptr, nullptr) < 0) {
		set_err("medya açılamadı: " + std::string(path));
		return -1;
	}
	int adet = 0;
	try {
		for (unsigned i = 0; i < fmt->nb_streams; ++i) {
			auto const *akis = fmt->streams[i];
			auto const *par = akis->codecpar;
			if (par->codec_type != AVMEDIA_TYPE_ATTACHMENT || !par->extradata || par->extradata_size <= 0) continue;
			auto const *ad = av_dict_get(akis->metadata, "filename", nullptr, 0);
			if (!ad || !ad->value) continue;
			std::string isim(ad->value);
			auto kesme = isim.find_last_of("/\\:");
			if (kesme != std::string::npos) isim.erase(0, kesme + 1);
			for (auto &c : isim)
				if (static_cast<unsigned char>(c) < 32 || std::strchr("<>\"|?*", c)) c = '_';
			auto nokta = isim.rfind('.');
			if (nokta == std::string::npos || nokta == 0) continue;
			auto uzanti = boost::to_lower_copy(isim.substr(nokta));
			if (uzanti != ".ttf" && uzanti != ".otf" && uzanti != ".ttc" && uzanti != ".otc") continue;
			auto hedef = (std::filesystem::u8path(klasor) / std::filesystem::u8path(isim)).u8string();
			auto dosya = open_file(hedef.c_str(), true);
			if (!dosya) throw std::runtime_error("yazı tipi yazılamadı: " + hedef);
			auto n = static_cast<size_t>(par->extradata_size);
			bool tamam = std::fwrite(par->extradata, 1, n, dosya) == n;
			tamam = std::fclose(dosya) == 0 && tamam;
			if (!tamam) throw std::runtime_error("yazı tipi yazılamadı: " + hedef);
			al(data, hedef.c_str());
			++adet;
		}
	}
	catch (std::exception const& e) {
		avformat_close_input(&fmt);
		set_err(e.what());
		return -1;
	}
	avformat_close_input(&fmt);
	return adet;
}

} // extern "C"

#ifdef __ANDROID__
namespace {
std::mutex document_mutex;
int document_status = 0;
std::string document_path;
std::atomic<bool> close_requested{false};
using WakeEditor = void (*)();
std::atomic<WakeEditor> wake_editor{nullptr};

void wake_document_ui() {
	if (auto wake = wake_editor.load())
		wake();
}

jbyteArray document_bytes(JNIEnv *env, const char *value) {
	auto size = static_cast<jsize>(std::strlen(value));
	auto bytes = env->NewByteArray(size);
	if (bytes && size)
		env->SetByteArrayRegion(bytes, 0, size, reinterpret_cast<const jbyte *>(value));
	return bytes;
}
}

extern "C" JNIEXPORT void JNICALL
Java_com_velnoxy_velnosubui_DocumentActivity_documentResult(
	JNIEnv *env, jclass, jint status, jbyteArray path) {
	{
		std::lock_guard<std::mutex> lock(document_mutex);
		auto len = env->GetArrayLength(path);
		document_path.resize(len);
		if (len)
			env->GetByteArrayRegion(path, 0, len, reinterpret_cast<jbyte *>(document_path.data()));
		document_status = env->ExceptionCheck() ? -1 : status;
	}
	wake_document_ui();
}

extern "C" JNIEXPORT void JNICALL
Java_com_velnoxy_velnosubui_DocumentActivity_requestClose(JNIEnv *, jclass) {
	close_requested.store(true);
	wake_document_ui();
}

namespace {
std::mutex appearance_mutex;
std::uint32_t appearance[5] = {};
}

extern "C" JNIEXPORT void JNICALL
Java_com_velnoxy_velnosubui_DocumentActivity_appearanceChanged(
	JNIEnv *, jclass, jint dark, jint light_accent, jint dark_accent, jint light_surface, jint dark_surface) {
	{
		std::lock_guard<std::mutex> lock(appearance_mutex);
		appearance[0] = dark ? 2 : 1;
		appearance[1] = static_cast<std::uint32_t>(light_accent);
		appearance[2] = static_cast<std::uint32_t>(dark_accent);
		appearance[3] = static_cast<std::uint32_t>(light_surface);
		appearance[4] = static_cast<std::uint32_t>(dark_surface);
	}
	wake_document_ui();
}

extern "C" void velnosub_abi_appearance(std::uint32_t *out) {
	std::lock_guard<std::mutex> lock(appearance_mutex);
	std::copy_n(appearance, 5, out);
}

extern "C" int velnosub_abi_document_take_close() {
	return close_requested.exchange(false);
}

extern "C" void velnosub_abi_document_set_wake(WakeEditor wake) {
	wake_editor.store(wake);
}

extern "C" int velnosub_abi_document_pick(JavaVM *vm, jobject activity,
                                         int kind, const char *path, const char *title) {
	JNIEnv *env = nullptr;
	bool attached = vm->GetEnv(reinterpret_cast<void **>(&env), JNI_VERSION_1_6) == JNI_EDETACHED;
	if (attached && vm->AttachCurrentThread(&env, nullptr) != JNI_OK)
		return -1;
	if (!env)
		return -1;

	auto cls = env->GetObjectClass(activity);
	bool ok = false;
	if (kind < 0) {
		auto method = cls ? env->GetMethodID(cls, "closeEditor", "()V") : nullptr;
		if (method)
			env->CallVoidMethod(activity, method);
		ok = method && !env->ExceptionCheck();
	} else {
		{
			std::lock_guard<std::mutex> lock(document_mutex);
			document_status = 0;
			document_path.clear();
		}
		auto method = cls ? env->GetMethodID(cls, "pickDocument", "(I[B[B)V") : nullptr;
		auto jpath = method ? document_bytes(env, path) : nullptr;
		auto jtitle = jpath && !env->ExceptionCheck() ? document_bytes(env, title) : nullptr;
		if (jtitle && !env->ExceptionCheck()) {
			env->CallVoidMethod(activity, method, kind, jpath, jtitle);
			ok = !env->ExceptionCheck();
		}
		env->DeleteLocalRef(jtitle);
		env->DeleteLocalRef(jpath);
	}
	if (env->ExceptionCheck())
		env->ExceptionClear();
	env->DeleteLocalRef(cls);
	if (attached)
		vm->DetachCurrentThread();
	return ok ? 0 : -1;
}

extern "C" int velnosub_abi_document_poll(char *path, size_t len) {
	std::lock_guard<std::mutex> lock(document_mutex);
	int status = document_status;
	document_status = 0;
	if (status == 1 || status == -1) {
		if (document_path.size() >= len)
			return -1;
		std::memcpy(path, document_path.c_str(), document_path.size() + 1);
	}
	return status;
}
#endif
