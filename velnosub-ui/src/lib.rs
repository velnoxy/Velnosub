//! velnosub — arayüz kütüphanesi (P4.8 dilim 2).
//!
//! İki giriş: host masaüstünde `calistir_env` (bin), Android'de
//! `android_main` (cdylib, NativeActivity). Uygulama kurulumu (tema +
//! GridApp + run_native) ortak `kos` içinde; iki koşum da aynı kapıyı
//! kullanır, davranış birebir.

pub mod abi;
pub mod ass_tags;
pub mod audio_timing;
pub mod layout;
mod hotkeys;
mod betik;
mod islemler;
mod timing_processor;
pub mod visual_geom;
mod perspective;
mod yol;
mod video_metadata;
mod spelling;
mod presence;
mod esanlam;
mod medusa;
mod guncelleme;
#[cfg(windows)]
mod windows;

use eframe::egui;
use egui::ViewportBuilder;

/// VELNOSUB_OPEN / VELNOSUB_SAVE ortam değişkenlerinden koşum — host bin.
pub fn calistir_env() {
	#[cfg(windows)]
	if let Err(error) = windows::prepare() {
		windows::error(&error.to_string());
		return;
	}
	let open = std::env::var("VELNOSUB_OPEN").ok()
		.or_else(|| std::env::args_os().nth(1).map(|file| file.to_string_lossy().into_owned()));
	let save = std::env::var("VELNOSUB_SAVE").ok();
	calistir(open, save);
}

/// Açıkça yollu koşum: open altyazı yolu, save Kayıt hedefi.
pub fn calistir(open: Option<String>, save: Option<String>) {
	#[cfg_attr(not(windows), allow(unused_mut))]
	let (mut size, minimum): ([f32; 2], [f32; 2]) = if cfg!(windows) {
		([1280.0, 810.0], [720.0, 470.0])
	} else {
		([440.0, 320.0], [300.0, 240.0])
	};
	// İlk boyut ekranın çalışma alanına sığmalı: sabit boyut küçük/ölçekli ekranlarda
	// alt kenarı (durum çubuğu) ekran dışına taşırıyordu.
	#[cfg(windows)]
	if let Some([gen, yuk]) = windows::calisma_alani() {
		size[0] = size[0].min((gen - 24.0).max(minimum[0]));
		size[1] = size[1].min((yuk - 72.0).max(minimum[1]));
	}
	let viewport = ViewportBuilder::default().with_inner_size(size)
		.with_min_inner_size(minimum).with_title("Velnosub").with_icon(simge());
	#[cfg_attr(not(windows), allow(unused_mut))]
	let mut options = eframe::NativeOptions {
		viewport,
		centered: true,
		..Default::default()
	};
	#[cfg(windows)]
	medusa::dinle(&mut options);
	kos(open, save, options);
}

/// Velnosub logosu. egui simgeyi adresine göre karşılaştırdığından bir kez çözülür.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub(crate) fn simge() -> std::sync::Arc<eframe::egui::IconData> {
	static SIMGE: std::sync::OnceLock<std::sync::Arc<eframe::egui::IconData>> = std::sync::OnceLock::new();
	SIMGE.get_or_init(|| std::sync::Arc::new(
		eframe::icon_data::from_png_bytes(include_bytes!("../assets/velnosub.png")).expect("gömülü logo"),
	)).clone()
}

/// Ortak tapa: run_native + AppCreation kurulumu (tema: ayar_yukle →
/// stil_tamir; GridApp). Host ve Android aynı yolu kullanır.
fn kos(
	open: Option<String>,
	save: Option<String>,
	options: eframe::NativeOptions,
) {
	if let Err(e) = eframe::run_native(
		"velnosub",
		options,
		Box::new(move |cc| {
			// kayıtlı tema başlangıçta uygulanır (koyu varsayılan);
			// kontrast tamiri egui'nin soluk metnini AA uyumlu yapar
			let ayar = abi::ayar_yukle();
			let tema = match ayar.tema.as_deref() {
				Some("acik") => abi::Tema::Acik,
				_ => abi::Tema::Koyu,
			};
			let visuals = match tema {
				abi::Tema::Koyu => egui::Visuals::dark(),
				abi::Tema::Acik => egui::Visuals::light(),
			};
			cc.egui_ctx.all_styles_mut(|st| {
				st.visuals = visuals.clone();
				abi::stil_tamir(st, tema);
			});
			// P8.1: Material Icons gömülü font — tüm menü/düğme ikonları.
			// Ailelere SON sıradan eklenir; metin glifleri DejaVu'da kalır.
			cc.egui_ctx.set_fonts(yazi_tipleri());
			Ok(Box::new(abi::GridApp::new(open, save)))
		}),
	) {
		#[cfg(target_os = "android")]
		not_yaz(&format!("A3 run_native HATA: {e}"));
		#[cfg(windows)]
		windows::error(&e.to_string());
		eprintln!("eframe error: {e}");
	}
	#[cfg(target_os = "android")]
	not_yaz("A3 run_native kapandı");
}

// Android girişi: ANativeActivity_onCreate glue'u android-activity'nin
// kendisinden gelir (native-activity feature, eframe zinciri üzerinden
// etkin); burada yalnız android_main sağlanır.
//
// P4.8.1 teşhis: filesDir/velnosub-boot.txt'e adım-adım breadcrumb —
// logcat erişilemezse de çökme noktası tek bakışta görülür.
#[cfg(target_os = "android")]
static BOOT_YOL: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
#[cfg(target_os = "android")]
static EXT_YOL: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
#[cfg(target_os = "android")]
static BAS: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

// liblog.so platform kütüphanesi: MAIN buffer'a yazar — çökme sonrası
// `logcat -d -s velnosub` ile okunur (crash buffer bu ortamda okunamıyor)
#[cfg(target_os = "android")]
extern "C" {
	fn __android_log_print(prio: i32, tag: *const std::os::raw::c_char, fmt: *const std::os::raw::c_char, ...) -> i32;
}

#[cfg(target_os = "android")]
unsafe fn android_log(not: &str) {
	let tag = b"velnosub\0".as_ptr().cast::<std::os::raw::c_char>();
	let fmt = b"%s\0".as_ptr().cast::<std::os::raw::c_char>();
	let mesaj = std::ffi::CString::new(not).unwrap_or_default();
	let _ = __android_log_print(4, tag, fmt, mesaj.as_ptr());
}

// breadcrumb: logd + filesDir + dış filesDir (termux'a "tüm dosyalar" izni
// verildiyse proot /mnt/sdcard/Android/data/com.velnoxy.velnosubui/files
// içinden doğrudan okunur — logcat erişilemese bile kanıt dışarı çıkar)
#[cfg(target_os = "android")]
fn not_yaz(not: &str) {
	use std::io::Write;
	unsafe { android_log(not) };
	let ms = BAS.get().map(|b| b.elapsed().as_millis()).unwrap_or(0);
	let satir = format!("[{ms}] {not}\n");
	for yol in [BOOT_YOL.get(), EXT_YOL.get()].into_iter().flatten() {
		let sonuc = std::fs::OpenOptions::new()
			.create(true)
			.append(true)
			.open(yol)
			.and_then(|mut f| f.write_all(satir.as_bytes()));
		if let Err(e) = sonuc {
			eprintln!("velnosub breadcrumb yazılamadı {}: {e}", yol.display());
		}
	}
}

// .init_array: lib dlopen anında (android_main'den önce) tetiklenir —
// "L0 lib yüklendi" işareti düşmezse çökme linker/DT_NEEDED katmanındadır
#[cfg(target_os = "android")]
#[used]
#[link_section = ".init_array"]
static LIB_YUKLENDI_ISARETI: extern "C" fn() = lib_yuklendi_isareti;

#[cfg(target_os = "android")]
extern "C" fn lib_yuklendi_isareti() {
	unsafe { android_log("L0 libvelnosub_ui.so yuklendi (init_array)") };
}

#[cfg(target_os = "android")]
static DOCUMENT_ACTIVITY: std::sync::Mutex<Option<android_activity::AndroidApp>> =
	std::sync::Mutex::new(None);

/// Sistem çubukları ve klavyenin pencereden kapladığı pay: sol, üst, sağ, alt (piksel).
#[cfg(target_os = "android")]
pub(crate) static KENARLAR: std::sync::Mutex<[i32; 4]> = std::sync::Mutex::new([0; 4]);

/// `DocumentActivity.insetsChanged`; `jint` i32 olduğundan `jni` paketine gerek yok.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn Java_com_velnoxy_velnosubui_DocumentActivity_insetsChanged(
	_env: *mut std::ffi::c_void, _sinif: *mut std::ffi::c_void, sol: i32, ust: i32, sag: i32, alt: i32,
) {
	*KENARLAR.lock().unwrap_or_else(|e| e.into_inner()) = [sol, ust, sag, alt];
	abi::belge_arayuzunu_uyandir();
}

/// Klavyenin tuş olayıyla gelmeyen düzenlemeleri.
#[cfg(target_os = "android")]
pub(crate) static KLAVYE: std::sync::LazyLock<std::sync::Mutex<abi::klavye::Kuyruk>> = std::sync::LazyLock::new(Default::default);

/// `DocumentActivity.textInput`: sıradaki düzenlemenin tek bir Unicode karakteri.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn Java_com_velnoxy_velnosubui_DocumentActivity_textInput(
	_env: *mut std::ffi::c_void, _sinif: *mut std::ffi::c_void, kod: i32,
) {
	if let Some(harf) = u32::try_from(kod).ok().and_then(char::from_u32) {
		KLAVYE.lock().unwrap_or_else(|e| e.into_inner()).yazi.push(harf);
	}
}

/// `DocumentActivity.textEdit`: biriken metni `bas..son` yerine koyar; `bas < 0`: imlecin yerine.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn Java_com_velnoxy_velnosubui_DocumentActivity_textEdit(
	_env: *mut std::ffi::c_void, _sinif: *mut std::ffi::c_void, bas: i32, son: i32, secim_bas: i32, secim_son: i32, sira: i32,
) {
	let konum = |deger: i32| deger.max(0) as usize;
	let mut kuyruk = KLAVYE.lock().unwrap_or_else(|e| e.into_inner());
	let metin = std::mem::take(&mut kuyruk.yazi);
	kuyruk.isler.push_back(abi::klavye::Is {
		parca: (bas >= 0).then(|| (konum(bas), konum(son))), metin, secim: (konum(secim_bas), konum(secim_son)), sira,
	});
	drop(kuyruk);
	abi::belge_arayuzunu_uyandir();
}

/// Odaktaki alanın metni ya da imleci değiştiyse klavyeye bildirir (`DocumentActivity.textState`).
#[cfg(target_os = "android")]
pub(crate) fn klavyeye_bildir(ctx: &eframe::egui::Context) {
	static SON: std::sync::Mutex<Option<abi::klavye::Durum>> = std::sync::Mutex::new(None);
	if abi::klavye::klavye_istensin(ctx) {
		if let Some(app) = DOCUMENT_ACTIVITY.lock().unwrap_or_else(|e| e.into_inner()).as_ref() { app.show_soft_input(true); }
	}
	let Some(durum) = KLAVYE.lock().unwrap_or_else(|e| e.into_inner()).durum(ctx) else { return };
	let mut son = SON.lock().unwrap_or_else(|e| e.into_inner());
	if son.as_ref() == Some(&durum) { return; }
	let app = DOCUMENT_ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
	let Some(app) = app.as_ref() else { return };
	let sonuc = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }.attach_current_thread(|env| -> jni::errors::Result<()> {
		let etkinlik = unsafe { jni::objects::JObject::from_raw(env, app.activity_as_ptr().cast()) };
		let metin = env.new_string(&durum.metin)?;
		env.call_method(&etkinlik, jni::jni_str!("textState"), jni::jni_sig!("(Ljava/lang/String;IIII)V"), &[
			jni::JValue::Object(&metin), jni::JValue::Int(durum.secim.0 as i32), jni::JValue::Int(durum.secim.1 as i32),
			jni::JValue::Int(durum.alan), jni::JValue::Int(durum.sira),
		])?;
		Ok(())
	});
	if sonuc.is_ok() { *son = Some(durum); }
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
	*DOCUMENT_ACTIVITY.lock().unwrap_or_else(|e| e.into_inner()) = Some(app.clone());
	// --- alpha kapsam (ruling 5): asset kopyası + tek örnek açılış ---
	// internal_data_path: android-activity-0.6.1/src/lib.rs:1272
	let _ = BAS.set(std::time::Instant::now());
	let baz = match app.internal_data_path() {
		Some(y) => y,
		None => {
			let mesaj = "internal_data_path yok — koşum atlandı";
			eprintln!("velnosub: {mesaj}");
			return;
		}
	};
	if BOOT_YOL.set(baz.join("velnosub-boot.txt")).is_ok() {
		std::panic::set_hook(Box::new(|info| {
			let nerede = info
				.location()
				.map(|l| format!("{}:{}", l.file(), l.line()))
				.unwrap_or_else(|| "?".to_string());
			not_yaz(&format!("PANIC {nerede}: {info}"));
		}));
	}
	if let Some(dis) = app.external_data_path() {
		// dış filesDir: /storage/emulated/0/Android/data/<pkg>/files —
		// termux "tüm dosyalar" izniyle proot üzerinde OKUNUR
		let _ = EXT_YOL.set(dis.join("velnosub-boot.txt"));
		// P4.8.2 N3: video/ses rish ile buraya konur; abi.rs menüsü bu
		// dizini tarar (uzanti_listele)
		std::env::set_var("VELNOSUB_EXTDIR", &dis);
	}
	// The core resolves its paths during initialization. NativeActivity does
	// not supply the shell's HOME and /tmp is unavailable on Android.
	let cache = baz.join("cache");
	let cache = if std::fs::create_dir_all(&cache).is_ok() { &cache } else { &baz };
	std::env::set_var("HOME", &baz);
	std::env::set_var("TMPDIR", cache);
	std::env::set_var("VELNOSUB_CACHE", cache);
	not_yaz("A0 android_main girdi");
	not_yaz(&format!(
		"A1 filesDir={} sdk={}",
		baz.display(),
		android_activity::AndroidApp::sdk_version()
	));
	// filesDir'e karaskel-dene.ass + DejaVuSans.ttf kopyala
	// (asset_manager: lib.rs:1030; ndk-0.9.0 asset.rs:47/225)
	not_yaz("A1b asset kopyası başlıyor");
	// asset yolları APK içinde assets/velnosub/ altında (aapt list kanıtı)
	varlik_yaz(&app, "velnosub/karaskel-dene.ass", &baz.join("karaskel-dene.ass"));
	not_yaz("A1c karaskel-dene.ass tamam");
	varlik_yaz(&app, "velnosub/DejaVuSans.ttf", &baz.join("DejaVuSans.ttf"));
	not_yaz("A1d DejaVuSans.ttf tamam");
	varlik_yaz(&app, "velnosub/default_config.json", &baz.join("default_config.json"));
	not_yaz("A1e default_config.json tamam");
	let bundled = baz.join("bundled");
	let include_dir = bundled.join("automation/include");
	if std::fs::create_dir_all(include_dir.join("aegisub")).is_ok() {
		for name in [
			"karaskel.lua", "karaskel-auto4.lua", "utils.lua", "utils-auto4.lua",
			"unicode.lua", "cleantags.lua", "moonscript.lua", "lfs.lua", "re.lua",
			"aegisub/argcheck.moon", "aegisub/ffi.moon", "aegisub/lfs.moon",
			"aegisub/re.moon", "aegisub/unicode.moon", "aegisub/util.moon",
		] {
			varlik_yaz(&app, &format!("velnosub/share/lua/inc/{name}"), &include_dir.join(name));
		}
		std::env::set_var("VELNOSUB_AEGIINC", &include_dir);
		std::env::set_var("VELNOSUB_DATA_DIR", bundled);
	}
	let scripts = baz.join("scripts");
	if std::fs::create_dir_all(&scripts).is_ok() {
		std::env::set_var("VELNOSUB_SCRIPT_DIR", scripts);
	}
	std::env::set_var("VELNOSUB_USER_DIR", &baz);
	let modules = baz.join("automation/include");
	if std::fs::create_dir_all(&modules).is_ok() {
		std::env::set_var("VELNOSUB_MODULE_DIR", modules);
	}

	// abi.rs CWD-fallbacklerini abs yola bağla (Android'de cwd=/ = read-only);
	// fonts/config/ayar kayıt dosyaları filesDir'den okunur/yazılır
	std::env::set_var("VELNOSUB_CONFIG_JSON", baz.join("default_config.json"));
	std::env::set_var("VELNOSUB_UI_JSON", baz.join("velnosub-ui.json"));
	std::env::set_var("VELNOSUB_FONT", baz.join("DejaVuSans.ttf"));
	not_yaz("A1f VE env yolları set edildi");

	let viewport = ViewportBuilder::default()
		.with_inner_size([440.0, 320.0])
		.with_min_inner_size([300.0, 240.0])
		.with_title("velnosub");
	// eframe 0.37: android_app zorunlu alan — event-loop'u eframe kendisi
	// builder.with_android_app(native_options.android_app) ile kurar
	// (run.rs:47-56); bizim event_loop_builder hook'u artık çift uygulama
	// yapardı — kaldırıldı, alan doğrudan geçilir
	let mut options = eframe::NativeOptions {
		viewport,
		android_app: Some(app),
		..Default::default()
	};
	not_yaz("A2 event-loop kurulum tamam — run_native çağrılıyor");
	kos(None, None, options);
}

/// APK varlığı asset manager'dan okur filesDir'e yazar (mevcutsa üstüne).
#[cfg(target_os = "android")]
fn varlik_yaz(app: &android_activity::AndroidApp, ad: &str, hedef: &std::path::Path) {
	let ad_c = match std::ffi::CString::new(ad) {
		Ok(y) => y,
		Err(_) => return,
	};
	let sonuc = match app.asset_manager().open(ad_c.as_c_str()) {
		Some(mut ust) => ust
			.buffer()
			.and_then(|dizi| std::fs::write(hedef, dizi)),
		None => {
			not_yaz(&format!("V0 asset manager'da yok: {ad}"));
			eprintln!("velnosub: asset yok: {ad}");
			return;
		}
	};
	if let Err(e) = sonuc {
		not_yaz(&format!(
			"V1 asset kopyası olmaz {ad} → {}: {e}",
			hedef.display()
		));
		eprintln!(
			"velnosub: asset kopyası olmaz {ad} → {}: {e}",
			hedef.display()
		);
	}
}

/// egui yazı tipleri, simgeler ve normal ailede bulunmayan ⋯ → ▼ için Hack yedeği.
fn yazi_tipleri() -> eframe::egui::FontDefinitions {
	let mut fonts = eframe::egui::FontDefinitions::default();
	fonts.font_data.insert(
		"material".to_owned(),
		std::sync::Arc::new(eframe::egui::FontData::from_static(include_bytes!("../assets/MaterialIcons-Regular.ttf"))),
	);
	// Simgeler sona eklenir; metin glifleri asıl yazı tiplerinde kalır.
	for aile in [eframe::egui::FontFamily::Proportional, eframe::egui::FontFamily::Monospace] {
		fonts.families.entry(aile).or_default().push("material".to_owned());
	}
	fonts.families.entry(eframe::egui::FontFamily::Proportional).or_default().push("Hack".to_owned());
	fonts
}

#[cfg(test)]
mod yazi_tipi_testleri {
	#[test]
	fn arayuz_karakterleri_kutu_cikmaz() {
		let ctx = eframe::egui::Context::default();
		ctx.set_fonts(super::yazi_tipleri());
		ctx.run_ui(eframe::egui::RawInput::default(), |_| {}).textures_delta.clear();
		for aile in [eframe::egui::FontId::proportional(14.0), eframe::egui::FontId::monospace(14.0)] {
			for harf in "⋯→▼…—·×ğĞıİşŞ".chars() {
				assert!(ctx.fonts_mut(|f| f.has_glyph(&aile, harf)), "{aile:?} {harf}");
			}
		}
	}
}
